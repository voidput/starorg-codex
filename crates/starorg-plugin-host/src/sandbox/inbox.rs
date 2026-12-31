//! One plugin's queue: what sources and services put in, what its runner takes out, and the
//! commands from outside.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;
use starorg_plugin_api::wasm::{Event, EventKind, LinkValue, Opaque, StopReason};

use super::gate::{self, Need};
use super::grants::{GrantError, Granted, needs_no_service};
use super::runner::Interrupt;
use super::service::{Counts, Tally};
use crate::host::lock;

/// Events waiting for one plugin.
pub const QUEUE: usize = 256;
/// What they carry together, in bytes: bodies, and the values and lists in their heads.
pub const MAX_QUEUED_BYTES: usize = 8 << 20;

pub(crate) enum Command {
    Stop(StopReason),
    Regrant(Granted),
}

#[derive(Default)]
struct State {
    /// The instance that takes events; `None` between instances.
    open: Option<u64>,
    last: u64,
    /// With the bytes each carries.
    queue: VecDeque<(Event, usize)>,
    bytes: usize,
    /// Kept free for answers to come ([`Room`]): how many events, and their bytes.
    held: (usize, usize),
    command: Option<Command>,
    /// Other options, for a fresh instance. Beside the command, so neither is lost to the other.
    options: Option<BTreeMap<String, bool>>,
    /// A fresh instance is asked for; the running one is told this. Kept like the options.
    restart: Option<StopReason>,
    interrupt: Option<Arc<dyn Interrupt>>,
    /// [`Control::stop`] was called; stays when the runner has taken the command.
    stopping: bool,
    /// The runner is gone for good.
    ended: bool,
    /// Counts every change a waiting runner should look at.
    changes: u64,
}

impl State {
    /// Is the instance to end, for whatever reason?
    fn ending(&self) -> bool {
        self.command.is_some() || self.options.is_some() || self.restart.is_some()
    }

    fn close(&mut self) {
        self.open = None;
        self.queue.clear();
        self.bytes = 0;
        self.held = (0, 0);
    }

    fn has_room(&self, events: usize, bytes: usize) -> bool {
        self.queue.len() + self.held.0 + events <= QUEUE
            && self.bytes + self.held.1 + bytes <= MAX_QUEUED_BYTES
    }

    /// `instance`: whose place it was. One of an instance that is over went with it.
    fn give_up(&mut self, instance: u64, bytes: usize) {
        if self.open == Some(instance) {
            self.held.0 -= 1;
            self.held.1 -= bytes;
        }
    }
}

pub(crate) struct Inbox {
    state: Mutex<State>,
    changed: Condvar,
    tally: Tally,
}

/// What became of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pushed {
    Queued,
    /// It took the place of an older one of its kind that was still waiting.
    Replaced,
    /// Dropped and counted: 256 events or 8 MiB of what they carry are waiting.
    Full,
    /// Dropped and counted: not granted, or not a service's to send.
    Denied,
    /// The instance is over.
    Over,
}

/// The bytes an event holds beside its fixed fields. Every kind is named, so that a new one is
/// thought about.
fn carried(kind: &EventKind) -> usize {
    match kind {
        EventKind::Frame { body }
        | EventKind::WsText { body }
        | EventKind::Http { body, .. }
        | EventKind::LogLines { body, .. } => body.0.len(),
        EventKind::Signals { data } | EventKind::Session { data } => {
            data.as_ref().map_or(0, |d| json(&d.0))
        }
        EventKind::LogEvents { items, .. } => items
            .iter()
            .map(|i| size_of_val(i) + i.kind.len() + i.data.as_ref().map_or(0, |d| json(&d.0)))
            .sum(),
        EventKind::StoreValue { key, value, .. } => {
            key.0.len() + value.as_ref().map_or(0, |v| v.0.len())
        }
        EventKind::SqlRows { columns, body, .. } => {
            let names = columns.iter().map(|c| size_of_val(c) + c.0.len());
            body.0.len() + names.sum::<usize>()
        }
        EventKind::Link { name, values } => {
            let one = |(k, v): (&String, &Opaque<LinkValue>)| {
                let text = match &v.0 {
                    LinkValue::Text(t) => t.len(),
                    LinkValue::Number(_) | LinkValue::Bool(_) => 0,
                };
                size_of_val(k) + size_of_val(v) + k.len() + text
            };
            name.len() + values.iter().map(one).sum::<usize>()
        }
        EventKind::StoreKeys { keys, .. } => keys.iter().map(|k| size_of_val(k) + k.0.len()).sum(),
        // Small and capped, or the runner's own.
        EventKind::Start { .. }
        | EventKind::Stop { .. }
        | EventKind::Timer { .. }
        | EventKind::Help { .. }
        | EventKind::Game { .. }
        | EventKind::WsOpen {}
        | EventKind::WsClosed { .. }
        | EventKind::HttpFailed { .. }
        | EventKind::SignIn { .. }
        | EventKind::SignInResult { .. }
        | EventKind::SqlDone { .. }
        | EventKind::SqlFailed { .. }
        | EventKind::StoreFailed { .. } => 0,
    }
}

/// About what a JSON value takes in memory.
fn json(v: &Value) -> usize {
    size_of::<Value>()
        + match v {
            Value::String(s) => s.len(),
            Value::Array(a) => a.iter().map(json).sum(),
            Value::Object(o) => o.iter().map(|(k, v)| k.len() + json(v)).sum(),
            _ => 0,
        }
}

/// The newest one says everything the waiting one said.
fn replaces(new: &EventKind, waiting: &EventKind) -> bool {
    match (new, waiting) {
        (EventKind::Frame { .. }, EventKind::Frame { .. }) => true,
        (EventKind::Game { .. }, EventKind::Game { .. }) => true,
        (EventKind::Timer { slot: a }, EventKind::Timer { slot: b }) => a == b,
        _ => false,
    }
}

impl Inbox {
    pub fn new(tally: Tally) -> Inbox {
        Inbox {
            state: Mutex::default(),
            changed: Condvar::new(),
            tally,
        }
    }

    fn change<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut s = lock(&self.state);
        let out = f(&mut s);
        s.changes += 1;
        drop(s);
        self.changed.notify_all();
        out
    }

    /// Opens the queue, empty, for a new instance. `None`: a command or a change came first.
    pub fn open(&self, interrupt: Arc<dyn Interrupt>) -> Option<u64> {
        let mut s = lock(&self.state);
        if s.ending() {
            return None;
        }
        s.close();
        s.last += 1;
        s.open = Some(s.last);
        s.interrupt = Some(interrupt);
        s.open
    }

    pub fn close(&self) {
        // The interrupt stays: it still ends a `stop` call that hangs.
        lock(&self.state).close();
    }

    pub fn end(&self) {
        let mut s = lock(&self.state);
        s.close();
        s.interrupt = None;
        s.ended = true;
    }

    /// Keeps a place for one event of up to `bytes`. `false`: there is none, or the instance is
    /// over.
    fn hold(&self, instance: u64, bytes: usize) -> bool {
        let mut s = lock(&self.state);
        let ok = s.open == Some(instance) && s.has_room(1, bytes);
        if ok {
            s.held.0 += 1;
            s.held.1 += bytes;
        }
        ok
    }

    /// `instance`: whose event this is. `held`: the bytes of a place that was kept for it. The
    /// gate was asked already.
    pub fn push(&self, instance: u64, kind: EventKind, held: Option<usize>) -> Pushed {
        let event = Event {
            now_ms: 0,
            mono_ms: 0,
            kind,
        };
        let len = carried(&event.kind);
        self.change(|s| {
            if s.open != Some(instance) {
                return Pushed::Over;
            }
            if let Some(bytes) = held {
                s.give_up(instance, bytes);
            }
            let old = s
                .queue
                .iter()
                .position(|(w, _)| replaces(&event.kind, &w.kind));
            let freed = old.map_or(0, |i| s.queue[i].1);
            // One that takes an older one's place needs no more than its bytes.
            if !s.has_room(usize::from(old.is_none()), len.saturating_sub(freed)) {
                return Pushed::Full;
            }
            s.bytes = s.bytes - freed + len;
            match old {
                // In place, so a fast source does not push its own event back for ever.
                Some(i) => {
                    s.queue[i] = (event, len);
                    Pushed::Replaced
                }
                None => {
                    s.queue.push_back((event, len));
                    Pushed::Queued
                }
            }
        })
    }

    pub fn pop(&self) -> Option<EventKind> {
        let mut s = lock(&self.state);
        let (event, len) = s.queue.pop_front()?;
        s.bytes -= len;
        Some(event.kind)
    }

    pub fn is_empty(&self) -> bool {
        lock(&self.state).queue.is_empty()
    }

    pub fn take_command(&self) -> Option<Command> {
        lock(&self.state).command.take()
    }

    pub fn take_options(&self) -> Option<BTreeMap<String, bool>> {
        lock(&self.state).options.take()
    }

    pub fn take_restart(&self) -> Option<StopReason> {
        lock(&self.state).restart.take()
    }

    /// Is the instance to end, for whatever reason?
    pub fn has_command(&self) -> bool {
        lock(&self.state).ending()
    }

    pub fn changes(&self) -> u64 {
        lock(&self.state).changes
    }

    /// Until something changed after `seen`, or `longest` has passed.
    pub fn wait(&self, seen: u64, longest: Option<Duration>) {
        let s = lock(&self.state);
        let same = |s: &mut State| s.changes == seen;
        match longest {
            Some(d) => drop(
                self.changed
                    .wait_timeout_while(s, d, same)
                    .unwrap_or_else(PoisonError::into_inner),
            ),
            None => drop(
                self.changed
                    .wait_while(s, same)
                    .unwrap_or_else(PoisonError::into_inner),
            ),
        }
    }
}

/// Sends events to one instance of one plugin, for one service. Never waits.
#[derive(Clone)]
pub struct EventSink {
    pub(crate) inbox: Arc<Inbox>,
    pub(crate) instance: u64,
    pub(crate) granted: Arc<Granted>,
}

impl fmt::Debug for EventSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventSink")
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

impl EventSink {
    pub fn push(&self, kind: EventKind) -> Pushed {
        self.send(kind, None)
    }

    /// Keeps a place in the queue for an answer of up to `bytes`, so that what is about to be
    /// done can also be told. `None`: the queue is too full, or the instance is over.
    pub fn reserve(&self, bytes: usize) -> Option<Room> {
        self.inbox.hold(self.instance, bytes).then(|| Room {
            sink: self.clone(),
            bytes: Some(bytes),
        })
    }

    fn send(&self, kind: EventKind, held: Option<usize>) -> Pushed {
        let need = gate::event(&kind);
        if need == Need::RunnerOnly || !self.granted.meets(need) {
            self.inbox.tally.deny("event", kind.type_name());
            return Pushed::Denied;
        }
        let pushed = self.inbox.push(self.instance, kind, held);
        match pushed {
            Pushed::Full => self.inbox.tally.add(|c| c.dropped_events += 1),
            Pushed::Over => self.inbox.tally.add(|c| c.late_events += 1),
            _ => {}
        }
        pushed
    }

    /// Does the instance still take events? A worker can end early when not.
    pub fn is_open(&self) -> bool {
        lock(&self.inbox.state).open == Some(self.instance)
    }
}

/// A place in the queue, from [`EventSink::reserve`]. Free again when it is dropped unused.
#[derive(Debug)]
pub struct Room {
    sink: EventSink,
    bytes: Option<usize>,
}

impl Room {
    pub fn push(mut self, kind: EventKind) -> Pushed {
        let sink = self.sink.clone();
        let pushed = sink.send(kind, self.bytes);
        if pushed != Pushed::Denied {
            self.bytes = None;
        }
        pushed
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if let Some(bytes) = self.bytes {
            let instance = self.sink.instance;
            lock(&self.sink.inbox.state).give_up(instance, bytes);
        }
    }
}

/// The host's handle on a runner, from any thread. No call waits for the plugin.
#[derive(Clone)]
pub struct Control {
    pub(crate) inbox: Arc<Inbox>,
    /// The kinds of grant some service of this plugin serves.
    pub(crate) served: Arc<[&'static str]>,
}

impl fmt::Debug for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Control(..)")
    }
}

impl Control {
    /// Ends the plugin: from now on no event is queued and no action carried out. A running
    /// call may end by itself, then the plugin gets its `stop`; [`Control::interrupt`] cuts it
    /// short. The first reason stands.
    pub fn stop(&self, reason: StopReason) {
        self.inbox.change(|s| {
            s.close();
            s.stopping = true;
            if !matches!(s.command, Some(Command::Stop(_))) {
                s.command = Some(Command::Stop(reason));
            }
        });
    }

    /// Other grants: what is queued is dropped, the instance ends at once, without a `stop`
    /// event, and a fresh one starts with `granted`. A list this plugin's services cannot serve
    /// changes nothing; one the package does not ask for fails the plugin, as at a first start
    /// ([`super::Guest::arm`]).
    pub fn regrant(&self, granted: Granted) -> Result<(), GrantError> {
        served(&self.served, &granted)?;
        self.inbox.change(|s| {
            s.close();
            if matches!(s.command, Some(Command::Stop(_))) {
                return;
            }
            s.command = Some(Command::Regrant(granted));
            if let Some(i) = &s.interrupt {
                i.raise();
            }
        });
        Ok(())
    }

    /// Other options: what is queued is dropped and no action carried out any more, the instance
    /// gets its `stop` with `settings_change`, and a fresh one starts with these.
    pub fn set_options(&self, options: BTreeMap<String, bool>) {
        self.inbox.change(|s| {
            s.close();
            s.options = Some(options);
        });
    }

    /// A fresh instance with the same grants: from now on nothing of the running one is carried
    /// out and what is queued for it is dropped. It gets a `stop` with `reason` once its
    /// services are closed; a running call ends by itself first, within its deadline. The first
    /// reason stands, and a stop or other grants that wait already end the instance too.
    pub fn restart(&self, reason: StopReason) {
        self.inbox.change(|s| {
            s.close();
            s.restart.get_or_insert(reason);
        });
    }

    /// The sign-in the host kept is gone or another: the instance is told `sign_in_change`, and a
    /// fresh one starts with what is stored then.
    pub fn sign_in_changed(&self) {
        self.restart(StopReason::SignInChange);
    }

    /// After [`Control::stop`]: ends a running call at the engine's next look at its stop flag.
    /// Without a stop it does nothing.
    pub fn interrupt(&self) {
        let s = lock(&self.inbox.state);
        if let Some(i) = s.interrupt.as_ref().filter(|_| s.stopping) {
            i.raise();
        }
    }

    pub fn has_ended(&self) -> bool {
        lock(&self.inbox.state).ended
    }

    pub fn counts(&self) -> Counts {
        self.inbox.tally.get()
    }
}

/// Is there a service for every grant that needs one?
pub(crate) fn served(served: &[&'static str], granted: &Granted) -> Result<(), GrantError> {
    match granted
        .names()
        .find(|n| !served.contains(n) && !needs_no_service(n))
    {
        Some(name) => Err(GrantError::NoService(name)),
        None => Ok(()),
    }
}
