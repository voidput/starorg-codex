//! The timers' alerts (docs/plans/specs/v21-timers-sounds-links.md 2): one thread that sleeps until
//! the next one comes due and hands it to the windows. It needs no game, no Live telemetry and no
//! network; while every timer's alerts are off it waits for a change and does nothing.

use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::Duration;

use starorg_core::timers::{BUILT_IN, Due, Timers, due, next_due};
use starorg_telemetry::alerts::Alert;

use crate::contract::Backend;

pub mod signals;

/// The longest sleep while an alert is on: a PC that slept or whose clock was set is noticed.
const LONGEST: Duration = Duration::from_secs(15);

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Counts the changes made in this process, to wake the thread.
static CHANGES: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

/// A timer or a switch was changed.
pub fn changed() {
    *CHANGES.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    CHANGES.1.notify_all();
}

/// Which alerts were already given: everything up to the last look.
#[derive(Default)]
struct Watch {
    /// None while every switch is off: turning one on starts from that moment.
    last: Option<i64>,
}

impl Watch {
    /// What came due since the last look, and how long to sleep (`None`: until a change).
    fn look(&mut self, t: Option<&Timers>, now: i64) -> (Vec<Due>, Option<Duration>) {
        let Some(t) = t.filter(|t| t.alerts.any()) else {
            self.last = None;
            return (Vec::new(), None);
        };
        // A clock set back starts again from there.
        let from = self.last.filter(|&l| l <= now).unwrap_or(now);
        self.last = Some(now);
        let wait = next_due(t, &BUILT_IN, now)
            .and_then(|at| u64::try_from(at - now).ok())
            .map_or(LONGEST, Duration::from_millis)
            .min(LONGEST);
        (due(t, &BUILT_IN, from, now), Some(wait))
    }
}

/// Start the thread; it ends with the backend.
pub fn start(b: Weak<dyn Backend>, tell: Arc<dyn Fn(Vec<Alert>) + Send + Sync>) {
    let _ = std::thread::Builder::new()
        .name("starorg-timers".into())
        .spawn(move || {
            let mut watch = Watch::default();
            loop {
                // Read before the file, so a change made in between is not slept through.
                let seen = *CHANGES.0.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(b) = b.upgrade() else { return };
                let (fired, wait) = watch.look(b.timers_saved().as_ref(), now_ms());
                if !fired.is_empty() {
                    tell(b.timers_alerts(&fired));
                }
                drop(b);
                let g = CHANGES.0.lock().unwrap_or_else(PoisonError::into_inner);
                match wait {
                    Some(d) => drop(CHANGES.1.wait_timeout_while(g, d, |n| *n == seen)),
                    None => drop(CHANGES.1.wait_while(g, |n| *n == seen)),
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::mock::MockBackend;
    use crate::contract::timers::TimersBackend as _;
    use starorg_core::timers::{AlertSwitches, Change};

    const T0: i64 = BUILT_IN.opened_ms();

    fn on() -> Timers {
        Timers {
            alerts: AlertSwitches {
                hangar: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn it_gives_each_alert_once_and_nothing_from_before_it_was_on() {
        let mut w = Watch::default();
        assert_eq!(w.look(None, T0), (vec![], None));
        assert_eq!(w.look(Some(&Timers::default()), T0), (vec![], None));
        let len = BUILT_IN.length_ms();
        // Turned on a second after the doors opened: that is not told any more.
        let (fired, wait) = w.look(Some(&on()), T0 + len + 1000);
        assert!(fired.is_empty());
        assert_eq!(wait, Some(LONGEST));
        let mut now = T0 + len + 1000;
        let mut told = Vec::new();
        while now < T0 + 2 * len + 1000 {
            let (fired, wait) = w.look(Some(&on()), now);
            told.extend(fired.iter().map(|d| (d.id, now - d.at_ms)));
            now += wait.unwrap().as_millis().max(1) as i64;
        }
        assert_eq!(
            told,
            [
                ("hangar_closing", 0),
                ("hangar_closed", 0),
                ("hangar_opening_soon", 0),
                ("hangar_open", 0)
            ]
        );
        // The clock set back: nothing old, and it goes on from there.
        let (fired, wait) = w.look(Some(&on()), T0 + 1);
        assert!(fired.is_empty() && wait.is_some());
    }

    /// The real thread over the mock backend: no stream runs, notifications are off.
    #[test]
    fn a_countdown_alert_reaches_the_window_with_no_stream() {
        let b = Arc::new(MockBackend::default());
        b.timers_change(Change::Alerts {
            alerts: AlertSwitches {
                zone: true,
                ..Default::default()
            },
        })
        .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let shared: Arc<dyn Backend> = b.clone();
        start(
            Arc::downgrade(&shared),
            Arc::new(move |a| tx.lock().unwrap().send(a).unwrap()),
        );
        // Started 29 minutes 58 seconds ago.
        b.timers_set_for_test(
            Timers::default()
                .changed(
                    &BUILT_IN,
                    &Change::Start {
                        id: "ruin-crypt".into(),
                    },
                    now_ms() - 30 * 60_000 + 2_000,
                )
                .map(|t| Timers {
                    alerts: AlertSwitches {
                        zone: true,
                        ..Default::default()
                    },
                    ..t
                })
                .unwrap(),
        );
        let got = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].rule, "zone_timer_done");
        assert_eq!(got[0].text, "Ruin Green Keycard Printer (Crypt): ready");
        assert!(got[0].plan.is_some());
    }
}
