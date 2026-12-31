//! What a grant is served by. The trait is here; a service that opens a file, a socket or the
//! log reader is written in the app.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use starorg_plugin_api::wasm::{
    Action, Mode, Opaque, Secrets, StartData, StartSettings, StopReason,
};

use super::grants::Granted;
use super::inbox::EventSink;
use crate::host::lock;

/// What a service may see and use during a call.
pub struct Cx<'a> {
    pub granted: &'a Granted,
    /// Events to this instance. Clone it for a worker thread; it goes dead with the instance.
    pub events: &'a EventSink,
    pub now: Instant,
    /// Wall clock, Unix milliseconds.
    pub wall_ms: u64,
}

/// What became of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Done, or taken over: its result, if any, comes back as an event.
    Taken,
    /// Another service's.
    NotMine,
    /// Not done, and counted under this fixed code.
    Denied(&'static str),
}

/// Why an instance ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopCause {
    /// The host stops the plugin; it is told why.
    Stopped(StopReason),
    /// The grants changed: a fresh instance follows.
    Regranted,
    /// The host starts it afresh ([`super::Control::restart`]); the instance is told why.
    Restarted(StopReason),
    /// Past a deadline: a fresh instance follows, unless this was one overrun too many.
    Overrun,
    /// The plugin may not run until the user starts it again.
    Failed,
}

/// The relay part of `start`: what the host's own connection is for and with what. Only an
/// adapter in the app hands it out; a plugin of the generic services never gets one.
#[derive(Clone, PartialEq)]
pub struct StartProfile {
    pub mode: Mode,
    pub settings: Option<StartSettings>,
    pub secrets: Option<Secrets>,
}

/// The host's side of one or more grants, for one plugin. Every call comes from the plugin's
/// own runner thread and must not wait: slow work goes to a thread or task of the service, its
/// result comes back through [`Cx::events`].
///
/// A panic in a call fails this plugin only. The service is then dropped without
/// [`Service::on_stop`], so whatever it holds open must also close on drop.
pub trait Service: Send {
    /// For the audit list: fixed, snake_case.
    fn name(&self) -> &'static str;
    /// The kinds of grant it serves (`"net"`). With none of them on it is not started and sees
    /// no action. Empty: it runs for every plugin.
    fn grants(&self) -> &'static [&'static str];
    /// A fresh instance is about to get its `start`.
    fn on_start(&mut self, _cx: &mut Cx<'_>) {}
    /// What `start` says of the plugin's database; asked right after [`Service::on_start`].
    fn start_data(&self) -> Option<StartData> {
        None
    }
    /// The relay part of `start`; asked right after [`Service::on_start`].
    fn start_profile(&self) -> Option<StartProfile> {
        None
    }
    /// What `start` says of the game; asked right after [`Service::on_start`].
    fn start_game(&self) -> Option<bool> {
        None
    }
    /// The sign-in the host keeps for the plugin, for `start`; asked right after
    /// [`Service::on_start`]. Given only with `secrets:token`.
    fn start_token(&mut self) -> Option<Opaque<String>> {
        None
    }
    /// An action whose type is granted. The service checks its value against the grant.
    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome;
    /// When it wants [`Service::on_wake`]; asked after every call.
    fn wake(&self) -> Option<Instant> {
        None
    }
    fn on_wake(&mut self, _cx: &mut Cx<'_>) {}
    /// The instance is over. Close what is open, now; called before the plugin gets its `stop`.
    fn on_stop(&mut self, cause: StopCause);
}

/// What happened so far, by fixed names and numbers only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Refusals: (`"action"`, an action's type), (`"event"`, an event's type) or (a service's
    /// name, its code).
    pub denied: BTreeMap<(&'static str, &'static str), u64>,
    /// Instances started.
    pub starts: u64,
    /// Events the plugin handled.
    pub events: u64,
    /// Events dropped because its queue was full.
    pub dropped_events: u64,
    /// Events that came for an instance that was over.
    pub late_events: u64,
    /// Events the plugin had no room for.
    pub no_room: u64,
    /// Events the host made that break the interface; never delivered.
    pub bad_events: u64,
    /// Answers dropped whole: too large, too many actions, not JSON, an unknown action.
    pub dropped_answers: u64,
    /// Actions not carried out because the plugin was being stopped.
    pub late_actions: u64,
    pub overruns: u64,
}

/// Called with every refusal, from any thread; must not wait.
pub(crate) type OnDenied = Arc<dyn Fn(&'static str, &'static str) + Send + Sync>;

/// The counts, shared by the runner and its sinks.
#[derive(Clone)]
pub(crate) struct Tally {
    counts: Arc<Mutex<Counts>>,
    on_denied: OnDenied,
}

impl Tally {
    pub fn new(on_denied: OnDenied) -> Tally {
        Tally {
            counts: Arc::default(),
            on_denied,
        }
    }

    pub fn add(&self, change: impl FnOnce(&mut Counts)) {
        change(&mut lock(&self.counts));
    }

    pub fn deny(&self, scope: &'static str, what: &'static str) {
        self.add(|c| *c.denied.entry((scope, what)).or_default() += 1);
        (self.on_denied)(scope, what);
    }

    pub fn get(&self) -> Counts {
        lock(&self.counts).clone()
    }
}
