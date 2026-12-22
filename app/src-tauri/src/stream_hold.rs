//! One rule for a served view that holds Live telemetry's background stream while a page of its
//! own is connected (LAN view's paired devices, the stream overlay's OBS pages): the count of
//! open event streams, and the backend's sync on its 0 <-> n changes. The first stream asks at
//! once; the last one leaving asks after [`RELEASE_GRACE`], and that ask is dropped when another
//! change came meanwhile (a page that reconnects does not stop and restart the stream; one that
//! comes back and leaves again waits a full grace of its own).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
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

/// Open event streams of one served view, and what runs on their 0 <-> n changes.
pub struct StreamHold {
    /// The thread the hook runs on is named so.
    thread: &'static str,
    /// Open streams, read without a lock. Set through [`StreamHold::set`] only.
    streams: AtomicUsize,
    /// [`RELEASE_GRACE`] (tests shorten it).
    grace: Mutex<Duration>,
    hook: Mutex<Option<Hold>>,
    /// Counts 0 <-> n changes: a release whose wait outlived a newer change does nothing (that
    /// change runs its own).
    generation: Arc<AtomicU64>,
}

impl StreamHold {
    pub fn new(thread: &'static str) -> Self {
        Self {
            thread,
            streams: AtomicUsize::new(0),
            grace: Mutex::new(RELEASE_GRACE),
            hook: Mutex::default(),
            generation: Arc::default(),
        }
    }

    /// Open streams now.
    pub fn count(&self) -> usize {
        self.streams.load(Ordering::SeqCst)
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
    /// grace and is dropped when another change came meanwhile.
    pub fn set(&self, n: usize) {
        let old = self.streams.swap(n, Ordering::SeqCst);
        if (old == 0) == (n == 0) {
            return;
        }
        let this = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let Some(hook) = lock(&self.hook).clone() else {
            return;
        };
        let wait = if n == 0 {
            *lock(&self.grace)
        } else {
            Duration::ZERO
        };
        let generation = self.generation.clone();
        let _ = std::thread::Builder::new()
            .name(self.thread.into())
            .spawn(move || {
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                    if generation.load(Ordering::SeqCst) != this {
                        return;
                    }
                }
                hook();
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counting(h: &StreamHold) -> Arc<AtomicUsize> {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        h.set_hook(Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }));
        n
    }

    fn settle() {
        std::thread::sleep(Duration::from_millis(150));
    }

    #[test]
    fn only_0_n_changes_ask_and_a_return_within_the_grace_drops_the_release() {
        let h = StreamHold::new("test-hold");
        h.set_grace(Duration::from_millis(300));
        let calls = counting(&h);
        h.set(1);
        settle();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "the first stream asks at once"
        );
        h.set(2);
        h.set(1);
        settle();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "n -> m asks nothing");
        h.set(0);
        h.set(1);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "back within the grace: one ask for the return, none for the release"
        );
        h.set(0);
        settle();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "the release waits the grace"
        );
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(calls.load(Ordering::SeqCst), 3, "then asks");
        assert_eq!(h.count(), 0);
    }
}
