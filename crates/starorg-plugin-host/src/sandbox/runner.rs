//! One plugin's life: instances one after another, one event at a time.

use std::collections::BTreeMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use starorg_plugin_api::API_MAJOR;
use starorg_plugin_api::wasm::{Action, Event, EventKind, Opaque, Secrets, StopReason, WasmError};

use super::gate;
use super::grants::{GrantError, Granted};
use super::inbox::{Command, Control, EventSink, Inbox, Pushed, served};
use super::service::{Cx, Outcome, Service, StartProfile, StopCause, Tally};
use super::status::{StatusBoard, StatusService};
use super::timers::Timers;
use super::totals::{Seat, Totals};

/// A timer that found the queue full is tried again after this.
const TIMER_RETRY: Duration = Duration::from_millis(50);
/// The runner never sleeps shorter than this, whatever a service asks.
const MIN_SLEEP: Duration = Duration::from_millis(1);

/// Raised from another thread to end one instance. Belongs to one start; cannot be lowered.
pub trait Interrupt: Send + Sync {
    fn raise(&self);
}

/// One plugin's code. The app implements it over the engine; tests over a script. The engine
/// keeps the plugin's own budgets, across instances.
pub trait Guest: Send {
    /// Before every start: load the code if that has not happened, refuse `granted` if the
    /// package does not ask for all of it ([`Granted::asked_by`]), and make the flag of the next
    /// instance. Not counted as the plugin's run time.
    fn arm(&mut self, granted: &Granted) -> Result<Arc<dyn Interrupt>, Failure>;
    /// Drop the instance, if any, make a fresh one and hand it its `start` event.
    fn start(&mut self, event: &Event) -> Result<Answered, Fault>;
    /// Hand the instance one event. After `stop` the instance is gone.
    fn send(&mut self, event: &Event) -> Result<Answered, Fault>;
    /// Drop the instance and its memory.
    fn end(&mut self);
}

/// The actions of one answer, or why it was dropped whole.
pub type Answered = Result<Vec<Action>, WasmError>;

/// Why an event brought no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The plugin may not run until the user starts it again.
    Failed(Failure),
    /// Past its deadline: this instance is gone, a new one may start.
    Overrun,
    /// The interrupt was raised: this instance is gone, and so is what it answered.
    Interrupted,
    /// The plugin had no room for the event and did not see it.
    NoRoom,
    /// The event breaks the interface; nothing was called.
    BadEvent,
}

/// Why a plugin is failed. Fixed texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// Its package or module does not load.
    #[error("the plugin could not be loaded: {0}")]
    Load(&'static str),
    #[error("the plugin stopped working: {0}")]
    Trap(&'static str),
    #[error("the plugin took too long three times in a minute")]
    Overruns,
    #[error("the plugin used too much processor time")]
    Work,
    /// Its start did not go through, for a reason that would only repeat.
    #[error("the plugin could not be started")]
    Start,
    #[error("the app has no secure random numbers for the plugin")]
    Random,
    /// Host code on the plugin's thread panicked.
    #[error("the app had an error while running the plugin")]
    Host,
}

/// How a runner ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Stopped(StopReason),
    Failed(Failure),
}

/// The two clocks of an event.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
    /// Unix milliseconds.
    fn wall_ms(&self) -> u64;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn wall_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }
}

/// What a runner is made of.
pub struct RunnerParts {
    /// The plugin's row in the slot table: an earlier row goes first when run time is short.
    pub rank: usize,
    pub totals: Arc<Totals>,
    pub granted: Granted,
    pub guest: Box<dyn Guest>,
    /// The services of this plugin; timers and `status` are always there.
    pub services: Vec<Box<dyn Service>>,
    pub status: Arc<StatusBoard>,
    pub clock: Arc<dyn Clock>,
    /// 32 fresh random bytes as 64 lowercase hex characters; `None`: the system has none.
    pub random: Box<dyn Fn() -> Option<String> + Send>,
    pub app_version: String,
    /// Told every refusal by fixed names (`"action"`, `"ws_open"`), from any thread. Must not
    /// wait.
    pub on_denied: Arc<dyn Fn(&'static str, &'static str) + Send + Sync>,
    /// The plugin's switches and their values, for `start`.
    pub options: BTreeMap<String, bool>,
}

/// What a [`Runner::step`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Something; there may be more.
    Busy,
    /// Nothing to do before this time, or before something is queued.
    Idle(Option<Instant>),
    Ended(Ended),
}

/// Runs one plugin. The app moves it to a thread of its own and calls [`run`].
pub struct Runner {
    inbox: Arc<Inbox>,
    tally: Tally,
    seat: Seat,
    granted: Arc<Granted>,
    guest: Box<dyn Guest>,
    pub(super) services: Vec<Box<dyn Service>>,
    timers: Timers,
    clock: Arc<dyn Clock>,
    random: Box<dyn Fn() -> Option<String> + Send>,
    app_version: String,
    options: BTreeMap<String, bool>,
    /// The start of the rising clock the plugin sees.
    origin: Instant,
    /// The running instance.
    instance: Option<u64>,
    /// The inbox's count of changes when the last step began.
    seen: u64,
}

impl fmt::Debug for Runner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runner")
            .field("granted", &self.granted)
            .field("running", &self.instance.is_some())
            .finish_non_exhaustive()
    }
}

impl Runner {
    /// Refuses grants that none of the services serves. Nothing runs yet.
    pub fn new(parts: RunnerParts) -> Result<(Runner, Control), GrantError> {
        // First, so no other service can take a `status`.
        let mut services = parts.services;
        services.insert(0, Box::new(StatusService::new(parts.status)));
        let kinds: Vec<&'static str> = services.iter().flat_map(|s| s.grants()).copied().collect();
        served(&kinds, &parts.granted)?;
        let tally = Tally::new(parts.on_denied);
        let inbox = Arc::new(Inbox::new(tally.clone()));
        let control = Control {
            inbox: inbox.clone(),
            served: kinds.into(),
        };
        let origin = parts.clock.now();
        let runner = Runner {
            inbox,
            tally,
            seat: Seat::new(parts.totals, parts.rank),
            granted: Arc::new(parts.granted),
            guest: parts.guest,
            services,
            timers: Timers::default(),
            clock: parts.clock,
            random: parts.random,
            app_version: parts.app_version,
            options: parts.options,
            origin,
            instance: None,
            seen: 0,
        };
        Ok((runner, control))
    }

    /// One command, one start or one event. After [`Step::Ended`] the runner is only dropped.
    pub fn step(&mut self) -> Step {
        self.seen = self.inbox.changes();
        let options = self.inbox.take_options();
        // Of both, the restart's reason is what the instance is told; the fresh one has both changes.
        let restart = self.inbox.take_restart();
        let changed = restart.or(options.is_some().then_some(StopReason::SettingsChange));
        if let Some(options) = options {
            self.options = options;
        }
        match self.inbox.take_command() {
            Some(Command::Stop(reason)) => return Step::Ended(self.finish(reason)),
            Some(Command::Regrant(granted)) => {
                self.end_instance(StopCause::Regranted);
                self.granted = Arc::new(granted);
            }
            None => {
                if let Some(reason) = changed {
                    self.say_goodbye(StopCause::Restarted(reason), reason);
                }
            }
        }
        let done = if self.instance.is_none() {
            self.begin()
        } else {
            self.serve()
        };
        done.unwrap_or_else(|failure| {
            self.end_instance(StopCause::Failed);
            Step::Ended(Ended::Failed(failure))
        })
    }

    /// Sleeps until `until` or until something changed since the last step began.
    fn wait(&self, until: Option<Instant>) {
        let longest = until.map(|t| t.saturating_duration_since(self.clock.now()).max(MIN_SLEEP));
        self.inbox.wait(self.seen, longest);
    }

    fn begin(&mut self) -> Result<Step, Failure> {
        let random = (self.random)().ok_or(Failure::Random)?;
        let interrupt = self.guest.arm(&self.granted)?;
        let Some(instance) = self.inbox.open(interrupt) else {
            return Ok(Step::Busy); // a command or a change came first
        };
        self.instance = Some(instance);
        self.tally.add(|c| c.starts += 1);
        let (mut data, mut game_running, mut token) = (None, None, None);
        let mut profile = None;
        self.each_service(|s, cx| {
            s.on_start(cx);
            data = data.or_else(|| s.start_data());
            profile = profile.take().or_else(|| s.start_profile());
            game_running = game_running.or_else(|| s.start_game());
            token = token.take().or_else(|| s.start_token());
        });
        let token = token.filter(|_| self.granted.has_value("secrets", "token"));
        // The adapter that has a profile says all of it; else there is only a kept sign-in.
        let (mode, settings, secrets) = match profile {
            Some(StartProfile {
                mode,
                settings,
                secrets,
            }) => (Some(mode), settings.map(Box::new), secrets),
            None => (
                None,
                None,
                token.map(|t| Secrets {
                    token: Some(t),
                    pass: None,
                    invite: None,
                }),
            ),
        };
        self.call(EventKind::Start {
            mode,
            settings,
            secrets,
            grants: self.granted.to_strings().into_iter().map(Opaque).collect(),
            data,
            game_running,
            options: self.options.clone(),
            random: Opaque(random),
            app_version: self.app_version.clone(),
            api: API_MAJOR.to_string(),
        })?;
        Ok(Step::Busy)
    }

    fn serve(&mut self) -> Result<Step, Failure> {
        let now = self.clock.now();
        self.wake_services();
        if let Some(instance) = self.instance {
            let inbox = &self.inbox;
            self.timers.due(now, TIMER_RETRY, |slot| {
                inbox.push(instance, EventKind::Timer { slot }, None) != Pushed::Full
            });
        }
        if self.inbox.is_empty() {
            self.seat.leave();
            return Ok(Step::Idle(self.next_wake()));
        }
        if let Err(room) = self.seat.ask(now) {
            let wake = self.next_wake().map_or(room, |w| w.min(room));
            return Ok(Step::Idle(Some(wake)));
        }
        // Gone meanwhile only when a command dropped it.
        if let Some(kind) = self.inbox.pop() {
            self.call(kind)?;
        }
        Ok(Step::Busy)
    }

    /// One guest call and what follows from it. `Err`: the plugin is failed.
    fn call(&mut self, kind: EventKind) -> Result<(), Failure> {
        let starting = matches!(kind, EventKind::Start { .. });
        let answer = self.deliver(kind);
        match answer {
            Ok(answer) => {
                self.tally.add(|c| {
                    c.events += 1;
                    c.dropped_answers += u64::from(answer.is_err());
                });
                self.carry_out(answer.unwrap_or_default());
            }
            Err(Fault::Failed(failure)) => return Err(failure),
            Err(Fault::Overrun) => {
                self.tally.add(|c| c.overruns += 1);
                self.end_instance(StopCause::Overrun);
            }
            // The command behind it says what comes next. Without one nobody raised it: a fresh
            // instance could go round for ever, and no budget would count it.
            Err(Fault::Interrupted) if self.inbox.has_command() => {}
            Err(Fault::Interrupted) => return Err(Failure::Host),
            // Trying a start again would only repeat it.
            Err(Fault::NoRoom | Fault::BadEvent) if starting => return Err(Failure::Start),
            Err(Fault::NoRoom) => self.tally.add(|c| c.no_room += 1),
            Err(Fault::BadEvent) => self.tally.add(|c| c.bad_events += 1),
        }
        Ok(())
    }

    fn deliver(&mut self, kind: EventKind) -> Result<Answered, Fault> {
        let began = self.clock.now();
        let rising = began.saturating_duration_since(self.origin).as_millis();
        let event = Event {
            now_ms: self.clock.wall_ms(),
            mono_ms: u64::try_from(rising).unwrap_or(u64::MAX),
            kind,
        };
        self.seat.begin(began);
        let answer = match event.kind {
            EventKind::Start { .. } => self.guest.start(&event),
            _ => self.guest.send(&event),
        };
        self.seat.finish(self.clock.now());
        answer
    }

    fn carry_out(&mut self, actions: Vec<Action>) {
        let mut actions = actions.into_iter();
        // Looked at again before each: a stop from another thread counts from its call on. The
        // interrupt is never raised without a command, so this covers it too.
        while !self.inbox.has_command()
            && let Some(action) = actions.next()
        {
            if self.granted.meets(gate::action(&action)) {
                self.route(&action);
            } else {
                self.tally.deny("action", action.type_name());
            }
        }
        self.tally.add(|c| c.late_actions += actions.len() as u64);
    }

    fn route(&mut self, action: &Action) {
        match action {
            Action::TimerSet { slot, after_ms } => {
                let at = self.clock.now() + Duration::from_millis(*after_ms);
                return self.timers.set(*slot, Some(at));
            }
            Action::TimerClear { slot } => return self.timers.set(*slot, None),
            _ => {}
        }
        let mut taken = false;
        let tally = self.tally.clone();
        self.each_service(|s, cx| {
            if taken {
                return;
            }
            match s.on_action(action, cx) {
                Outcome::NotMine => {}
                Outcome::Taken => taken = true,
                Outcome::Denied(code) => {
                    taken = true;
                    tally.deny(s.name(), code);
                }
            }
        });
        if !taken {
            self.tally.deny("action", action.type_name());
        }
    }

    /// Calls every service that serves one of the grants that are on, with its context.
    fn each_service(&mut self, mut f: impl FnMut(&mut dyn Service, &mut Cx<'_>)) {
        let Some(instance) = self.instance else {
            return;
        };
        let sink = EventSink {
            inbox: self.inbox.clone(),
            instance,
            granted: self.granted.clone(),
        };
        let mut cx = Cx {
            granted: &self.granted,
            events: &sink,
            now: self.clock.now(),
            wall_ms: self.clock.wall_ms(),
        };
        for s in &mut self.services {
            if is_on(s.as_ref(), &self.granted) {
                f(s.as_mut(), &mut cx);
            }
        }
    }

    fn wake_services(&mut self) {
        let clock = self.clock.clone();
        self.each_service(|s, cx| {
            // The clock is read after the service answered: "now" from a service is due.
            if s.wake().is_some_and(|t| t <= clock.now()) {
                s.on_wake(cx);
            }
        });
    }

    fn next_wake(&self) -> Option<Instant> {
        self.services
            .iter()
            .filter(|s| is_on(s.as_ref(), &self.granted))
            .filter_map(|s| s.wake())
            .chain(self.timers.next())
            .min()
    }

    /// Closes the queue and the services, then drops the instance.
    fn end_instance(&mut self, cause: StopCause) {
        self.close(cause);
        self.guest.end();
    }

    fn close(&mut self, cause: StopCause) {
        self.inbox.close();
        self.each_service(|s, _| s.on_stop(cause));
        self.instance = None;
        self.timers = Timers::default();
        self.seat.leave();
    }

    fn finish(&mut self, reason: StopReason) -> Ended {
        self.say_goodbye(StopCause::Stopped(reason), reason);
        Ended::Stopped(reason)
    }

    /// Ends the instance, if there is one. The services close first, so nothing is open while
    /// the plugin gets its `stop`. What it answers is not carried out.
    fn say_goodbye(&mut self, cause: StopCause, reason: StopReason) {
        if self.instance.is_some() {
            self.close(cause);
            if let Ok(Ok(actions)) = self.deliver(EventKind::Stop { reason }) {
                self.tally.add(|c| {
                    c.events += 1;
                    c.late_actions += actions.len() as u64;
                });
            }
        }
        self.guest.end();
    }
}

fn is_on(s: &dyn Service, granted: &Granted) -> bool {
    s.grants().is_empty() || s.grants().iter().any(|n| granted.has(n))
}

/// Runs a plugin to its end on the caller's thread. A panic in host code ends this plugin
/// only. The guest and its code are dropped before this returns.
pub fn run(mut runner: Runner) -> Ended {
    let inbox = runner.inbox.clone();
    let ended = catch_unwind(AssertUnwindSafe(|| {
        loop {
            match runner.step() {
                Step::Busy => {}
                Step::Idle(until) => runner.wait(until),
                Step::Ended(ended) => return ended,
            }
        }
    }))
    .unwrap_or(Ended::Failed(Failure::Host));
    inbox.end();
    // A service that panicked once may do so again while it is dropped.
    let _ = catch_unwind(AssertUnwindSafe(move || drop(runner)));
    ended
}
