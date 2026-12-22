//! One rule for a served view that holds Live telemetry's background stream while a page of its
//! own is connected (LAN view's paired devices, the stream overlay's OBS pages): the count of
//! open event streams, whether the view holds the stream ([`StreamHold::held`]), and the
//! backend's sync on its 0 <-> n changes. The first stream holds and asks at once; the last one
//! leaving keeps the hold for [`RELEASE_GRACE`], then lets go and asks. A change that comes
//! meanwhile drops that release (a page that reconnects does not stop and restart the stream;
//! one that comes back and leaves again waits a full grace of its own). The hold covers the
//! grace, so any other sync in it (the Live page closing, a settings save, another view letting
//! go) keeps the stream too.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How long the live stream a served view started is kept after its last page's stream closed.
pub const RELEASE_GRACE: Duration = Duration::from_secs(10);

/// Run when the view starts or stops wanting the live stream (the app: the backend's
/// `TelemetryBackend::telemetry_bridge_sync`).
pub type Hold = Arc<dyn Fn() + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The count and the hold, changed together under one lock.
#[derive(Default)]
struct State {
    /// Open streams.
    streams: usize,
    /// Counts 0 <-> n changes: a release whose wait outlived a newer change does nothing (that
    /// change runs its own).
    generation: u64,
    /// The view holds the stream: from the first stream until the release after the last one
    /// actually ran.
    held: bool,
}

/// Open event streams of one served view, and what runs on their 0 <-> n changes.
pub struct StreamHold {
    /// The thread the hook runs on is named so.
    thread: &'static str,
    state: Arc<Mutex<State>>,
    /// [`RELEASE_GRACE`] (tests shorten it).
    grace: Mutex<Duration>,
    hook: Mutex<Option<Hold>>,
}

impl StreamHold {
    pub fn new(thread: &'static str) -> Self {
        Self {
            thread,
            state: Arc::default(),
            grace: Mutex::new(RELEASE_GRACE),
            hook: Mutex::default(),
        }
    }

    /// Open streams now.
    pub fn count(&self) -> usize {
        lock(&self.state).streams
    }

    /// The view holds the live stream: a stream is open, or the last one closed less than the
    /// grace ago (and no release ran since).
    pub fn held(&self) -> bool {
        lock(&self.state).held
    }

    /// What runs when the view starts or stops wanting the stream.
    pub fn set_hook(&self, f: Hold) {
        *lock(&self.hook) = Some(f);
    }

    /// How long the stream is kept after the last stream closed.
    pub fn set_grace(&self, d: Duration) {
        *lock(&self.grace) = d;
    }

    /// The number of open streams is now `n`. The first one, and the last one going, run the
    /// hook on a thread of its own (a caller may hold the view's locks); the release waits the
    /// grace, still holding, and is dropped when another change came meanwhile.
    pub fn set(&self, n: usize) {
        let mut s = lock(&self.state);
        let old = std::mem::replace(&mut s.streams, n);
        if (old == 0) == (n == 0) {
            return;
        }
        s.generation += 1;
        let this = s.generation;
        let hook = lock(&self.hook).clone();
        let wait = if n == 0 {
            *lock(&self.grace)
        } else {
            Duration::ZERO
        };
        // Held from the first stream; let go at once only when nothing waits the grace.
        s.held = n > 0 || (hook.is_some() && !wait.is_zero());
        drop(s);
        let Some(hook) = hook else {
            return;
        };
        let state = self.state.clone();
        let release = move |state: &Mutex<State>| {
            let mut s = lock(state);
            if s.generation != this {
                return false;
            }
            s.held = false;
            true
        };
        let spawned = std::thread::Builder::new().name(self.thread.into()).spawn({
            let state = state.clone();
            move || {
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                    if !release(&state) {
                        return;
                    }
                }
                hook();
            }
        });
        if spawned.is_err() && n == 0 {
            // No thread to wait the grace: let go now rather than hold for ever.
            release(&state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    const GRACE: Duration = Duration::from_millis(1000);

    fn counting(h: &StreamHold) -> Arc<AtomicUsize> {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        h.set_hook(Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }));
        n
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !f() {
            assert!(t0.elapsed() < Duration::from_secs(10), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn only_0_n_changes_ask_and_a_return_within_the_grace_drops_the_release() {
        let h = StreamHold::new("test-hold");
        h.set_grace(GRACE);
        let calls = counting(&h);
        h.set(1);
        assert!(h.held());
        until("the first stream asks at once", || {
            calls.load(Ordering::SeqCst) == 1
        });
        h.set(2);
        h.set(1);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(calls.load(Ordering::SeqCst), 1, "n -> m asks nothing");
        h.set(0);
        h.set(1);
        until("one ask for the return", || {
            calls.load(Ordering::SeqCst) == 2
        });
        std::thread::sleep(GRACE + Duration::from_millis(300));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "back within the grace: no ask for the release"
        );
        assert!(h.held());
        h.set(0);
        assert!(h.held(), "the release waits the grace, still holding");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        until("then lets go and asks", || {
            calls.load(Ordering::SeqCst) == 3
        });
        assert!(!h.held());
        assert_eq!(h.count(), 0);
    }

    /// A sync that runs during the grace for another reason reads the hold as still on: the
    /// stream is not stopped before the release.
    #[test]
    fn the_hold_lasts_through_the_grace_until_the_release_runs() {
        let h = Arc::new(StreamHold::new("test-hold"));
        h.set_grace(GRACE);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (hh, s) = (Arc::downgrade(&h), seen.clone());
        h.set_hook(Arc::new(move || {
            if let Some(h) = hh.upgrade() {
                lock(&s).push(h.held());
            }
        }));
        h.set(1);
        until("held", || lock(&seen).len() == 1);
        h.set(0);
        assert_eq!(h.count(), 0);
        assert!(h.held(), "held while the grace runs");
        until("released", || lock(&seen).len() == 2);
        assert_eq!(
            *lock(&seen),
            [true, false],
            "the release's sync reads it let go"
        );
    }

    #[test]
    fn without_a_hook_the_hold_follows_the_count() {
        let h = StreamHold::new("test-hold");
        h.set(2);
        assert!(h.held());
        h.set(0);
        assert!(!h.held(), "nothing waits the grace");
    }
}
