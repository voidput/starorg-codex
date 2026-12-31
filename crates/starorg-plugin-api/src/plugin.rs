//! The trait a built-in implements and the context it gets from the host (spec section 3).

use std::fmt;
use std::sync::Arc;

use starorg_signals::{Publisher, Subscription};

use crate::id::PluginId;
use crate::state::{
    Availability, Denied, LogLevel, PluginError, PluginState, Readiness, Report, SetupTarget,
    StopReason, SwitchOutcome,
};
use crate::storage::Storage;

/// A plugin. Synchronous on purpose: this crate has no async runtime, and a plugin that needs
/// one spawns its own work.
///
/// Rules the host keeps: it never calls a plugin while holding a host lock, every call runs
/// under `catch_unwind` (a panic marks the plugin failed), and all calls come from one host
/// thread. A panic on a thread the plugin spawned is the plugin's to catch and send as
/// [`Report::Failed`].
pub trait Plugin: Send + Sync + 'static {
    /// The manifest text (`include_str!("plugin.toml")`).
    fn manifest(&self) -> &'static str;

    /// Fixed for the life of the process. `Unavailable` = not in this build.
    fn availability(&self) -> Availability {
        Availability::Available
    }

    /// The user's switch, read from where it lives today.
    fn enabled(&self) -> bool;
    /// Change the switch. `NeedsSetup` = cannot be done in one click: nothing changed.
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError>;

    /// Can it run now, its own conditions only. Cheap, no I/O that can block; called on every
    /// reconcile pass.
    fn readiness(&self) -> Readiness;

    /// Start and return quickly; long work goes to the plugin's own threads or tasks.
    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError>;
    /// Stop and release everything. Must not fail; called at most once per start.
    fn stop(&self, why: StopReason);

    /// Providers only: whether anybody holds this plugin now.
    fn demand(&self, _held: bool) {}
    /// The user changed one of the plugin's options. Most read the value when they need it.
    fn option_changed(&self) {}
    /// One line for the row while running ("Streaming").
    fn activity(&self) -> Option<String> {
        None
    }

    /// Where the plugin's own settings live (a Settings anchor). Read once, at host start; the
    /// row links to it.
    fn setup(&self) -> Option<SetupTarget> {
        None
    }
    /// Providers only: one sentence the confirm shows when switching this plugin off pauses
    /// others ("The telemetry line is removed from USER.cfg."). Read once, at host start.
    fn pause_note(&self) -> Option<String> {
        None
    }
}

/// The host side of a [`PluginCtx`]. The host implements it, one value per plugin start; a
/// plugin only ever calls it through the context.
pub trait CtxBackend: Send + Sync {
    fn subscribe(&self, pattern: &str) -> Result<Subscription, Denied>;
    fn publisher(&self, family: &str) -> Result<Publisher, Denied>;
    fn dependency(&self, id: &str) -> Result<PluginState, Denied>;
    fn report(&self, r: Report);
    fn log(&self, level: LogLevel, line: &str);
    /// One of the plugin's options (a `bool` field of its `[settings]`): the saved value, or
    /// the manifest's default. `None` for a key that is not one of its options.
    fn option(&self, _key: &str) -> Option<bool> {
        None
    }
    /// One of the plugin's choices (an `enum` field of its `[settings]`): the saved value while it
    /// is one of the field's `options`, else the manifest's default. `None` for a key that is not
    /// one of its choices.
    fn choice(&self, _key: &str) -> Option<String> {
        None
    }
    /// The plugin's own key-value space. A host without plugin storage refuses.
    fn storage(&self) -> Result<Storage, Denied> {
        Err(Denied::new("storage", "this host keeps no plugin storage"))
    }
    /// The backend itself, so the host that made it can find which plugin and which start a
    /// context belongs to (frame taps, action ports and device drivers are minted from the
    /// context, never from an id a caller names). Only the host's own type downcasts.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
}

/// The only thing a plugin gets from the host: its id and a handle into the host. No raw
/// handle, no way to reach another plugin's object, no frame tap, no action handle.
#[derive(Clone)]
pub struct PluginCtx {
    id: PluginId,
    backend: Arc<dyn CtxBackend>,
}

impl fmt::Debug for PluginCtx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginCtx").field("id", &self.id).finish()
    }
}

impl PluginCtx {
    /// Made by the host. A context made anywhere else only reaches the backend it was made
    /// with.
    pub fn new(id: PluginId, backend: Arc<dyn CtxBackend>) -> PluginCtx {
        PluginCtx { id, backend }
    }

    pub fn id(&self) -> &PluginId {
        &self.id
    }

    /// One of its options (its own extra switches, the `bool` fields of `[settings]`): the
    /// value the user chose, or the manifest's default. False for a key it does not declare.
    pub fn option(&self, key: &str) -> bool {
        self.backend.option(key).unwrap_or(false)
    }

    /// One of its choices (the `enum` fields of `[settings]`): the value the user picked, or the
    /// manifest's default. `None` for a key it does not declare.
    pub fn choice(&self, key: &str) -> Option<String> {
        self.backend.choice(key)
    }

    /// Read signals: the broker checks the pattern and the sources against the manifest.
    pub fn subscribe(&self, pattern: &str) -> Result<Subscription, Denied> {
        self.backend.subscribe(pattern)
    }

    /// Fill signals: only families in `publish` (`"control"` or `"control.*"`).
    pub fn publisher(&self, family: &str) -> Result<Publisher, Denied> {
        self.backend.publisher(family)
    }

    /// State of a plugin named in `requires` or `optional`; anything else is `Denied`.
    pub fn dependency(&self, id: &str) -> Result<PluginState, Denied> {
        self.backend.dependency(id)
    }

    /// Tell the host something changed. Only queues; safe to call under the plugin's locks.
    pub fn report(&self, r: Report) {
        self.backend.report(r)
    }

    /// A line for Activity. No values from signals in it.
    pub fn log(&self, level: LogLevel, line: &str) {
        self.backend.log(level, line)
    }

    /// The backend, for the host that made this context ([`CtxBackend::as_any`]).
    pub fn backend_any(&self) -> Option<&dyn std::any::Any> {
        self.backend.as_any()
    }

    /// This plugin's own key-value space, capped by the manifest's `storage`. `Denied` when
    /// the manifest has no `storage`. No other plugin can read it.
    pub fn storage(&self) -> Result<Storage, Denied> {
        self.backend.storage()
    }
}
