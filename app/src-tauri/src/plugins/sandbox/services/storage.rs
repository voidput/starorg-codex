//! The plugin's own keys and values (spec 22.4.3), in the file `starorg_plugin_host` keeps for
//! its id. The entries are held in memory; the file is written whole, so it is written only when
//! something changed, at most every 5 s and at every stop.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{Action, EventKind, Opaque, StoreFailClass};
use starorg_plugin_api::{MAX_STORAGE, check_key};
use starorg_plugin_host::sandbox::{Cx, Outcome, Pushed, Service, StopCause};
use starorg_plugin_host::{SpaceFile, space_size};

use super::usage::{Usage, today};
use super::{Rate, lock};

/// Sets and deletes a plugin may ask for in a minute.
pub const CHANGES_PER_MINUTE: usize = 30;
/// Writes of its file in a UTC day.
pub const WRITES_PER_DAY: u64 = 512;
/// Between two writes of the file.
pub const WRITE_EVERY: Duration = Duration::from_secs(5);

/// The file, written by one thread at a time and never with older entries than it has.
struct Writer {
    file: Option<SpaceFile>,
    /// The number of the newest entries written.
    at: Mutex<u64>,
    /// The plugin has saved something, or has nothing any more: its page says so.
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl Writer {
    /// Is this, or something newer, in the file now?
    fn write(&self, number: u64, map: &BTreeMap<String, String>) -> bool {
        let mut at = lock(&self.at);
        if number > *at {
            let Some(file) = &self.file else { return false };
            // Told at the first and the last entry only, not at each of the day's writes.
            let had = file.read().is_ok_and(|m| !m.is_empty());
            if file.write(map).is_err() {
                return false;
            }
            *at = number;
            drop(at);
            if had == map.is_empty() {
                (self.changed)();
            }
        }
        true
    }
}

pub struct StorageService {
    writer: Arc<Writer>,
    rate: Arc<Mutex<Rate>>,
    usage: Arc<Usage>,
    /// `Err`: the file does not read, and stays as it is.
    map: Result<BTreeMap<String, String>, ()>,
    /// Changed since the last write; that write is counted already.
    dirty: bool,
    /// Of the entries as they were last handed to the writer.
    number: u64,
    written: Option<Instant>,
}

impl StorageService {
    pub fn new(
        file: Option<SpaceFile>,
        rate: Arc<Mutex<Rate>>,
        usage: Arc<Usage>,
        changed: Arc<dyn Fn() + Send + Sync>,
    ) -> StorageService {
        StorageService {
            writer: Arc::new(Writer {
                file,
                at: Mutex::new(0),
                changed,
            }),
            rate,
            usage,
            map: Err(()),
            dirty: false,
            number: 0,
            written: None,
        }
    }

    /// `value`: `None` removes the key.
    fn change(
        &mut self,
        key: &str,
        value: Option<&str>,
        cap: u64,
        now: Instant,
    ) -> Result<(), StoreFailClass> {
        if !lock(&self.rate).take(now) {
            return Err(StoreFailClass::RateLimited);
        }
        let map = self.map.as_mut().map_err(|()| StoreFailClass::Io)?;
        if check_key(key).is_err() || value.is_some_and(|v| v.chars().any(char::is_control)) {
            return Err(StoreFailClass::BadKey);
        }
        if map.get(key).map(String::as_str) == value {
            return Ok(());
        }
        let before = space_size(map);
        let old = match value {
            Some(v) => map.insert(key.into(), v.into()),
            None => map.remove(key),
        };
        let after = space_size(map);
        let refused = if after > cap.min(MAX_STORAGE) && after >= before {
            Some(StoreFailClass::Full)
        } else if !self.dirty && !self.usage.write_file(WRITES_PER_DAY, today()) {
            Some(StoreFailClass::RateLimited)
        } else {
            None
        };
        if let Some(class) = refused {
            match old {
                Some(v) => map.insert(key.into(), v),
                None => map.remove(key),
            };
            return Err(class);
        }
        self.dirty = true;
        Ok(())
    }

    /// Writes what is not in the file yet, a write that was handed to a thread included.
    fn save_now(&mut self) {
        self.number += u64::from(std::mem::take(&mut self.dirty));
        if let Ok(map) = &self.map {
            self.writer.write(self.number, map);
        }
    }
}

/// Sends an answer; the plugin is told when too much waits for it already.
fn answer(cx: &Cx<'_>, event: EventKind) -> Result<(), StoreFailClass> {
    match cx.events.push(event) {
        Pushed::Full => Err(StoreFailClass::RateLimited),
        _ => Ok(()),
    }
}

impl Service for StorageService {
    fn name(&self) -> &'static str {
        "storage"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["storage"]
    }

    fn on_start(&mut self, _: &mut Cx<'_>) {
        self.map = match &self.writer.file {
            Some(f) => f.read().map_err(drop),
            None => Err(()),
        };
        self.dirty = false;
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        let cap = cx.granted.storage().unwrap_or(0);
        let (id, class) = match action {
            Action::StoreSet { key, value } => {
                (None, self.change(&key.0, Some(&value.0), cap, cx.now))
            }
            Action::StoreDelete { key } => (None, self.change(&key.0, None, cap, cx.now)),
            Action::StoreGet { id, key } => {
                let value = match &self.map {
                    Err(()) => Err(StoreFailClass::Io),
                    Ok(_) if check_key(&key.0).is_err() => Err(StoreFailClass::BadKey),
                    Ok(map) => Ok(map.get(&key.0).cloned()),
                };
                (
                    Some(*id),
                    value.and_then(|value| {
                        let key = key.clone();
                        let value = value.map(Opaque);
                        answer(
                            cx,
                            EventKind::StoreValue {
                                id: *id,
                                key,
                                value,
                            },
                        )
                    }),
                )
            }
            Action::StoreList { id } => {
                let keys = self.map.as_ref().map_err(|()| StoreFailClass::Io);
                (
                    Some(*id),
                    keys.and_then(|map| {
                        let keys = map.keys().cloned().map(Opaque).collect();
                        answer(cx, EventKind::StoreKeys { id: *id, keys })
                    }),
                )
            }
            _ => return Outcome::NotMine,
        };
        if let Err(class) = class {
            cx.events.push(EventKind::StoreFailed { id, class });
        }
        Outcome::Taken
    }

    fn wake(&self) -> Option<Instant> {
        self.dirty
            .then(|| self.written.map_or_else(Instant::now, |t| t + WRITE_EVERY))
    }

    fn on_wake(&mut self, cx: &mut Cx<'_>) {
        self.written = Some(cx.now);
        self.dirty = false;
        self.number += 1;
        let Ok(map) = self.map.clone() else { return };
        let (writer, number, events) = (self.writer.clone(), self.number, cx.events.clone());
        super::in_background(move || {
            if !writer.write(number, &map) {
                let class = StoreFailClass::Io;
                events.push(EventKind::StoreFailed { id: None, class });
            }
        });
    }

    fn on_stop(&mut self, _: StopCause) {
        self.save_now();
    }
}

impl Drop for StorageService {
    fn drop(&mut self) {
        self.save_now();
    }
}
