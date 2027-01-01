//! Installing and changing packages in the app: what [`Installer`] asks of it (system dialogs,
//! the two requests, stopping a plugin), and the commands' side of it ([`PluginPackages`]).
//!
//! [`Store`] is made with the plugin host and only for a build with at least one slot. It reads
//! the official list by itself, every six hours at most, and only while something is installed.

use std::collections::BTreeMap;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use starorg_core::source::plugin_index::{
    AtBuild, INDEX_REPO_ID, IndexId, IndexRead, IndexState, index_addr, read_before_start,
    read_index,
};
use starorg_plugin_api::manifest::ValueKind;
use starorg_plugin_api::{ContentGrant, Manifest, Plugin as _, PluginId};
use starorg_plugin_host::installed::Installed;
use starorg_plugin_host::installer::{Confirm, Installer, Private, PrivateRow, Row, Side};
use starorg_plugin_host::package::{KeyId, PackageError, PluginKeys, Slot, hex, sha256};
use starorg_plugin_host::private::{
    PRIVATE_SLOTS, PrivateError, PrivateList, Unread, is_private_slot,
};
use starorg_plugin_host::review::{Ask, Refusal};
use starorg_plugin_host::sandbox::PackageState;
use starorg_plugin_host::sandbox::values::{self, PluginValue, PluginValues, Reading};
use starorg_plugin_host::{Host, SetOutcome, bundle};
use starorg_plugin_net::ServerAddress;

use super::links::AlwaysLinks;
use super::packages::Packages;
use super::plugin::SlotPlugin;
use super::services::signin::{ClickError, SignInPhase};
use super::slots::SlotDef;
use super::{Registered, files_in_this_flavour};
use crate::contract::packs::{PackDocument, PackKind};
use crate::contract::plugin_links::PluginLinkHost;
use crate::contract::plugin_packages::*;
use crate::contract::plugins::PluginOption;
use crate::contract::real::{DialogSlot, FileFilter};
use crate::contract::signals::SPECIAL_NA;
use crate::contract::types::{AppError, CmdResult, ErrorCode};

/// Longest wait for the official list, the statements included.
const READ_INDEX: Duration = Duration::from_secs(5);
/// Longest wait for the bytes of the picked file.
const READ_FILE: Duration = Duration::from_secs(10);
/// Longest wait for a plugin to be gone, after the host stopped it.
const ENDED: Duration = Duration::from_secs(5);
/// How often [`Store::look`] runs.
const LOOK_EVERY: Duration = Duration::from_secs(60);

const PLUGIN_FILE: FileFilter = FileFilter {
    name: "StarOrg plugin",
    extensions: &["zip", "starorg"],
};

/// The two requests of an install. Tests script it.
pub trait Online: Send + Sync {
    /// `None`: no answer, or one that was refused.
    fn read_index(
        &self,
        ids: &[IndexId],
        keep_going: &dyn Fn() -> Result<(), String>,
    ) -> Option<IndexRead>;
    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, String>;
}

struct GitHub;

impl Online for GitHub {
    fn read_index(
        &self,
        ids: &[IndexId],
        keep_going: &dyn Fn() -> Result<(), String>,
    ) -> Option<IndexRead> {
        // No repository is compiled in: nothing to ask, and no client to build.
        INDEX_REPO_ID?;
        let github = starorg_net::plugin_index::GitHubPluginIndex::new();
        read_index(&github, &index_addr(), INDEX_REPO_ID, ids, keep_going).ok()
    }

    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, String> {
        let get = starorg_net::plugin_index::PackageDownload::new();
        get.download(url, max).map_err(|e| e.to_string())
    }
}

/// Runs `work` on a thread of its own and waits at most `longest` for it.
fn within<T: Send + 'static>(
    longest: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RecvTimeoutError> {
    let (tx, rx) = channel();
    let started = std::thread::Builder::new()
        .name("plugin-install".into())
        .spawn(move || {
            // Nobody waits any more after a timeout.
            let _ = tx.send(work());
        });
    started.map_err(|_| RecvTimeoutError::Disconnected)?;
    rx.recv_timeout(longest)
}

struct AppSide {
    packages: Arc<Packages>,
    plugins: Vec<Arc<SlotPlugin>>,
    host: Weak<Host>,
    online: Arc<dyn Online>,
    /// The links that need no question any more.
    always: AlwaysLinks,
    /// Without one every dialog is a "Cancel".
    dialogs: OnceLock<DialogSlot>,
}

impl AppSide {
    fn plugin(&self, id: &PluginId) -> Option<&Arc<SlotPlugin>> {
        self.plugins.iter().find(|p| p.slot().id == id.as_str())
    }

    fn refresh_host(&self) {
        if let Some(host) = self.host.upgrade() {
            host.refresh();
        }
    }
}

impl Confirm for AppSide {
    fn confirm(&self, ask: &Ask) -> bool {
        let dialogs = self.dialogs.get().and_then(DialogSlot::get);
        dialogs.is_some_and(|d| d.confirm(&ask.title, &ask.text, ask.yes))
    }
}

impl Side for AppSide {
    fn now(&self) -> u64 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.map_or(0, |d| d.as_secs())
    }

    fn developer(&self) -> bool {
        self.packages.developer()
    }

    fn read_index(&self, ids: &[IndexId]) -> Option<IndexRead> {
        let (online, ids) = (self.online.clone(), ids.to_vec());
        within(READ_INDEX, move || {
            let end = Instant::now() + READ_INDEX;
            online.read_index(&ids, &|| {
                if Instant::now() < end {
                    Ok(())
                } else {
                    Err("no answer in time".into())
                }
            })
        })
        .ok()
        .flatten()
    }

    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, String> {
        self.online.download(url, max)
    }

    fn hold(&self, id: &PluginId) -> bool {
        self.packages.set_changing(id, true);
        // The host stops it: it may not run while it is changed.
        self.refresh_host();
        self.plugin(id).is_none_or(|p| p.has_ended(ENDED))
    }

    fn resume(&self, id: &PluginId) {
        self.packages.set_changing(id, false);
    }

    /// A plugin here has nothing beyond its grants.
    fn consent_ended(&self, _: &PluginId) -> Result<(), String> {
        Ok(())
    }

    fn keep_switches(&self, id: &PluginId, keep: &[String]) -> Result<(), String> {
        self.plugin(id)
            .map_or(Ok(()), |p| p.forget_other_switches(keep))
    }

    fn set_server(&self, id: &PluginId, host: Option<&str>) -> Result<(), String> {
        let Some(plugin) = self.plugin(id) else {
            return Ok(());
        };
        let address = host.map(ServerAddress::from_host).transpose();
        plugin.set_server(address.map_err(|e| e.to_string())?.as_ref())
    }

    fn removed(&self, id: &PluginId) -> Result<(), String> {
        // Every step, whatever became of the one before; what failed is said at the end. The
        // sign-in first, and whatever the user keeps of its data: it is not saved data.
        let plugin = self.plugin(id);
        let signed_out = plugin.map_or(Ok(()), |p| p.sign_out());
        // Another plugin may be next in a private slot.
        let server = plugin.map_or(Ok(()), |p| p.forget_server());
        let private = plugin.filter(|p| p.slot().is_private());
        let switches = private.map_or(Ok(()), |p| p.forget_switches());
        let switches = switches.map_err(|why| format!("The plugin's options are kept: {why}"));
        let off = self
            .host
            .upgrade()
            .map(|h| h.set_enabled(id.as_str(), false, true));
        let off = match off.map(|r| r.outcome) {
            Some(SetOutcome::Refused(why)) => {
                Err(format!("The plugin's switch is still on: {why}"))
            }
            _ => Ok(()),
        };
        let links = self.always.forget(id.as_str());
        let links = links.map_err(|e| format!("Its allowed links are kept: {e}"));
        let steps = [signed_out, server, switches, off, links];
        let failed: Vec<String> = steps.into_iter().filter_map(Result::err).collect();
        match failed.is_empty() {
            true => Ok(()),
            false => Err(failed.join(" ")),
        }
    }

    fn changed(&self) {
        self.packages.forget();
        self.refresh_host();
    }
}

/// A plugin, which file it is, and the name its cockpit content is under.
type Told = (&'static str, [u8; 32], Option<String>);

/// The sandboxed plugins of this app.
pub struct Store {
    installer: Installer,
    side: Arc<AppSide>,
    values: PluginValues,
    /// The plugins whose cockpit content the windows were last told of.
    told: Mutex<Vec<Told>>,
}

impl Store {
    /// `None`: this app has no slot, or no data folder.
    pub fn new(registered: Registered, host: Weak<Host>) -> Option<Arc<Store>> {
        Store::with(registered, host, Arc::new(GitHub))
    }

    pub(super) fn with(
        registered: Registered,
        host: Weak<Host>,
        online: Arc<dyn Online>,
    ) -> Option<Arc<Store>> {
        let Registered {
            packages,
            plugins,
            values,
            names,
        } = registered;
        let data = packages.data()?.to_path_buf();
        if plugins.is_empty() || !super::in_this_flavour() {
            return None;
        }
        let rows = plugins.iter().filter_map(|p| row(p.slot())).collect();
        let private = packages.private_keys().map(|keys| Private {
            rows: (plugins.iter())
                .filter_map(|p| private_row(p.slot()))
                .collect(),
            keys: keys.clone(),
            limits: super::private::LIMITS,
            names,
        });
        if let (Some(keys), Some(host)) = (packages.private_keys(), host.upgrade()) {
            // A keyring that answers late: a plugin that waits for it can start now, and the page
            // reads the keys again.
            let tell = host.republisher();
            keys.on_late_answer(move || tell());
        }
        let side = Arc::new(AppSide {
            always: AlwaysLinks::new(packages.data().map(Into::into)),
            packages,
            plugins,
            host,
            online,
            dialogs: OnceLock::new(),
        });
        let app = super::app_version();
        let installer = Installer::new(data, rows, AtBuild::COMPILED, app, side.clone());
        Some(Arc::new(Store {
            installer: match private {
                Some(private) => installer.with_private(private),
                None => installer,
            },
            side,
            values,
            told: Mutex::default(),
        }))
    }

    /// Where the system dialogs come from. Once.
    pub fn set_dialogs(&self, dialogs: DialogSlot) {
        let _ = self.side.dialogs.set(dialogs);
    }

    pub(super) fn plugins(&self) -> &[Arc<SlotPlugin>] {
        &self.side.plugins
    }

    pub(super) fn always(&self) -> &AlwaysLinks {
        &self.side.always
    }

    pub(super) fn packages(&self) -> &Packages {
        &self.side.packages
    }

    /// What the windows call the plugin of a row: a private one's own name when there is one to
    /// show. For them and for questions only: logs, the audit list and the report have the stub's.
    pub(super) fn name_of(&self, stub: &Manifest) -> String {
        let own = self.installer.shown_name(&stub.id);
        own.unwrap_or_else(|| stub.name.clone())
    }

    /// The user's label of the maker of the private plugin in `id`.
    pub(super) fn maker(&self, id: &PluginId) -> Option<String> {
        self.installer.maker(id)
    }

    #[cfg(test)]
    pub(super) fn installer(&self) -> &Installer {
        &self.installer
    }

    /// Looks by itself from now on: a due read of the official list, and whether each plugin
    /// may still run. Ends with the store.
    pub fn start_looking(self: &Arc<Self>) {
        let store = Arc::downgrade(self);
        let started = std::thread::Builder::new()
            .name("plugin-list".into())
            .spawn(move || {
                let mut first = true;
                while let Some(s) = store.upgrade() {
                    s.look(first);
                    first = false;
                    drop(s);
                    std::thread::sleep(LOOK_EVERY);
                }
            });
        // Without it, the list is read when a plugin is switched on, reviewed or updated.
        drop(started);
    }

    /// `first`: since the app started, so an answer older than an hour is read again.
    pub(super) fn look(&self, first: bool) {
        if self.installer.refresh_due() || (first && self.list_is_old()) {
            self.installer.refresh();
        } else {
            // The age of the list alone can stop a plugin.
            self.side.refresh_host();
        }
    }

    /// Something is installed, and the last good read is too old to start a plugin with.
    fn list_is_old(&self) -> bool {
        let data = self.installer.data();
        // No list says anything about a private plugin.
        let any = Installed::read(data)
            .is_ok_and(|i| i.plugins().any(|(id, _)| !is_private_slot(id.as_str())));
        any && IndexState::load(data)
            .is_ok_and(|i| read_before_start(self.side.now(), i.last_good_read))
    }

    fn id(text: &str) -> Result<PluginId, Refusal> {
        PluginId::parse(text).map_err(|_| Refusal::Package(PackageError::NoSlot))
    }

    /// Is the cockpit content of `plugin` there for the designer: installed, may run, switched
    /// on, and `content` granted? Whether it runs (or failed) does not matter: content does
    /// nothing.
    fn shows_content(&self, plugin: &SlotPlugin, id: &PluginId) -> bool {
        plugin.enabled()
            && self.side.packages.state(id) == PackageState::Ready
            && !self.content_kinds(id).is_empty()
    }

    /// The kinds of content that are granted and on.
    fn content_kinds(&self, id: &PluginId) -> Vec<ContentGrant> {
        let grants = self.side.packages.grants(id);
        let kinds = grants.iter().find_map(|g| g.strip_prefix("content:"));
        let kinds = kinds.unwrap_or_default().split('+');
        kinds.filter_map(ContentGrant::parse).collect()
    }

    fn known(&self, id: &str) -> CmdResult<&Arc<SlotPlugin>> {
        Store::id(id)
            .ok()
            .and_then(|id| self.side.plugin(&id))
            .ok_or_else(|| refused(Refusal::Package(PackageError::NoSlot)))
    }

    /// Refused in a build without private plugins.
    fn private(&self) -> CmdResult<()> {
        let keys = self.side.packages.private_keys();
        keys.map(drop).ok_or_else(not_available)
    }

    /// `change` on the plugin `id`.
    fn on<T>(
        &self,
        id: &str,
        change: impl FnOnce(&Installer, &PluginId) -> Result<T, Refusal>,
    ) -> CmdResult<T> {
        Store::id(id)
            .and_then(|id| change(&self.installer, &id))
            .map_err(refused)
    }
}

/// `None`: a private row, or one whose stub or keys do not read. A test reads every row of the
/// table.
fn row(slot: &'static SlotDef) -> Option<Row> {
    let source = slot.source?;
    let updater = super::updater_key()?;
    Some(Row {
        slot: Slot {
            stub: Manifest::parse(slot.stub).ok()?,
            keys: PluginKeys::new(slot.keys, &updater).ok()?,
            max_wasm: slot.wasm as u64,
        },
        source,
        sent_per_day: slot.sent_per_day,
    })
}

fn private_row(slot: &'static SlotDef) -> Option<PrivateRow> {
    let stub = Manifest::parse(slot.stub).ok()?;
    slot.is_private().then_some(PrivateRow {
        stub,
        sent_per_day: slot.sent_per_day,
    })
}

/// What a plugin may bring of a pack's kinds.
fn grant_of(kind: PackKind) -> Option<ContentGrant> {
    match kind {
        PackKind::Look => Some(ContentGrant::Looks),
        PackKind::Panel => Some(ContentGrant::Panels),
        PackKind::Mfd => Some(ContentGrant::Mfds),
        PackKind::Overlay => Some(ContentGrant::Overlays),
        _ => None,
    }
}

/// The designer's id of a plugin's document: the same after an update and a reinstall, and
/// never another plugin's.
pub(super) fn document_id(plugin: &str, kind: ContentGrant, name: &str) -> String {
    let parts = [plugin, kind.as_str(), name].join("\0");
    hex(&sha256(parts.as_bytes()))[..16].to_string()
}

impl From<SignInPhase> for PluginSignInPhase {
    fn from(p: SignInPhase) -> Self {
        match p {
            SignInPhase::None => Self::None,
            SignInPhase::Waiting => Self::Waiting,
            SignInPhase::Refused => Self::Refused,
            SignInPhase::Failed => Self::Failed,
        }
    }
}

/// Encoded like a signal of the same kind (`contract/signals.rs`).
fn value_wire(r: &Reading) -> serde_json::Value {
    use serde_json::json;
    match r {
        Reading::NotSet => serde_json::Value::Null,
        Reading::NotAvailable => json!({ "special": SPECIAL_NA }),
        // Of a plugin's values alone.
        Reading::TooOld => json!({ "special": "stale" }),
        Reading::Value(PluginValue::Bool(b)) => json!(b),
        Reading::Value(PluginValue::Number(n)) => json!(n),
        Reading::Value(PluginValue::Count(n)) => json!(n),
        Reading::Value(PluginValue::State(key)) => json!({
            "key": key,
            "on": null,
            "pending": false,
            "caution": false,
        }),
        Reading::Value(PluginValue::Text(t)) => json!(t),
    }
}

fn value_kind(k: &ValueKind) -> PluginValueKind {
    match k {
        ValueKind::Bool => PluginValueKind::Bool,
        ValueKind::Number { unit, min, max } => PluginValueKind::Number {
            unit: unit.as_str().into(),
            min: *min,
            max: *max,
        },
        ValueKind::Count => PluginValueKind::Count,
        ValueKind::State { keys } => PluginValueKind::State { keys: keys.clone() },
        ValueKind::Text { max_chars } => PluginValueKind::Text {
            max_chars: *max_chars,
        },
    }
}

impl PluginPackages for Store {
    fn package(&self, id: &str) -> Option<PluginPackage> {
        let plugin = self.side.plugins.iter().find(|p| p.slot().id == id)?;
        let id = PluginId::parse(id).ok()?;
        let state = self.side.packages.state(&id);
        let (sent_today, sent_per_day) = plugin.sent_today();
        Some(PluginPackage {
            state: state.code().into(),
            text: state.text(),
            sent_today,
            sent_per_day,
            signed_in: plugin.is_signed_in(),
            sign_in_phase: plugin.sign_in_phase().into(),
            needs_address: plugin.needs_address(),
            installed: self.installer.view(&id).as_ref().map(Into::into),
        })
    }

    fn shown_name(&self, id: &str) -> Option<String> {
        self.installer.shown_name(&PluginId::parse(id).ok()?)
    }

    fn hides(&self, id: &str) -> bool {
        let packages = &self.side.packages;
        is_private_slot(id)
            && self.side.plugins.iter().any(|p| p.slot().id == id)
            && !files_in_this_flavour()
            && !packages.list_unreadable()
            && PluginId::parse(id).is_ok_and(|id| !packages.is_installed(&id))
    }

    fn info(&self) -> Option<PluginPackagesInfo> {
        // Nothing can be installed and nothing is: as in a build without sandboxed plugins. A
        // list of keys and saved data are something: they can always be taken away.
        let keys = self.side.packages.private_keys();
        if self.side.plugins.iter().all(|p| self.hides(p.slot().id))
            && !keys.is_some_and(|k| k.has_file())
            && self.installer.kept().is_empty()
        {
            return None;
        }
        Some(PluginPackagesInfo {
            from_file: files_in_this_flavour(),
            list_unreadable: self.side.plugins.iter().any(|p| {
                PluginId::parse(p.slot().id).is_ok_and(|id| {
                    self.side.packages.state(&id) == PackageState::InstalledListUnreadable
                })
            }),
            stop_list_damaged: self.side.packages.stop_list_damaged(),
        })
    }

    fn documents(&self, kind: PackKind) -> Vec<PackDocument> {
        let Some(grant) = grant_of(kind) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for plugin in &self.side.plugins {
            let slot = plugin.slot();
            let Ok(stub) = Manifest::parse(slot.stub) else {
                continue;
            };
            if !self.shows_content(plugin, &stub.id)
                || !self.content_kinds(&stub.id).contains(&grant)
            {
                continue;
            }
            // With the hash of every file.
            let Ok(checked) = self.side.packages.check(slot, &stub) else {
                continue;
            };
            let slug = checked.slug();
            let name = self.name_of(&stub);
            for item in checked.content().iter().filter(|i| i.kind == grant) {
                let Some(text) = item.text(slug.as_deref()) else {
                    continue;
                };
                out.push(PackDocument {
                    pack: slot.id.into(),
                    pack_name: name.clone(),
                    id: document_id(checked.names_documents(), grant, &item.name),
                    kind,
                    name: item.name.clone(),
                    text,
                    local: false,
                    license: None,
                    plugin: true,
                });
            }
        }
        out
    }

    fn documents_changed(&self) -> bool {
        let shown = self.side.plugins.iter().filter_map(|p| {
            let id = PluginId::parse(p.slot().id).ok()?;
            let shown = self.shows_content(p, &id);
            let file = shown.then(|| self.side.packages.installed_file(&id))??;
            Some((p.slot().id, file, self.installer.shown_name(&id)))
        });
        let now: Vec<_> = shown.collect();
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = *told != now;
        *told = now;
        changed
    }

    fn values(&self) -> (u64, BTreeMap<String, serde_json::Value>) {
        let (revision, latest) = self.values.latest();
        let wire = latest.into_iter().map(|(id, r)| (id, value_wire(&r)));
        (revision, wire.collect())
    }

    fn value_sources(&self) -> Vec<PluginValueSource> {
        let mut out = Vec::new();
        for plugin in &self.side.plugins {
            let slot = plugin.slot();
            let Ok(stub) = Manifest::parse(slot.stub) else {
                continue;
            };
            // A private place may have values, and whose they are is known with its package.
            if !slot.is_private() && stub.capabilities.values.is_none() {
                continue;
            }
            let checked = self.side.packages.check(slot, &stub).ok();
            let slug = match &checked {
                Some(c) => c.slug(),
                None if slot.is_private() => None,
                None => values::slug(&stub.id).map(str::to_string),
            };
            let Some(slug) = slug else {
                continue;
            };
            let none = checked.as_ref().is_some_and(|c| c.values().is_empty());
            if slot.is_private() && none {
                continue;
            }
            out.push(PluginValueSource {
                id: slot.id.into(),
                slug,
                name: self.name_of(&stub),
                installed: checked.is_some(),
                values: checked
                    .iter()
                    .flat_map(|c| c.values())
                    .map(|d| PluginValueDef {
                        name: d.name.clone(),
                        kind: value_kind(&d.kind),
                    })
                    .collect(),
            });
        }
        out
    }

    fn options(&self, id: &str) -> Vec<PluginOption> {
        let Some(plugin) = self.side.plugins.iter().find(|p| p.slot().id == id) else {
            return Vec::new();
        };
        let Ok(id) = PluginId::parse(id) else {
            return Vec::new();
        };
        let own = self.installer.options(&id).into_iter();
        own.map(|f| PluginOption {
            on: plugin.own_switch(&f.key),
            key: f.key,
            label: f.label,
            help: f.help,
            choices: Vec::new(),
            value: None,
            own: true,
        })
        .collect()
    }

    fn set_option(&self, id: &str, key: &str, on: bool) -> CmdResult<()> {
        let done = self.known(id)?.set_own_switch(key, on);
        done.map_err(|why| AppError::new(ErrorCode::Invalid, why))?;
        // The host's own list has no such switch, so nothing in it changed.
        if let Some(host) = self.side.host.upgrade() {
            host.republisher()();
        }
        Ok(())
    }

    fn before_start(&self, id: &str) {
        let installed = || {
            let id = PluginId::parse(id).ok()?;
            let list = Installed::read(self.installer.data()).ok()?;
            list.get(&id).map(drop)
        };
        if self
            .side
            .plugins
            .iter()
            .any(|p| p.slot().id == id && !p.slot().is_private())
            && installed().is_some()
            && self.list_is_old()
        {
            self.installer.refresh();
        }
    }

    fn review_index(&self, id: &str) -> CmdResult<PluginReview> {
        let ticket = self.on(id, Installer::review_index)?;
        Ok((&ticket).into())
    }

    fn review_file(&self) -> CmdResult<Option<PluginReview>> {
        if !files_in_this_flavour() {
            return Err(not_available());
        }
        let dialogs = self.side.dialogs.get().and_then(DialogSlot::get);
        let title = "Install a plugin from a file";
        let Some(path) = dialogs.and_then(|d| d.pick_file_in(title, PLUGIN_FILE, None)) else {
            return Ok(None);
        };
        let bytes = within(READ_FILE, move || bundle::read_file(&path))
            .map_err(|_| Refusal::Other("The file could not be read in time.".into()))
            .and_then(|read| read.map_err(Refusal::from))
            .map_err(refused)?;
        let ticket = self.installer.review_bundle(&bytes).map_err(refused)?;
        Ok(Some((&ticket).into()))
    }

    fn cancel(&self, ticket: u64) {
        self.installer.cancel(ticket);
    }

    fn install(&self, req: PluginInstallRequest) -> CmdResult<()> {
        let done = self.installer.install(req.ticket, req.log.map(Into::into));
        done.map(drop).map_err(refused)
    }

    fn set_log(&self, req: PluginLogRequest) -> CmdResult<()> {
        self.on(&req.id, |i, id| i.set_log(id, req.log.into()))
    }

    fn set_data_limit(&self, req: PluginDataLimitRequest) -> CmdResult<()> {
        self.on(&req.id, |i, id| i.set_data_limit(id, req.bytes).map(drop))
    }

    fn set_address(&self, req: PluginAddressRequest) -> CmdResult<()> {
        let plugin = self.known(&req.id)?;
        let address = match req.address.as_deref().map(ServerAddress::parse) {
            None => None,
            Some(Ok(address)) => Some(address),
            Some(Err(why)) => return Err(AppError::new(ErrorCode::Invalid, why.to_string())),
        };
        if address.is_some() && plugin.server() == address {
            return Ok(());
        }
        let host = address.as_ref().map(ServerAddress::expose_host);
        self.on(&req.id, |i, id| i.set_server(id, host))
    }

    fn delete_data(&self, id: &str) -> CmdResult<()> {
        self.on(id, Installer::delete_data)
    }

    fn start_empty(&self, id: &str) -> CmdResult<()> {
        self.on(id, Installer::start_empty)
    }

    fn uninstall(&self, req: PluginUninstallRequest) -> CmdResult<()> {
        self.on(&req.id, |i, id| i.uninstall(id, req.saved.into()))
    }

    fn sign_in(&self, id: &str) -> CmdResult<()> {
        let plugin = self.known(id)?;
        if plugin.needs_address() {
            let text = "Enter the address of your server first, then press Connect.";
            return Err(AppError::new(ErrorCode::Invalid, text));
        }
        plugin.sign_in().map_err(|e| {
            let text = match e {
                ClickError::NotRunning => {
                    "The plugin does not run, or does not sign in anywhere. Turn it on, then \
                     press Connect."
                }
                ClickError::Busy => "The plugin is busy. Try again in a moment.",
                ClickError::Random => "This system has no secure random numbers.",
            };
            AppError::new(ErrorCode::Invalid, text)
        })
    }

    fn sign_out(&self, id: &str) -> CmdResult<()> {
        let gone = self.known(id)?.sign_out();
        gone.map_err(|why| AppError::new(ErrorCode::Internal, why))
    }

    fn remove_all(&self) -> CmdResult<()> {
        self.installer.remove_all().map_err(refused)
    }

    fn repair_stop_list(&self) -> CmdResult<()> {
        self.installer.repair_stop_list().map_err(refused)
    }

    fn kept(&self) -> PluginKeptData {
        self.installer.kept().into()
    }

    fn delete_kept(&self, id: &str) -> CmdResult<()> {
        self.on(id, Installer::delete_kept)
    }

    fn private_keys(&self) -> CmdResult<PrivateKeys> {
        let keys = self
            .side
            .packages
            .private_keys()
            .ok_or_else(not_available)?;
        // Without a list and a plugin that needs one, nobody has asked for a keyring.
        let installed =
            |id: &str| PluginId::parse(id).is_ok_and(|id| self.side.packages.is_installed(&id));
        if !keys.has_file() && !keys.was_asked() && !PRIVATE_SLOTS.into_iter().any(installed) {
            return Ok((&PrivateList::default()).into());
        }
        match self.installer.private_list() {
            Some(Ok(list)) => {
                let mut out = PrivateKeys::from(&list);
                for p in &mut out.plugins {
                    p.installed = PluginId::parse(&p.slot)
                        .is_ok_and(|id| self.side.packages.is_installed(&id));
                    let plugin = self.side.plugins.iter().find(|x| x.slot().id == p.slot);
                    p.address = (plugin.filter(|_| p.installed))
                        .and_then(|x| x.server())
                        .map(|a| a.expose_host().into());
                }
                Ok(out)
            }
            Some(Err(why)) => Ok(PrivateKeys {
                nobodys_data: why == Unread::Damaged && self.installer.keeps_nobodys(),
                ..why.into()
            }),
            None => Err(not_available()),
        }
    }

    fn private_keys_retry(&self) -> CmdResult<()> {
        self.private()?;
        self.installer.retry_keys().map_err(refused)
    }

    fn private_key_add(&self, req: PrivateKeyAddRequest) -> CmdResult<()> {
        self.private()?;
        let added = self.installer.add_key(&req.key, &req.label);
        added.map(drop).map_err(refused)
    }

    fn private_key_remove(&self, req: PrivateKeyRemoveRequest) -> CmdResult<()> {
        self.private()?;
        let id = KeyId::parse(&req.key_id)
            .ok_or(Refusal::Private(PrivateError::NoSuchKey))
            .map_err(refused)?;
        let removed = self.installer.remove_key(id, req.saved.into());
        removed.map_err(refused)
    }

    fn private_keys_start_anew(&self, req: PrivateKeysAnewRequest) -> CmdResult<()> {
        self.private()?;
        let done = self.installer.start_keys_anew(req.saved.into());
        done.map_err(refused)
    }

    fn links(&self) -> &dyn PluginLinkHost {
        self
    }
}
