//! Settings backup as a built-in plugin (docs/plans/specs/v2-settings-backup-plugin.md).
//!
//! One thread while it runs: it takes the copies that are due by themselves. The copies, the
//! restore and everything a page asks are the backend's
//! ([`crate::contract::settings_backup::SettingsBackupBackend`]); the switch is
//! `[experimental] settings_backup` in `config.toml`.
//!
//! - When it starts: a copy of every set that has none; with the option on, of those whose
//!   newest copy is over a day old.
//! - `game.running` turns true (Live telemetry sees the game): a copy, unless the game ran already
//!   when this began.
//! - The game closes: a copy, once its process is gone. `game.running` also turns false when only
//!   the stream ends, so after a start the process is what counts. The game writes its settings
//!   while it closes. A process the scan has not seen once since the start is unknown, not
//!   closed: no exit copy then (a scan that cannot see the game would take one 10 s after the
//!   start and none at the real exit).
//!
//! No text here names a file or a device: the row says how the last copy went.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use starorg_plugin_api::{
    Plugin, PluginCtx, PluginError, Readiness, Report, StopReason, SwitchOutcome,
};
use starorg_signals::{SignalId, Subscription, Value};

use super::{BackendLink, SETTINGS_BACKUP_MANIFEST, backend};
use crate::contract::settings_backup::SettingsBackupMade;
use crate::settings_backup::Reason;

/// Its options (the manifest's `[settings]`).
pub const AT_GAME_START: &str = "at_game_start";
pub const AT_GAME_EXIT: &str = "at_game_exit";
pub const AT_APP_START: &str = "at_app_start";
pub const COPY_TO_FOLDER: &str = "copy_to_folder";

const DAY: u64 = 86_400;
/// How long a stop may take to be seen.
const TICK: Duration = Duration::from_secs(1);
/// How often the game's process is looked for while it is known to run.
const LOOK: Duration = Duration::from_secs(10);

pub struct SettingsBackupPlugin {
    link: BackendLink,
    /// The running start's end sign; a new start gets a new one.
    stop: Mutex<Arc<AtomicBool>>,
    said: Arc<Mutex<Option<&'static str>>>,
}

impl SettingsBackupPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self {
            link,
            stop: Mutex::default(),
            said: Arc::default(),
        }
    }
}

/// What the signals and the process say about the game, and which copy is due.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Game {
    /// The game runs, as far as known; with its channel when a signal named one.
    on: bool,
    /// The process scan has seen the game since it started: only then is "not there" a close.
    seen: bool,
    /// The game ran already when the watch began, and `game.running` was not true since: the next
    /// time it turns true is no start.
    already: bool,
    channel: Option<String>,
}

impl Game {
    /// The watch begins, with the game's process there or not.
    pub(crate) fn watch(runs: bool) -> Self {
        Self {
            already: runs,
            ..Self::default()
        }
    }

    /// `game.running` or `game.channel` changed. True: the game has just started.
    pub(crate) fn signal(&mut self, running: Option<bool>, channel: Option<String>) -> bool {
        if channel.is_some() {
            self.channel = channel;
        }
        // False alone is not the end of the game: the stream ends with its last viewer.
        if running != Some(true) || self.on {
            return false;
        }
        self.on = true;
        self.seen = false;
        !std::mem::take(&mut self.already)
    }

    /// The process was looked for (`ended`: because `game.running` turned false). True: the
    /// game has just closed. Never seen by the scan since the start: unknown, never a close;
    /// once `game.running` is false too the session is over without an exit copy.
    pub(crate) fn process(&mut self, runs: bool, ended: bool) -> bool {
        if runs {
            self.seen |= self.on;
            return false;
        }
        self.already = false;
        let closed = self.on && self.seen;
        if closed || ended {
            self.on = false;
            self.seen = false;
        }
        closed
    }
}

struct Worker {
    link: BackendLink,
    ctx: PluginCtx,
    stop: Arc<AtomicBool>,
    said: Arc<Mutex<Option<&'static str>>>,
}

impl Worker {
    fn copy(&self, reason: Reason, channel: Option<&str>, older_than: Option<u64>) {
        let Some(b) = backend(&self.link) else {
            return;
        };
        // Switched off a moment ago: refused, and nothing to say.
        let Ok(made) = b.settings_backup_auto(reason, channel, older_than) else {
            return;
        };
        if let Some(text) = said(&made) {
            *self.said.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
            self.ctx.report(Report::ActivityChanged);
        }
    }

    fn game_runs(&self, channel: Option<&str>) -> bool {
        backend(&self.link).is_some_and(|b| b.settings_backup_game_runs(channel))
    }

    fn run(&self) {
        // Before the copy, which takes a moment: a game that starts meanwhile is a start.
        let mut game = Game::watch(self.game_runs(None));
        // One that has no copy at all gets one at once, whatever the options say.
        let age = if self.ctx.option(AT_APP_START) {
            DAY
        } else {
            u64::MAX
        };
        self.copy(Reason::App, None, Some(age));
        let sub = self.ctx.subscribe("game.running").ok();
        let on = self.ctx.subscribe("game.channel").ok();
        let mut looked = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            let running = match &sub {
                Some(s) => bool_of(s, TICK),
                None => {
                    std::thread::sleep(TICK);
                    None
                }
            };
            let channel = on.as_ref().and_then(|s| text_of(s, Duration::ZERO));
            if self.stop.load(Ordering::Relaxed) {
                return;
            }
            if game.signal(running, channel) {
                looked = Instant::now();
                if self.ctx.option(AT_GAME_START) {
                    self.copy(Reason::Start, game.channel.as_deref(), None);
                }
                continue;
            }
            if (game.on || game.already) && (running == Some(false) || looked.elapsed() >= LOOK) {
                looked = Instant::now();
                let runs = self.game_runs(game.channel.as_deref());
                if game.process(runs, running == Some(false)) && self.ctx.option(AT_GAME_EXIT) {
                    self.copy(Reason::Exit, game.channel.as_deref(), None);
                }
            }
        }
    }
}

fn last(s: &Subscription, wait: Duration) -> Option<Value> {
    s.changes(wait)
        .into_iter()
        .next_back()
        .map(|(_, x): (SignalId, _)| x.value)
}

fn bool_of(s: &Subscription, wait: Duration) -> Option<bool> {
    match last(s, wait)? {
        Value::Bool(b) => Some(b),
        _ => None,
    }
}

fn text_of(s: &Subscription, wait: Duration) -> Option<String> {
    match last(s, wait)? {
        Value::Text(t) => Some(t.to_string()),
        _ => None,
    }
}

/// The row's line after a round of copies; `None` keeps the last one.
fn said(m: &SettingsBackupMade) -> Option<&'static str> {
    if m.failed > 0 {
        Some("The last copy could not be written. Activity says why")
    } else if m.folder_failed {
        Some("Copies are kept in the app. Your own folder cannot be written")
    } else if m.made + m.same > 0 {
        Some("Your settings are copied")
    } else {
        None
    }
}

impl Plugin for SettingsBackupPlugin {
    fn manifest(&self) -> &'static str {
        SETTINGS_BACKUP_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.settings_backup_switch())
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if let Some(b) = backend(&self.link) {
            b.settings_backup_set_switch(on)
                .map_err(|e| PluginError::new(e.message))?;
        }
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        let stop = Arc::new(AtomicBool::new(false));
        let before = std::mem::replace(
            &mut *self.stop.lock().unwrap_or_else(PoisonError::into_inner),
            stop.clone(),
        );
        before.store(true, Ordering::Relaxed);
        *self.said.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let w = Worker {
            link: self.link.clone(),
            ctx,
            stop,
            said: self.said.clone(),
        };
        std::thread::Builder::new()
            .name("starorg-settings-backup".into())
            .spawn(move || {
                if catch_unwind(AssertUnwindSafe(|| w.run())).is_err() {
                    w.ctx
                        .report(Report::Failed("it stopped while taking a copy".into()));
                }
            })
            .map(|_| ())
            .map_err(|_| PluginError::new("its thread could not start"))
    }

    /// The thread sees it within a second. A copy on its way is finished: a list never shows half
    /// of one.
    fn stop(&self, _why: StopReason) {
        self.stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .store(true, Ordering::Relaxed);
    }

    fn activity(&self) -> Option<String> {
        self.said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_and_a_real_exit_each_ask_for_one_copy() {
        let mut g = Game::default();
        assert!(!g.signal(Some(false), None), "off at first");
        assert!(!g.process(false, false));
        assert!(g.signal(Some(true), Some("PTU".into())));
        assert!(!g.signal(Some(true), None), "once per session");
        assert!(!g.process(true, false), "seen running");
        // The stream ends while the game runs on: no exit, and no second start after it.
        assert!(!g.signal(Some(false), None));
        assert!(!g.process(true, true));
        assert!(!g.signal(Some(true), None));
        assert!(!g.signal(Some(false), None));
        assert!(g.process(false, true));
        assert!(!g.process(false, false), "once");
        assert_eq!(g.channel.as_deref(), Some("PTU"));
        assert!(
            g.signal(Some(true), Some("LIVE".into())),
            "the next session"
        );
        assert_eq!(g.channel.as_deref(), Some("LIVE"));
    }

    /// The app or the plugin started in the middle of a game: no copy named "Game started", and
    /// one when that game closes. The next game is a start again.
    #[test]
    fn a_game_that_ran_already_is_no_start() {
        let mut g = Game::watch(true);
        assert!(!g.signal(Some(false), None), "not connected yet");
        assert!(!g.process(true, true));
        assert!(!g.signal(Some(true), Some("LIVE".into())));
        assert!(!g.process(true, false));
        assert!(g.process(false, true), "its exit");
        assert!(g.signal(Some(true), None), "the next game");
        // Gone before Live telemetry saw it: no exit copy, and the next one is a start.
        let mut g = Game::watch(true);
        assert!(!g.process(false, false));
        assert!(g.signal(Some(true), None));
        assert!(Game::watch(false).signal(Some(true), None));
    }

    /// A scan that never matched the game since the start is unknown, not closed: no exit copy
    /// 10 s after the start, and none at the end either; the next start is one again.
    #[test]
    fn never_seen_by_the_scan_is_no_exit() {
        let mut g = Game::default();
        assert!(g.signal(Some(true), None));
        for _ in 0..5 {
            assert!(!g.process(false, false), "the 10 s looks");
        }
        assert!(
            !g.process(false, true),
            "game.running false: over, no exit copy"
        );
        assert!(g.signal(Some(true), None), "the next session starts again");
        // Seen once, then gone: the exit.
        assert!(!g.process(true, false));
        assert!(g.process(false, false));
    }

    #[test]
    fn the_line_says_how_the_last_round_went() {
        let m = SettingsBackupMade::default();
        assert_eq!(said(&m), None);
        assert!(said(&SettingsBackupMade { same: 1, ..m }).is_some());
        assert!(
            said(&SettingsBackupMade {
                failed: 1,
                made: 1,
                ..m
            })
            .unwrap()
            .contains("could not")
        );
        assert!(
            said(&SettingsBackupMade {
                folder_failed: true,
                made: 1,
                ..m
            })
            .unwrap()
            .contains("folder")
        );
    }
}
