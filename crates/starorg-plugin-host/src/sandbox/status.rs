//! The `status` action: every plugin may say how it is doing, in closed codes. The words and
//! where they are shown are the host's.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{Action, StatusAction};

use super::service::{Cx, Outcome, Service, StopCause};
use crate::host::lock;

/// Changes of the shown status in any second; the newest one is shown when there is room.
pub const STATUS_PER_SECOND: usize = 4;
const WINDOW: Duration = Duration::from_secs(1);

/// The status a running plugin last reported. `None` while it does not run.
pub struct StatusBoard {
    now: Mutex<Option<StatusAction>>,
    on_change: Box<dyn Fn() + Send + Sync>,
}

impl StatusBoard {
    /// `on_change` runs on the plugin's thread and must not wait.
    pub fn new(on_change: impl Fn() + Send + Sync + 'static) -> Arc<StatusBoard> {
        Arc::new(StatusBoard {
            now: Mutex::default(),
            on_change: Box::new(on_change),
        })
    }

    pub fn get(&self) -> Option<StatusAction> {
        lock(&self.now).clone()
    }

    fn set(&self, new: Option<StatusAction>) {
        let changed = {
            let mut now = lock(&self.now);
            let changed = *now != new;
            *now = new;
            changed
        };
        if changed {
            (self.on_change)();
        }
    }
}

pub(crate) struct StatusService {
    board: Arc<StatusBoard>,
    shown: VecDeque<Instant>,
    waiting: Option<StatusAction>,
}

impl StatusService {
    pub fn new(board: Arc<StatusBoard>) -> StatusService {
        StatusService {
            board,
            shown: VecDeque::new(),
            waiting: None,
        }
    }

    fn show(&mut self, now: Instant) {
        while self
            .shown
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= WINDOW)
        {
            self.shown.pop_front();
        }
        if self.shown.len() < STATUS_PER_SECOND
            && let Some(status) = self.waiting.take()
        {
            self.shown.push_back(now);
            self.board.set(Some(status));
        }
    }
}

impl Service for StatusService {
    fn name(&self) -> &'static str {
        "status"
    }
    fn grants(&self) -> &'static [&'static str] {
        &[]
    }
    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        let Action::Status(status) = action else {
            return Outcome::NotMine;
        };
        self.waiting = Some(status.clone());
        self.show(cx.now);
        Outcome::Taken
    }
    fn wake(&self) -> Option<Instant> {
        self.waiting.as_ref()?;
        self.shown.front().map(|t| *t + WINDOW)
    }
    fn on_wake(&mut self, cx: &mut Cx<'_>) {
        self.show(cx.now);
    }
    fn on_stop(&mut self, _: StopCause) {
        self.waiting = None;
        self.board.set(None);
    }
}

impl Drop for StatusService {
    /// After a panic no `on_stop` came: a dead plugin must not read as connected.
    fn drop(&mut self) {
        self.board.set(None);
    }
}
