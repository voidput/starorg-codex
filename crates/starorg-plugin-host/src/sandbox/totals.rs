//! The run time of all plugins together. Over it nobody fails: the next event of every plugin
//! waits, and the earliest row of the slot table goes first when there is room.
//!
//! No plugin is told about this, nor about another plugin.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::host::lock;

/// All plugins together may run this long ...
pub const MAX_TOTAL_WORK: Duration = Duration::from_secs(4);
/// ... in any stretch of this length. A call that began while there was room ends by its own
/// deadline, so the sum can pass the limit by the calls running at that moment.
pub const TOTAL_WINDOW: Duration = Duration::from_secs(10);

/// Runs that ended this close to each other are one entry (as in the engine's own meter).
const GRAIN: Duration = Duration::from_millis(100);
/// How soon a plugin asks again when only an earlier row is in its way.
const TURN: Duration = Duration::from_millis(5);

struct Entry {
    first: Instant,
    last: Instant,
    ran: Duration,
}

#[derive(Default)]
struct State {
    done: VecDeque<Entry>,
    /// Calls that run now, by rank.
    running: BTreeMap<usize, Instant>,
    /// Ranks with an event to deliver that were told to wait.
    waiting: BTreeSet<usize>,
}

impl State {
    fn used(&mut self, now: Instant) -> Duration {
        while self
            .done
            .front()
            .is_some_and(|e| now.saturating_duration_since(e.last) >= TOTAL_WINDOW)
        {
            self.done.pop_front();
        }
        let done: Duration = self.done.iter().map(|e| e.ran).sum();
        let running: Duration = self
            .running
            .values()
            .map(|began| now.saturating_duration_since(*began))
            .sum();
        done + running
    }

    /// When enough runs have left the window, if nobody runs until then.
    fn room(&mut self, now: Instant) -> Instant {
        let mut left = self.used(now);
        for e in &self.done {
            left = left.saturating_sub(e.ran);
            if left < MAX_TOTAL_WORK {
                return e.last + TOTAL_WINDOW;
            }
        }
        now + TURN
    }
}

/// One for the app, shared by its runners.
#[derive(Default)]
pub struct Totals(Mutex<State>);

impl Totals {
    pub fn new() -> Arc<Totals> {
        Arc::default()
    }
}

/// One runner's place: `rank` is its row in the slot table, a number no other runner has.
pub(crate) struct Seat {
    totals: Arc<Totals>,
    rank: usize,
}

impl Seat {
    pub fn new(totals: Arc<Totals>, rank: usize) -> Seat {
        Seat { totals, rank }
    }

    /// May an event be delivered now? `Err`: ask again then.
    pub fn ask(&self, now: Instant) -> Result<(), Instant> {
        let mut s = lock(&self.totals.0);
        if s.used(now) >= MAX_TOTAL_WORK {
            s.waiting.insert(self.rank);
            return Err(s.room(now).max(now + TURN));
        }
        if s.waiting.first().is_some_and(|first| *first < self.rank) {
            s.waiting.insert(self.rank);
            return Err(now + TURN);
        }
        s.waiting.remove(&self.rank);
        Ok(())
    }

    /// It has nothing to deliver: nobody waits for it.
    pub fn leave(&self) {
        lock(&self.totals.0).waiting.remove(&self.rank);
    }

    pub fn begin(&self, now: Instant) {
        lock(&self.totals.0).running.insert(self.rank, now);
    }

    pub fn finish(&self, now: Instant) {
        let mut s = lock(&self.totals.0);
        let Some(began) = s.running.remove(&self.rank) else {
            return;
        };
        let ran = now.saturating_duration_since(began);
        match s.done.back_mut() {
            Some(e) if now.saturating_duration_since(e.first) < GRAIN => {
                e.last = e.last.max(now);
                e.ran += ran;
            }
            _ => s.done.push_back(Entry {
                first: now,
                last: now,
                ran,
            }),
        }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut s = lock(&self.totals.0);
        s.waiting.remove(&self.rank);
        s.running.remove(&self.rank);
    }
}
