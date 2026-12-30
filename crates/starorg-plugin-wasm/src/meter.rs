//! The limits that outlive an instance: deadline overruns in a minute and run time in ten
//! seconds. A plugin restarted after an overrun does not start with a clean sheet.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::{MAX_OVERRUNS, MAX_WORK, OVERRUN_WINDOW, WORK_WINDOW};

/// Runs that began within this long of each other are kept as one entry, so a flood of short
/// events keeps the list at about a hundred. An entry counts until its last run is out of the
/// window: the sum is never too low.
const GRAIN: Duration = Duration::from_millis(100);

#[derive(Debug)]
struct Entry {
    first: Instant,
    last: Instant,
    ran: Duration,
}

#[derive(Debug, Default)]
pub(crate) struct Meter {
    work: VecDeque<Entry>,
    overruns: VecDeque<Instant>,
}

impl Meter {
    /// Note a run that ended at `now`; false: over the run time budget.
    pub fn charge(&mut self, now: Instant, ran: Duration) -> bool {
        while let Some(entry) = self.work.front()
            && now.saturating_duration_since(entry.last) >= WORK_WINDOW
        {
            self.work.pop_front();
        }
        match self.work.back_mut() {
            Some(entry) if now.saturating_duration_since(entry.first) < GRAIN => {
                entry.last = now;
                entry.ran += ran;
            }
            _ => self.work.push_back(Entry {
                first: now,
                last: now,
                ran,
            }),
        }
        self.work.iter().map(|entry| entry.ran).sum::<Duration>() <= MAX_WORK
    }

    /// Note a deadline overrun; false: one too many.
    pub fn overrun(&mut self, now: Instant) -> bool {
        while let Some(at) = self.overruns.front()
            && now.saturating_duration_since(*at) >= OVERRUN_WINDOW
        {
            self.overruns.pop_front();
        }
        self.overruns.push_back(now);
        self.overruns.len() < MAX_OVERRUNS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_fifth_of_a_core_is_the_most() {
        // Eight 50 ms timers that each work 200 ms: over after the tenth run.
        let t0 = Instant::now();
        let mut meter = Meter::default();
        for n in 1..=10 {
            assert!(meter.charge(t0 + ms(200 * n), ms(200)), "run {n}");
        }
        assert!(!meter.charge(t0 + ms(2200), ms(200)));
    }

    #[test]
    fn work_leaves_the_window() {
        let t0 = Instant::now();
        let mut meter = Meter::default();
        assert!(meter.charge(t0, ms(1900)));
        assert!(meter.charge(t0 + ms(10_000), ms(1900)));
        // The second run is still inside: 9.999 s later the sum is over.
        assert!(!meter.charge(t0 + ms(19_999), ms(1900)));
    }

    #[test]
    fn a_steady_flood_keeps_the_list_short() {
        let t0 = Instant::now();
        let mut meter = Meter::default();
        for n in 0..200_000u64 {
            meter.charge(
                t0 + Duration::from_micros(100 * n),
                Duration::from_micros(10),
            );
        }
        assert!(meter.work.len() <= 102, "{}", meter.work.len());
        let sum: Duration = meter.work.iter().map(|e| e.ran).sum();
        assert!(sum >= ms(1000) && sum <= ms(1020), "{sum:?}");
    }

    #[test]
    fn three_overruns_in_a_minute() {
        let t0 = Instant::now();
        let mut meter = Meter::default();
        assert!(meter.overrun(t0));
        assert!(meter.overrun(t0 + ms(30_000)));
        // The first is a minute old.
        assert!(meter.overrun(t0 + ms(60_000)));
        assert!(!meter.overrun(t0 + ms(89_999)));
    }
}
