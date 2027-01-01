//! One plugin's running instance, its deadlines and what fails it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{Action, Event, EventKind, WasmError, parse_answer};

use crate::engine::Module;
use crate::guest::{Guest, Halt, Limit, Raw, deliver};
use crate::meter::Meter;
use crate::{DEADLINE, DEADLINE_LARGE, DEADLINE_START, LARGE_BODY, Trap};

/// Ends an instance from another thread: a running call stops at its next look at the clock,
/// the answer of one that ends before that is dropped, and no further call begins. A flag
/// belongs to one start and cannot be lowered, so raising it early or twice loses nothing.
///
/// An [`Answer`] says that the flag was down when the call returned, no more. Whoever carries
/// out its actions looks at the flag again before each of them.
#[derive(Clone, Debug, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> StopFlag {
        StopFlag::default()
    }
    pub fn raise(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_raised(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// What came back for one event.
#[derive(Debug, PartialEq)]
pub struct Answer {
    /// The actions in order. An error: the answer was dropped whole, which is the only
    /// consequence; the instance goes on.
    pub actions: Result<Vec<Action>, WasmError>,
    /// How long the plugin ran.
    pub ran: Duration,
}

/// Why the plugin may not run until the user starts it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FailReason {
    #[error("the plugin stopped working: {0}")]
    Trap(#[from] Trap),
    #[error("the plugin took too long three times in a minute")]
    Overruns,
    #[error("the plugin used too much processor time")]
    Work,
}

/// Why an event brought no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// The instance is gone and `start` is refused until [`Sandbox::clear_failure`].
    #[error(transparent)]
    Failed(#[from] FailReason),
    /// Past its deadline. The instance is gone; a new one may start.
    #[error("the plugin took too long")]
    Overrun,
    /// The stop flag was raised. The instance is gone, and so is what it answered.
    #[error("stopped")]
    Stopped,
    /// The plugin had no room for the event and did not see it. The instance goes on, except
    /// at `start`.
    #[error("the plugin had no room for the event")]
    NoRoom,
    #[error("the plugin is not running")]
    NotRunning,
    /// `start` was given another event, or `send` a start. Nothing was called.
    #[error("the wrong event for this call")]
    WrongEvent,
    /// The host's own event breaks the interface. Nothing was called.
    #[error("invalid event: {0}")]
    Event(WasmError),
}

/// What happened so far, as counts only, for the audit list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Events the plugin handled.
    pub events: u64,
    /// Answers dropped whole: too large, too many actions, not JSON, an unknown action.
    pub dropped_answers: u64,
    /// Events it had no room for.
    pub no_room: u64,
    pub overruns: u64,
    pub traps: u64,
}

struct Running {
    guest: Box<dyn Guest>,
    stop: StopFlag,
}

/// One plugin: its module, at most one instance, and the limits that outlive an instance. One
/// call at a time. Never prints an event, an answer or the plugin's memory.
pub struct Sandbox {
    module: Module,
    running: Option<Running>,
    meter: Meter,
    failed: Option<FailReason>,
    counters: Counters,
}

impl std::fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sandbox")
            .field("running", &self.running.is_some())
            .field("failed", &self.failed)
            .field("counters", &self.counters)
            .finish_non_exhaustive()
    }
}

impl Sandbox {
    pub fn new(module: Module) -> Sandbox {
        Sandbox {
            module,
            running: None,
            meter: Meter::default(),
            failed: None,
            counters: Counters::default(),
        }
    }

    /// Drop the running instance, if any, make a fresh one and hand it its `start` event, all
    /// within [`DEADLINE_START`]. `stop` ends this instance only.
    pub fn start(&mut self, event: &Event, stop: StopFlag) -> Result<Answer, CallError> {
        self.end();
        if let Some(reason) = self.failed {
            return Err(reason.into());
        }
        if !matches!(event.kind, EventKind::Start { .. }) {
            return Err(CallError::WrongEvent);
        }
        let head = event.head_json().map_err(CallError::Event)?;
        let began = Instant::now();
        let limit = Limit {
            deadline: began + DEADLINE_START,
            stop: stop.clone(),
        };
        let module = &self.module;
        let mut fresh = None;
        let outcome = module.instantiate(limit.clone()).and_then(|mut guest| {
            let raw = deliver(guest.as_mut(), limit, head.as_bytes(), event.body())?;
            // An instance that missed its start is of no use.
            if raw != Raw::NoRoom {
                let stop = stop.clone();
                fresh = Some(Running { guest, stop });
            }
            Ok(raw)
        });
        self.running = fresh;
        self.settle(began, outcome, &stop)
    }

    /// Hand the running instance one event. After `stop` the instance is dropped, whatever it
    /// answered.
    pub fn send(&mut self, event: &Event) -> Result<Answer, CallError> {
        if let Some(reason) = self.failed {
            return Err(reason.into());
        }
        if matches!(event.kind, EventKind::Start { .. }) {
            return Err(CallError::WrongEvent);
        }
        let Some(running) = self.running.as_mut() else {
            return Err(CallError::NotRunning);
        };
        let head = event.head_json().map_err(CallError::Event)?;
        let body = event.body();
        let allowed = if body.len() > LARGE_BODY {
            DEADLINE_LARGE
        } else {
            DEADLINE
        };
        let began = Instant::now();
        let stop = running.stop.clone();
        let limit = Limit {
            deadline: began + allowed,
            stop: stop.clone(),
        };
        let outcome = deliver(running.guest.as_mut(), limit, head.as_bytes(), body);
        let answer = self.settle(began, outcome, &stop);
        if matches!(event.kind, EventKind::Stop { .. }) {
            self.end();
        }
        answer
    }

    /// Charge the run, then sort its outcome. The plugin's time is what passed since `began`;
    /// reading its answer comes after. A raised `stop` drops the answer: a call that ends inside
    /// its fuel slice never looked at the flag.
    fn settle(
        &mut self,
        began: Instant,
        outcome: Result<Raw, Halt>,
        stop: &StopFlag,
    ) -> Result<Answer, CallError> {
        let now = Instant::now();
        let ran = now.saturating_duration_since(began);
        let in_budget = self.meter.charge(now, ran);
        let raw = match outcome {
            Ok(raw) => raw,
            Err(Halt::Trap(trap)) => {
                self.counters.traps += 1;
                return Err(self.fail(trap.into()));
            }
            Err(Halt::Deadline) => {
                self.counters.overruns += 1;
                let may_restart = self.meter.overrun(now);
                if !in_budget {
                    return Err(self.fail(FailReason::Work));
                }
                if !may_restart {
                    return Err(self.fail(FailReason::Overruns));
                }
                self.end();
                return Err(CallError::Overrun);
            }
            Err(Halt::Stopped) => {
                self.end();
                return Err(CallError::Stopped);
            }
        };
        if !in_budget {
            return Err(self.fail(FailReason::Work));
        }
        let actions = match raw {
            Raw::NoRoom => None,
            Raw::Nothing => Some(Ok(Vec::new())),
            Raw::Bytes(bytes) => Some(parse_answer(&bytes)),
            Raw::TooLarge => Some(Err(WasmError::TooLarge("answer"))),
        };
        // As late as can be.
        if stop.is_raised() {
            self.end();
            return Err(CallError::Stopped);
        }
        let Some(actions) = actions else {
            self.counters.no_room += 1;
            return Err(CallError::NoRoom);
        };
        self.counters.events += 1;
        if actions.is_err() {
            self.counters.dropped_answers += 1;
        }
        Ok(Answer { actions, ran })
    }

    fn fail(&mut self, reason: FailReason) -> CallError {
        self.end();
        self.failed = Some(reason);
        reason.into()
    }

    /// Drop the instance and its memory without a `stop` event.
    pub fn end(&mut self) {
        self.running = None;
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Set while the plugin may not run.
    pub fn failure(&self) -> Option<FailReason> {
        self.failed
    }

    /// The user starts the plugin again: a clean sheet, no instance yet.
    pub fn clear_failure(&mut self) {
        self.end();
        self.failed = None;
        self.meter = Meter::default();
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }
}

#[cfg(test)]
mod tests {
    use starorg_plugin_api::wasm::Opaque;

    use super::*;
    use crate::guest::Block;

    /// Raises the flag inside a call and then returns as if nothing had happened, which is what
    /// a real guest that ends inside its fuel slice looks like.
    struct Raises {
        stop: StopFlag,
        room: bool,
        answer: &'static [u8],
        in_free: bool,
    }

    impl Guest for Raises {
        fn begin(&mut self, _: Limit) {}
        fn alloc(&mut self, _: u32) -> Result<u32, Halt> {
            if !self.room {
                self.stop.raise();
            }
            Ok(u32::from(self.room))
        }
        fn free(&mut self, _: u32, _: u32) -> Result<(), Halt> {
            if self.in_free {
                self.stop.raise();
            }
            Ok(())
        }
        fn event(&mut self, _: Block, _: Block) -> Result<u64, Halt> {
            if !self.in_free {
                self.stop.raise();
            }
            Ok(self.answer.len() as u64)
        }
        fn write(&mut self, _: u32, _: &[u8]) -> Result<(), Halt> {
            Ok(())
        }
        fn read(&self, _: Block) -> Result<&[u8], Halt> {
            Ok(self.answer)
        }
    }

    fn sandbox() -> Sandbox {
        let module = r#"(module (memory (export "memory") 1)
            (func (export "so_alloc") (param i32) (result i32) (i32.const 16))
            (func (export "so_free") (param i32 i32))
            (func (export "so_event") (param i32 i32 i32 i32) (result i64) (i64.const 0)))"#;
        Sandbox::new(Module::load(&wat::parse_str(module).unwrap()).unwrap())
    }

    #[test]
    fn an_answer_built_while_the_flag_goes_up_is_dropped() {
        let event = Event {
            now_ms: 1_000,
            mono_ms: 10,
            kind: EventKind::Http {
                id: 1,
                status: 200,
                body: Opaque("x".into()),
            },
        };
        for (room, answer, in_free) in [
            (true, &br#"[{"t":"timer_clear","slot":0}]"#[..], false),
            (true, br#"[{"t":"timer_clear","slot":0}]"#, true),
            (true, b"not json", false),
            (true, b"", false),
            (false, b"", false),
        ] {
            let mut sandbox = sandbox();
            let stop = StopFlag::new();
            sandbox.running = Some(Running {
                guest: Box::new(Raises {
                    stop: stop.clone(),
                    room,
                    answer,
                    in_free,
                }),
                stop,
            });
            assert_eq!(sandbox.send(&event), Err(CallError::Stopped));
            assert!(!sandbox.is_running());
            assert_eq!(sandbox.failure(), None);
            assert_eq!(sandbox.counters(), Counters::default());
        }
    }
}
