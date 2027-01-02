//! The services that do I/O for a sandboxed plugin (spec 22.4): the game's log ([`log`]),
//! requests to named hosts ([`net`]), its storage ([`storage`]) and database ([`data`], with the
//! [`disk`]'s free space), its own live values ([`values`]), and what it used today
//! ([`usage`]). A sign-in at a host the package names is [`signin`]'s, and what it brought is kept
//! by [`secrets`]. The address of the server the user enters for a private plugin is [`server`]'s.
//! Timers and `status` need none of these and are the runner's.
//!
//! Every service is behind one kind of grant and is not started without it. What must outlast
//! a start (rates, the day's count) is kept per id in [`Services`], for as long as the app runs.

pub mod data;
pub mod disk;
pub mod links;
pub mod log;
pub mod net;
pub mod secrets;
pub mod server;
pub mod signin;
pub mod storage;
pub mod usage;
pub mod values;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use starorg_plugin_api::PluginId;
use starorg_plugin_api::manifest::{SignIn, ValueDecl};
use starorg_plugin_host::sandbox::Service;
use starorg_plugin_host::sandbox::data::SqlClock;
use starorg_plugin_host::sandbox::values::PluginValues;
use starorg_plugin_net::{InFlight, NamedService, Resolve, ServerAddress, SystemResolver};

use self::data::{DataHome, DataService, DataStart};
use self::disk::FreeSpace;
use self::links::{HandError, LinkSink, LinksService};
use self::log::{LogHub, LogService};
use self::net::NetService;
use self::secrets::{SecretsService, Vault};
use self::server::{Place, ServerFile};
use self::signin::{ClickError, SignInDesk, SignInParts, SignInPhase, SignInService};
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
    desk: Arc<SignInDesk>,
    links: Arc<LinkSink>,
    /// `None`: this app keeps no sign-ins.
    vault: Option<Arc<Vault>>,
    /// Sets and deletes of the sign-in.
    secret_changes: Arc<Mutex<Rate>>,
}

/// The services of every slot.
pub struct Services {
    data: Option<PathBuf>,
    logs: Arc<LogHub>,
    resolver: Arc<dyn Resolve>,
    /// Requests of all plugins that are under way.
    requests: Arc<InFlight>,
    free: Arc<FreeSpace>,
    values: PluginValues,
    sign_in: Option<SignInParts>,
    kept: Mutex<BTreeMap<&'static str, Kept>>,
}

/// What a start hands its services.
pub struct Start {
    pub audit: Audit,
    /// The plugin's page, or its row, reads different now.
    pub changed: Arc<dyn Fn() + Send + Sync>,
    /// With the grant `data`.
    pub data: Option<DataStart>,
    /// With the grant `values`: what the package declares.
    pub values: Vec<ValueDecl>,
    /// Whose those are: `plugin.<slug>.<name>`.
    pub slug: Option<String>,
    /// Where the package signs in: a host it names itself.
    pub sign_in: Option<SignIn>,
    /// With the grant `user_server`: the address the user entered.
    pub server: Option<ServerAddress>,
}

impl Services {
    /// `data`: the app's data folder.
    pub fn new(data: Option<PathBuf>, link: BackendLink) -> Services {
        Services {
            free: Arc::new(FreeSpace::new(data.clone().unwrap_or_default())),
            data,
            logs: LogHub::new(link),
            resolver: Arc::new(SystemResolver),
            requests: Arc::default(),
            values: PluginValues::default(),
            sign_in: None,
            kept: Mutex::default(),
        }
    }

    /// With what a sign-in needs. Without it a plugin that asks for one does not start.
    pub fn with_sign_in(self, parts: Option<SignInParts>) -> Services {
        Services {
            sign_in: parts,
            ..self
        }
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
            desk: Arc::default(),
            links: Arc::default(),
            vault: self
                .sign_in
                .as_ref()
                .map(|p| Arc::new(Vault::new(slot.id, self.data.clone(), p.keyring.clone()))),
            secret_changes: Arc::new(Mutex::new(Rate::new(secrets::CHANGES_PER_MINUTE))),
        };
        lock(&self.kept).entry(slot.id).or_insert_with(make).clone()
    }

    /// Bytes the plugin of `slot` has sent today (UTC), and how many it may send.
    pub fn sent_today(&self, slot: &SlotDef) -> (u64, u64) {
        let sent = self.kept(slot).usage.sent(usage::today());
        (sent.min(slot.sent_per_day), slot.sent_per_day)
    }

    /// The user pressed Connect for the plugin of `slot`. Nothing else starts a sign-in.
    pub fn sign_in(&self, slot: &SlotDef) -> Result<(), ClickError> {
        self.kept(slot).desk.click(super::plugin::random())
    }

    pub fn sign_in_phase(&self, slot: &SlotDef) -> SignInPhase {
        self.kept(slot).desk.phase()
    }

    /// Is a sign-in kept for the plugin of `slot`?
    pub fn is_signed_in(&self, slot: &SlotDef) -> bool {
        self.kept(slot).vault.is_some_and(|v| v.has_any())
    }

    /// Ends a sign-in that is under way and deletes what is kept for the plugin of `slot`,
    /// whether it runs or not. Blocking.
    pub fn sign_out(&self, slot: &SlotDef) -> Result<(), String> {
        let kept = self.kept(slot);
        kept.desk.cancel();
        kept.vault.map_or(Ok(()), |v| v.forget())
    }

    fn server_file(&self, slot: &SlotDef) -> ServerFile {
        ServerFile::new(self.data.as_deref(), slot.id)
    }

    /// The address the user entered for the plugin of `slot`.
    pub fn server(&self, slot: &SlotDef) -> Option<ServerAddress> {
        self.server_file(slot).read()
    }

    /// Another address, or none, for the plugin of `slot`, which is stopped. First the old one
    /// goes, then the sign-in that was for it, and then the new one comes: an app that ends in
    /// between leaves no address, never the old sign-in beside the new address. And a sign-in
    /// the keyring does not delete is never handed out for another host ([`Vault::load`]).
    /// Nothing happens without a change. Blocking.
    pub fn set_server(
        &self,
        slot: &SlotDef,
        address: Option<&ServerAddress>,
    ) -> Result<(), String> {
        let file = self.server_file(slot);
        let same = match address {
            Some(_) => file.read().as_ref() == address,
            None => !file.is_there(),
        };
        if same {
            return Ok(());
        }
        file.remove()?;
        let signed_out = self.sign_out(slot);
        if let Some(address) = address {
            file.write(address)?;
        }
        signed_out.map_err(|why| format!("The address is changed. {why}"))
    }

    /// The plugin of `slot` is gone, and its sign-in with it.
    pub fn forget_server(&self, slot: &SlotDef) -> Result<(), String> {
        self.server_file(slot).remove()
    }

    /// The user said yes to a link for the plugin of `slot`.
    pub fn hand_link(
        &self,
        slot: &SlotDef,
        name: &str,
        values: crate::pluginlink::Values,
    ) -> Result<(), HandError> {
        self.kept(slot).links.hand(name, values)
    }

    /// The browser a sign-in uses, or the system's.
    pub fn open_in_browser(&self, url: &str) -> Result<(), String> {
        match &self.sign_in {
            Some(parts) => (parts.browser)(url),
            None => (SignInParts::system().browser)(url),
        }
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
        let values = ValuesService::new(
            self.values.clone(),
            start.slug.take(),
            declared,
            audit.clone(),
        );
        let server = start.server.take();
        let mut all: Vec<Box<dyn Service>> = Vec::new();
        // Without a place to sign in at, nobody serves the two grants and the start is refused.
        if let (Some(at), Some(parts), Some(vault)) =
            (start.sign_in.take(), &self.sign_in, kept.vault)
        {
            all.push(Box::new(SecretsService::new(
                vault,
                kept.desk.clone(),
                kept.secret_changes,
                Place::new(&at.host, server.as_ref()),
                audit.clone(),
                changed.clone(),
            )));
            let sign_in = SignInService::new(
                kept.desk,
                at,
                parts.browser.clone(),
                kept.net.clone(),
                kept.usage.clone(),
                slot.sent_per_day,
                changed.clone(),
            );
            all.push(Box::new(sign_in.with_server(server.clone())));
        }
        let others: [Box<dyn Service>; 7] = [
            Box::new(LinksService(kept.links)),
            Box::new(DataService::new(home, start.data, audit, changed.clone())),
            Box::new(LogService::new(self.logs.clone(), start)),
            Box::new(
                NetService::new(kept.net, kept.usage.clone(), slot.sent_per_day)
                    .with_server(server),
            ),
            Box::new(StorageService::new(
                file,
                kept.changes,
                kept.usage.clone(),
                changed,
            )),
            Box::new(values),
            // Last, so that what the others count at a stop is written too.
            Box::new(UsageService::new(kept.usage)),
        ];
        all.extend(others);
        all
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
