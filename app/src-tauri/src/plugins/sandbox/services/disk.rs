//! Free space on the disk the plugins' databases are on, looked at every 10 s at most.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::lock;

const LOOK_EVERY: Duration = Duration::from_secs(10);

type Read = Box<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

pub struct FreeSpace {
    path: PathBuf,
    read: Read,
    seen: Mutex<Option<(Instant, u64)>>,
}

impl FreeSpace {
    /// Of the disk `path` is on.
    pub fn new(path: PathBuf) -> FreeSpace {
        FreeSpace::with(path, Box::new(starorg_core::fsutil::free_space))
    }

    pub fn with(path: PathBuf, read: Read) -> FreeSpace {
        FreeSpace {
            path,
            read,
            seen: Mutex::default(),
        }
    }

    /// Bytes. What cannot be read counts as none.
    pub fn bytes(&self) -> u64 {
        let now = Instant::now();
        let mut seen = lock(&self.seen);
        match *seen {
            Some((at, bytes)) if now.saturating_duration_since(at) < LOOK_EVERY => bytes,
            _ => {
                let bytes = (self.read)(&self.path).unwrap_or(0);
                *seen = Some((now, bytes));
                bytes
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_is_read_and_kept_for_a_while() {
        let dir = tempfile::tempdir().unwrap();
        assert!(FreeSpace::new(dir.path().into()).bytes() > 0);
        assert_eq!(
            FreeSpace::with(PathBuf::new(), Box::new(|_| None)).bytes(),
            0
        );
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let c = calls.clone();
        let read = move |_: &Path| Some(c.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 7);
        let f = FreeSpace::with(PathBuf::new(), Box::new(read));
        assert_eq!((f.bytes(), f.bytes()), (7, 7));
    }
}
