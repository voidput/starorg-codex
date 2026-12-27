//! The bus: the latest sample of every catalogue signal, and who was told about a change.
//!
//! Locks (spec section 5). There is one mutex. `publish` takes it, swaps values, sets dirty
//! bits, releases it and then notifies. It runs no code it was handed, and a subscriber reads
//! on its own thread, so:
//!
//! 1. A publisher may call in with none of its own locks held and never waits on a subscriber.
//! 2. The bus lock is a leaf: nothing else is locked while it is held.
//! 3. A panic in a subscriber stays on the subscriber's thread.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::catalogue::{Family, SignalDef, SignalId, signals};
use crate::frames::FrameSlot;
use crate::select::{Access, Selector};
use crate::value::{Sample, Source, Sources, Value, fit, initial};

/// Numeric signals reach a subscriber at most this often, whatever it asks for (the UI rate
/// of the telemetry stream).
pub const MAX_HZ_LIMIT: f32 = 10.0;
pub const DEFAULT_MAX_HZ: f32 = 2.0;
const MIN_HZ: f32 = 0.1;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ClaimError {
    #[error("the {family:?} signals already have a publisher: {owner}")]
    Taken { family: Family, owner: &'static str },
    #[error("a publisher needs at least one family")]
    Empty,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SubscribeError {
    #[error("no access to the signal {0}")]
    Denied(&'static str),
    #[error("the selector names no signal")]
    Empty,
}

/// One stream of a publisher. A batch that arrives with an old epoch is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Epoch(u64);

/// One consistent cut: all values of one frame. They share a sequence number.
#[derive(Debug, Default)]
pub struct Batch {
    entries: Vec<Entry>,
}

#[derive(Debug)]
enum Entry {
    Set(SignalId, Value),
    Pulse(SignalId),
}

impl Batch {
    pub fn new() -> Batch {
        Batch::default()
    }

    pub fn set(&mut self, id: SignalId, value: Value) -> &mut Batch {
        self.entries.push(Entry::Set(id, value));
        self
    }

    /// Counts a pulse signal up by one.
    pub fn pulse(&mut self, id: SignalId) -> &mut Batch {
        self.entries.push(Entry::Pulse(id));
        self
    }

    /// Adds another batch's entries after this one's: still one cut, one sequence number.
    pub fn append(&mut self, mut other: Batch) -> &mut Batch {
        self.entries.append(&mut other.entries);
        self
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubOptions {
    /// Default: the game only.
    pub sources: Sources,
    /// For numbers and ratio lists. Default 2, at most 10.
    pub max_hz: f32,
}

impl Default for SubOptions {
    fn default() -> Self {
        SubOptions {
            sources: Sources::GAME,
            max_hz: DEFAULT_MAX_HZ,
        }
    }
}

pub(crate) struct Shared {
    inner: Mutex<Inner>,
    pub(crate) wake: Condvar,
}

impl Shared {
    /// The bus runs no outside code under its lock, so a poisoned lock still holds a
    /// consistent state (a panic can only come from a caller's thread dying elsewhere).
    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) struct Inner {
    seq: u64,
    last_epoch: u64,
    slots: Vec<Sample>,
    pulses: Vec<u64>,
    publishers: Vec<Option<PubState>>,
    subs: Vec<Option<SubState>>,
    pub(crate) frame: Option<FrameSlot>,
    pub(crate) frame_seq: u64,
    /// Values of the wrong kind, or for a family the publisher does not own.
    rejected: u64,
    /// Batches with an old epoch.
    dropped: u64,
    /// Every publisher and subscription gets its own number, so a handle whose slot was
    /// revoked and reused never reaches the new holder's state.
    next_token: u64,
}

struct PubState {
    token: u64,
    owner: &'static str,
    families: u16,
    /// 0: no stream.
    epoch: u64,
}

struct SubState {
    token: u64,
    selected: Vec<bool>,
    dirty: Vec<bool>,
    last: Vec<Option<Instant>>,
    sources: Sources,
    interval: Duration,
}

/// What a subscriber with `sources` reads for a stored sample.
fn seen<'a>(sample: &'a Sample, sources: Sources, first: &'a Value) -> &'a Value {
    if sources.has(sample.source) {
        &sample.value
    } else {
        first
    }
}

impl Inner {
    pub(crate) fn current(&self, slot: usize, token: u64, epoch: Epoch) -> bool {
        self.publishers[slot]
            .as_ref()
            .is_some_and(|p| p.token == token && p.epoch != 0 && p.epoch == epoch.0)
    }

    fn token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    /// Stores a sample and marks the subscribers whose view of it changed.
    fn put(&mut self, id: SignalId, value: Value, source: Source, at_ms: u64) -> bool {
        let i = id.index();
        let old = &self.slots[i];
        if old.value == value && old.source == source {
            return false;
        }
        let new = Sample {
            value,
            seq: self.seq,
            at_ms,
            source,
        };
        let first = initial(id.def());
        let mut woke = false;
        for sub in self.subs.iter_mut().flatten() {
            if sub.selected[i] && seen(old, sub.sources, &first) != seen(&new, sub.sources, &first)
            {
                sub.dirty[i] = true;
                woke = true;
            }
        }
        self.slots[i] = new;
        woke
    }

    /// Every non-pulse signal of `families` goes back to its first value.
    fn reset(&mut self, families: u16, source: Source, at_ms: u64) -> bool {
        let mut woke = false;
        for id in SignalId::all() {
            let def = id.def();
            if families & def.family.bit() != 0 && !def.kind.is_pulse() {
                woke |= self.put(id, initial(def), source, at_ms);
            }
        }
        woke
    }
}

/// One per app process. Cloning gives another handle to the same bus.
#[derive(Clone)]
pub struct Bus {
    shared: Arc<Shared>,
}

impl Default for Bus {
    fn default() -> Self {
        Bus::new()
    }
}

impl Bus {
    pub fn new() -> Bus {
        let slots = signals()
            .iter()
            .map(|def| Sample {
                value: initial(def),
                seq: 0,
                at_ms: 0,
                source: Source::Game,
            })
            .collect();
        Bus {
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner {
                    seq: 0,
                    last_epoch: 0,
                    slots,
                    pulses: vec![0; signals().len()],
                    publishers: Vec::new(),
                    subs: Vec::new(),
                    frame: None,
                    frame_seq: 0,
                    rejected: 0,
                    dropped: 0,
                    next_token: 0,
                }),
                wake: Condvar::new(),
            }),
        }
    }

    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// One publisher per family. The claim ends when the publisher is dropped.
    pub fn publisher(
        &self,
        owner: &'static str,
        families: &[Family],
    ) -> Result<Publisher, ClaimError> {
        let mask = families.iter().fold(0, |m, f| m | f.bit());
        if mask == 0 {
            return Err(ClaimError::Empty);
        }
        let mut inner = self.shared.lock();
        for p in inner.publishers.iter().flatten() {
            if let Some(family) = Family::ALL
                .into_iter()
                .find(|f| p.families & mask & f.bit() != 0)
            {
                return Err(ClaimError::Taken {
                    family,
                    owner: p.owner,
                });
            }
        }
        let token = inner.token();
        let state = Some(PubState {
            token,
            owner,
            families: mask,
            epoch: 0,
        });
        let slot = match inner.publishers.iter().position(Option::is_none) {
            Some(i) => {
                inner.publishers[i] = state;
                i
            }
            None => {
                inner.publishers.push(state);
                inner.publishers.len() - 1
            }
        };
        Ok(Publisher {
            shared: self.shared.clone(),
            slot,
            token,
            families: mask,
        })
    }

    /// A change stream over the selected signals. The first call to
    /// [`Subscription::changes`] returns all of them, so a new subscriber starts from the
    /// current state.
    pub fn subscribe(
        &self,
        select: &Selector,
        opts: SubOptions,
        access: &dyn Access,
    ) -> Result<Subscription, SubscribeError> {
        if select.ids().is_empty() {
            return Err(SubscribeError::Empty);
        }
        if let Some(id) = select.ids().iter().find(|id| !access.allows(id.def())) {
            return Err(SubscribeError::Denied(id.as_str()));
        }
        let n = signals().len();
        let mut selected = vec![false; n];
        for id in select.ids() {
            selected[id.index()] = true;
        }
        let hz = if opts.max_hz.is_finite() {
            opts.max_hz.clamp(MIN_HZ, MAX_HZ_LIMIT)
        } else {
            DEFAULT_MAX_HZ
        };
        let mut inner = self.shared.lock();
        let token = inner.token();
        let state = Some(SubState {
            token,
            dirty: selected.clone(),
            selected,
            last: vec![None; n],
            sources: opts.sources,
            interval: Duration::from_secs_f32(1.0 / hz),
        });
        let slot = match inner.subs.iter().position(Option::is_none) {
            Some(i) => {
                inner.subs[i] = state;
                i
            }
            None => {
                inner.subs.push(state);
                inner.subs.len() - 1
            }
        };
        Ok(Subscription {
            shared: self.shared.clone(),
            slot,
            token,
        })
    }

    /// The latest sample, as a reader with `sources` sees it. No access check: this is for
    /// the host, which checks before it answers for a plugin.
    pub fn latest(&self, id: SignalId, sources: Sources) -> Sample {
        view(&self.shared.lock().slots[id.index()], id, sources)
    }

    /// Goes up once per accepted batch and once per begin, stale and end.
    pub fn seq(&self) -> u64 {
        self.shared.lock().seq
    }

    /// Values a publisher sent that did not fit their signal, or that were for a family it
    /// does not own. Not zero means a bug in a publisher; tests hold it at zero.
    pub fn rejected(&self) -> u64 {
        self.shared.lock().rejected
    }

    /// Batches and frames that came with an old epoch.
    pub fn dropped(&self) -> u64 {
        self.shared.lock().dropped
    }
}

fn view(sample: &Sample, id: SignalId, sources: Sources) -> Sample {
    if sources.has(sample.source) {
        sample.clone()
    } else {
        Sample {
            value: initial(id.def()),
            ..sample.clone()
        }
    }
}

/// The write side for some families. Call it with none of your own locks held.
pub struct Publisher {
    pub(crate) shared: Arc<Shared>,
    pub(crate) slot: usize,
    pub(crate) token: u64,
    families: u16,
}

impl Publisher {
    /// A handle that ends this publisher's claim from outside (the plugin host, when the
    /// plugin that holds it stops). After it, every call of this publisher is dropped and the
    /// families can be claimed again.
    pub fn revoker(&self) -> Revoker {
        Revoker {
            shared: self.shared.clone(),
            publisher: true,
            slot: self.slot,
            token: self.token,
        }
    }

    /// The claim still holds (not revoked).
    pub fn is_live(&self) -> bool {
        self.shared.lock().publishers[self.slot]
            .as_ref()
            .is_some_and(|p| p.token == self.token)
    }

    /// A new stream. Every signal of this publisher's families goes back to its first value
    /// (`NoData` for all but `game.link` and `game.running`); pulse counters keep counting.
    pub fn begin(&self, source: Source, at_ms: u64) -> Epoch {
        let mut inner = self.shared.lock();
        // A revoked publisher starts nothing: epoch 0 is never current.
        if !inner.publishers[self.slot]
            .as_ref()
            .is_some_and(|p| p.token == self.token)
        {
            inner.dropped += 1;
            return Epoch(0);
        }
        inner.last_epoch += 1;
        let epoch = inner.last_epoch;
        if let Some(p) = inner.publishers[self.slot].as_mut() {
            p.epoch = epoch;
        }
        inner.seq += 1;
        inner.frame = None;
        let woke = inner.reset(self.families, source, at_ms);
        drop(inner);
        if woke {
            self.shared.wake.notify_all();
        }
        Epoch(epoch)
    }

    /// One consistent cut. Dropped whole if `epoch` is not this publisher's current one.
    pub fn publish(&self, epoch: Epoch, source: Source, at_ms: u64, batch: Batch) {
        let mut woke = false;
        {
            let mut inner = self.shared.lock();
            if !inner.current(self.slot, self.token, epoch) {
                inner.dropped += 1;
                return;
            }
            inner.seq += 1;
            for entry in batch.entries {
                let (id, value) = match entry {
                    Entry::Set(id, value) => (id, fit(id.def(), value)),
                    Entry::Pulse(id) if id.def().kind.is_pulse() => {
                        // Counted below, once the family check passed.
                        (id, Some(Value::Pulse { count: 0 }))
                    }
                    Entry::Pulse(id) => (id, None),
                };
                if self.families & id.def().family.bit() == 0 {
                    inner.rejected += 1;
                    continue;
                }
                let value = match value {
                    Some(Value::Pulse { .. }) => {
                        inner.pulses[id.index()] += 1;
                        Value::Pulse {
                            count: inner.pulses[id.index()],
                        }
                    }
                    Some(v) => v,
                    None => {
                        inner.rejected += 1;
                        Value::NotAvailable
                    }
                };
                woke |= inner.put(id, value, source, at_ms);
            }
        }
        if woke {
            self.shared.wake.notify_all();
        }
    }

    /// The stream went stale: the signals of `families` (those read from a frame) go back to
    /// their first value. Families this publisher does not own are ignored.
    pub fn stale(&self, epoch: Epoch, families: &[Family], at_ms: u64) {
        let mask = families.iter().fold(0, |m, f| m | f.bit()) & self.families;
        self.clear(epoch, mask, at_ms, false);
    }

    /// [`Self::stale`] for the frames only: what comes from Game.log stays as it is.
    pub fn frames_stale(&self, epoch: Epoch, families: &[Family], at_ms: u64) {
        let mask = families.iter().fold(0, |m, f| m | f.bit()) & self.families;
        self.clear_if(epoch, mask, at_ms, false, |d| !d.from_log());
    }

    /// The stream is over: every signal of this publisher's families goes back to its first
    /// value and the epoch ends.
    pub fn end(&self, epoch: Epoch, at_ms: u64) {
        self.clear(epoch, self.families, at_ms, true);
    }

    fn clear(&self, epoch: Epoch, families: u16, at_ms: u64, end: bool) {
        self.clear_if(epoch, families, at_ms, end, |_| true);
    }

    fn clear_if(
        &self,
        epoch: Epoch,
        families: u16,
        at_ms: u64,
        end: bool,
        pick: fn(&SignalDef) -> bool,
    ) {
        let mut inner = self.shared.lock();
        if !inner.current(self.slot, self.token, epoch) {
            inner.dropped += 1;
            return;
        }
        inner.seq += 1;
        inner.frame = None;
        // The reset keeps the source of what it clears: a reader of that source sees the
        // change, and nobody else is woken.
        let mut woke = false;
        for id in SignalId::all() {
            let def = id.def();
            if families & def.family.bit() != 0 && !def.kind.is_pulse() && pick(def) {
                let source = inner.slots[id.index()].source;
                woke |= inner.put(id, initial(def), source, at_ms);
            }
        }
        if end && let Some(p) = inner.publishers[self.slot].as_mut() {
            p.epoch = 0;
        }
        drop(inner);
        if woke {
            self.shared.wake.notify_all();
        }
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        let mut inner = self.shared.lock();
        if inner.publishers[self.slot]
            .as_ref()
            .is_some_and(|p| p.token == self.token)
        {
            inner.publishers[self.slot] = None;
        }
    }
}

/// Ends one publisher's claim or one subscription from outside its holder
/// ([`Publisher::revoker`], [`Subscription::revoker`]). Revoking twice, or after the holder
/// dropped its handle, does nothing.
pub struct Revoker {
    shared: Arc<Shared>,
    publisher: bool,
    slot: usize,
    token: u64,
}

impl Revoker {
    /// The handle is still in force (not dropped, not revoked).
    pub fn held(&self) -> bool {
        let inner = self.shared.lock();
        if self.publisher {
            inner.publishers[self.slot]
                .as_ref()
                .is_some_and(|p| p.token == self.token)
        } else {
            inner.subs[self.slot]
                .as_ref()
                .is_some_and(|s| s.token == self.token)
        }
    }

    pub fn revoke(&self) {
        {
            let mut inner = self.shared.lock();
            if self.publisher {
                if inner.publishers[self.slot]
                    .as_ref()
                    .is_some_and(|p| p.token == self.token)
                {
                    inner.publishers[self.slot] = None;
                }
            } else if inner.subs[self.slot]
                .as_ref()
                .is_some_and(|s| s.token == self.token)
            {
                inner.subs[self.slot] = None;
            }
        }
        // A reader blocked in `changes` wakes and finds its subscription gone.
        self.shared.wake.notify_all();
    }
}

/// The read side. It holds no value queue: a slow reader always gets the latest value and
/// costs the publisher nothing.
pub struct Subscription {
    shared: Arc<Shared>,
    slot: usize,
    token: u64,
}

impl Subscription {
    /// A handle that ends this subscription from outside (the plugin host, when the plugin
    /// that holds it stops). After it, `changes` delivers nothing.
    pub fn revoker(&self) -> Revoker {
        Revoker {
            shared: self.shared.clone(),
            publisher: false,
            slot: self.slot,
            token: self.token,
        }
    }

    /// Blocks the caller's own thread. Returns the signals that changed since the last call,
    /// each with its latest sample, or an empty list on timeout.
    ///
    /// Numbers and ratio lists come at most `max_hz` times a second per signal; the last
    /// value is always delivered.
    pub fn changes(&self, timeout: Duration) -> Vec<(SignalId, Sample)> {
        let deadline = Instant::now() + timeout;
        let mut inner = self.shared.lock();
        loop {
            if !inner.subs[self.slot]
                .as_ref()
                .is_some_and(|s| s.token == self.token)
            {
                // Revoked: nothing ever again. Wait out the timeout so a reader that loops
                // on `changes` does not spin.
                drop(inner);
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                return Vec::new();
            }
            let now = Instant::now();
            let mut out = Vec::new();
            let mut next: Option<Instant> = None;
            {
                let Inner { slots, subs, .. } = &mut *inner;
                let Some(sub) = subs[self.slot].as_mut().filter(|s| s.token == self.token) else {
                    return out;
                };
                for id in SignalId::all() {
                    let i = id.index();
                    if !sub.dirty[i] {
                        continue;
                    }
                    if id.def().kind.rate_capped()
                        && let Some(ready) = sub.last[i].map(|t| t + sub.interval)
                        && ready > now
                    {
                        next = Some(next.map_or(ready, |n| n.min(ready)));
                        continue;
                    }
                    sub.dirty[i] = false;
                    sub.last[i] = Some(now);
                    out.push((id, view(&slots[i], id, sub.sources)));
                }
            }
            if !out.is_empty() || now >= deadline {
                return out;
            }
            let until = next.map_or(deadline, |n| n.min(deadline));
            let wait = until.saturating_duration_since(now);
            inner = self
                .shared
                .wake
                .wait_timeout(inner, wait.max(Duration::from_millis(1)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let mut inner = self.shared.lock();
        if inner.subs[self.slot]
            .as_ref()
            .is_some_and(|s| s.token == self.token)
        {
            inner.subs[self.slot] = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::{AllowAll, PlainOnly};
    use crate::value::State;
    use std::sync::mpsc;
    use std::thread;

    const NOW: Duration = Duration::from_millis(0);
    const SOON: Duration = Duration::from_millis(500);

    fn id(s: &str) -> SignalId {
        SignalId::of(s).unwrap()
    }

    fn sel(patterns: &[&str]) -> Selector {
        Selector::parse(patterns).unwrap()
    }

    fn all_sources() -> SubOptions {
        SubOptions {
            sources: Sources::ALL,
            max_hz: MAX_HZ_LIMIT,
        }
    }

    fn telemetry(bus: &Bus) -> Publisher {
        bus.publisher("test", &Family::ALL).unwrap()
    }

    fn gear(key: &'static str) -> Value {
        Value::State(State::key(key))
    }

    fn names(changes: &[(SignalId, Sample)]) -> Vec<&'static str> {
        changes.iter().map(|(i, _)| i.as_str()).collect()
    }

    #[test]
    fn a_batch_is_one_seq() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let before = bus.seq();
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"))
            .set(id("ship.hull"), Value::Number(0.5))
            .set(id("game.in_ship"), Value::Bool(true));
        p.publish(e, Source::Game, 2, b);
        assert_eq!(bus.seq(), before + 1);
        let a = bus.latest(id("control.gear"), Sources::GAME);
        let h = bus.latest(id("ship.hull"), Sources::GAME);
        assert_eq!((a.seq, h.seq, a.at_ms), (before + 1, before + 1, 2));
        assert_eq!(a.value, gear("DOWN"));
        // An unchanged value keeps the seq of the batch that last changed it.
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"))
            .set(id("ship.hull"), Value::Number(0.25));
        p.publish(e, Source::Game, 3, b);
        assert_eq!(
            bus.latest(id("control.gear"), Sources::GAME).seq,
            before + 1
        );
        assert_eq!(bus.latest(id("ship.hull"), Sources::GAME).seq, before + 2);
        assert_eq!(bus.rejected(), 0);
    }

    #[test]
    fn an_old_epoch_is_dropped_and_begin_resets() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let old = p.begin(Source::Game, 1);
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"));
        p.publish(old, Source::Game, 2, b);
        let new = p.begin(Source::Game, 3);
        assert!(new > old);
        assert_eq!(
            bus.latest(id("control.gear"), Sources::GAME).value,
            Value::NoData
        );
        // A frame of the old stream arrives after the next one began.
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("UP"));
        p.publish(old, Source::Game, 4, b);
        assert_eq!(
            bus.latest(id("control.gear"), Sources::GAME).value,
            Value::NoData
        );
        assert_eq!(bus.dropped(), 1);
        p.end(new, 5);
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("UP"));
        p.publish(new, Source::Game, 6, b);
        assert_eq!(bus.dropped(), 2);
    }

    #[test]
    fn link_and_running_never_read_no_data() {
        let bus = Bus::new();
        let off = Value::State(State::key("off"));
        assert_eq!(bus.latest(id("game.link"), Sources::GAME).value, off);
        assert_eq!(
            bus.latest(id("game.running"), Sources::GAME).value,
            Value::Bool(false)
        );
        let p = telemetry(&bus);
        let e = p.begin(Source::Mock, 1);
        let mut b = Batch::new();
        b.set(id("game.link"), Value::State(State::key("streaming")))
            .set(id("game.running"), Value::Bool(true));
        p.publish(e, Source::Mock, 2, b);
        // The mock stream is not the game: a game-only reader still sees "off".
        assert_eq!(bus.latest(id("game.link"), Sources::GAME).value, off);
        assert_eq!(
            bus.latest(id("game.link"), Sources::ALL).value,
            Value::State(State::key("streaming"))
        );
        p.end(e, 3);
        assert_eq!(bus.latest(id("game.link"), Sources::ALL).value, off);
    }

    #[test]
    fn one_publisher_per_family() {
        let bus = Bus::new();
        let a = bus
            .publisher("telemetry", &[Family::Control, Family::Ship])
            .unwrap();
        assert_eq!(
            bus.publisher("other", &[Family::Game, Family::Ship]).err(),
            Some(ClaimError::Taken {
                family: Family::Ship,
                owner: "telemetry"
            })
        );
        assert_eq!(bus.publisher("none", &[]).err(), Some(ClaimError::Empty));
        let _game = bus.publisher("other", &[Family::Game]).unwrap();
        drop(a);
        bus.publisher("again", &[Family::Ship]).unwrap();
    }

    #[test]
    fn a_value_for_a_family_not_owned_is_rejected() {
        let bus = Bus::new();
        let p = bus.publisher("ship only", &[Family::Ship]).unwrap();
        let e = p.begin(Source::Game, 1);
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"))
            .set(id("ship.hull"), Value::Bool(true))
            .pulse(id("ship.speed"));
        p.publish(e, Source::Game, 2, b);
        assert_eq!(bus.rejected(), 3);
        assert_eq!(
            bus.latest(id("control.gear"), Sources::GAME).value,
            Value::NoData
        );
        assert_eq!(
            bus.latest(id("ship.hull"), Sources::GAME).value,
            Value::NotAvailable
        );
    }

    #[test]
    fn a_subscriber_starts_from_the_current_state_then_gets_changes() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let sub = bus
            .subscribe(
                &sel(&["control.gear", "control.lights"]),
                SubOptions::default(),
                &PlainOnly,
            )
            .unwrap();
        assert_eq!(names(&sub.changes(NOW)), ["control.lights", "control.gear"]);
        assert!(sub.changes(NOW).is_empty());
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"))
            .set(id("control.vtol"), Value::State(State::key("ON")));
        p.publish(e, Source::Game, 2, b);
        let got = sub.changes(SOON);
        assert_eq!(names(&got), ["control.gear"]);
        assert_eq!(got[0].1.value, gear("DOWN"));
        // The same value again is not a change.
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"));
        p.publish(e, Source::Game, 3, b);
        assert!(sub.changes(NOW).is_empty());
    }

    #[test]
    fn a_game_only_subscriber_is_not_woken_by_a_replay() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let game_only = bus
            .subscribe(&sel(&["control.*"]), SubOptions::default(), &PlainOnly)
            .unwrap();
        let everything = bus
            .subscribe(&sel(&["control.*"]), all_sources(), &PlainOnly)
            .unwrap();
        game_only.changes(NOW);
        everything.changes(NOW);
        let e = p.begin(Source::Replay, 1);
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"));
        p.publish(e, Source::Replay, 2, b);
        assert!(game_only.changes(NOW).is_empty());
        assert_eq!(
            bus.latest(id("control.gear"), Sources::GAME).value,
            Value::NoData
        );
        assert_eq!(names(&everything.changes(NOW)), ["control.gear"]);
    }

    #[test]
    fn a_pulse_counts_every_fire() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let sub = bus
            .subscribe(&sel(&["alert.you_died"]), SubOptions::default(), &PlainOnly)
            .unwrap();
        sub.changes(NOW);
        let e = p.begin(Source::Game, 1);
        for _ in 0..3 {
            let mut b = Batch::new();
            b.pulse(id("alert.you_died"));
            p.publish(e, Source::Game, 2, b);
        }
        let got = sub.changes(NOW);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1.value, Value::Pulse { count: 3 });
        // A new stream does not start the counter again.
        let e = p.begin(Source::Game, 3);
        let mut b = Batch::new();
        b.pulse(id("alert.you_died"));
        p.publish(e, Source::Game, 4, b);
        assert_eq!(sub.changes(NOW)[0].1.value, Value::Pulse { count: 4 });
        assert_eq!(bus.rejected(), 0);
    }

    #[test]
    fn numbers_are_rate_capped_and_the_last_value_arrives() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let sub = bus
            .subscribe(
                &sel(&["ship.speed", "control.gear"]),
                SubOptions {
                    sources: Sources::GAME,
                    max_hz: 5.0,
                },
                &PlainOnly,
            )
            .unwrap();
        sub.changes(NOW);
        let start = Instant::now();
        for n in 1..=20 {
            let mut b = Batch::new();
            b.set(id("ship.speed"), Value::Number(f64::from(n)));
            p.publish(e, Source::Game, 2, b);
        }
        // Inside the 200 ms window nothing numeric comes, but a state change does at once.
        assert!(sub.changes(NOW).is_empty());
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"));
        p.publish(e, Source::Game, 3, b);
        assert_eq!(names(&sub.changes(NOW)), ["control.gear"]);
        let got = sub.changes(Duration::from_secs(2));
        assert_eq!(names(&got), ["ship.speed"]);
        assert_eq!(got[0].1.value, Value::Number(20.0));
        assert!(start.elapsed() >= Duration::from_millis(150));
    }

    #[test]
    fn identity_is_refused_by_name_and_by_wildcard() {
        let bus = Bus::new();
        for def in signals()
            .iter()
            .filter(|d| d.class == crate::Class::Identity)
        {
            let s = Selector::of(vec![id(def.id)]);
            assert_eq!(
                bus.subscribe(&s, SubOptions::default(), &PlainOnly).err(),
                Some(SubscribeError::Denied(def.id))
            );
            assert!(bus.subscribe(&s, SubOptions::default(), &AllowAll).is_ok());
        }
        for family in Family::ALL {
            let Ok(s) = Selector::parse(&[format!("{}.*", family.prefix())]) else {
                assert!(
                    matches!(family, Family::Identity | Family::Nav),
                    "{family:?}"
                );
                continue;
            };
            assert!(bus.subscribe(&s, SubOptions::default(), &PlainOnly).is_ok());
        }
    }

    #[test]
    fn stale_clears_only_the_named_families() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"))
            .set(id("mission.active.count"), Value::Count(2));
        p.publish(e, Source::Game, 2, b);
        p.stale(e, &[Family::Control, Family::Ship], 3);
        assert_eq!(
            bus.latest(id("control.gear"), Sources::GAME).value,
            Value::NoData
        );
        assert_eq!(
            bus.latest(id("mission.active.count"), Sources::GAME).value,
            Value::Count(2)
        );
    }

    #[test]
    fn a_waiting_subscriber_is_woken() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let sub = bus
            .subscribe(&sel(&["control.gear"]), SubOptions::default(), &PlainOnly)
            .unwrap();
        sub.changes(NOW);
        let (tx, rx) = mpsc::channel();
        let reader = thread::spawn(move || {
            tx.send(()).unwrap();
            sub.changes(Duration::from_secs(10))
        });
        rx.recv().unwrap();
        thread::sleep(Duration::from_millis(20));
        let start = Instant::now();
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"));
        p.publish(e, Source::Game, 2, b);
        assert_eq!(names(&reader.join().unwrap()), ["control.gear"]);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    /// Spec "Locks": a subscriber that takes a mutex the publisher also uses cannot hold the
    /// publisher up, because no subscriber code runs on the publisher's thread.
    #[test]
    fn a_subscriber_holding_a_shared_lock_does_not_block_the_publisher() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let shared = Arc::new(Mutex::new(0u32));
        let sub = bus
            .subscribe(&sel(&["control.gear"]), all_sources(), &PlainOnly)
            .unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        let seen_lock = shared.clone();
        let reader = thread::spawn(move || {
            let mut last = None;
            while done_rx.try_recv().is_err() {
                for (_, sample) in sub.changes(Duration::from_millis(5)) {
                    // React under the lock the publisher's side also takes.
                    *seen_lock.lock().unwrap() += 1;
                    last = Some(sample.value);
                }
            }
            for (_, sample) in sub.changes(NOW) {
                last = Some(sample.value);
            }
            last
        });
        let (tx, rx) = mpsc::channel();
        let lock = shared.clone();
        let writer = thread::spawn(move || {
            for n in 0..1000u32 {
                // As forward() does: work under the own lock, publish after it.
                let key = {
                    let _held = lock.lock().unwrap();
                    if n % 2 == 0 { "DOWN" } else { "UP" }
                };
                let mut b = Batch::new();
                b.set(id("control.gear"), gear(key));
                p.publish(e, Source::Game, u64::from(n), b);
            }
            tx.send(()).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(20))
            .expect("the publisher finished");
        writer.join().unwrap();
        done_tx.send(()).unwrap();
        // The reader may have missed values in between, never the last one.
        assert_eq!(reader.join().unwrap(), Some(gear("UP")));
        assert_eq!(bus.rejected(), 0);
    }

    #[test]
    fn publishing_with_no_subscriber_does_not_block() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        for n in 0..1000u32 {
            let mut b = Batch::new();
            b.set(id("ship.speed"), Value::Number(f64::from(n)));
            p.publish(e, Source::Game, 2, b);
        }
        assert_eq!(
            bus.latest(id("ship.speed"), Sources::GAME).value,
            Value::Number(999.0)
        );
    }

    #[test]
    fn a_dropped_subscription_frees_its_slot() {
        let bus = Bus::new();
        let s = sel(&["control.gear"]);
        let a = bus
            .subscribe(&s, SubOptions::default(), &PlainOnly)
            .unwrap();
        let slot = a.slot;
        drop(a);
        let b = bus
            .subscribe(&s, SubOptions::default(), &PlainOnly)
            .unwrap();
        assert_eq!(b.slot, slot);
    }

    #[test]
    fn a_revoked_subscription_delivers_nothing_and_its_slot_is_not_shared() {
        let bus = Bus::new();
        let p = telemetry(&bus);
        let e = p.begin(Source::Game, 1);
        let a = bus
            .subscribe(&sel(&["control.gear"]), all_sources(), &PlainOnly)
            .unwrap();
        assert_eq!(names(&a.changes(SOON)), ["control.gear"]);
        a.revoker().revoke();
        let mut b = Batch::new();
        b.set(id("control.gear"), gear("DOWN"));
        p.publish(e, Source::Game, 2, b);
        assert!(a.changes(Duration::from_millis(20)).is_empty());
        // The slot is reused by a new subscription; the old handle never reads it, and its
        // drop leaves it alone.
        let c = bus
            .subscribe(&sel(&["control.gear"]), all_sources(), &PlainOnly)
            .unwrap();
        assert!(a.changes(Duration::from_millis(5)).is_empty());
        drop(a);
        assert_eq!(names(&c.changes(SOON)), ["control.gear"]);
    }

    #[test]
    fn a_revoked_subscription_wakes_a_blocked_reader() {
        let bus = Bus::new();
        let a = bus
            .subscribe(&sel(&["control.gear"]), all_sources(), &PlainOnly)
            .unwrap();
        a.changes(NOW);
        let r = a.revoker();
        let (tx, rx) = mpsc::channel();
        let t = thread::spawn(move || {
            let got = a.changes(Duration::from_millis(300));
            tx.send(got.len()).unwrap();
        });
        thread::sleep(Duration::from_millis(20));
        r.revoke();
        assert_eq!(rx.recv().unwrap(), 0);
        t.join().unwrap();
    }

    #[test]
    fn a_revoked_publisher_is_dropped_and_its_claim_is_free() {
        let bus = Bus::new();
        let p = bus.publisher("old", &[Family::Ship]).unwrap();
        let e = p.begin(Source::Game, 1);
        p.revoker().revoke();
        assert!(!p.is_live());
        let mut b = Batch::new();
        b.set(id("ship.hull"), Value::Number(0.5));
        p.publish(e, Source::Game, 2, b);
        assert_ne!(
            bus.latest(id("ship.hull"), Sources::GAME).value,
            Value::Number(0.5)
        );
        assert_eq!(p.begin(Source::Game, 3), Epoch(0));
        // The family can be claimed again, and the old handle's drop does not end the new claim.
        let q = bus.publisher("new", &[Family::Ship]).unwrap();
        drop(p);
        assert!(q.is_live());
        assert!(matches!(
            bus.publisher("third", &[Family::Ship]),
            Err(ClaimError::Taken { .. })
        ));
        let e = q.begin(Source::Game, 4);
        let mut b = Batch::new();
        b.set(id("ship.hull"), Value::Number(0.25));
        q.publish(e, Source::Game, 5, b);
        assert_eq!(
            bus.latest(id("ship.hull"), Sources::GAME).value,
            Value::Number(0.25)
        );
    }
}
