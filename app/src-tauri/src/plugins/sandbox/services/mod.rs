//! The services that do I/O for a sandboxed plugin (spec 22.4): the game's log ([`log`]),
//! requests to named hosts ([`net`]), its storage ([`storage`]) and database ([`data`], with the
//! [`disk`]'s free space), its own live values ([`values`]), and what it used today
//! ([`usage`]). Timers and `status` need none of these and are the runner's.
//!
//! Every service is behind one kind of grant and is not started without it. What must outlast
//! a start (rates, the day's count) is kept per id in [`Services`], for as long as the app runs.

pub mod data;
pub mod disk;
pub mod log;
pub mod net;
pub mod storage;
pub mod usage;
pub mod values;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use starorg_plugin_api::PluginId;
use starorg_plugin_api::manifest::ValueDecl;
use starorg_plugin_host::sandbox::Service;
use starorg_plugin_host::sandbox::data::SqlClock;
use starorg_plugin_host::sandbox::values::PluginValues;
use starorg_plugin_net::{InFlight, NamedService, Resolve, SystemResolver};

use self::data::{DataHome, DataService, DataStart};
use self::disk::FreeSpace;
use self::log::{LogHub, LogService};
use self::net::NetService;
use self::storage::StorageService;
use self::usage::{Usage, UsageService};
use self::values::ValuesService;
use super::slots::SlotDef;
use crate::plugins::BackendLink;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a write that would hold up the runner's thread; here and now without a thread.
pub(super) fn in_background(write: impl FnOnce() + Send + 'static) {
    type Write = Box<dyn FnOnce() + Send>;
    let write: Arc<Mutex<Option<Write>>> = Arc::new(Mutex::new(Some(Box::new(write))));
    let run = |w: &Mutex<Option<Write>>| {
        let write = lock(w).take();
        if let Some(write) = write {
            write();
        }
    };
    let there = write.clone();
    let started = std::thread::Builder::new()
        .name("plugin-save".into())
        .spawn(move || run(&there));
    if started.is_err() {
        run(&write);
    }
}

/// Writes numbers to the audit list, under the plugin they are about.
pub type Audit = Arc<dyn Fn(&'static str, &[(&'static str, u64)]) + Send + Sync>;

/// What one plugin has for as long as the app runs, whatever happens to it.
#[derive(Clone)]
struct Kept {
    usage: Arc<Usage>,
    net: Arc<NamedService>,
    /// Sets and deletes.
    changes: Arc<Mutex<Rate>>,
    sql: Arc<Mutex<SqlClock>>,
}

/// The services of every slot.
pub struct Services {
    data: Option<PathBuf>,
    link: BackendLink,
    logs: Arc<LogHub>,
    resolver: Arc<dyn Resolve>,
    /// Requests of all plugins that are under way.
    requests: Arc<InFlight>,
    free: Arc<FreeSpace>,
    values: PluginValues,
    kept: Mutex<BTreeMap<&'static str, Kept>>,
}

/// What a start hands its services.
pub struct Start {
    pub audit: Audit,
    /// The plugin's row reads different now.
    pub changed: Arc<dyn Fn() + Send + Sync>,
    /// With the grant `data`.
    pub data: Option<DataStart>,
    /// With the grant `values`: what the package declares.
    pub values: Vec<ValueDecl>,
}

impl Services {
    /// `data`: the app's data folder.
    pub fn new(data: Option<PathBuf>, link: BackendLink) -> Services {
        Services {
            free: Arc::new(FreeSpace::new(data.clone().unwrap_or_default())),
            data,
            logs: LogHub::new(link.clone()),
            link,
            resolver: Arc::new(SystemResolver),
            requests: Arc::default(),
            values: PluginValues::default(),
            kept: Mutex::default(),
        }
    }

    /// The app's backend, once it is there.
    pub fn app(&self) -> &BackendLink {
        &self.link
    }

    pub fn logs(&self) -> &Arc<LogHub> {
        &self.logs
    }

    /// The live values of every plugin that runs.
    pub fn values(&self) -> &PluginValues {
        &self.values
    }

    fn kept(&self, slot: &SlotDef) -> Kept {
        let make = || Kept {
            usage: Arc::new(Usage::new(
                self.data
                    .as_ref()
                    .map(|d| d.join("plugins/usage").join(format!("{}.json", slot.id))),
            )),
            net: Arc::new(NamedService::new(
                self.resolver.clone(),
                self.requests.clone(),
            )),
            changes: Arc::new(Mutex::new(Rate::new(storage::CHANGES_PER_MINUTE))),
            sql: Arc::default(),
        };
        lock(&self.kept).entry(slot.id).or_insert_with(make).clone()
    }

    /// Bytes the plugin of `slot` has sent today (UTC), and how many it may send.
    pub fn sent_today(&self, slot: &SlotDef) -> (u64, u64) {
        let sent = self.kept(slot).usage.sent(usage::today());
        (sent.min(slot.sent_per_day), slot.sent_per_day)
    }

    /// The services of one start of the plugin in `slot`.
    pub fn for_slot(&self, slot: &SlotDef, mut start: Start) -> Vec<Box<dyn Service>> {
        let kept = self.kept(slot);
        let file = PluginId::parse(slot.id).ok().and_then(|id| {
            let dir = self.data.as_ref()?.join("plugins");
            Some(starorg_plugin_host::SpaceFile::new(&dir, &id))
        });
        let home = PluginId::parse(slot.id).ok().and_then(|id| {
            Some(DataHome {
                data: self.data.clone()?,
                id,
                clock: kept.sql,
                free: self.free.clone(),
            })
        });
        let (audit, changed) = (start.audit.clone(), start.changed.clone());
        let declared = std::mem::take(&mut start.values);
        let values = ValuesService::new(self.values.clone(), slot, declared, audit.clone());
        vec![
            Box::new(DataService::new(home, start.data, audit, changed)),
            Box::new(LogService::new(self.logs.clone(), start)),
            Box::new(NetService::new(
                kept.net,
                kept.usage.clone(),
                slot.sent_per_day,
            )),
            Box::new(StorageService::new(file, kept.changes, kept.usage.clone())),
            Box::new(values),
            // Last, so that what the others count at a stop is written too.
            Box::new(UsageService::new(kept.usage)),
        ]
    }
}

/// At most so many in any minute.
#[derive(Debug)]
pub struct Rate {
    max: usize,
    times: VecDeque<Instant>,
}

impl Rate {
    pub fn new(max: usize) -> Rate {
        Rate {
            max,
            times: VecDeque::new(),
        }
    }

    pub fn take(&mut self, now: Instant) -> bool {
        let minute = Duration::from_secs(60);
        while self
            .times
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= minute)
        {
            self.times.pop_front();
        }
        let free = self.times.len() < self.max;
        if free {
            self.times.push_back(now);
        }
        free
    }
}

#[cfg(test)]
mod tests;
