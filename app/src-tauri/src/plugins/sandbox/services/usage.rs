//! What one plugin used today: bytes sent to named hosts and writes of its storage file.
//!
//! Kept per id and UTC day in `<data>/plugins/usage/<id>.json`, so that no restart, failure,
//! grant change, update or fresh install starts the count again. A file that is there and does
//! not read counts as "used up for today". Written at most every 10 s and at every stop.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use starorg_plugin_api::wasm::Action;
use starorg_plugin_host::sandbox::{Cx, Outcome, Service, StopCause};

use super::lock;

/// Between two writes of the file.
pub const WRITE_EVERY: Duration = Duration::from_secs(10);
/// A larger file is not one of ours.
const MAX_FILE: u64 = 4096;

/// The UTC day now, counted from 1970.
pub fn today() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs()) / 86_400
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Day {
    /// Days since 1970, UTC.
    day: u64,
    /// Bytes sent.
    sent: u64,
    /// Writes of the storage file.
    writes: u64,
}

impl Day {
    const fn used_up(day: u64) -> Day {
        Day {
            day,
            sent: u64::MAX,
            writes: u64::MAX,
        }
    }
}

fn read(path: &Path, today: u64) -> Day {
    use std::io::Read;
    // A day is lost when it fails, so not for a program that holds the file for a moment.
    let file = match starorg_core::fsutil::open_retry(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Day::default(),
        Err(_) => return Day::used_up(today),
    };
    let mut text = String::new();
    match file.take(MAX_FILE).read_to_string(&mut text) {
        Ok(_) => serde_json::from_str(&text).unwrap_or(Day::used_up(today)),
        Err(_) => Day::used_up(today),
    }
}

#[derive(Default)]
struct Count {
    /// `None`: the file was not read yet.
    day: Option<Day>,
    /// Not in the file yet.
    dirty: bool,
    written: Option<Instant>,
}

pub struct Usage {
    path: Option<PathBuf>,
    count: Mutex<Count>,
    /// Held during a write, so that an older count never lands on a newer one.
    writing: Mutex<()>,
}

impl Usage {
    /// `None`: kept in memory only.
    pub fn new(path: Option<PathBuf>) -> Usage {
        Usage {
            path,
            count: Mutex::default(),
            writing: Mutex::default(),
        }
    }

    fn with<R>(&self, today: u64, f: impl FnOnce(&mut Count, &mut Day) -> R) -> R {
        let mut c = lock(&self.count);
        let mut day = c.day.unwrap_or_else(|| match &self.path {
            Some(p) => read(p, today),
            None => Day::default(),
        });
        if day.day < today {
            day = Day {
                day: today,
                ..Day::default()
            };
        }
        // A clock that was set back starts no new day, now or when it is right again: the count
        // goes on. A clock that was once far ahead costs one day, not all until then.
        day.day = day.day.min(today + 1);
        let out = f(&mut c, &mut day);
        c.day = Some(day);
        out
    }

    /// Bytes sent on the day `today`.
    pub fn sent(&self, today: u64) -> u64 {
        self.with(today, |_, d| d.sent)
    }

    /// Counts `bytes` about to be sent, or says that they are more than `cap` allows.
    pub fn send(&self, bytes: u64, cap: u64, today: u64) -> bool {
        self.with(today, |c, d| {
            let sent = d.sent.saturating_add(bytes);
            if sent > cap {
                return false;
            }
            d.sent = sent;
            c.dirty = true;
            true
        })
    }

    /// Takes back what [`Usage::send`] counted: nothing went out.
    pub fn unsent(&self, bytes: u64, today: u64) {
        self.with(today, |c, d| {
            if d.sent != u64::MAX {
                d.sent = d.sent.saturating_sub(bytes);
                c.dirty = true;
            }
        });
    }

    /// Counts one write of the storage file, or says that `cap` were made today.
    pub fn write_file(&self, cap: u64, today: u64) -> bool {
        self.with(today, |c, d| {
            if d.writes >= cap {
                return false;
            }
            d.writes += 1;
            c.dirty = true;
            true
        })
    }

    /// When the file should be written next.
    pub fn due(&self) -> Option<Instant> {
        let c = lock(&self.count);
        // Without an earlier write: now.
        c.dirty
            .then(|| c.written.map_or_else(Instant::now, |t| t + WRITE_EVERY))
    }

    /// Writes the count if it changed. Blocking.
    pub fn save(&self) {
        let _one = lock(&self.writing);
        let day = {
            let mut c = lock(&self.count);
            if !std::mem::take(&mut c.dirty) {
                return;
            }
            c.written = Some(Instant::now());
            c.day.unwrap_or_default()
        };
        let Some(path) = &self.path else { return };
        let saved = path
            .parent()
            .is_none_or(|p| std::fs::create_dir_all(p).is_ok())
            && serde_json::to_vec(&day)
                .is_ok_and(|b| starorg_core::fsutil::write_atomic(path, &b).is_ok());
        if !saved {
            // Tried again later; the count in memory holds meanwhile.
            lock(&self.count).dirty = true;
        }
    }
}

/// Writes the file. It serves no grant: it runs beside the services that count.
pub struct UsageService {
    usage: Arc<Usage>,
}

impl UsageService {
    pub fn new(usage: Arc<Usage>) -> UsageService {
        UsageService { usage }
    }
}

impl Service for UsageService {
    fn name(&self) -> &'static str {
        "usage"
    }

    fn grants(&self) -> &'static [&'static str] {
        &[]
    }

    fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
        Outcome::NotMine
    }

    fn wake(&self) -> Option<Instant> {
        self.usage.due()
    }

    fn on_wake(&mut self, _: &mut Cx<'_>) {
        // Not due again meanwhile.
        lock(&self.usage.count).written = Some(Instant::now());
        let usage = self.usage.clone();
        super::in_background(move || usage.save());
    }

    fn on_stop(&mut self, _: StopCause) {
        self.usage.save();
    }
}

impl Drop for UsageService {
    fn drop(&mut self) {
        self.usage.save();
    }
}
