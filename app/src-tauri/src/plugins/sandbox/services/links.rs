//! A link the user said yes to, handed to the running plugin (spec 22.16): one `link` event with
//! the link's name and its checked values. The app checks and asks (`crate::pluginlink`); the
//! plugin has no action for links and hears of none that was refused.

use std::sync::{Arc, Mutex};

use starorg_plugin_api::wasm::{Action, EventKind};
use starorg_plugin_host::sandbox::{Cx, EventSink, Outcome, Pushed, Service, StopCause};

use super::lock;
use crate::pluginlink::Values;

/// Where the user's yes and the running plugin meet. One for each slot.
#[derive(Default)]
pub struct LinkSink(Mutex<Option<EventSink>>);

/// Why a link was not handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandError {
    /// The plugin does not run, or has no `links`.
    NotRunning,
    /// Its queue is full.
    Busy,
}

impl LinkSink {
    pub fn hand(&self, name: &str, values: Values) -> Result<(), HandError> {
        let live = lock(&self.0).clone().filter(EventSink::is_open);
        let live = live.ok_or(HandError::NotRunning)?;
        let name = name.to_string();
        match live.push(EventKind::Link { name, values }) {
            Pushed::Queued | Pushed::Replaced => Ok(()),
            Pushed::Full => Err(HandError::Busy),
            Pushed::Denied | Pushed::Over => Err(HandError::NotRunning),
        }
    }
}

pub struct LinksService(pub Arc<LinkSink>);

impl Service for LinksService {
    fn name(&self) -> &'static str {
        "links"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["links"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        *lock(&self.0.0) = Some(cx.events.clone());
    }

    fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
        Outcome::NotMine
    }

    fn on_stop(&mut self, _: StopCause) {
        *lock(&self.0.0) = None;
    }
}

impl Drop for LinksService {
    fn drop(&mut self) {
        *lock(&self.0.0) = None;
    }
}
