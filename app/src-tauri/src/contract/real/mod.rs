//! The real backend: [`Backend`] over `starorg-core` and `starorg-data` (issue #15).
//!
//! - Same core calls as the CLI (`crates/starorg-cli/src/*_cmds.rs`), so the app and the CLI
//!   share one apply, one status, one set of locks and one data folder (spec 4.2).
//! - Guards and refusals come back as reports (`skipped` + reason, `needs-setup`,
//!   `needs-decision`, ...), exactly as M1 returns them; `Err` only when a call cannot run.
//! - Every method is blocking and runs on Tauri's blocking pool (`contract::run`).
//! - Extraction runs in a separate worker process: this same binary started as
//!   `starorg-codex-app extract-worker ...` (see `main.rs`, spec 3.3).
//! - The core has no cancellation points inside an apply, so every job reports
//!   `cancellable: false` and `cancel_job` refuses.
//! - StarOrg Tools ([`starorg`]): loopback PKCE sign-in, pull, push and the hangar against
//!   starorg.tools or dev.starorg.tools (SC-ORG-BOT#1659), only while the network switch and
//!   the matching "What to sync" switch are on.

mod assets;
mod caches;
mod cockpit;
pub(crate) mod convert;
mod design_drafts;
mod dev;
mod devices;
pub(crate) mod diag;
pub mod dialogs;
mod dumpers;
mod first_seen;
mod game_overlay;
mod hotkeys;
pub mod jobfeed;
mod joysticks;
mod lan;
mod loot;
mod memory;
mod nav;
mod overlay;
mod packs;
mod palette;
mod patch_news;
mod patch_repos;
mod plugins;
mod refinery;
mod relay;
mod settings_backup;
mod starorg;
mod storage;
mod table;
mod telemetry;
mod timers;
mod trade_log;
mod uex;

pub use assets::{AssetSpawner, AssetWorkerSpawner};
pub use dev::{DevSpawner, WorkerSpawner};
pub use dialogs::{DialogSlot, Dialogs, FileFilter, TauriDialogs};
pub use dumpers::DumpersDeps;
pub use starorg::{Browser, StarOrgDeps};
pub use uex::UexDeps;

use super::types::*;
use super::{Backend, Progress, schema};
use crate::contract::strings_query;
use convert::{err, internal, kebab, path_text};
use serde::{Deserialize, Serialize};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::{self, ApplyOpts, Ctx, Target};
use starorg_core::backup;
use starorg_core::blueprints::{
    self, Choice,
    catalog::{BlueprintCatalog, GameDataCatalog},
    finder as bp_finder, import as bp_import,
    logscan::{self, Store},
    repair as bp_repair,
};
use starorg_core::cache::{self, KeyInputs};
use starorg_core::config::{self, Config, Outputs};
use starorg_core::discovery::{self, Channel, DiscoveryEnv, DiscoveryRequest, Install};
use starorg_core::fleet::Catalog;
use starorg_core::fleet::import as fleet_import;
use starorg_core::fleet::store::{self as fleet_store, FleetFile};
use starorg_core::fsutil;
use starorg_core::hooks;
use starorg_core::ini::StockIni;
use starorg_core::lock::{self, LockError};
use starorg_core::model::GameData;
use starorg_core::patch;
use starorg_core::source::{Budget, GameSource, local::LocalExtraction};
use starorg_core::state::{self, ChannelState};
use starorg_core::usercfg;
use starorg_core::validate;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use table::Table;

/// The UEX files WHERE TO GET's shop and sell lines read (`starorg_mcp` `Store::uex`), as
/// `fetch_uex` writes them.
pub const UEX_FILES: &[&str] = starorg_net::uex::FILES;

/// What is in a UEX folder: file metadata only, never the contents.
pub fn obtain_status_in(dir: &Path) -> ObtainStatus {
    let files: Vec<UexFile> = UEX_FILES
        .iter()
        .map(|name| {
            let meta = std::fs::metadata(dir.join(name))
                .ok()
                .filter(|m| m.is_file());
            UexFile {
                name: (*name).into(),
                present: meta.is_some(),
                modified: meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| fsutil::rfc3339(d.as_secs())),
            }
        })
        .collect();
    use starorg_net::uex;
    let ready = |names: &[&str]| {
        names
            .iter()
            .all(|n| files.iter().any(|f| f.name == *n && f.present))
    };
    ObtainStatus {
        uex_folder: convert::path_text(dir),
        shops_ready: ready(&[uex::PRICES_FILE, uex::TERMINALS_FILE]),
        prices_ready: ready(&[uex::COMMODITY_PRICES_FILE, uex::TERMINALS_FILE]),
        files,
    }
}

/// Makes the game source for loads (extraction worker by default; a file in tests).
pub trait SourceFactory: Send + Sync {
    fn source(&self, dirs: &AppDirs) -> Result<Box<dyn GameSource>, String>;
    /// Whether apply and the preview read obtain hints from the MCP datasets (spec
    /// obtain-hints; the real worker only: a test source has no `Data.p4k` to read them
    /// from).
    fn obtain_hints(&self) -> bool {
        false
    }
    /// Where prebuilt datasets come from while Settings -> Game -> "Download prebuilt
    /// game data" is on (`starorg_mcp::prebuilt`): GitHub for the real worker, nothing for a
    /// test source (no test reaches the network).
    fn prebuilt_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::source::dump::DumpTransport + Send + Sync>> {
        None
    }
    /// The transport of the background check whether a cached dump was published again
    /// (short timeouts); [`Self::prebuilt_transport`]'s when `None`.
    fn prebuilt_check_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::source::dump::DumpTransport + Send + Sync>> {
        None
    }
    /// How patch repos are downloaded while "Download text fixes from patch repositories" is on
    /// (spec patch-repos): GitHub for the real worker; a test source passes an in-memory one
    /// or none (then nothing is ever requested).
    fn patch_repo_transport(
        &self,
    ) -> Option<Arc<dyn starorg_core::source::patch_repo::PatchRepoTransport + Send + Sync>> {
        None
    }
    /// The same for the private repo `addr`, read with its access token.
    fn private_patch_repo_transport(
        &self,
        addr: starorg_core::source::patch_repo::RepoAddr,
        token: starorg_core::source::patch_repo::RepoToken,
    ) -> Option<Arc<dyn starorg_core::source::patch_repo::PatchRepoTransport + Send + Sync>> {
        let _ = (addr, token);
        None
    }
    /// How the first-seen index ("Added in", spec first-seen-version) is downloaded while
    /// the prebuilt game data switch is on: GitHub for the real worker, nothing for a test
    /// source.
    fn first_seen_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::first_seen::IndexTransport + Send>> {
        None
    }
}

/// The extraction worker: this binary, `extract-worker` subcommand.
pub struct WorkerSource;

impl SourceFactory for WorkerSource {
    fn source(&self, dirs: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        let exe = starorg_core::selfexe::own_exe()?;
        // App-started extractions also run the loc-reference pass (Strings grouping).
        let mut s = LocalExtraction::new(exe).with_keyrefs();
        s.work_root = Some(dirs.cache.join("work"));
        Ok(Box::new(s))
    }

    fn obtain_hints(&self) -> bool {
        true
    }

    fn prebuilt_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::source::dump::DumpTransport + Send + Sync>> {
        Some(Box::new(starorg_net::GitHubTransport::new()))
    }

    fn prebuilt_check_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::source::dump::DumpTransport + Send + Sync>> {
        Some(Box::new(starorg_net::GitHubTransport::quick()))
    }

    fn patch_repo_transport(
        &self,
    ) -> Option<Arc<dyn starorg_core::source::patch_repo::PatchRepoTransport + Send + Sync>> {
        Some(Arc::new(starorg_net::patch_repos::GitHubPatchRepos::new()))
    }

    fn private_patch_repo_transport(
        &self,
        addr: starorg_core::source::patch_repo::RepoAddr,
        token: starorg_core::source::patch_repo::RepoToken,
    ) -> Option<Arc<dyn starorg_core::source::patch_repo::PatchRepoTransport + Send + Sync>> {
        Some(Arc::new(
            starorg_net::patch_repos::GitHubPatchRepos::with_token(addr, token),
        ))
    }

    fn first_seen_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::first_seen::IndexTransport + Send>> {
        Some(Box::new(starorg_net::GitHubTransport::new()))
    }
}

/// Everything the real backend needs from outside.
pub struct RealConfig {
    /// App folders and core settings (the CLI builds the same `Ctx`).
    pub ctx: Ctx,
    /// Where discovery looks; tests pin it to a fake install with `game_dir`.
    pub discovery: DiscoveryRequest,
    pub env: DiscoveryEnv,
    pub source: Arc<dyn SourceFactory>,
    pub dialogs: DialogSlot,
}

impl RealConfig {
    /// The app's own setup: XDG / %APPDATA% folders, process discovery, the worker.
    pub fn from_env() -> Result<Self, String> {
        let dirs =
            AppDirs::from_env().ok_or("cannot find the home directory for the app folders")?;
        let mut ctx = Ctx::new(
            dirs,
            env!("CARGO_PKG_VERSION"),
            starorg_data::starbreaker::STARBREAKER_COMMIT,
        );
        // A click on Apply waits a little for a background run that is nearly done.
        ctx.lock_wait = std::time::Duration::from_secs(20);
        Ok(Self {
            ctx,
            discovery: DiscoveryRequest::default(),
            env: DiscoveryEnv::from_process(),
            source: Arc::new(WorkerSource),
            dialogs: DialogSlot::default(),
        })
    }
}

impl AppFile {
    /// The characters ticked for a StarOrg push from `channel`'s blueprint store (`None`: all).
    /// Kept under the store's channel (LIVE for HOTFIX: one store, one choice); a list an
    /// older version kept under HOTFIX counts only while LIVE has none.
    fn sync_ticks(&self, channel: &str) -> Option<&Vec<String>> {
        let channels = blueprints::store_channels(channel);
        channels.iter().find_map(|c| self.sync.get(c))
    }

    /// Mutable [`Self::sync_ticks`], moved under the store's channel first.
    fn sync_ticks_mut(&mut self, channel: &str) -> Option<&mut Vec<String>> {
        let key = blueprints::store_channel(channel).to_string();
        if !self.sync.contains_key(&key)
            && let Some(old) = blueprints::store_channels(channel)
                .iter()
                .skip(1)
                .find_map(|c| self.sync.get(c).cloned())
        {
            self.sync.insert(key.clone(), old);
        }
        for c in blueprints::store_channels(channel).iter().skip(1) {
            self.sync.remove(c);
        }
        self.sync.get_mut(&key)
    }

    /// Set the ticks for `channel`'s store.
    fn set_sync_ticks(&mut self, channel: &str, ticked: Vec<String>) {
        for c in blueprints::store_channels(channel).iter().skip(1) {
            self.sync.remove(c);
        }
        self.sync
            .insert(blueprints::store_channel(channel).to_string(), ticked);
    }
}

/// App-only settings beside `config.toml` (the core never reads them).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct AppFile {
    #[serde(default)]
    appearance: Option<Appearance>,
    #[serde(default)]
    network: Option<NetworkSettings>,
    #[serde(default)]
    safe_gpu: bool,
    /// Settings -> Game -> "Show older channels" (display only).
    #[serde(default)]
    show_older_channels: bool,
    /// Settings -> Game -> "Always apply automatically when needed" (the app's own; the
    /// launch hooks do not read it).
    #[serde(default)]
    auto_apply: bool,
    /// Per channel: characters ticked for a StarOrg push.
    #[serde(default)]
    sync: BTreeMap<String, Vec<String>>,
    /// Developer mode switch and dataset folders (addendum 7).
    #[serde(default)]
    dev: dev::DevFile,
    /// StarOrg Tools account card per environment (no token; see `starorg`).
    #[serde(default)]
    starorg: BTreeMap<String, starorg::Account>,
    /// Where the UEX token is (no token; see `uex`).
    #[serde(default)]
    uex_token: Option<TokenStoreKind>,
    /// The Dumper's Repo upload card (no key; see `dumpers`).
    #[serde(default)]
    dumpers: dumpers::DumpersCard,
    /// Live telemetry's "Remember passphrase on this PC" (off by default; stored as no key).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    telemetry_remember_passphrase: bool,
    /// Where the remembered telemetry passphrases are (no value; see `telemetry_dial::remember`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    telemetry_passphrase: Option<TokenStoreKind>,
    /// Where the remembered OBS WebSocket password is (no value; see `contract::overlay`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    obs_password: Option<TokenStoreKind>,
}

const APP_JSON: &str = "app.json";

/// `app.json` as saved by any version. Appearance's `show_internal_names` came in 2.1: a file
/// without it takes Developer mode's value, which showed the same ids before. A file that does
/// not parse reads as the defaults, as before.
fn app_file_from_json(mut v: serde_json::Value) -> AppFile {
    let dev = v
        .pointer("/dev/developer_mode")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if let Some(ap) = v
        .get_mut("appearance")
        .and_then(serde_json::Value::as_object_mut)
    {
        ap.entry("show_internal_names")
            .or_insert(serde_json::Value::Bool(dev));
    }
    serde_json::from_value(v).unwrap_or_default()
}

#[cfg(test)]
mod app_file_tests {
    use super::*;

    fn names(text: &str) -> Option<bool> {
        let a = app_file_from_json(serde_json::from_str(text).unwrap());
        a.appearance.map(|ap| ap.show_internal_names)
    }

    const AP: &str = r#""theme":"dark","accent":"cyan","palette":"void","reduce_effects":false"#;

    /// A settings file without the field takes Developer mode's value; one with it keeps its own.
    #[test]
    fn show_internal_names_missing_takes_developer_modes_value() {
        assert_eq!(
            names(&format!(
                r#"{{"appearance":{{{AP}}},"dev":{{"developer_mode":true}}}}"#
            )),
            Some(true)
        );
        assert_eq!(
            names(&format!(
                r#"{{"appearance":{{{AP}}},"dev":{{"developer_mode":false}}}}"#
            )),
            Some(false)
        );
        assert_eq!(names(&format!(r#"{{"appearance":{{{AP}}}}}"#)), Some(false));
        assert_eq!(
            names(&format!(
                r#"{{"appearance":{{{AP},"show_internal_names":false}},"dev":{{"developer_mode":true}}}}"#
            )),
            Some(false),
            "a saved value wins"
        );
        assert_eq!(
            names(&format!(
                r#"{{"appearance":{{{AP},"show_internal_names":true}}}}"#
            )),
            Some(true)
        );
        // No appearance at all: the defaults are built from Developer mode in `settings()`.
        let a = app_file_from_json(serde_json::json!({"dev": {"developer_mode": true}}));
        assert!(a.appearance.is_none() && a.dev.developer_mode);
        // Junk reads as the defaults, as before.
        let a = app_file_from_json(serde_json::json!({"appearance": 3}));
        assert!(a.appearance.is_none() && !a.dev.developer_mode);
    }
}
/// Our record of the last apply's numbers (M1's `applied.json` keeps no counts).
const LAST_APPLY_JSON: &str = "app-last-apply.json";
const LOG_KEEP: usize = 500;
/// Update checker state (last check, result, skipped version, repo), in the data folder.
pub const UPDATE_JSON: &str = "app-update.json";

/// One install as the UI knows it.
#[derive(Debug, Clone)]
struct Found {
    install: Install,
    /// Config id, when registered.
    id: Option<String>,
    found_by: FoundBy,
    label: String,
}

impl Found {
    /// Before registration the UI uses a stable discovery-time id from the root.
    fn discovery_id(&self) -> String {
        discovery_id(&self.install.root)
    }

    fn ui_id(&self) -> String {
        self.id.clone().unwrap_or_else(|| self.discovery_id())
    }

    fn channel(&self, name: &str) -> CmdResult<&Channel> {
        self.install.channel(name).ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                format!(
                    "channel {name} not found in {}",
                    self.install.root.display()
                ),
            )
        })
    }
}

/// The Activity line for a schema-1 `profile.toml` rewrite: names the settings whose value
/// changed (they now follow the current default) and only counts the ones saved at the
/// current default (nothing changes for them).
fn migration_note(m: &state::Migration) -> String {
    let mut parts = Vec::new();
    if !m.followed.is_empty() {
        let keys: Vec<&str> = m
            .followed
            .iter()
            .map(|k| k.rsplit('.').next().unwrap_or(k))
            .collect();
        parts.push(if keys.len() == 1 {
            format!(
                "{} now follows the current default (it was saved at the old one)",
                keys[0]
            )
        } else {
            format!(
                "{} now follow the current defaults (they were saved at the old ones)",
                keys.join(", ")
            )
        });
    }
    match m.unpinned.len() {
        0 => {}
        1 => parts.push("removed 1 saved default (no change)".into()),
        n => parts.push(format!("removed {n} saved defaults (no change)")),
    }
    format!(
        "Profile updated: {}; a backup is in {}",
        parts.join("; "),
        state::profile_backup_name(m.from)
    )
}

fn discovery_id(root: &Path) -> String {
    let h = fsutil::sha256_hex(fsutil::canonical_lenient(root).to_string_lossy().as_bytes());
    format!("found-{}", &h[..10])
}

/// Loaded game data of one build, kept for the Strings screen and previews.
struct LoadedData {
    key: String,
    stock: Arc<StockIni>,
    game_data: Arc<GameData>,
    /// Strings grouping of this build, computed once per cache entry (addendum 8.2).
    groups: Arc<starorg_core::groups::GroupIndex>,
    /// Key owners of this build, built on the first Strings table (about 55 ms on LIVE).
    owners: std::sync::OnceLock<Arc<starorg_core::groups::owners::OwnerIndex>>,
    /// Mission details and blueprint rewards per contract (Live telemetry "Missions"), built
    /// on the first missions view of this build.
    missions:
        std::sync::OnceLock<Arc<starorg_telemetry::gamelog::missions::details::MissionsIndex>>,
    /// Group state and manufacturer names for the Strings query, made once.
    meta: strings_query::GroupMeta,
}

impl LoadedData {
    fn new(key: String, l: starorg_core::source::Loaded) -> Self {
        let stock = StockIni::parse(l.base_ini);
        let groups = starorg_core::groups::assign(&stock, &l.game_data, l.keyrefs.as_ref());
        let meta = Self::meta_of(&groups);
        Self {
            key,
            stock: Arc::new(stock),
            game_data: Arc::new(l.game_data),
            groups: Arc::new(groups),
            owners: std::sync::OnceLock::new(),
            missions: std::sync::OnceLock::new(),
            meta,
        }
    }

    fn missions_index(&self) -> Arc<starorg_telemetry::gamelog::missions::details::MissionsIndex> {
        self.missions
            .get_or_init(|| {
                Arc::new(
                    starorg_telemetry::gamelog::missions::details::MissionsIndex::build(
                        &self.game_data,
                        Some(&self.stock),
                    ),
                )
            })
            .clone()
    }

    fn owners(&self) -> &Arc<starorg_core::groups::owners::OwnerIndex> {
        self.owners.get_or_init(|| {
            Arc::new(starorg_core::groups::owners::OwnerIndex::build(
                &self.stock,
                &self.game_data,
            ))
        })
    }

    fn group_meta(&self) -> &strings_query::GroupMeta {
        &self.meta
    }

    fn meta_of(groups: &starorg_core::groups::GroupIndex) -> strings_query::GroupMeta {
        strings_query::GroupMeta {
            state: if groups.exact {
                GroupState::Exact
            } else {
                GroupState::Approximate
            },
            manufacturers: groups
                .manufacturers
                .iter()
                .map(|m| (m.code.clone(), m.label.clone()))
                .collect(),
        }
    }
}

/// One build's finder catalogue.
type BpCatalog = Arc<Vec<bp_finder::CatalogItem>>;

/// [`resolver_of`] from game data instead of the finder's catalogue.
fn resolver_for(d: &LoadedData) -> blueprints::catalog::Resolver {
    blueprints::catalog::Resolver::new(GameDataCatalog::new(&d.game_data, &d.stock).blueprints())
}

/// Finds the blueprints behind names another text mod wrote into the logs.
fn resolver_of(c: &[bp_finder::CatalogItem]) -> blueprints::catalog::Resolver {
    blueprints::catalog::Resolver::new(c.iter().map(|i| blueprints::catalog::CatalogEntry {
        id: i.id.clone(),
        record: i.record.clone(),
        name: i.name.clone(),
    }))
}

/// Draft-profile tables kept for the preview (each holds a channel's generated text).
const PREVIEW_TABLES: usize = 3;

#[derive(Default)]
struct Mem {
    manual: Vec<PathBuf>,
    log: VecDeque<LogEntry>,
    next_log: u64,
    next_job: u64,
    job: Option<JobProgress>,
    data: HashMap<(String, String), Arc<LoadedData>>,
    tables: HashMap<(String, String), (String, Arc<Table>)>,
    /// Tables of draft profiles (the Enhancements preview), newest last, at most
    /// [`PREVIEW_TABLES`]: switching an option back and forth does not build again.
    previews: VecDeque<((String, String), String, Arc<Table>)>,
    /// Blueprint finder catalogue per channel, by build key (a few hundred KB; addendum §7.19).
    bp_catalogs: HashMap<(String, String), (String, BpCatalog)>,
    /// The fleet file picked for the last dry run (name, bytes): the confirm step imports it
    /// without a second picker.
    last_fleet: Option<(String, Vec<u8>)>,
    /// The Smart Citizen export picked for the last dry run, per channel (install, channel):
    /// the confirm step (`reuse_last`) imports it without a second picker.
    last_sc_pick: Option<((String, String), PathBuf)>,
    /// Channel data dirs whose `profile.toml` migration failed: warned about once.
    profile_migrate_failed: HashSet<PathBuf>,
    /// What each entry of `tables` was built from, to reuse it without reading the inputs.
    table_stamps: HashMap<(String, String), caches::TableStamp>,
    /// Strings queries (sorted rows and facets) per table, so paging only slices.
    strings: caches::StringsCache,
    /// The owned blueprints the missions view joins (channel data folder, when read, the
    /// selection): reused for `telemetry::MISSION_OWNED_TTL`.
    mission_owned: Option<(
        PathBuf,
        std::time::Instant,
        Option<starorg_core::blueprints::Selection>,
    )>,
    /// The last install discovery, reused for a few seconds.
    installs: Option<caches::InstallsCache<Found>>,
    /// The channel `list_characters` last scanned (install id, channel) and when: the
    /// Blueprints screen's current channel. The finder skips its own log scan of it for
    /// [`SCAN_FRESH`] and keeps its game data resident (see `bp_catalog`).
    listed: Option<((String, String), std::time::Instant)>,
}

/// How long a log scan by `list_characters` stands in for the finder's scan of that channel.
const SCAN_FRESH: std::time::Duration = std::time::Duration::from_secs(10);

pub struct RealBackend {
    cfg: RealConfig,
    mem: Mutex<Mem>,
    /// Held while this app reads a channel's game data (see `loaded`) or applies.
    reads: Mutex<()>,
    /// Ctrl+K's index of one build, by [`palette`]'s key; held while it is built.
    palette: Mutex<Option<(String, Arc<starorg_core::palette::PaletteIndex>)>>,
    /// Held while an install is saved to config.toml (`register`).
    registering: Mutex<()>,
    /// [`Self::config_lock`]; shared with the plugin options store (`[plugins]`).
    config_writes: Arc<Mutex<()>>,
    /// Plugin options (`[plugins]` in config.toml); the plugin host reads the same store.
    plugin_options: Arc<crate::plugins::options::ConfigOptions>,
    /// Held across a blueprint log scan in this process (and `list_characters` noting the
    /// channel it scanned): a second caller waits for the running scan instead of losing the
    /// store lock and reading the store mid-scan.
    scans: Mutex<()>,
    update: crate::update::Updater,
    dev: dev::DevState,
    assets: assets::AssetState,
    mcp: crate::mcp::McpHost,
    /// Live telemetry (experimental): the stream and the trigger gate (real/telemetry.rs).
    telemetry: crate::telemetry::TelemetryHost,
    /// The global keys (crate::hotkeys), held once the app runs.
    hotkeys: crate::hotkeys::Host,
    starorg: starorg::StarOrgDeps,
    starorg_mem: starorg::StarOrgMem,
    uex: uex::UexDeps,
    dumpers: dumpers::DumpersDeps,
    /// Job progress on its way to the window (real/jobfeed.rs).
    feed: Arc<jobfeed::JobFeed>,
    /// Longest one patch repo check may take ([`patch_repos::CHECK_BUDGET`]).
    repo_check_budget: std::time::Duration,
    /// The official patch repo's GitHub id; `None`: the official repo is never requested.
    official_repo_id: Option<u64>,
    /// The access tokens of private patch repos (real/patch_repos.rs).
    repo_tokens: patch_repos::RepoTokens,
    /// The tray icon (Settings -> Look and window), once the app's window exists.
    tray: crate::tray::TraySlot,
    /// "Start with the PC" (crate::autostart); empty, and so not available, in tests.
    autostart: crate::autostart::AutostartSlot,
    /// The telemetry relay (real/relay.rs), fed by `telemetry`'s live game streams.
    relay: crate::relay::RelayHost,
    /// Live navigation's state (crate::navlive).
    nav: Arc<crate::navlive::NavHost>,
    /// "Added in": the index refresh and the local record (real/first_seen.rs).
    first_seen: first_seen::FirstSeenHost,
    /// "What changed this patch": the builds noted this run (real/patch_news.rs).
    patch_news: patch_news::PatchNewsHost,
    /// What the screens' dataset stores say (a dataset not used and why, cache folders
    /// removed), on its way to Activity ([`Self::store_notify`]).
    store_notes: Arc<Mutex<Vec<String>>>,
    /// The plugin host (real/plugins.rs), on the telemetry host's signal bus.
    plugins: crate::plugins::PluginRuntime,
    /// Device lights (real/devices.rs): the registry and the binding engine, on the same bus.
    devices: crate::devices::DevicesRuntime,
    /// Settings backup (real/settings_backup.rs): its lock.
    settings_backup: settings_backup::SettingsBackupHost,
    /// The Trade log's trades and reader state (crate::tradelog).
    trade_log: Arc<crate::tradelog::TradeLogHost>,
}

/// Longest header line accepted (the core has no limit; the line goes into every block).
pub const MAX_HEADER: usize = 80;
/// Mission list cap range, as the Enhancements screen offers it.
pub const MAX_LIST: std::ops::RangeInclusive<u32> = 1..=200;

/// Values the core would ignore or that have no sane limit there are refused up front:
/// unknown stat lines and tag elements, an over-long header, a huge list cap.
fn check_profile(p: &Profile) -> CmdResult<()> {
    let sch = schema::profile_schema();
    let bad = |m: String| Err(err(ErrorCode::Invalid, m));
    for l in &p.lines_off {
        if !sch
            .categories
            .iter()
            .any(|c| c.lines.iter().any(|x| x.key == *l))
        {
            return bad(format!("unknown stat line {l}"));
        }
    }
    for (kind, t) in [
        (TagKind::Components, &p.tags.components),
        (TagKind::ShipWeapons, &p.tags.ship_weapons),
        (TagKind::Missiles, &p.tags.missiles),
    ] {
        let known = sch.tag_kinds.iter().find(|k| k.kind == kind);
        for e in t.elements.iter().chain(t.styles.keys()) {
            if !known.is_some_and(|k| k.elements.iter().any(|x| x.id == *e)) {
                return bad(format!("unknown tag element {e}"));
            }
        }
    }
    if p.header.chars().count() > MAX_HEADER {
        return bad(format!(
            "The header line is longer than {MAX_HEADER} characters."
        ));
    }
    if !MAX_LIST.contains(&p.mission.max_list) {
        return bad(format!(
            "The list length must be {} to {}.",
            MAX_LIST.start(),
            MAX_LIST.end()
        ));
    }
    Ok(())
}

/// `user-<slug>`; a title with letters the slug drops (non-ASCII) or no slug at all gets a
/// short hash of the title, so distinct titles do not collapse into one id.
fn user_patch_id(title: &str, slug: &str) -> String {
    let lossy = title
        .chars()
        .any(|c| c.is_alphanumeric() && !c.is_ascii_alphanumeric());
    if slug.is_empty() || lossy {
        let h = fsutil::sha256_parts(&[title.trim().as_bytes()]);
        let h = &h[..8.min(h.len())];
        if slug.is_empty() {
            format!("user-{h}")
        } else {
            format!("user-{slug}-{h}")
        }
    } else {
        format!("user-{slug}")
    }
}

fn now() -> String {
    fsutil::rfc3339(fsutil::unix_now())
}

/// Export or delete of a repo patch.
fn repo_patch_refused() -> AppError {
    err(
        ErrorCode::Invalid,
        "Patches from a repository are switched off or copied, not deleted.",
    )
}

/// One patch's switch in a profile (spec patch-repos, per-patch switches): `disabled` wins
/// over `enabled`, and a patch in neither has its default. Switching on takes the qid out of
/// `disabled` (for an official copy of a built-in also `official/<id>`, which keeps the pair
/// off as well) and lists an opt-in patch in `enabled`; switching off takes it out of
/// `enabled` and lists it in `disabled` only when it would otherwise be on.
fn switch_patch(p: &mut Profile, lp: &patch::LoadedPatch, on: bool) {
    let qid = lp.qid.as_str();
    let twin = format!("{}/{qid}", starorg_core::source::patch_repo::OFFICIAL_KEY);
    let is_pair = matches!(lp.origin, patch::PatchOrigin::Builtin) || lp.replaces_builtin;
    p.patches_enabled.retain(|x| x != qid);
    p.patches_disabled
        .retain(|x| x != qid && !(is_pair && *x == twin));
    if on {
        if !lp.default_on {
            p.patches_enabled.push(qid.to_string());
        }
    } else if lp.default_on {
        p.patches_disabled.push(qid.to_string());
    }
}

/// An option's switch in the profile (`<qid>#<option>` in the same lists as the patches'):
/// only a switch that differs from the option's default is stored.
fn switch_option(p: &mut Profile, lp: &patch::LoadedPatch, o: &patch::PatchOption, on: bool) {
    let q = patch::option_qid(&lp.qid, &o.id);
    p.patches_enabled.retain(|x| *x != q);
    p.patches_disabled.retain(|x| *x != q);
    if on && !o.default {
        p.patches_enabled.push(q);
    } else if !on && o.default {
        p.patches_disabled.push(q);
    }
}

fn io(e: impl std::fmt::Display) -> AppError {
    err(ErrorCode::Internal, e.to_string())
}

/// The hook block's options: the installed CLI by its absolute path when one was found (so
/// the game launch runs that file, not whatever `PATH` holds then), else `PATH` lookup.
fn block_opts_for(cli: Option<&Path>) -> hooks::BlockOpts {
    hooks::BlockOpts {
        bin: cli
            .filter(|p| p.is_absolute())
            .and_then(Path::to_str)
            .map(str::to_string),
        game_dir: None,
        timeout: None,
        notify: false,
    }
}

fn busy_or(e: LockError, what: &str) -> AppError {
    match e {
        LockError::Held(_) => err(ErrorCode::Busy, format!("{what} is busy; try again")),
        other => io(other),
    }
}

const JSON_FILTER: FileFilter = FileFilter {
    name: "Owned-blueprints export (JSON)",
    extensions: &["json"],
};
const FLEET_FILTER: FileFilter = FileFilter {
    name: "Fleet export or list",
    extensions: &["json", "csv", "txt"],
};
const PATCH_FILTER: FileFilter = FileFilter {
    name: "Patch file",
    extensions: &["toml"],
};
const TEXT_FILTER: FileFilter = FileFilter {
    name: "Text file",
    extensions: &["txt"],
};

impl RealBackend {
    pub fn new(cfg: RealConfig) -> Self {
        let update = crate::update::Updater::github(cfg.ctx.dirs.data.join(UPDATE_JSON));
        let starorg = starorg::StarOrgDeps::system(cfg.ctx.dirs.config.join("starorg-tokens"));
        let telemetry = crate::telemetry::TelemetryHost::with_dirs(
            Some(starorg_core::storage::telemetry_recordings_dir(
                &cfg.ctx.dirs,
            )),
            Some(starorg_core::storage::telemetry_sessions_dir(&cfg.ctx.dirs)),
            Some(starorg_core::storage::telemetry_missions_dir(&cfg.ctx.dirs)),
        );
        let relay_tokens = cfg.ctx.dirs.config.join("starorg-tokens");
        let trade_log = Arc::new(crate::tradelog::TradeLogHost::new(Some(
            starorg_core::storage::trade_log_dir(&cfg.ctx.dirs),
        )));
        #[cfg(not(feature = "relay-plugin"))]
        let relay = crate::relay::RelayHost::new(crate::relay::RelayDeps::system(
            cfg.ctx.dirs.clone(),
            relay_tokens,
        ));
        #[cfg(feature = "relay-plugin")]
        let relay = crate::plugins::sandbox::relay::host(&cfg.ctx.dirs, relay_tokens);
        telemetry.set_relay_tap(relay.tap());
        // LAN view (crate::lan): the device list beside config.toml, the one secret in the
        // keyring. Neither is read in a build without LAN view.
        telemetry.lan().set_store(
            Some(cfg.ctx.dirs.config.join("lan-devices.json")),
            Arc::new(crate::tokens::KeyringOrFile::new(
                cfg.ctx.dirs.config.join("starorg-tokens"),
            )),
        );
        let repo_tokens = patch_repos::RepoTokens::new(Arc::new(
            crate::tokens::KeyringOrFile::new(cfg.ctx.dirs.config.join("starorg-tokens")),
        ));
        let devices = devices::runtime(&telemetry);
        let config_writes = Arc::new(Mutex::new(()));
        let developer_mode = fsutil::read_json::<AppFile>(&cfg.ctx.dirs.config.join(APP_JSON))
            .ok()
            .flatten()
            .is_some_and(|a| a.dev.developer_mode);
        let plugin_options = plugins::options(&cfg.ctx.dirs, &config_writes, developer_mode);
        let plugins = plugins::runtime(
            &telemetry,
            &devices,
            &cfg.ctx.dirs,
            &plugin_options,
            &cfg.dialogs,
        );
        let b = Self {
            cfg,
            mem: Mutex::new(Mem::default()),
            reads: Mutex::new(()),
            palette: Mutex::default(),
            registering: Mutex::new(()),
            config_writes,
            plugin_options,
            scans: Mutex::new(()),
            update,
            dev: dev::DevState::default(),
            assets: assets::AssetState::default(),
            mcp: crate::mcp::McpHost::default(),
            telemetry,
            hotkeys: Default::default(),
            starorg,
            starorg_mem: starorg::StarOrgMem::default(),
            uex: uex::UexDeps::default(),
            dumpers: dumpers::DumpersDeps::default(),
            feed: Arc::default(),
            repo_check_budget: patch_repos::CHECK_BUDGET,
            official_repo_id: starorg_core::source::patch_repo::OFFICIAL_REPO_ID,
            repo_tokens,
            tray: crate::tray::TraySlot::default(),
            autostart: Default::default(),
            relay,
            nav: Arc::default(),
            first_seen: first_seen::FirstSeenHost::default(),
            patch_news: patch_news::PatchNewsHost::default(),
            store_notes: Arc::default(),
            plugins,
            devices,
            settings_backup: Default::default(),
            trade_log,
        };
        // LAN view names the ship's maker in its events while Appearance > Ship maker is Auto.
        let auto = b
            .app_file()
            .appearance
            .is_some_and(|a| a.maker_accent == MakerAccent::Auto);
        b.telemetry.lan().set_maker_auto(auto);
        b
    }

    /// How long one patch repo check may take before it stops between two requests (tests:
    /// a short budget, so the stop can be seen).
    pub fn with_repo_check_budget(mut self, budget: std::time::Duration) -> Self {
        self.repo_check_budget = budget;
        self
    }

    /// How long a token given at Fetch waits for Add (tests: none).
    pub fn with_waiting_token_ttl(mut self, ttl: std::time::Duration) -> Self {
        self.repo_tokens.ttl = ttl;
        self
    }

    /// Where private patch repos' access tokens are kept (tests: in memory).
    pub fn with_patch_repo_tokens(mut self, store: Arc<dyn crate::tokens::TokenStore>) -> Self {
        self.repo_tokens = patch_repos::RepoTokens::new(store);
        self
    }

    /// The official patch repo's id (tests: their own id for a fake repo, or `None` for an
    /// app that does not know the official repo yet).
    pub fn with_official_repo_id(mut self, id: Option<u64>) -> Self {
        self.official_repo_id = id;
        self
    }

    /// Swap the relay's config store, keyring, publisher, sign-in and browser (tests: no
    /// network). The live telemetry stream feeds the new host.
    pub fn with_relay(mut self, deps: crate::relay::RelayDeps) -> Self {
        self.relay = crate::relay::RelayHost::new(deps);
        self.telemetry.set_relay_tap(self.relay.tap());
        self
    }

    /// Swap how the Dumper's Repo upload is sent (tests: a fake transport).
    pub fn with_dumpers(mut self, deps: DumpersDeps) -> Self {
        self.dumpers = deps;
        self
    }

    /// Swap how UEX market data is downloaded (tests: a fake transport).
    pub fn with_uex(mut self, deps: UexDeps) -> Self {
        self.uex = deps;
        self
    }

    /// Swap the StarOrg Tools hosts, token store and browser (tests: a loopback mock).
    pub fn with_starorg(mut self, deps: StarOrgDeps) -> Self {
        self.starorg = deps;
        self
    }

    /// Swap the update checker (tests: a fake HTTP layer). Keeps the current host slot.
    pub fn with_updater(mut self, u: crate::update::Updater) -> Self {
        let host = self.update.host();
        self.update = u.with_host(host);
        self
    }

    /// Where the app puts the opener and installer once its window exists.
    /// Where job progress goes; the app gives it the window's event once it exists.
    pub fn job_feed(&self) -> Arc<jobfeed::JobFeed> {
        self.feed.clone()
    }

    pub fn update_host(&self) -> crate::update::HostSlot {
        self.update.host()
    }

    /// Where the app puts its tray icon host once its window exists.
    pub fn tray_slot(&self) -> crate::tray::TraySlot {
        self.tray.clone()
    }

    /// Where the app puts this system's "start with the PC".
    pub fn autostart_slot(&self) -> &crate::autostart::AutostartSlot {
        &self.autostart
    }

    fn updates_on(&self) -> bool {
        self.settings().network.check_updates
    }

    fn mem(&self) -> MutexGuard<'_, Mem> {
        self.mem.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn ctx(&self) -> &Ctx {
        &self.cfg.ctx
    }

    fn dirs(&self) -> &AppDirs {
        &self.cfg.ctx.dirs
    }

    /// Pre-0.3.0 app folders (`found`): one Activity line, once per folder.
    pub fn say_old_folders(&self, found: Vec<starorg_core::appdirs::OldFolder>) {
        use starorg_core::old_folders;
        let new = old_folders::untold(self.dirs(), found);
        if let Some(line) = old_folders::notice(&new) {
            self.log(LogLevel::Warn, None, None, &line);
            if let Err(e) = old_folders::mark_told(self.dirs(), &new) {
                self.log(
                    LogLevel::Warn,
                    None,
                    None,
                    &format!("Could not remember that notice: {e}"),
                );
            }
        }
    }

    fn log(&self, level: LogLevel, job: Option<JobKind>, channel: Option<&str>, msg: &str) {
        let mut m = self.mem();
        m.next_log += 1;
        let e = LogEntry {
            id: m.next_log,
            time: now(),
            level,
            job,
            channel: channel.map(str::to_string),
            message: msg.to_string(),
        };
        m.log.push_back(e);
        while m.log.len() > LOG_KEEP {
            m.log.pop_front();
        }
    }

    // -----------------------------------------------------------------------------------
    // Jobs
    // -----------------------------------------------------------------------------------

    fn job_start(
        &self,
        kind: JobKind,
        channel: Option<&str>,
        steps: u32,
        label: &str,
    ) -> JobProgress {
        let mut m = self.mem();
        m.next_job += 1;
        let p = JobProgress {
            job: format!("job-{}", m.next_job),
            kind,
            channel: channel.map(str::to_string),
            phase: JobPhase::Running,
            step: 1,
            steps,
            label: label.to_string(),
            cancellable: false,
            detail: None,
        };
        self.feed.report(&p);
        // One slot for overview.job: a second job (remove while an apply runs, or an apply
        // skipped on the lock) does not hide the one already running.
        if m.job.is_none() {
            m.job = Some(p.clone());
        }
        p
    }

    fn job_step(
        &self,
        p: &mut JobProgress,
        step: u32,
        label: &str,
        progress: Option<Progress<'_>>,
    ) {
        p.step = step;
        p.label = label.to_string();
        p.detail = None;
        {
            let mut m = self.mem();
            if m.job.as_ref().is_none_or(|j| j.job == p.job) {
                m.job = Some(p.clone());
            }
        }
        // The feed reaches the window on its own; a caller's callback (tests, the wizard's
        // own listener) gets the step as before.
        self.feed.report(p);
        if let Some(cb) = progress {
            cb(p.clone());
        }
    }

    fn job_end(
        &self,
        mut p: JobProgress,
        phase: JobPhase,
        label: &str,
        progress: Option<Progress<'_>>,
    ) {
        p.phase = phase;
        p.step = p.steps;
        p.label = label.to_string();
        p.detail = None;
        self.feed.report(&p);
        // A job may have written to the cache or the backups: Settings measures again.
        self.sizes_changed();
        {
            let mut m = self.mem();
            if m.job.as_ref().is_some_and(|j| j.job == p.job) {
                m.job = None;
            }
        }
        if let Some(cb) = progress {
            cb(p);
        }
    }

    // -----------------------------------------------------------------------------------
    // Installs
    // -----------------------------------------------------------------------------------

    fn config(&self) -> Config {
        Config::load(self.dirs()).unwrap_or_default()
    }

    fn found_by(f: &discovery::FoundBy) -> FoundBy {
        use discovery::FoundBy as D;
        match f {
            D::GameDir => FoundBy::GameDir,
            D::PrefixOption | D::WinePrefixEnv => FoundBy::Prefix,
            D::LugConfig => FoundBy::LugConfig,
            D::DefaultPrefix => FoundBy::DefaultPrefix,
            D::LauncherLog => FoundBy::LauncherLog,
            D::DefaultPath => FoundBy::CommonPath,
        }
    }

    /// Discover a folder the user named (picked, or saved in config.toml): as an install
    /// root first, then as a Wine prefix.
    fn discover_folder(&self, dir: &Path) -> Option<Install> {
        let as_root = DiscoveryRequest {
            game_dir: Some(dir.to_path_buf()),
            prefix: None,
        };
        if let Some(i) = discovery::discover(&as_root, &self.cfg.env)
            .installs
            .into_iter()
            .next()
        {
            return Some(i);
        }
        let as_prefix = DiscoveryRequest {
            game_dir: None,
            prefix: Some(dir.to_path_buf()),
        };
        discovery::discover(&as_prefix, &self.cfg.env)
            .installs
            .into_iter()
            .next()
    }

    /// Every install: discovery, then saved installs discovery missed, then folders the
    /// user picked this session. One entry per root. Reused for [`caches::INSTALLS_TTL`]
    /// while config.toml, outputs.json and the picked folders are unchanged.
    fn installs(&self) -> Vec<Found> {
        let stamp = caches::Stamp::new()
            .file(self.dirs().config_toml())
            .file(self.dirs().outputs_json());
        let manual = self.mem().manual.clone();
        let now = std::time::Instant::now();
        let hit = self
            .mem()
            .installs
            .as_ref()
            .and_then(|c| c.fresh(now, &stamp, &manual));
        if let Some(list) = hit {
            return list;
        }
        let list = self.discover_all();
        self.mem().installs = Some(caches::InstallsCache {
            at: now,
            stamp,
            manual,
            list: list.clone(),
        });
        list
    }

    /// Drop the cached discovery (an install registered, a folder picked, setup ran).
    fn forget_installs(&self) {
        self.mem().installs = None;
    }

    fn discover_all(&self) -> Vec<Found> {
        let cfg = self.config();
        let outputs = Outputs::load(self.dirs()).unwrap_or_default();
        let mut out: Vec<Found> = Vec::new();
        let mut push = |install: Install, found_by: FoundBy, label: String| {
            let key = fsutil::canonical_lenient(&install.root);
            if out
                .iter()
                .any(|f| fsutil::canonical_lenient(&f.install.root) == key)
            {
                return;
            }
            let id = config::lookup_install(&cfg, &outputs, &install).map(|(id, _)| id);
            out.push(Found {
                install,
                id,
                found_by,
                label,
            });
        };
        for i in discovery::discover(&self.cfg.discovery, &self.cfg.env).installs {
            let fb = Self::found_by(&i.found_by);
            let label = i.found_by.describe().to_string();
            push(i, fb, label);
        }
        // With a pinned game_dir (tests, `--game-dir`) nothing else is looked at.
        if self.cfg.discovery.game_dir.is_none() {
            for e in &cfg.installs {
                if e.path.is_dir()
                    && let Some(i) = self.discover_folder(&e.path)
                {
                    push(i, FoundBy::Config, "Saved install".into());
                }
            }
        }
        let manual = self.mem().manual.clone();
        for dir in manual {
            if let Some(i) = self.discover_folder(&dir) {
                push(i, FoundBy::Manual, "Chosen folder".into());
            }
        }
        out
    }

    fn find(&self, install: &str) -> CmdResult<Found> {
        self.installs()
            .into_iter()
            .find(|f| f.id.as_deref() == Some(install) || f.discovery_id() == install)
            .ok_or_else(|| {
                err(
                    ErrorCode::NotFound,
                    format!("install {install} not found (moved or unplugged?)"),
                )
            })
    }

    /// One load, change and save of `config.toml` at a time: the switches of the Plugins list
    /// (on the plugin host's thread) and every settings save. Not reentrant; held for the save
    /// only.
    pub(super) fn config_lock(&self) -> MutexGuard<'_, ()> {
        self.config_writes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Give the install an id in config.toml (commands that write; CLI `register`).
    fn register(&self, f: &mut Found) -> CmdResult<String> {
        if let Some(id) = &f.id {
            return Ok(id.clone());
        }
        // Two wizard calls can register at once (Enhancements' read, Review): one at a time,
        // and the second finds the id the first saved.
        let _one = self.registering.lock().unwrap_or_else(|e| e.into_inner());
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let outputs = Outputs::load(self.dirs()).unwrap_or_default();
        let (id, _) =
            config::register_install(self.dirs(), &mut cfg, &outputs, &f.install).map_err(io)?;
        self.forget_installs();
        f.id = Some(id.clone());
        Ok(id)
    }

    fn data_dir(&self, f: &Found, ch: &Channel) -> PathBuf {
        Target::new(&f.install, f.id.clone(), ch).data_dir(self.dirs())
    }

    fn is_set_up(&self, f: &Found, ch: &Channel) -> bool {
        f.id.is_some()
            && ChannelState::load(&self.data_dir(f, ch))
                .map(|s| s.consent)
                .unwrap_or(false)
    }

    fn language(ch: &Channel) -> (Language, Option<String>) {
        let line = usercfg::locate(&ch.dir)
            .ok()
            .and_then(|t| usercfg::read(&t).ok())
            .map(|x| match x {
                None => usercfg::LanguageLine::NoFile,
                Some(t) => usercfg::inspect(&t),
            });
        match line {
            Some(usercfg::LanguageLine::English { .. }) => (Language::English, None),
            Some(usercfg::LanguageLine::Other { value, .. }) => (Language::Other, Some(value)),
            _ => (Language::Unknown, None),
        }
    }

    fn cache_state(&self, f: &Found, ch: &Channel) -> CacheState {
        let Some(id) = &f.id else {
            return CacheState::Missing;
        };
        let dir = self.dirs().channel_cache(id, &ch.name);
        let fresh = ch.fingerprint().ok().is_some_and(|fp| {
            cache::has_entry(&dir, &KeyInputs::local(&fp, &self.ctx().starbreaker_commit))
        });
        if fresh {
            return CacheState::Fresh;
        }
        let any = std::fs::read_dir(&dir).is_ok_and(|mut rd| rd.next().is_some());
        if any {
            CacheState::Stale
        } else {
            CacheState::Missing
        }
    }

    /// Rewrite a schema-1 `profile.toml` once ([`state::migrate_profile_file`]), saying so
    /// in Activity when it changed a setting. Readers already see the migrated settings,
    /// so a failure here only leaves the file as it was. The caller holds the profile lock.
    fn migrate_profile(&self, f: &Found, ch: &Channel) {
        let data = self.data_dir(f, ch);
        match state::migrate_profile_file(&data) {
            Ok(Some(m)) if !m.is_empty() => {
                self.log(LogLevel::Info, None, Some(&ch.name), &migration_note(&m));
            }
            Ok(_) => {}
            Err(e) => {
                if self.mem().profile_migrate_failed.insert(data) {
                    self.log(
                        LogLevel::Warn,
                        None,
                        Some(&ch.name),
                        &format!("profile.toml could not be updated to the new format: {e}"),
                    );
                }
            }
        }
    }

    fn summary(&self, f: &Found, ch: &Channel) -> ChannelSummary {
        {
            let l = self.profile_lock(f, ch);
            let _held = l.lock().unwrap_or_else(|e| e.into_inner());
            self.migrate_profile(f, ch);
        }
        let t = Target::new(&f.install, f.id.clone(), ch);
        let inputs = apply::current_inputs(self.ctx(), &t, None, None);
        let change_key = inputs.as_ref().ok().map(apply::change_key);
        let st = inputs.and_then(|inp| apply::status(self.ctx(), &t, &inp));
        let (status, interrupted, applied, stale_detail) = match st {
            Ok(s) => (
                convert::state(&s.state),
                s.interrupted_apply,
                s.applied,
                s.stale.as_ref().map(convert::stale_detail),
            ),
            Err(e) => {
                self.log(
                    LogLevel::Warn,
                    None,
                    Some(&ch.name),
                    &format!("status: {e}"),
                );
                (ApplyState::NotApplied, false, None, None)
            }
        };
        let (language, language_value) = Self::language(ch);
        let foreign_tool = match &status {
            ApplyState::ChangedByAnotherTool { tool } => tool.clone(),
            _ => None,
        };
        let data = t.data_dir(self.dirs());
        let last_apply = fsutil::read_json::<LastApply>(&data.join(LAST_APPLY_JSON))
            .ok()
            .flatten()
            .filter(|l| applied.as_ref().is_some_and(|a| a.time == l.time))
            .or_else(|| {
                applied.as_ref().map(|a| LastApply {
                    time: a.time.clone(),
                    result: ApplyResult::Applied,
                    changed: 0,
                    warnings: a.warnings.len() as u32,
                    dropped: 0,
                    duration_ms: 0,
                })
            });
        ChannelSummary {
            channel: ch.name.clone(),
            build: convert::build(ch.build.as_ref()),
            build_error: ch.build_error.clone(),
            set_up: self.is_set_up(f, ch),
            foreign_file: matches!(status, ApplyState::ChangedByAnotherTool { .. }),
            status,
            language,
            language_value,
            foreign_tool,
            game_running: starorg_core::running::game_running(
                t.prefix.as_deref(),
                &ch.name,
                &ch.dir,
            )
            .is_some(),
            interrupted_apply: interrupted,
            p4k_time: std::fs::metadata(&ch.p4k)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| fsutil::rfc3339(d.as_secs())),
            cache: self.cache_state(f, ch),
            applied_build: applied.as_ref().map(convert::applied_build),
            last_apply,
            change_key,
            stale_detail,
        }
    }

    fn install_summary(&self, f: &Found) -> InstallSummary {
        InstallSummary {
            id: f.ui_id(),
            root: path_text(&f.install.root),
            prefix: f.install.prefix.as_deref().map(path_text),
            found_by: f.found_by,
            found_by_label: f.label.clone(),
            saved: f.id.is_some(),
            channels: f
                .install
                .channels
                .iter()
                .map(|c| self.summary(f, c))
                .collect(),
        }
    }

    // -----------------------------------------------------------------------------------
    // Game data and the Strings table
    // -----------------------------------------------------------------------------------

    /// Stock text and GameData of the channel's build. `extract`: run the worker when the
    /// cache has no entry (slow); otherwise only a cached entry is used.
    fn loaded(&self, f: &Found, ch: &Channel, extract: bool) -> CmdResult<Arc<LoadedData>> {
        let id = f.id.clone().ok_or_else(|| {
            err(
                ErrorCode::NeedsDecision,
                format!("{} is not set up yet", ch.name),
            )
        })?;
        let fp = ch
            .fingerprint()
            .map_err(|e| err(ErrorCode::NotFound, format!("{}: {e}", ch.p4k.display())))?;
        let k = KeyInputs::local(&fp, &self.ctx().starbreaker_commit);
        let key = k.key();
        let slot = (id.clone(), ch.name.clone());
        let in_mem = || self.mem().data.get(&slot).filter(|d| d.key == key).cloned();
        let from_disk = || {
            self.ctx()
                .use_cache
                .then(|| {
                    cache::load(
                        &self.dirs().channel_cache(&id, &ch.name),
                        &k,
                        self.ctx().min_stock_keys,
                    )
                    .ok()
                })
                .flatten()
        };
        if let Some(d) = in_mem() {
            return Ok(d);
        }
        // Reads in this app run one at a time: a second caller (Review asking again while
        // Enhancements' read runs, Apply right after Review) waits and then uses that read,
        // instead of the core's "another extraction is running" skip.
        let _reading = extract.then(|| self.reads.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(d) = in_mem() {
            return Ok(d);
        }
        let l = match from_disk() {
            Some(l) => l,
            None if extract => {
                // Storing the new build removes the older entries: summarise the one before.
                self.note_earlier_from_cache(&id, ch);
                let t = Target::new(&f.install, Some(id.clone()), ch);
                let src = self.cfg.source.source(self.dirs()).map_err(internal)?;
                let mut w = Vec::new();
                apply::load_channel(self.ctx(), &t, src.as_ref(), &Budget::unlimited(), &mut w)
                    .map_err(|e| {
                        // Only another process can hold the lock now (a launch hook, the CLI).
                        let code = if e.contains("another extraction") {
                            ErrorCode::Busy
                        } else {
                            ErrorCode::Internal
                        };
                        err(code, format!("reading game data: {e}"))
                    })?
            }
            None => {
                return Err(err(
                    ErrorCode::NotFound,
                    format!(
                        "The game data of {} has not been read for this build yet. Apply (or Preview changes) reads it.",
                        ch.name
                    ),
                ));
            }
        };
        let d = Arc::new(LoadedData::new(key, l));
        self.note_seen(ch, &d.game_data);
        self.note_patch_news(&id, ch, &d);
        // One build per channel in memory.
        self.mem().data.insert(slot, d.clone());
        Ok(d)
    }

    /// Build the table with the channel's inputs, or with `profile`/`disabled` instead of
    /// the saved profile.
    fn build_table(
        &self,
        f: &Found,
        ch: &Channel,
        profile: Option<(
            &starorg_core::enhance::profile::Profile,
            patch::PatchSwitches<'_>,
        )>,
        extract: bool,
    ) -> CmdResult<Arc<Table>> {
        let d = self.loaded(f, ch, extract)?;
        let slot = (f.id.clone().unwrap_or_default(), ch.name.clone());
        // The saved inputs unchanged since the cached table was built: no need to read them
        // (and obtain hints) again. Taken before they are read, so an edit while they are
        // read shows as a change next time.
        let stamp = profile.is_none().then(|| self.input_stamp(f, ch));
        if let Some(s) = &stamp
            && let Some(t) = self.stamped_table(&slot, &d.key, s)
        {
            return Ok(t);
        }
        let t = Target::new(&f.install, f.id.clone(), ch);
        let inp = apply::current_inputs(self.ctx(), &t, None, None).map_err(internal)?;
        let (eprof, patches) = match profile {
            Some((p, sw)) => (
                p.clone(),
                patch::load_patches(self.dirs(), sw, ch.build.as_ref()),
            ),
            None => (
                inp.profile
                    .enhance()
                    .map_err(|e| err(ErrorCode::Invalid, format!("profile.toml: {e}")))?,
                inp.patches.clone(),
            ),
        };
        let provider = self.obtain_provider(f, extract);
        let (hints, hint_warnings, _) =
            apply::obtain_hints(&d.game_data, &eprof, provider.as_ref(), &ch.name);
        if extract && let Some(w) = hint_warnings.first() {
            self.log(
                LogLevel::Warn,
                Some(JobKind::Apply),
                Some(&ch.name),
                &format!("{}: {}", ch.name, w.detail),
            );
        }
        let hints_tag = format!(
            "{}:{}",
            hints.as_ref().map_or(0, |h| h.items.len() + h.facts.len()),
            hint_warnings.len()
        );
        let key = fsutil::sha256_parts(&[
            d.key.as_bytes(),
            eprof.hash().as_bytes(),
            patches.hash().as_bytes(),
            inp.overrides_hash.as_bytes(),
            inp.owned.hash.as_bytes(),
            inp.ship_names_hash.as_bytes(),
            hints_tag.as_bytes(),
        ]);
        // Hints with warnings (a dataset not extracted yet) can change without any stamped
        // file changing: those tables are checked the long way every time.
        let stamp = stamp
            .filter(|_| hint_warnings.is_empty())
            .map(|files| caches::TableStamp {
                data_key: d.key.clone(),
                table_key: key.clone(),
                files,
            });
        {
            let mut m = self.mem();
            if let Some((k, t)) = m.tables.get(&slot)
                && *k == key
            {
                let t = t.clone();
                match stamp {
                    Some(s) => m.table_stamps.insert(slot, s),
                    None => m.table_stamps.remove(&slot),
                };
                return Ok(t);
            }
            if profile.is_some()
                && let Some(i) = m
                    .previews
                    .iter()
                    .position(|(s, k, _)| *s == slot && *k == key)
            {
                let hit = m.previews.remove(i).expect("position is in range");
                let t = hit.2.clone();
                m.previews.push_back(hit);
                return Ok(t);
            }
        }
        // As apply does: a store no scan has matched yet reads the same here.
        let mut owned = inp.owned.clone();
        owned.resolve_names(&resolver_for(&d));
        let tbl = Arc::new(table::build(&table::Inputs {
            stock: &d.stock,
            game_data: &d.game_data,
            build: ch.build.as_ref(),
            profile: &eprof,
            patches: &patches,
            overrides: &inp.overrides,
            owned: &owned,
            groups: &d.groups,
            owners: d.owners(),
            ship_names: inp.ship_names.active(),
            obtain: hints.as_ref(),
        }));
        let mut m = self.mem();
        if profile.is_none() {
            match stamp {
                Some(s) => m.table_stamps.insert(slot.clone(), s),
                None => m.table_stamps.remove(&slot),
            };
            m.tables.insert(slot, (key, tbl.clone()));
        } else {
            m.previews.push_back((slot, key, tbl.clone()));
            while m.previews.len() > PREVIEW_TABLES {
                m.previews.pop_front();
            }
        }
        Ok(tbl)
    }

    fn profile_file(&self, f: &Found, ch: &Channel) -> CmdResult<state::Profile> {
        let l = self.profile_lock(f, ch);
        let _held = l.lock().unwrap_or_else(|e| e.into_inner());
        self.profile_file_held(f, ch)
    }

    /// [`Self::profile_file`] by a caller that holds the profile lock (every writer: from this
    /// read to its save).
    fn profile_file_held(&self, f: &Found, ch: &Channel) -> CmdResult<state::Profile> {
        self.migrate_profile(f, ch);
        state::Profile::load_file(&state::Profile::path(&self.data_dir(f, ch))).map_err(io)
    }

    fn overrides_text(data: &Path) -> CmdResult<String> {
        match fsutil::read_limited(&data.join(state::OVERRIDES_INI), state::OVERRIDES_LIMIT) {
            Ok(Some(b)) => String::from_utf8(b)
                .map_err(|_| err(ErrorCode::Invalid, "overrides.ini is not valid UTF-8")),
            Ok(None) => Ok(String::new()),
            Err(e) => Err(io(e)),
        }
    }

    fn override_of(data: &Path, key: &str) -> Option<String> {
        let text = Self::overrides_text(data).ok()?;
        state::parse_overrides(&text)
            .0
            .into_iter()
            .rev()
            .find(|o| o.key.eq_ignore_ascii_case(key))
            .map(|o| o.value)
    }

    /// Replace (or with `None` remove) the line for `key`, keeping comments and order.
    fn write_override(data: &Path, key: &str, value: Option<&str>) -> CmdResult<()> {
        let text = Self::overrides_text(data)?;
        let mut out = String::new();
        let mut done = false;
        for line in text.split_inclusive('\n') {
            let bare = line.trim_end_matches(['\n', '\r']);
            let is_key = bare
                .split_once('=')
                .is_some_and(|(k, _)| !bare.starts_with(';') && k.eq_ignore_ascii_case(key));
            if is_key {
                if let (Some(v), false) = (value, done) {
                    out.push_str(&format!("{key}={v}\n"));
                    done = true;
                }
                continue;
            }
            out.push_str(line);
        }
        if let (Some(v), false) = (value, done) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("{key}={v}\n"));
        }
        std::fs::create_dir_all(data).map_err(io)?;
        state::save_overrides(data, &out).map_err(io)
    }

    fn forget_tables(&self, f: &Found, ch: &Channel) {
        let slot = (f.id.clone().unwrap_or_default(), ch.name.clone());
        let mut m = self.mem();
        m.tables.remove(&slot);
        m.table_stamps.remove(&slot);
        m.previews.retain(|(s, _, _)| *s != slot);
    }

    /// The files a channel's table is built from (besides the game data): its data folder
    /// (profile, overrides, state, applied.json), owned blueprints, the user patches, the
    /// ship-name and fleet files, the UEX files WHERE TO GET reads, and `config.toml` and
    /// `patch-repos.json` (which repo patches load).
    fn input_stamp(&self, f: &Found, ch: &Channel) -> caches::Stamp {
        let data = self.data_dir(f, ch);
        caches::Stamp::new()
            .dir(&data)
            .dir(&blueprints::dir(&data))
            .dir(&self.dirs().user_patches())
            .file(self.dirs().ship_names_toml())
            .file(self.dirs().fleet_json())
            .dir(&self.uex_dir())
            // Repo patches: which repos are on, and their pins.
            .file(self.dirs().config_toml())
            .file(self.dirs().patch_repos_json())
    }

    /// The cached table of `slot`, when the game data key and the stamped inputs are the
    /// ones it was built from.
    fn stamped_table(
        &self,
        slot: &(String, String),
        data_key: &str,
        now: &caches::Stamp,
    ) -> Option<Arc<Table>> {
        let m = self.mem();
        let s = m.table_stamps.get(slot)?;
        if s.data_key != data_key || !s.files.settled() || !s.files.same(now) {
            return None;
        }
        m.tables
            .get(slot)
            .filter(|(k, _)| *k == s.table_key)
            .map(|(_, t)| t.clone())
    }

    /// The channel's table only when it is in memory and current, without loading game
    /// data or reading inputs (the Patches list, which fills states in a second call).
    fn cached_table(&self, f: &Found, ch: &Channel) -> Option<Arc<Table>> {
        let fp = ch.fingerprint().ok()?;
        let key = KeyInputs::local(&fp, &self.ctx().starbreaker_commit).key();
        let slot = (f.id.clone()?, ch.name.clone());
        self.stamped_table(&slot, &key, &self.input_stamp(f, ch))
    }

    /// The patches with their state on this build. `build`: build the table when it is not
    /// cached; otherwise an enabled patch reads `checking` until [`Backend::patch_states`].
    fn patch_views(&self, req: &ChannelRef, build: bool) -> CmdResult<Vec<PatchView>> {
        let f = self.resolve(req)?;
        let ch = f.channel(&req.channel)?;
        let prof = self.profile_file(&f, ch)?;
        let set = patch::load_patches(
            self.dirs(),
            patch::PatchSwitches {
                disabled: &prof.disabled_patches(),
                enabled: &prof.enabled_patches(),
            },
            ch.build.as_ref(),
        );
        let tbl = if build {
            self.build_table(&f, ch, None, false).ok()
        } else {
            self.cached_table(&f, ch)
        };
        let checking = !build && tbl.is_none();
        Ok(set
            .patches
            .iter()
            .map(|p| {
                let mut v = diag::patch_view(p, tbl.as_deref());
                if checking && v.state == PatchState::NoData {
                    v.state = PatchState::Checking;
                }
                v
            })
            .collect())
    }

    // -----------------------------------------------------------------------------------
    // Backups
    // -----------------------------------------------------------------------------------

    fn offers(&self, s: &ChannelSummary, list: &[backup::Backup]) -> RestoreOffers {
        let views: Vec<BackupView> = list.iter().map(convert::backup_view).collect();
        let undo = views
            .iter()
            .rev()
            .find(|b| {
                b.reason == BackupReason::BeforeApply
                    && b.origin == FileOrigin::Ours
                    && b.build.change == s.build.change
            })
            .map(|b| b.id.clone());
        let foreign = views
            .iter()
            .find(|b| b.pinned && b.origin == FileOrigin::Foreign)
            .map(|b| ForeignRestore {
                backup: b.id.clone(),
                tool: b.foreign_tool.clone(),
                made_for: b.build.clone(),
                current: s.build.clone(),
                build_mismatch: b.build.change != s.build.change,
            });
        RestoreOffers {
            remove: !matches!(s.status, ApplyState::NotApplied),
            remove_foreign: matches!(s.status, ApplyState::ChangedByAnotherTool { .. }),
            undo_last_apply: undo,
            restore_foreign: foreign,
        }
    }

    fn backup_list(&self, f: &Found, ch: &Channel) -> BackupList {
        let data = self.data_dir(f, ch);
        let list = if f.id.is_some() {
            backup::list(&data)
        } else {
            Vec::new()
        };
        let s = self.summary(f, ch);
        BackupList {
            channel: ch.name.clone(),
            folder: path_text(&backup::backups_dir(&data)),
            offers: self.offers(&s, &list),
            backups: list.iter().rev().map(convert::backup_view).collect(),
            keep_newest: backup::KEEP_NEWEST as u32,
            keep_builds: backup::KEEP_BUILDS as u32,
        }
    }

    fn channel_lock(&self, id: &str, ch: &Channel) -> CmdResult<lock::Lock> {
        lock::try_lock(&self.dirs().channel_lock(id, &ch.name))
            .map_err(|e| busy_or(e, &format!("{} (another StarOrg Codex run)", ch.name)))
    }

    // -----------------------------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------------------------

    fn app_file(&self) -> AppFile {
        fsutil::read_json::<serde_json::Value>(&self.dirs().config.join(APP_JSON))
            .ok()
            .flatten()
            .map(app_file_from_json)
            .unwrap_or_default()
    }

    /// Prebuilt datasets for the Sources card's tools ("Read game data" and the screens that
    /// read the dataset cache; never the MCP server): the source's transport, used only
    /// while Settings -> Game -> "Download prebuilt game data" is on (read at every
    /// fetch, so the switch counts at once). `None` for a test source. One for the process
    /// (every install and channel), so each build's tag is asked once.
    fn prebuilt(&self) -> Option<Arc<dyn starorg_mcp::prebuilt::Prebuilt>> {
        let mut g = dev::lock_or(&self.dev.prebuilt);
        if let Some(p) = g.as_ref() {
            return Some(p.clone());
        }
        let transport = self.cfg.source.prebuilt_transport()?;
        let dirs = self.dirs().clone();
        let on = Arc::new(move || {
            Config::load(&dirs)
                .map(|c| config::prebuilt_dumps(&c))
                .unwrap_or(true)
        });
        let mut p = starorg_mcp::prebuilt::DumpPrebuilt::new(transport, on);
        if let Some(check) = self.cfg.source.prebuilt_check_transport() {
            p = p.with_check_transport(check);
        }
        let p: Arc<dyn starorg_mcp::prebuilt::Prebuilt> = Arc::new(p);
        *g = Some(p.clone());
        Some(p)
    }

    fn save_app_file(&self, a: &AppFile) -> CmdResult<()> {
        fsutil::write_json(&self.dirs().config.join(APP_JSON), a).map_err(io)
    }

    fn settings(&self) -> Settings {
        let a = self.app_file();
        Settings {
            appearance: a
                .appearance
                .map(|mut ap| {
                    ap.ui_scale = ui_scale_or_default(ap.ui_scale);
                    ap
                })
                .unwrap_or(Appearance {
                    theme: Theme::Dark,
                    accent: Accent::Cyan,
                    palette: Palette::Void,
                    reduce_effects: false,
                    ui_scale: DEFAULT_UI_SCALE,
                    maker_accent: MakerAccent::Default,
                    show_internal_names: a.dev.developer_mode,
                }),
            // published_dumps: Developer mode's Diff may download published LIVE builds
            // (addendum §1). An older app.json could only store it off.
            network: NetworkSettings {
                check_updates: a.network.as_ref().is_some_and(|n| n.check_updates),
                published_dumps: a.network.as_ref().is_some_and(|n| n.published_dumps),
                starorg: a.network.as_ref().is_some_and(|n| n.starorg),
                uex: a.network.as_ref().is_some_and(|n| n.uex),
                dumpers: a.network.as_ref().is_some_and(|n| n.dumpers),
                dumpers_auto: a.network.as_ref().is_some_and(|n| n.dumpers_auto),
            },
            // config.toml `[data]`: the command-line tool and the MCP server read it too.
            data: DataSettings {
                prebuilt_dumps: config::prebuilt_dumps(&self.config()),
            },
            default_channel: self.config().default_channel,
            safe_gpu: a.safe_gpu,
            advanced: AdvancedSettings {
                developer_mode: a.dev.developer_mode,
            },
            starorg: starorg::settings_of(&self.config().sync),
            // config.toml `[patch_repos]`, shared with the command-line tool.
            patch_repos: PatchRepoSettings {
                download: self.config().patch_repos.download,
            },
            show_older_channels: a.show_older_channels,
            auto_apply: a.auto_apply,
        }
    }

    // -----------------------------------------------------------------------------------
    // Blueprints
    // -----------------------------------------------------------------------------------

    fn blueprint_lock(&self, id: &str, ch: &Channel) -> CmdResult<lock::Lock> {
        let p = self.dirs().blueprint_lock(id, &ch.name);
        lock::try_lock(&p).map_err(|e| busy_or(e, &format!("{} blueprint store", ch.name)))
    }

    /// Read new log lines into the store (registered installs only; waits for a scan running
    /// in this app, skipped while another process holds the store lock).
    fn scan(&self, f: &Found, ch: &Channel) {
        let _one = self.scans_lock();
        self.scan_held(f, ch);
    }

    /// Finds the blueprints behind other text mods' names in `ch`'s store, from names already
    /// in memory (never read just for this). Only for the channel the store belongs to, as
    /// for marks.
    fn store_resolver(&self, id: &str, ch: &Channel) -> Option<blueprints::catalog::Resolver> {
        if blueprints::store_channel(&ch.name) != ch.name {
            return None;
        }
        let slot = (id.to_string(), ch.name.clone());
        let (catalog, data) = {
            let m = self.mem();
            let c = m.bp_catalogs.get(&slot).map(|(_, c)| c.clone());
            (c, m.data.get(&slot).cloned())
        };
        match catalog {
            Some(c) => Some(resolver_of(&c)),
            None => data.map(|d| resolver_for(&d)),
        }
    }

    fn scans_lock(&self) -> MutexGuard<'_, ()> {
        self.scans.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// [`Self::scan`] with `scans` already held by the caller.
    fn scan_held(&self, f: &Found, ch: &Channel) {
        let Some(id) = &f.id else { return };
        let Ok(_l) = self.blueprint_lock(id, ch) else {
            return;
        };
        let data = self.data_dir(f, ch);
        let Ok(mut store) = Store::load(&data) else {
            return;
        };
        if store.wants_known_names() {
            // Cut names wait for the blueprint names: from this build's data when it is
            // already in memory (never read just for this; an import gives them too).
            let held = self.mem().data.get(&(id.clone(), ch.name.clone())).cloned();
            store.known_names = held
                .map(|d| blueprints::catalog::names(&GameDataCatalog::new(&d.game_data, &d.stock)));
        }
        let r = logscan::scan_if(
            self.prefs().import_game_log,
            &ch.dir,
            &data,
            &mut store,
            None,
        );
        let repaired = r.repaired.as_ref().filter(|x| x.changed());
        // Marks follow a renamed item, from the names last read for this build. LIVE's for the
        // store it shares with HOTFIX: two builds must not rename in turns.
        let build = self
            .mem()
            .bp_catalogs
            .get(&(id.clone(), ch.name.clone()))
            .map(|(_, c)| c.clone())
            .filter(|_| blueprints::store_channel(&ch.name) == ch.name);
        let renamed = build.is_some_and(|c| {
            let name_of = |id: &str| {
                c.iter()
                    .find(|i| i.id.eq_ignore_ascii_case(id))
                    .map(|i| i.name.clone())
            };
            store.rename_marks(&data, &name_of).unwrap_or(0) > 0
        });
        // Names another text mod wrote into the log get their blueprint.
        let resolved = self
            .store_resolver(id, ch)
            .is_some_and(|n| store.resolve_names(&data, &n).unwrap_or(0) > 0);
        for w in r
            .warnings
            .iter()
            .filter(|w| w.starts_with(blueprints::shared::NOT_MERGED))
        {
            self.log(LogLevel::Warn, Some(JobKind::Import), Some(&ch.name), w);
        }
        if r.disabled && repaired.is_none() && r.hotfix_merge.is_none() && !renamed && !resolved {
            return;
        }
        if let Err(e) = store.save(&data) {
            self.log(
                LogLevel::Warn,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!("blueprint scan not saved: {e}"),
            );
            return;
        }
        self.after_merge(&ch.name, &store);
        if let Some(x) = repaired {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!(
                    "Owned blueprints updated for this version: {}. Backup in {}",
                    x.summary(),
                    x.backup
                        .as_ref()
                        .map_or_else(|| "-".into(), |b| b.display().to_string())
                ),
            );
            self.forget_tables(f, ch);
        }
        if let Some(m) = &r.hotfix_merge {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &m.summary(),
            );
            self.forget_tables(f, ch);
        }
        if !r.merged.is_empty() {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!(
                    "Merged {} reset character{} into the newest one (same account and name)",
                    r.merged.len(),
                    if r.merged.len() == 1 { "" } else { "s" }
                ),
            );
            self.forget_tables(f, ch);
        }
        if r.disabled {
            return;
        }
        if r.claimed > 0 {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!(
                    "Credited {} unattributed blueprint{} to a character (logs read again once)",
                    r.claimed,
                    if r.claimed == 1 { "" } else { "s" }
                ),
            );
        }
        if r.backfilled > 0 {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!(
                    "Read {} blueprint name{} an older version missed (logs read again once)",
                    r.backfilled,
                    if r.backfilled == 1 { "" } else { "s" },
                ),
            );
        }
        if !r.dropped_cut.is_empty() {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!(
                    "Removed {} blueprint name{} an older version cut at a quote",
                    r.dropped_cut.len(),
                    if r.dropped_cut.len() == 1 { "" } else { "s" }
                ),
            );
        }
        if r.backfilled > 0 || !r.dropped_cut.is_empty() {
            self.forget_tables(f, ch);
        }
        if !r.new_blueprints.is_empty() {
            self.log(
                LogLevel::Info,
                Some(JobKind::Import),
                Some(&ch.name),
                &format!(
                    "Read {} new blueprints from the logs",
                    r.new_blueprints.len()
                ),
            );
        }
    }

    /// The finder catalogue of a channel's build from cached game data only (never extracts).
    /// A build already in memory is reused; otherwise the cache entry is read, the catalogue
    /// kept and the game data dropped again, so "All channels" does not hold every build.
    /// `current` (the channel the screens work on): read through `loaded`, so the build stays
    /// in memory for Strings, Ships and Patches instead of being read from disk again.
    fn bp_catalog(&self, f: &Found, ch: &Channel, current: bool) -> Option<BpCatalog> {
        let id = f.id.clone()?;
        let fp = ch.fingerprint().ok()?;
        let k = KeyInputs::local(&fp, &self.ctx().starbreaker_commit);
        let key = k.key();
        let slot = (id.clone(), ch.name.clone());
        if let Some((kk, c)) = self.mem().bp_catalogs.get(&slot)
            && *kk == key
        {
            return Some(c.clone());
        }
        let resident = self.mem().data.get(&slot).filter(|d| d.key == key).cloned();
        let d = match resident {
            Some(d) => d,
            None if current => self.loaded(f, ch, false).ok()?,
            None if self.ctx().use_cache => {
                let l = cache::load(
                    &self.dirs().channel_cache(&id, &ch.name),
                    &k,
                    self.ctx().min_stock_keys,
                )
                .ok()?;
                let d = Arc::new(LoadedData::new(key.clone(), l));
                self.note_seen(ch, &d.game_data);
                self.note_patch_news(&id, ch, &d);
                d
            }
            None => return None,
        };
        let c = Arc::new(bp_finder::catalog(&d.game_data, &d.stock, Some(&d.groups)));
        self.mem().bp_catalogs.insert(slot, (key, c.clone()));
        Some(c)
    }

    /// One channel's part of the finder: its catalogue and every character's owned set, read
    /// from the channel data folder as stored (ownership is per character and per store: HOTFIX
    /// reads LIVE's, see `blueprints::store_channel`).
    fn finder_input(&self, f: &Found, ch: &Channel, current: bool) -> bp_finder::ChannelInput {
        let mut inp = bp_finder::ChannelInput {
            channel: ch.name.clone(),
            ..Default::default()
        };
        if f.id.is_none() {
            return inp;
        }
        let data = self.data_dir(f, ch);
        // Reading never creates folders: only a channel that already has blueprint data gets
        // the incremental log scan, unless `list_characters` scanned it a moment ago. Held
        // across the check, so a `list_characters` scan running now is waited for and reused.
        if blueprints::dir(&data).is_dir() {
            let _one = self.scans_lock();
            if !self.just_listed(f, ch) {
                self.scan_held(f, ch);
            }
        }
        inp.characters = blueprints::load_characters(&data).unwrap_or_default();
        for g in inp.characters.characters.keys() {
            match blueprints::load_set(&data, g) {
                Ok(mut set) => {
                    if set.geid.is_none() {
                        // Placed by its file name; said once per read (no ids in the log).
                        self.log(
                            LogLevel::Warn,
                            Some(JobKind::Import),
                            Some(&ch.name),
                            "a blueprint set file has no character id; read it as its file name says",
                        );
                        set.geid = Some(g.clone());
                    }
                    inp.sets.push(set);
                }
                Err(_) => {
                    self.log(
                        LogLevel::Warn,
                        Some(JobKind::Import),
                        Some(&ch.name),
                        "a blueprint set file could not be read; its blueprints are not shown",
                    );
                    inp.unreadable += 1;
                }
            }
        }
        inp.unattributed = blueprints::load_unattributed(&data).ok();
        inp.catalog = self.bp_catalog(f, ch, current);
        // The scan above may have run before this build's names were read.
        if let Some(c) = &inp.catalog {
            let names = resolver_of(c);
            for set in inp.sets.iter_mut().chain(inp.unattributed.as_mut()) {
                set.resolve_names(&names);
            }
        }
        inp
    }

    /// `list_characters` scanned this channel's logs less than [`SCAN_FRESH`] ago.
    fn just_listed(&self, f: &Found, ch: &Channel) -> bool {
        let Some(id) = &f.id else { return false };
        self.mem()
            .listed
            .as_ref()
            .is_some_and(|((i, c), at)| i == id && *c == ch.name && at.elapsed() < SCAN_FRESH)
    }

    /// The channel `list_characters` last served (any age): the Blueprints screen's channel.
    fn is_listed(&self, f: &Found, ch: &Channel) -> bool {
        let Some(id) = &f.id else { return false };
        self.mem()
            .listed
            .as_ref()
            .is_some_and(|((i, c), _)| i == id && *c == ch.name)
    }

    /// After characters were merged: StarOrg push ticks that name a merged geid follow it.
    fn after_merge(&self, channel: &str, store: &Store) {
        if store.characters.aliases.is_empty() {
            return;
        }
        let mut a = self.app_file();
        let Some(ticked) = a.sync_ticks_mut(channel) else {
            return;
        };
        let mut next: Vec<String> = Vec::new();
        for g in ticked.iter() {
            let c = store.characters.canonical(g);
            if !next.contains(&c) {
                next.push(c);
            }
        }
        if *ticked != next {
            *ticked = next;
            if let Err(e) = self.save_app_file(&a) {
                self.log(
                    LogLevel::Warn,
                    None,
                    Some(channel),
                    &format!("push characters not updated after a merge: {}", e.message),
                );
            }
        }
    }

    /// `reuse_last`: the export the last real import on this channel read (`import.json`).
    /// `None` opens the picker: not asked for, never imported, or the file is gone.
    fn reuse_export(&self, req: &ImportRequest) -> CmdResult<Option<PathBuf>> {
        if !req.reuse_last {
            return Ok(None);
        }
        // The file the dry run just read (the import dialog's confirm), while it still exists.
        let key = (req.target.install.clone(), req.target.channel.clone());
        if let Some((k, p)) = &self.mem().last_sc_pick
            && *k == key
            && p.is_file()
        {
            return Ok(Some(p.clone()));
        }
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let data = self.data_dir(&f, ch);
        // The file the last real import read; gone (moved, renamed) means the picker.
        Ok(bp_import::last_import(&data)
            .smart_citizen
            .filter(|p| p.is_file()))
    }

    /// The folder of the export the last real import on this channel read, when it still
    /// exists (from our own `import.json`); `None` lets the picker open in Downloads.
    fn last_export_dir(&self, req: &ImportRequest) -> Option<PathBuf> {
        let f = self.resolve(&req.target).ok()?;
        let ch = f.channel(&req.target.channel).ok()?;
        bp_import::last_import(&self.data_dir(&f, ch))
            .smart_citizen?
            .parent()
            .filter(|d| d.is_dir())
            .map(Path::to_path_buf)
    }

    fn characters_view(&self, f: &Found, ch: &Channel) -> CmdResult<CharactersView> {
        let data = self.data_dir(f, ch);
        if f.id.is_none() {
            return Ok(CharactersView {
                channel: ch.name.clone(),
                characters: Vec::new(),
                active: ActiveCharacter {
                    mode: CharacterMode::Auto,
                    character: None,
                    resolved: None,
                    fallback_from: None,
                    larger: None,
                },
                unattributed: 0,
                last_scan: None,
                notice: None,
                last_import: None,
                shared_with: crate::contract::shared_with(&ch.name),
                setting_warning: None,
            });
        }
        let chars = blueprints::load_characters(&data).map_err(io)?;
        let mut by_name: BTreeMap<String, Vec<&blueprints::Character>> = BTreeMap::new();
        for c in chars.characters.values() {
            by_name
                .entry(blueprints::normalize(&c.name))
                .or_default()
                .push(c);
        }
        let notice = by_name.values().find(|v| v.len() > 1).map(|v| {
            let accounts: std::collections::BTreeSet<&str> =
                v.iter().filter_map(|c| c.account_id.as_deref()).collect();
            let why = if accounts.len() == v.len() {
                "on different accounts in the game logs"
            } else {
                "but the game logs do not show they are the same character"
            };
            format!(
                "{} characters are named {} {why}, so their blueprints are kept apart. To mark blueprints from all of them, choose Any of my characters; or re-import from Smart Citizen into your current character (the newest).",
                v.len(),
                v[0].name
            )
        });
        let setting = blueprints::active_setting(&data).ok().flatten();
        // A setting written before a merge names the old geid: show the kept one.
        let mut setting_warning = None;
        let (mode, character) = match setting.as_deref() {
            None => (CharacterMode::Auto, None),
            Some("any") => (CharacterMode::Union, None),
            Some(g) if chars.characters.contains_key(&chars.canonical(g)) => {
                (CharacterMode::Manual, Some(chars.canonical(g)))
            }
            // Forgotten (perhaps on the channel sharing the store): auto, as an apply does.
            Some(_) => {
                setting_warning = blueprints::select_setting(&data, setting.as_deref())
                    .ok()
                    .and_then(|s| s.warnings.into_iter().next());
                (CharacterMode::Auto, None)
            }
        };
        let pick = blueprints::auto_character(&data, &chars).unwrap_or_default();
        Ok(CharactersView {
            channel: ch.name.clone(),
            characters: chars
                .characters
                .iter()
                .map(|(g, c)| CharacterView {
                    id: g.clone(),
                    name: c.name.clone(),
                    last_seen: c.last_seen.clone(),
                    owned: blueprints::load_set(&data, g)
                        .map(|s| s.count() as u32)
                        .unwrap_or(0),
                })
                .collect(),
            active: ActiveCharacter {
                mode,
                character,
                resolved: pick.used,
                fallback_from: pick.fallback_from,
                larger: pick.larger,
            },
            unattributed: blueprints::load_unattributed(&data)
                .map(|s| s.count() as u32)
                .unwrap_or(0),
            last_scan: std::fs::metadata(blueprints::dir(&data).join(blueprints::SCAN_JSON))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| fsutil::rfc3339(d.as_secs())),
            notice,
            last_import: bp_import::last_import(&data)
                .smart_citizen
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
            shared_with: crate::contract::shared_with(&ch.name),
            setting_warning,
        })
    }

    // -----------------------------------------------------------------------------------
    // Hooks
    // -----------------------------------------------------------------------------------

    /// Wine prefix and the folders hook edits must never touch (CLI `places`).
    fn hook_places(&self) -> (Option<PathBuf>, Vec<PathBuf>) {
        let inst = self.installs().into_iter().next().map(|f| f.install);
        let prefix = inst.as_ref().and_then(|i| {
            i.prefix
                .clone()
                .or_else(|| starorg_core::running::enclosing_prefix(&i.root))
        });
        let mut forbidden = Vec::new();
        if let Some(i) = &inst {
            forbidden.push(i.root.clone());
        }
        if let Some(p) = &prefix {
            forbidden.push(p.join("drive_c"));
        }
        (prefix, forbidden)
    }

    fn block_opts() -> hooks::BlockOpts {
        block_opts_for(hooks::find_cli().as_deref())
    }

    fn cli_on_path() -> bool {
        hooks::find_cli().is_some()
    }

    fn hooks_view(&self) -> HooksStatus {
        let supported = cfg!(target_os = "linux");
        if !supported {
            return HooksStatus {
                supported,
                cli_on_path: Self::cli_on_path(),
                scripts: Vec::new(),
            };
        }
        let (prefix, forbidden) = self.hook_places();
        let scripts = hooks::Kind::ALL
            .iter()
            .map(|&kind| {
                let k = match kind {
                    hooks::Kind::Prelaunch => HookKind::Prelaunch,
                    hooks::Kind::Postexit => HookKind::Postexit,
                };
                let Some(path) = prefix.as_ref().map(|p| p.join(kind.script_name())) else {
                    return HookScript {
                        kind: k,
                        path: None,
                        is_link: false,
                        status: HookState::Missing,
                    };
                };
                match hooks::locate(kind, &path, &forbidden) {
                    Err((true, _)) => HookScript {
                        kind: k,
                        path: Some(path_text(&path)),
                        is_link: false,
                        status: HookState::Missing,
                    },
                    Err((false, why)) => HookScript {
                        kind: k,
                        path: Some(path_text(&path)),
                        is_link: false,
                        status: HookState::Broken { why },
                    },
                    Ok(s) => {
                        let text = hooks::read(&s).unwrap_or_default();
                        let status =
                            match hooks::inspect(&text, &hooks::block(kind, &Self::block_opts())) {
                                hooks::BlockState::Absent => HookState::Absent,
                                hooks::BlockState::Current => HookState::Current,
                                hooks::BlockState::Outdated => HookState::Outdated,
                                hooks::BlockState::Broken { why } => HookState::Broken { why },
                            };
                        HookScript {
                            kind: k,
                            path: Some(path_text(&s.path)),
                            is_link: s.is_link,
                            status,
                        }
                    }
                }
            })
            .collect();
        HooksStatus {
            supported,
            cli_on_path: Self::cli_on_path(),
            scripts,
        }
    }

    fn hooks_edit(&self, install_: bool) -> CmdResult<HooksStatus> {
        if !cfg!(target_os = "linux") {
            return Err(err(
                ErrorCode::Invalid,
                "LUG Helper hooks are Linux only; on Windows use Check now.",
            ));
        }
        let (prefix, forbidden) = self.hook_places();
        let prefix = prefix.ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                "No Wine prefix found for the install; hooks live in the prefix.",
            )
        })?;
        let backup_dir = self.dirs().data.join("hooks").join("backups");
        let mut problems = Vec::new();
        for kind in hooks::Kind::ALL {
            let path = prefix.join(kind.script_name());
            let script = match hooks::locate(kind, &path, &forbidden) {
                Ok(s) => s,
                Err((_, why)) => {
                    problems.push(format!("{}: {why}", kind.script_name()));
                    continue;
                }
            };
            let text = hooks::read(&script).map_err(io)?;
            let want = hooks::block(kind, &Self::block_opts());
            let state = hooks::inspect(&text, &want);
            let new = match (install_, state) {
                (true, hooks::BlockState::Current) | (false, hooks::BlockState::Absent) => None,
                (true, _) => Some(hooks::install(&text, &want)),
                (false, _) => {
                    Some(hooks::uninstall(&text).map(|o| o.unwrap_or_else(|| text.clone())))
                }
            };
            match new {
                None => {}
                Some(Err(e)) => problems.push(format!("{}: {e}", kind.script_name())),
                Some(Ok(new)) => match hooks::write(&script, &text, &new, &backup_dir) {
                    Ok(b) => self.log(
                        LogLevel::Info,
                        Some(JobKind::Hook),
                        None,
                        &format!(
                            "{} {} (backup {})",
                            if install_ {
                                "Added the StarOrg block to"
                            } else {
                                "Removed the StarOrg block from"
                            },
                            kind.script_name(),
                            b.display()
                        ),
                    ),
                    Err(e) => problems.push(format!("{}: {e}", kind.script_name())),
                },
            }
        }
        if !problems.is_empty() {
            let mut e = err(ErrorCode::Invalid, "Some hook scripts were not changed.");
            e.detail = Some(problems.join("\n"));
            return Err(e);
        }
        Ok(self.hooks_view())
    }

    // -----------------------------------------------------------------------------------
    // Fleet and ship names (addendum §6)
    // -----------------------------------------------------------------------------------

    /// The build's hull catalogue; `None` while its game data has not been read (and
    /// `extract` is off).
    fn hull_catalog(&self, f: &Found, ch: &Channel, extract: bool) -> CmdResult<Option<Catalog>> {
        if f.id.is_none() && !extract {
            return Ok(None);
        }
        match self.loaded(f, ch, extract) {
            Ok(d) => Ok(Some(Catalog::build(&d.game_data, &d.stock))),
            Err(e) if !extract && e.code == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn fleet_lock(&self) -> CmdResult<lock::Lock> {
        lock::try_lock(&self.dirs().locks().join("fleet.lock"))
            .map_err(|e| busy_or(e, "another fleet import is running"))
    }

    /// Hulls new to the fleet go to the end of the shared order list.
    fn append_to_order(&self, added: &[String]) -> CmdResult<usize> {
        if added.is_empty() {
            return Ok(0);
        }
        let mut s = fleet_store::load_shared(self.dirs()).map_err(io)?;
        let n = s.append(added);
        if n > 0 {
            fleet_store::save_shared(self.dirs(), &s).map_err(io)?;
        }
        Ok(n)
    }

    /// "Remove all ships first" on a real import; the fleet lock is held.
    fn prune_shared_order(
        &self,
        out: &fleet_import::Outcome,
        cat: &Catalog,
    ) -> CmdResult<Vec<RemovedShip>> {
        let mut s = fleet_store::load_shared(self.dirs()).map_err(io)?;
        let removed = super::fleet::prune_order(&mut s, out, cat);
        if !removed.is_empty() {
            fleet_store::save_shared(self.dirs(), &s).map_err(io)?;
        }
        Ok(removed)
    }

    fn fleet_view_of(
        &self,
        f: &Found,
        ch: &Channel,
        cat: Option<&Catalog>,
    ) -> CmdResult<FleetView> {
        let fleet = FleetFile::load(self.dirs()).map_err(io)?;
        let data = self.data_dir(f, ch);
        let profile = self.profile_file(f, ch)?;
        let eff = fleet_store::effective(self.dirs(), &profile);
        let shared = fleet_store::load_shared(self.dirs()).unwrap_or_default();
        let (_, overrides, _) = state::load_overrides(&data).map_err(io)?;
        let settings_file = if eff.scope == fleet_store::Scope::Channel {
            state::Profile::path(&data)
        } else {
            fleet_store::ship_names_path(self.dirs())
        };
        Ok(super::fleet::view(super::fleet::ViewParts {
            channel: &ch.name,
            catalog: cat,
            fleet: &fleet,
            effective: &eff,
            shared: &shared,
            overrides: &overrides,
            fleet_file: path_text(&fleet_store::fleet_path(self.dirs())),
            settings_file: path_text(&settings_file),
        }))
    }

    fn resolve(&self, r: &ChannelRef) -> CmdResult<Found> {
        let f = self.find(&r.install)?;
        f.channel(&r.channel)?;
        Ok(f)
    }
}

impl Backend for RealBackend {
    fn overview(&self) -> CmdResult<Overview> {
        let found = self.installs();
        let installs: Vec<InstallSummary> = found.iter().map(|f| self.install_summary(f)).collect();
        let first_run = !installs.iter().any(|i| i.channels.iter().any(|c| c.set_up));
        let active = installs
            .iter()
            .find(|i| i.saved && i.channels.iter().any(|c| c.set_up))
            .or_else(|| installs.iter().find(|i| i.saved))
            .map(|i| i.id.clone());
        Ok(Overview {
            contract: CONTRACT_VERSION,
            app_version: self.ctx().app_version.clone(),
            first_run,
            default_channel: self.config().default_channel,
            active_install: active,
            installs,
            job: self.mem().job.clone(),
        })
    }

    fn discover_installs(&self, _deep: bool) -> CmdResult<Vec<InstallSummary>> {
        // A scan the user asked for looks again.
        self.forget_installs();
        Ok(self
            .installs()
            .iter()
            .map(|f| self.install_summary(f))
            .collect())
    }

    fn pick_install_folder(&self) -> CmdResult<Option<InstallSummary>> {
        let Some(d) = self.cfg.dialogs.get() else {
            return Ok(None);
        };
        let Some(dir) = d.pick_folder("Choose the Star Citizen install folder") else {
            return Ok(None);
        };
        if self.discover_folder(&dir).is_none() {
            return Err(err(
                ErrorCode::NotFound,
                format!(
                    "No Star Citizen channels (LIVE, PTU, ...) in {}. Pick the StarCitizen folder that holds them, or the Wine prefix.",
                    dir.display()
                ),
            ));
        }
        self.mem().manual.push(dir.clone());
        self.forget_installs();
        let found = self.installs();
        let f = self
            .discover_folder(&dir)
            .and_then(|i| {
                let key = fsutil::canonical_lenient(&i.root);
                found
                    .into_iter()
                    .find(|f| fsutil::canonical_lenient(&f.install.root) == key)
            })
            .ok_or_else(|| internal("picked install vanished"))?;
        Ok(Some(self.install_summary(&f)))
    }

    fn plan_setup(&self, req: SetupRequest) -> CmdResult<SetupPlan> {
        let mut f = self.find(&req.install)?;
        let mut channels = Vec::new();
        let mut warnings = Vec::new();
        let wanted: Vec<&ChannelConsent> = req.channels.iter().filter(|c| c.consent).collect();
        if !wanted.is_empty() {
            // The dry-run build reads game data into our cache, keyed by the install id.
            self.register(&mut f)?;
        }
        let all = patch::load_patches(self.dirs(), patch::PatchSwitches::default(), None);
        let disabled = if req.fix_known_bugs {
            Vec::new()
        } else {
            convert::builtin_patch_ids(&all)
        };
        let mut eprof =
            starorg_core::enhance::profile::Profile::preset(convert::preset_name(req.preset))
                .map_err(internal)?;
        // The same placement setup writes, so the review counts what apply will do.
        eprof.tags.components.placement =
            convert::placement_name(req.component_tag_placement).into();
        for c in wanted {
            let ch = f.channel(&c.channel)?;
            let (lang, value) = Self::language(ch);
            if lang == Language::Other && !c.switch_language {
                warnings.push(Warning {
                    kind: "language".into(),
                    detail: format!(
                        "{}: the game language is {}; it will be skipped",
                        ch.name,
                        value.as_deref().unwrap_or("not English")
                    ),
                });
                continue;
            }
            let ini = apply::locate_ini(&ch.dir).map_err(internal)?;
            let cfg = usercfg::locate(&ch.dir).ok();
            let s = self.summary(&f, ch);
            // A channel that is already set up keeps its own profile (setup does not touch
            // it), so its counts come from that profile, not from the wizard's preset.
            let keep =
                self.is_set_up(&f, ch) && state::Profile::path(&self.data_dir(&f, ch)).is_file();
            let chosen = (!keep).then_some((
                &eprof,
                patch::PatchSwitches {
                    disabled: &disabled,
                    enabled: &[],
                },
            ));
            let counts = match self.build_table(&f, ch, chosen, true) {
                Ok(t) => t.counts.clone(),
                // Another process is reading: the wizard waits and asks again.
                Err(e) if e.code == ErrorCode::Busy => return Err(e),
                Err(e) => {
                    warnings.push(Warning {
                        kind: "game-data".into(),
                        detail: format!("{}: {}", ch.name, e.message),
                    });
                    convert::zero_counts()
                }
            };
            channels.push(PlannedChannel {
                channel: ch.name.clone(),
                target: path_text(&ini.path),
                target_is_link: ini.is_link,
                link_target: ini.is_link.then(|| path_text(&ini.real)),
                backup_dir: path_text(&backup::backups_dir(&self.data_dir(&f, ch))),
                user_cfg_line: (lang != Language::English).then(|| usercfg::OUR_LINE.to_string()),
                user_cfg_path: cfg.as_ref().map(|c| path_text(&c.path)),
                replaces_tool: match &s.status {
                    ApplyState::ChangedByAnotherTool { tool } => {
                        Some(tool.clone().unwrap_or_else(|| "another tool".into()))
                    }
                    _ => None,
                },
                counts,
            });
        }
        Ok(SetupPlan {
            install: req.install,
            channels,
            warnings,
        })
    }

    fn setup(&self, req: SetupRequest) -> CmdResult<SetupResult> {
        let mut f = self.find(&req.install)?;
        for c in req.channels.iter().filter(|c| c.consent) {
            let ch = f.channel(&c.channel)?;
            let (lang, value) = Self::language(ch);
            if lang == Language::Other && !c.switch_language {
                let mut e = err(
                    ErrorCode::NeedsDecision,
                    format!(
                        "{}: the game language is not English. Choose whether to switch it.",
                        ch.name
                    ),
                );
                e.detail = value;
                return Err(e);
            }
        }
        let id = self.register(&mut f)?;
        let all = patch::load_patches(self.dirs(), patch::PatchSwitches::default(), None);
        let mut set_up = Vec::new();
        let mut skipped = Vec::new();
        for c in &req.channels {
            let ch = f.channel(&c.channel)?;
            if !c.consent {
                skipped.push(ch.name.clone());
                continue;
            }
            let data = self.dirs().channel_dir(&id, &ch.name);
            let mut st = ChannelState::load(&data).map_err(io)?;
            let had_consent = st.consent;
            st.consent = true;
            if !had_consent || st.setup_time.is_none() {
                st.setup_time = Some(now());
            }
            st.switch_language = c.switch_language;
            let l = self.profile_lock(&f, ch);
            let _held = l.lock().unwrap_or_else(|e| e.into_inner());
            // Running setup again (Settings, "Set up PTU") must not wipe a channel's
            // settings: an existing profile.toml is kept as it is.
            if state::Profile::path(&data).is_file() {
                st.save(&data).map_err(io)?;
                set_up.push(ch.name.clone());
                continue;
            }
            let mut prof = state::Profile::preset(convert::preset_name(req.preset))
                .ok_or_else(|| internal("unknown preset"))?;
            if !req.fix_known_bugs || req.component_tag_placement != TagPlacement::Prefix {
                let mut p = convert::profile_of(&prof)?;
                p.tags.components.placement = req.component_tag_placement;
                if !req.fix_known_bugs {
                    p.patches_disabled = convert::builtin_patch_ids(&all);
                }
                convert::store_profile(&mut prof, &p)?;
            }
            st.save(&data).map_err(io)?;
            prof.save(&data).map_err(io)?;
            set_up.push(ch.name.clone());
        }
        let writes = self.config_lock();
        let mut cfg = Config::load(self.dirs()).unwrap_or_default();
        if cfg.default_channel.is_none()
            && let Some(first) = set_up.first()
        {
            cfg.default_channel = Some(first.clone());
            cfg.save(self.dirs()).map_err(io)?;
        }
        drop(writes);
        self.forget_installs();
        // Published game data is not built yet (plan_setup warns); nothing is stored for it.
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "Set up {} (skipped: {})",
                if set_up.is_empty() {
                    "nothing".into()
                } else {
                    set_up.join(", ")
                },
                if skipped.is_empty() {
                    "none".into()
                } else {
                    skipped.join(", ")
                }
            ),
        );
        Ok(SetupResult {
            install: id,
            set_up,
            skipped,
        })
    }

    fn channel_status(&self, req: ChannelRef) -> CmdResult<ChannelSummary> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        // "On the next run of any command for that channel" (spec 7.1, journal).
        let t = Target::new(&f.install, f.id.clone(), ch);
        if let Some(Ok(Some(m))) = apply::recover_if_idle(self.ctx(), &t) {
            self.log(LogLevel::Warn, Some(JobKind::Apply), Some(&ch.name), &m);
        }
        Ok(self.summary(&f, ch))
    }

    fn apply(&self, req: ApplyRequest, progress: Progress<'_>) -> CmdResult<ApplyReport> {
        let mut f = self.resolve(&req.target)?;
        let name = req.target.channel.clone();
        let mut job = self.job_start(JobKind::Apply, Some(&name), 3, "Checking the channel");
        progress(job.clone());
        let id = match self.register(&mut f) {
            Ok(id) => id,
            Err(e) => {
                self.job_end(job, JobPhase::Failed, &e.message, Some(progress));
                return Err(e);
            }
        };
        let ch = f.channel(&name)?;
        let src = match self.cfg.source.source(self.dirs()) {
            Ok(s) => s,
            Err(e) => {
                self.job_end(job, JobPhase::Failed, &e, Some(progress));
                return Err(internal(e));
            }
        };
        self.job_step(
            &mut job,
            2,
            if req.dry_run {
                "Reading game data and building (dry run)"
            } else {
                "Reading game data, building and writing"
            },
            Some(progress),
        );
        let t = Target::new(&f.install, Some(id.clone()), ch);
        let opts = ApplyOpts {
            dry_run: req.dry_run,
            obtain: self.obtain_provider(&f, true),
            ..ApplyOpts::default()
        };
        let r = {
            // Waits for a read the wizard or a screen started, then finds it in the cache.
            let _reading = self.reads.lock().unwrap_or_else(|e| e.into_inner());
            apply::apply(self.ctx(), &t, &opts, src.as_ref())
        };
        if let Some(o) = &r.obtain {
            self.log(
                LogLevel::Info,
                Some(JobKind::Apply),
                Some(&name),
                &format!(
                    "{name}: where to get: sources for {} items in {:.1} s",
                    o.items,
                    o.ms as f64 / 1000.0
                ),
            );
            // Why some lines are missing (the NPC loadouts not read yet): a note, not a
            // warning.
            for n in &o.notes {
                self.log(
                    LogLevel::Info,
                    Some(JobKind::Apply),
                    Some(&name),
                    &format!("{name}: where to get: {n}"),
                );
            }
        }
        let data = t.data_dir(self.dirs());
        let out = convert::report(&r, Some(&backup::backups_dir(&data)));
        if out.result == ApplyResult::Applied
            && let Ok(Some(a)) =
                fsutil::read_json::<apply::Applied>(&data.join(state::APPLIED_JSON))
        {
            let last = LastApply {
                time: a.time,
                result: out.result,
                changed: out.counts.changed,
                warnings: out.warnings.len() as u32,
                dropped: out.counts.dropped,
                duration_ms: out.duration_ms,
            };
            let _ = fsutil::write_json(&data.join(LAST_APPLY_JSON), &last);
        }
        self.forget_tables(&f, ch);
        let level = match out.result {
            ApplyResult::Failed => LogLevel::Error,
            ApplyResult::Skipped | ApplyResult::NeedsDecision | ApplyResult::NeedsSetup => {
                LogLevel::Warn
            }
            _ if !out.warnings.is_empty() => LogLevel::Warn,
            _ => LogLevel::Info,
        };
        let mut msg = format!("{}: {}", name, kebab(&out.result));
        if let Some(why) = &out.reason {
            msg.push_str(&format!(" ({why})"));
        }
        // A warning row must say what the warning is, not only "applied" (Activity list).
        if let Some(w) = out.warnings.first() {
            let n = out.warnings.len();
            msg.push_str(&format!(
                " with {n} warning{}: {}",
                if n == 1 { "" } else { "s" },
                w.detail
            ));
            if n > 1 {
                msg.push_str(&format!(" (+{} more)", n - 1));
            }
        }
        self.log(level, Some(JobKind::Apply), Some(&name), &msg);
        if let Some(why) = req.auto {
            // Its own line, with no job: the Backups timeline reads the apply line above.
            self.log(
                level,
                None,
                Some(&name),
                &why.activity(&name, out.result, out.reason.as_deref()),
            );
        }
        let phase = if out.result == ApplyResult::Failed {
            JobPhase::Failed
        } else {
            JobPhase::Done
        };
        self.job_end(job, phase, &msg, Some(progress));
        Ok(out)
    }

    fn remove_changes(&self, req: RemoveRequest) -> CmdResult<ApplyReport> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let job = self.job_start(JobKind::Remove, Some(&ch.name), 1, "Removing changes");
        let t = Target::new(&f.install, f.id.clone(), ch);
        let r = apply::remove(self.ctx(), &t, req.allow_foreign);
        let out = convert::report(&r, Some(&backup::backups_dir(&t.data_dir(self.dirs()))));
        self.forget_tables(&f, ch);
        self.log(
            if out.result == ApplyResult::Failed {
                LogLevel::Error
            } else {
                LogLevel::Info
            },
            Some(JobKind::Remove),
            Some(&ch.name),
            &format!("{}: {}", ch.name, kebab(&out.result)),
        );
        let phase = if out.result == ApplyResult::Failed {
            JobPhase::Failed
        } else {
            JobPhase::Done
        };
        self.job_end(job, phase, kebab(&out.result).as_str(), None);
        Ok(out)
    }

    fn undo_last_apply(&self, req: ChannelRef) -> CmdResult<ApplyReport> {
        let list = self.list_backups(req.clone())?;
        match list.offers.undo_last_apply {
            Some(b) => self.restore_backup(RestoreRequest {
                target: req,
                backup: b,
                allow_build_mismatch: false,
            }),
            None => {
                let f = self.resolve(&req)?;
                let ch = f.channel(&req.channel)?;
                Ok(convert::plain_report(
                    &ch.name,
                    convert::build(ch.build.as_ref()),
                    ApplyResult::NothingToDo,
                    "no earlier apply of this build to go back to",
                ))
            }
        }
    }

    fn restore_backup(&self, req: RestoreRequest) -> CmdResult<ApplyReport> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let job = self.job_start(JobKind::Restore, Some(&ch.name), 1, "Restoring a backup");
        let t = Target::new(&f.install, f.id.clone(), ch);
        let r = apply::restore(self.ctx(), &t, &req.backup, req.allow_build_mismatch);
        let out = convert::report(&r, Some(&backup::backups_dir(&t.data_dir(self.dirs()))));
        self.forget_tables(&f, ch);
        self.log(
            if out.result == ApplyResult::Failed {
                LogLevel::Error
            } else {
                LogLevel::Info
            },
            Some(JobKind::Restore),
            Some(&ch.name),
            &format!("{}: {} {}", ch.name, kebab(&out.result), req.backup),
        );
        let phase = if out.result == ApplyResult::Failed {
            JobPhase::Failed
        } else {
            JobPhase::Done
        };
        self.job_end(job, phase, kebab(&out.result).as_str(), None);
        Ok(out)
    }

    fn list_backups(&self, req: ChannelRef) -> CmdResult<BackupList> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        Ok(self.backup_list(&f, ch))
    }

    fn backup_now(&self, req: ChannelRef) -> CmdResult<BackupView> {
        let mut f = self.resolve(&req)?;
        let id = self.register(&mut f)?;
        let ch = f.channel(&req.channel)?;
        let _l = self.channel_lock(&id, ch)?;
        let data = self.data_dir(&f, ch);
        let ini = apply::locate_ini(&ch.dir).map_err(internal)?;
        let bytes = if ini.exists {
            Some(std::fs::read(&ini.real).map_err(io)?)
        } else {
            None
        };
        let outputs = Outputs::load(self.dirs()).map_err(io)?;
        let (origin, tool) = match &bytes {
            Some(b) if !outputs.contains(&fsutil::sha256_hex(b)) => {
                (backup::FileOrigin::Foreign, apply::foreign_tool(b, &ch.dir))
            }
            Some(_) => (backup::FileOrigin::Ours, None),
            None => (backup::FileOrigin::None, None),
        };
        let cur = backup::Current {
            real_path: &ini.real,
            bytes: bytes.as_deref(),
            origin,
            foreign_tool: tool,
        };
        let made = backup::create(
            &data,
            backup::Reason::Manual,
            &self.ctx().app_version,
            ch.build.as_ref(),
            &cur,
        )
        .map_err(io)?;
        self.sizes_changed();
        let b = match made {
            Some(b) => b,
            // Same bytes as the newest backup: that one is the backup.
            None => backup::list(&data)
                .pop()
                .ok_or_else(|| internal("no backup made"))?,
        };
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            &format!("Backed up {} ({})", ch.name, b.id),
        );
        Ok(convert::backup_view(&b))
    }

    fn delete_backup(&self, req: BackupRef) -> CmdResult<BackupList> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let id =
            f.id.clone()
                .ok_or_else(|| err(ErrorCode::NotFound, "no backups for this install"))?;
        let _l = self.channel_lock(&id, ch)?;
        let data = self.data_dir(&f, ch);
        let b = backup::find(&data, &req.backup).ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                format!("backup {} not found", req.backup),
            )
        })?;
        if b.pinned() {
            return Err(err(
                ErrorCode::Invalid,
                "The file from before StarOrg Codex is kept; it cannot be deleted.",
            ));
        }
        let gone = std::fs::remove_dir_all(&b.dir);
        self.sizes_changed();
        gone.map_err(io)?;
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            &format!("Deleted backup {}", req.backup),
        );
        Ok(self.backup_list(&f, ch))
    }

    fn cancel_job(&self, job: String) -> CmdResult<()> {
        if let Some(r) = self.dev_cancel(&job) {
            return r;
        }
        if let Some(r) = self.asset_cancel(&job) {
            return r;
        }
        let running = self.mem().job.as_ref().is_some_and(|j| j.job == job);
        if !running {
            return Err(err(ErrorCode::NotFound, format!("no running job {job}")));
        }
        Err(err(
            ErrorCode::Invalid,
            "This job cannot be cancelled; it stops by itself before writing if anything is wrong.",
        ))
    }

    fn note_auto_apply(&self, req: AutoApplyNote) -> CmdResult<()> {
        let f = self.resolve(&req.target)?;
        let name = f.channel(&req.target.channel)?.name.clone();
        let level = match req.kind {
            AutoApplyNoteKind::NothingToApply => LogLevel::Info,
            AutoApplyNoteKind::AnotherTool => LogLevel::Warn,
        };
        self.log(level, None, Some(&name), &req.trigger.note(&name, req.kind));
        Ok(())
    }

    fn build_preview(&self, req: PreviewRequest) -> CmdResult<Vec<PreviewItem>> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let profile = match (&req.profile, req.preset) {
            (Some(p), _) => Some(p.clone()),
            (None, Some(pre)) => Some(convert::setup_preset(pre, req.component_tag_placement)),
            (None, None) => None,
        };
        let eprof = profile.as_ref().map(convert::profile_from);
        let (disabled, enabled) = profile
            .as_ref()
            .map(|p| (p.patches_disabled.clone(), p.patches_enabled.clone()))
            .unwrap_or_default();
        let sw = patch::PatchSwitches {
            disabled: &disabled,
            enabled: &enabled,
        };
        let tbl = match self.build_table(&f, ch, eprof.as_ref().map(|p| (p, sw)), false) {
            Ok(t) => t,
            // No game data read yet: nothing to show (the wizard reads it at review).
            Err(e) if e.code == ErrorCode::NotFound || e.code == ErrorCode::NeedsDecision => {
                return Ok(Vec::new());
            }
            Err(e) => return Err(e),
        };
        Ok(diag::preview(&tbl))
    }

    fn read_game_data(&self, req: ReadGameDataRequest) -> CmdResult<ChannelSummary> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let job = self.job_start(JobKind::Extract, Some(&ch.name), 6, "Reading game data");
        let r = (|| {
            let d = self.loaded(&f, ch, true)?;
            // Where to get: extract its datasets whatever the saved profile says, so the
            // preview of an unsaved "obtain on" has them too. A failure is only a warning.
            let mut job = job.clone();
            self.job_step(&mut job, 2, "Reading Where to get data", None);
            let mut sources = self.dataset_sources(&f, &ch.name);
            let prof = starorg_core::enhance::profile::Profile {
                obtain: true,
                paint_ships: true,
                law: true,
                consumables: true,
                containers: true,
                ..Default::default()
            };
            let provider = self.obtain_provider(&f, true);
            let (_, warnings, _) =
                apply::obtain_hints(&d.game_data, &prof, provider.as_ref(), &ch.name);
            if let Some(w) = warnings.first() {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Extract),
                    Some(&ch.name),
                    &format!("{}: {}", ch.name, w.detail),
                );
            }
            sources = self.log_step_sources(&f, &ch.name, "Where to get data", sources);
            // Shops: the ship items item-tags lacks (ship-components), so the Shops screen
            // links ship guns, missiles and components. Same worker and memory limit as the
            // Where to get datasets; a failure is only a warning.
            self.job_step(&mut job, 3, "Reading ship item data for Shops", None);
            if let Err(e) = self.warm_shop_links(&f, &ch.name) {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Extract),
                    Some(&ch.name),
                    &format!("{}: shop item links: {e}", ch.name),
                );
            }
            sources = self.log_step_sources(&f, &ch.name, "Ship item data", sources);
            // Mining: rock physics (game-mining) and mining laser power (game-weapons) for
            // the Commodities screen's Mining tab. A failure is only a warning: the tab then
            // says those numbers are not known.
            self.job_step(&mut job, 4, "Reading mining data", None);
            if let Err(e) = self.warm_mining(&f, &ch.name) {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Extract),
                    Some(&ch.name),
                    &format!("{}: mining data: {e}", ch.name),
                );
            }
            sources = self.log_step_sources(&f, &ch.name, "Mining data", sources);
            // The star map, for the places open contracts name. A failure is only a warning:
            // contracts then link to no place.
            if let Err(e) = self.warm_starmap(&f, &ch.name) {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Extract),
                    Some(&ch.name),
                    &format!("{}: star map: {e}", ch.name),
                );
            }
            sources = self.log_step_sources(&f, &ch.name, "Star map", sources);
            // The cockpit's quantum floors come from game-bodies, the contracts' places from
            // game-starmap, both read just now.
            self.telemetry_game_data_refresh();
            // NPC gear: what each NPC type can spawn wearing (game-npc-loadouts), for the Loot
            // screen's worn-gear rows. A failure is only a warning: the screen then says the
            // worn gear is not read yet.
            self.job_step(&mut job, 5, "Reading NPC gear data", None);
            if let Err(e) = self.warm_npc_gear(&f, &ch.name) {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Extract),
                    Some(&ch.name),
                    &format!("{}: NPC gear data: {e}", ch.name),
                );
            }
            sources = self.log_step_sources(&f, &ch.name, "NPC gear data", sources);
            // Wikelo: the trades, blueprints, item names and strings of the Wikelo screen. A
            // failure is only a warning: the screen then says its data is not read.
            self.job_step(&mut job, 6, "Reading Wikelo data", None);
            if let Err(e) = self.warm_wikelo(&f, &ch.name) {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Extract),
                    Some(&ch.name),
                    &format!("{}: Wikelo data: {e}", ch.name),
                );
            }
            self.log_step_sources(&f, &ch.name, "Wikelo data", sources);
            Ok::<_, AppError>(())
        })();
        match &r {
            Ok(()) => {
                let msg = format!("Read the game data of {}", ch.name);
                self.log(LogLevel::Info, Some(JobKind::Extract), Some(&ch.name), &msg);
                self.job_end(job, JobPhase::Done, &msg, None);
            }
            Err(e) => self.job_end(job, JobPhase::Failed, &e.message, None),
        }
        r?;
        Ok(self.summary(&f, ch))
    }

    fn profile_schema(&self) -> CmdResult<ProfileSchema> {
        Ok(schema::profile_schema())
    }

    fn obtain_status(&self) -> CmdResult<ObtainStatus> {
        // The folder `starorg_mcp::config_for` gives the Sources card's tools.
        Ok(self.obtain_status_now())
    }

    fn uex_token_status(&self) -> CmdResult<UexTokenStatus> {
        Ok(self.uex_token_view())
    }

    fn set_uex_token(&self, req: UexTokenRequest) -> CmdResult<UexTokenStatus> {
        self.save_uex_token(req)
    }

    fn fetch_uex(&self) -> CmdResult<ObtainStatus> {
        self.run_fetch_uex()
    }

    fn dumpers_status(&self) -> CmdResult<DumpersStatus> {
        Ok(self.dumpers_view())
    }

    fn set_dumpers_key(&self, req: DumpersKeyRequest) -> CmdResult<DumpersStatus> {
        self.save_dumpers_key(req)
    }

    fn dumpers_sync(&self) -> CmdResult<DumpersSyncReport> {
        self.dumpers_sync_impl()
    }

    fn loot_list(&self, req: LootListRequest) -> CmdResult<LootList> {
        Ok(self.loot_list_of(req))
    }

    fn loot_detail(&self, req: LootDetailRequest) -> CmdResult<LootDetail> {
        Ok(self.loot_detail_of(req))
    }

    fn wikelo_list(&self, req: WikeloListRequest) -> CmdResult<WikeloList> {
        Ok(match self.loot_tools(req.target.as_ref()) {
            Some((tools, ch)) => tools.wikelo_list(Some(&ch)),
            None => starorg_mcp::wikelo::missing_list(),
        })
    }

    fn wikelo_detail(&self, req: WikeloDetailRequest) -> CmdResult<WikeloDetail> {
        Ok(match self.loot_tools(req.target.as_ref()) {
            Some((tools, ch)) => tools.wikelo_detail(Some(&ch), &req.id),
            None => starorg_mcp::wikelo::missing_detail(),
        })
    }

    fn blueprint_materials(&self, req: BlueprintMaterialsRequest) -> CmdResult<BlueprintMaterials> {
        Ok(match self.loot_tools(req.target.as_ref()) {
            Some((tools, ch)) => tools.plan_materials(Some(&ch), &req.keys),
            None => starorg_mcp::wikelo::missing_plan_materials(),
        })
    }

    fn shop_inventory(&self, req: ShopInventoryRequest) -> CmdResult<ShopDirectory> {
        Ok(self.shop_directory(req))
    }

    fn shop_items(&self, req: ShopItemsRequest) -> CmdResult<ShopItems> {
        Ok(self.shop_items_of(req))
    }

    fn shop_item_search(&self, req: ShopItemSearchRequest) -> CmdResult<ShopItemSearch> {
        Ok(self.shop_item_search_of(req))
    }

    fn commodity_list(&self, req: CommodityListRequest) -> CmdResult<CommodityDirectory> {
        Ok(self.commodity_list_of(req))
    }

    fn commodity_detail(&self, req: CommodityDetailRequest) -> CmdResult<CommodityInfo> {
        Ok(self.commodity_detail_of(req))
    }

    fn mining_list(&self, req: MiningListRequest) -> CmdResult<MiningDirectory> {
        Ok(self.mining_list_of(req))
    }

    fn mining_detail(&self, req: MiningDetailRequest) -> CmdResult<MiningInfo> {
        Ok(self.mining_detail_of(req))
    }

    fn mining_scan(&self, req: MiningScanRequest) -> CmdResult<MiningScan> {
        Ok(self.mining_scan_of(req))
    }

    fn get_profile(&self, req: ChannelRef) -> CmdResult<Profile> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        convert::profile_of(&self.profile_file(&f, ch)?)
    }

    fn preset_profile(&self, preset: Preset) -> CmdResult<Profile> {
        Ok(convert::preset(preset))
    }

    fn save_profile(&self, req: SaveProfileRequest) -> CmdResult<Profile> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        check_profile(&req.profile)?;
        // The binding commands change `[devices]` of the same file under this lock.
        let lock = self.profile_lock(&f, ch);
        let _locked = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut file = self.profile_file_held(&f, ch)?;
        convert::store_profile(&mut file, &req.profile)?;
        file.save(&self.data_dir(&f, ch)).map_err(io)?;
        self.forget_tables(&f, ch);
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            &format!("Saved the {} profile", ch.name),
        );
        convert::profile_of(&file)
    }

    fn copy_profile(&self, req: CopyProfileRequest) -> CmdResult<Profile> {
        let from = self.get_profile(req.from.clone())?;
        self.save_profile(SaveProfileRequest {
            target: req.to,
            profile: from,
        })
    }

    fn query_strings(&self, req: StringsQuery) -> CmdResult<StringsPage> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let tbl = self.build_table(&f, ch, None, false)?;
        let d = self.loaded(&f, ch, false)?;
        let meta = d.group_meta();
        // Every page of one query shares its filtered, sorted rows: later pages only slice.
        let key = strings_query::cache_key(&req);
        let hit = self.mem().strings.get(&tbl, &key);
        let prepared = match hit {
            Some(p) => p,
            None => {
                let search = (!req.search.is_empty()).then(|| tbl.search_text());
                let p = Arc::new(strings_query::prepare(&tbl.rows, search, &req, meta));
                self.mem().strings.put(&tbl, key, p.clone());
                p
            }
        };
        Ok(strings_query::page(
            &prepared,
            &tbl.rows,
            tbl.rows.len() as u32,
            &req,
            meta.state,
        ))
    }

    fn read_string_groups(&self, req: ChannelRef) -> CmdResult<GroupState> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        let d = self.loaded(&f, ch, false)?;
        if d.groups.exact {
            return Ok(GroupState::Exact);
        }
        let t = Target::new(&f.install, f.id.clone(), ch);
        let src = self.cfg.source.source(self.dirs()).map_err(internal)?;
        let mut w = Vec::new();
        let _reading = self.reads.lock().unwrap_or_else(|e| e.into_inner());
        let l = apply::reload_channel(self.ctx(), &t, src.as_ref(), &Budget::unlimited(), &mut w)
            .map_err(|e| {
            let code = if e.contains("another extraction") {
                ErrorCode::Busy
            } else {
                ErrorCode::Internal
            };
            err(code, format!("reading game data: {e}"))
        })?;
        let fresh = Arc::new(LoadedData::new(d.key.clone(), l));
        let state = fresh.group_meta().state;
        let slot = (f.id.clone().unwrap_or_default(), ch.name.clone());
        let mut m = self.mem();
        m.data.insert(slot.clone(), fresh);
        m.tables.remove(&slot);
        m.table_stamps.remove(&slot);
        m.previews.retain(|(s, _, _)| *s != slot);
        Ok(state)
    }

    fn string_detail(&self, req: KeyRequest) -> CmdResult<StringDetail> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let tbl = self.build_table(&f, ch, None, false)?;
        let (i, _) = tbl
            .row(&req.key)
            .ok_or_else(|| err(ErrorCode::NotFound, format!("no key {}", req.key)))?;
        Ok(tbl.detail(i, Self::override_of(&self.data_dir(&f, ch), &req.key)))
    }

    fn set_override(&self, req: OverrideRequest) -> CmdResult<OverrideResult> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        let d = self.loaded(&f, ch, false)?;
        let Some(stock) = d.stock.value(&req.key) else {
            return Ok(OverrideResult {
                accepted: false,
                rule: None,
                message: Some(format!(
                    "{} is not a key of this build (or it is spelled twice in the stock file).",
                    req.key
                )),
                detail: None,
            });
        };
        if req.value.contains(['\r', '\n']) {
            return Ok(OverrideResult {
                accepted: false,
                rule: Some(OverrideRule::ControlCharacter),
                message: Some("Use \\n for a new line.".into()),
                detail: None,
            });
        }
        if req.value != stock
            && let Err(rule) = validate::check_value(stock, &req.value, validate::Op::Override, &[])
        {
            let r = OverrideRule::ALL
                .iter()
                .copied()
                .find(|x| kebab(x) == rule.name());
            return Ok(OverrideResult {
                accepted: false,
                rule: r,
                message: Some(format!("Refused: {}", rule.name())),
                detail: None,
            });
        }
        let key = d
            .stock
            .find(&req.key)
            .ok()
            .and_then(|l| d.stock.key_at(l))
            .unwrap_or(&req.key)
            .to_string();
        let data = self.data_dir(&f, ch);
        Self::write_override(&data, &key, Some(&req.value))?;
        self.forget_tables(&f, ch);
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            &format!("Override set for {key}"),
        );
        let detail = self.string_detail(KeyRequest {
            target: req.target,
            key,
        })?;
        Ok(OverrideResult {
            accepted: true,
            rule: None,
            message: None,
            detail: Some(detail),
        })
    }

    fn reset_override(&self, req: KeyRequest) -> CmdResult<StringDetail> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let data = self.data_dir(&f, ch);
        let existing = state::parse_overrides(&Self::overrides_text(&data)?)
            .0
            .into_iter()
            .filter(|o| o.key.eq_ignore_ascii_case(&req.key))
            .map(|o| o.key)
            .collect::<Vec<_>>();
        for k in existing {
            Self::write_override(&data, &k, None)?;
        }
        self.forget_tables(&f, ch);
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            &format!("Override reset for {}", req.key),
        );
        self.string_detail(req)
    }

    fn list_overrides(&self, req: ChannelRef) -> CmdResult<Vec<OverrideEntry>> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        let data = self.data_dir(&f, ch);
        let stock = self.loaded(&f, ch, false).ok();
        Ok(state::parse_overrides(&Self::overrides_text(&data)?)
            .0
            .into_iter()
            .map(|o| OverrideEntry {
                original: stock
                    .as_ref()
                    .and_then(|d| d.stock.value(&o.key).map(str::to_string))
                    .unwrap_or_default(),
                key: o.key,
                value: o.value,
            })
            .collect())
    }

    fn list_patches(&self, req: ChannelRef) -> CmdResult<Vec<PatchView>> {
        self.patch_views(&req, false)
    }

    fn patch_states(&self, req: ChannelRef) -> CmdResult<Vec<PatchView>> {
        self.patch_views(&req, true)
    }

    fn set_patch_enabled(&self, req: PatchToggle) -> CmdResult<PatchView> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        let mut p = self.get_profile(req.target.clone())?;
        // An unknown id is refused before anything is saved.
        let set = patch::load_patches(
            self.dirs(),
            patch::PatchSwitches {
                disabled: &p.patches_disabled,
                enabled: &p.patches_enabled,
            },
            ch.build.as_ref(),
        );
        let Some(lp) = set.patches.iter().find(|x| x.qid == req.id) else {
            return Err(err(
                ErrorCode::NotFound,
                format!("no patch {} for {}", req.id, ch.name),
            ));
        };
        match &req.option {
            Some(o) => {
                let Some(opt) = lp.file.options.iter().find(|x| &x.id == o) else {
                    return Err(err(
                        ErrorCode::NotFound,
                        format!("patch {} has no option {o}", req.id),
                    ));
                };
                switch_option(&mut p, lp, opt, req.enabled);
            }
            None => switch_patch(&mut p, lp, req.enabled),
        }
        self.save_profile(SaveProfileRequest {
            target: req.target.clone(),
            profile: p,
        })?;
        self.patch_states(req.target)?
            .into_iter()
            .find(|v| v.id == req.id)
            .ok_or_else(|| {
                err(
                    ErrorCode::NotFound,
                    format!("no patch {} for {}", req.id, ch.name),
                )
            })
    }

    fn patch_detail(&self, req: PatchRef) -> CmdResult<PatchDetail> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let prof = self.profile_file(&f, ch)?;
        let set = patch::load_patches(
            self.dirs(),
            patch::PatchSwitches {
                disabled: &prof.disabled_patches(),
                enabled: &prof.enabled_patches(),
            },
            ch.build.as_ref(),
        );
        let p = set
            .patches
            .iter()
            .find(|p| p.qid == req.id)
            .ok_or_else(|| err(ErrorCode::NotFound, format!("no patch {}", req.id)))?;
        let tbl = self.build_table(&f, ch, None, false).ok();
        Ok(diag::patch_detail(p, tbl.as_deref()))
    }

    fn add_user_patch(&self, req: NewPatch) -> CmdResult<PatchView> {
        if req.title.trim().is_empty() || req.key.trim().is_empty() {
            return Err(err(ErrorCode::Invalid, "A patch needs a title and a key."));
        }
        if req.op == LocOp::Replace && req.find.as_deref().unwrap_or("").is_empty() {
            return Err(err(ErrorCode::Invalid, "Replace needs the text to find."));
        }
        let slug: String = req
            .title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let id = user_patch_id(&req.title, &slug);
        let path = patch::user_patch_path(self.dirs(), &id);
        let set = patch::load_patches(self.dirs(), patch::PatchSwitches::default(), None);
        if path.exists() || set.patches.iter().any(|p| p.qid == id) {
            return Err(err(
                ErrorCode::Invalid,
                format!("A patch with the id {id} exists. Pick another title."),
            ));
        }
        let text = diag::patch_toml(&id, &req);
        let name = format!("{id}.patch.toml");
        patch::parse_patch(&name, &text)
            .map_err(|e| err(ErrorCode::Invalid, format!("patch refused: {e}")))?;
        std::fs::create_dir_all(self.dirs().user_patches()).map_err(io)?;
        fsutil::write_atomic(&path, text.as_bytes()).map_err(io)?;
        self.log(
            LogLevel::Info,
            None,
            Some(&req.target.channel),
            &format!("Added patch {}", req.title.trim()),
        );
        self.patch_states(req.target)?
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| internal("the new patch was not loaded"))
    }

    fn import_user_patch(&self, req: ChannelRef) -> CmdResult<PatchView> {
        let d = self
            .cfg
            .dialogs
            .get()
            .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
        let file = d
            .pick_file("Import a patch file (.patch.toml)", PATCH_FILTER)
            .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
        let bytes = fsutil::read_limited(&file, patch::PATCH_LIMIT)
            .map_err(io)?
            .ok_or_else(|| err(ErrorCode::NotFound, format!("{} not found", file.display())))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| err(ErrorCode::Invalid, "the patch file is not UTF-8"))?;
        let p = patch::parse_patch("import.patch.toml", &text)
            .map_err(|e| err(ErrorCode::Invalid, format!("patch refused: {e}")))?;
        if patch::load_patches(self.dirs(), patch::PatchSwitches::default(), None)
            .patches
            .iter()
            .any(|x| x.qid == p.id)
        {
            return Err(err(
                ErrorCode::Invalid,
                format!("A patch with the id {} exists already.", p.id),
            ));
        }
        std::fs::create_dir_all(self.dirs().user_patches()).map_err(io)?;
        fsutil::write_atomic(&patch::user_patch_path(self.dirs(), &p.id), text.as_bytes())
            .map_err(io)?;
        self.log(
            LogLevel::Info,
            None,
            Some(&req.channel),
            &format!("Imported patch {}", p.id),
        );
        self.patch_states(req)?
            .into_iter()
            .find(|v| v.id == p.id)
            .ok_or_else(|| internal("the imported patch was not loaded"))
    }

    fn export_user_patch(&self, req: PatchRef) -> CmdResult<PatchExport> {
        let set = patch::load_patches(self.dirs(), patch::PatchSwitches::default(), None);
        let p = set
            .patches
            .iter()
            .find(|p| p.qid == req.id)
            .ok_or_else(|| err(ErrorCode::NotFound, format!("no patch {}", req.id)))?;
        let path = match &p.origin {
            patch::PatchOrigin::User { path } => path,
            patch::PatchOrigin::Repo { .. } => return Err(repo_patch_refused()),
            patch::PatchOrigin::Builtin => {
                return Err(err(
                    ErrorCode::Invalid,
                    "Built-in patches ship with the app; only your own patches can be exported.",
                ));
            }
        };
        let text = std::fs::read_to_string(path).map_err(io)?;
        let file_name = format!("{}.patch.toml", p.file.id);
        if let Some(d) = self.cfg.dialogs.get()
            && let Some(to) = d.save_file("Export patch", &file_name, PATCH_FILTER)
        {
            fsutil::write_atomic(&to, text.as_bytes()).map_err(io)?;
            self.log(
                LogLevel::Info,
                None,
                Some(&req.target.channel),
                &format!("Exported patch {} to {}", p.file.id, to.display()),
            );
        }
        Ok(PatchExport { file_name, text })
    }

    fn delete_user_patch(&self, req: PatchRef) -> CmdResult<Vec<PatchView>> {
        let set = patch::load_patches(self.dirs(), patch::PatchSwitches::default(), None);
        let p = set
            .patches
            .iter()
            .find(|p| p.qid == req.id)
            .ok_or_else(|| err(ErrorCode::NotFound, format!("no patch {}", req.id)))?;
        let path = match &p.origin {
            patch::PatchOrigin::User { path } => path,
            patch::PatchOrigin::Repo { .. } => return Err(repo_patch_refused()),
            patch::PatchOrigin::Builtin => {
                return Err(err(
                    ErrorCode::Invalid,
                    "Built-in patches can be switched off, not deleted.",
                ));
            }
        };
        std::fs::remove_file(path).map_err(io)?;
        self.log(
            LogLevel::Info,
            None,
            Some(&req.target.channel),
            &format!("Deleted patch {}", req.id),
        );
        self.patch_states(req.target)
    }

    fn list_patch_repos(&self) -> CmdResult<PatchReposView> {
        self.patch_repos_view()
    }

    fn set_patch_repo_enabled(&self, req: RepoEnableRequest) -> CmdResult<PatchReposView> {
        self.set_repo_enabled(req)
    }

    fn check_patch_repos(&self, req: RepoCheckRequest) -> CmdResult<PatchReposView> {
        self.check_repos(req)
    }

    fn preview_patch_repo(&self, req: RepoUrlRequest) -> CmdResult<RepoReview> {
        self.preview_repo(req)
    }

    fn cancel_patch_repo_preview(&self, req: RepoKeyRequest) -> CmdResult<()> {
        self.cancel_preview(req)
    }

    fn add_patch_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView> {
        self.add_repo(req)
    }

    fn review_patch_repo(&self, req: RepoKeyRequest) -> CmdResult<RepoReview> {
        self.review_repo(req)
    }

    fn accept_patch_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView> {
        self.accept_repo(req)
    }

    fn remove_patch_repo(&self, req: RepoKeyRequest) -> CmdResult<PatchReposView> {
        self.remove_repo(req)
    }

    fn set_patch_repo_token(&self, req: RepoTokenRequest) -> CmdResult<PatchReposView> {
        self.set_repo_token(req)
    }

    fn test_patch_repo_token(&self, req: RepoTokenRequest) -> CmdResult<String> {
        self.test_repo_token(req)
    }

    fn copy_patch_to_own(&self, req: PatchRef) -> CmdResult<PatchView> {
        self.copy_to_own(req)
    }

    fn activity(&self, limit: u32) -> CmdResult<Vec<LogEntry>> {
        self.mcp_to_log();
        self.store_to_log();
        self.relay_to_log();
        {
            use crate::contract::telemetry::TelemetryBackend;
            self.telemetry_dial_log();
        }
        let m = self.mem();
        Ok(m.log.iter().rev().take(limit as usize).cloned().collect())
    }

    fn get_settings(&self) -> CmdResult<Settings> {
        Ok(self.settings())
    }

    fn developer_mode(&self) -> bool {
        self.app_file().dev.developer_mode
    }

    fn save_settings(&self, req: Settings) -> CmdResult<Settings> {
        if !UI_SCALES.contains(&req.appearance.ui_scale) {
            return Err(err(ErrorCode::Invalid, "Pick one of the interface sizes."));
        }
        let mut a = self.app_file();
        a.appearance = Some(req.appearance.clone());
        // Every network switch is stored as given (check_updates: crate::update;
        // published_dumps: Developer mode's Diff only).
        a.network = Some(req.network.clone());
        a.safe_gpu = req.safe_gpu;
        a.show_older_channels = req.show_older_channels;
        a.auto_apply = req.auto_apply;
        let dev_off = a.dev.developer_mode && !req.advanced.developer_mode;
        let dev_changed = a.dev.developer_mode != req.advanced.developer_mode;
        if dev_changed {
            // Developer tools' exports stop following Developer mode (their migration).
            self.plugin_options
                .freeze(crate::plugins::DEVTOOLS_ID)
                .map_err(|m| err(ErrorCode::Internal, m))?;
        }
        a.dev.developer_mode = req.advanced.developer_mode;
        self.save_app_file(&a)?;
        self.telemetry
            .lan()
            .set_maker_auto(req.appearance.maker_accent == MakerAccent::Auto);
        if dev_changed {
            // A private plugin stops, or may start again. Not waited for: the switch of the
            // Developer tools plugin comes through here on the plugin host's own thread.
            (self.plugins.host().nudger())();
        }
        if dev_off {
            // Off: the explorer's memory is returned at once.
            self.dev.stop();
            self.assets.stop();
        }
        let writes = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        if config::prebuilt_dumps(&cfg) != req.data.prebuilt_dumps {
            config::set_prebuilt_dumps(&mut cfg, req.data.prebuilt_dumps);
            cfg.save(self.dirs()).map_err(io)?;
        }
        let prefs = starorg::prefs_of(&req.starorg);
        let old_env = starorg::contract_env(cfg.sync.environment);
        // Not while signing out: that may ask the network.
        drop(writes);
        // Tokens are per environment: switching signs the old one out (the UI asks first),
        // before the new environment is saved, so a failure leaves the old one chosen. A token
        // the keyring keeps (a failing or locked keyring) is never used again and is logged as
        // a warning by `sign_out`; it never blocks the switch.
        if old_env != req.starorg.environment {
            let _keyring_left = self.sign_out(old_env)?;
        }
        // To the end: `[patch_repos]` too is a load, change and save of the whole file.
        let writes = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        if cfg.default_channel != req.default_channel || cfg.sync != prefs {
            cfg.default_channel = req.default_channel.clone();
            cfg.sync = prefs;
            cfg.save(self.dirs()).map_err(io)?;
        }
        // `[patch_repos]` changes under the patch-repos lock (the default, on, is no key).
        if cfg.patch_repos.download != req.patch_repos.download {
            starorg_core::source::patch_repo::update_config(self.dirs(), |p| {
                p.download = req.patch_repos.download;
                Ok(())
            })
            .map_err(io)?;
        }
        drop(writes);
        Ok(self.settings())
    }

    fn list_characters(&self, req: ChannelRef) -> CmdResult<CharactersView> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        {
            // Scan and memo under one hold: a finder read waiting on it then skips its scan.
            let _one = self.scans_lock();
            self.scan_held(&f, ch);
            if let Some(id) = &f.id {
                self.mem().listed =
                    Some(((id.clone(), ch.name.clone()), std::time::Instant::now()));
            }
        }
        self.characters_view(&f, ch)
    }

    fn set_active_character(&self, req: SetActiveCharacter) -> CmdResult<CharactersView> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        let data = self.data_dir(&f, ch);
        let chars = blueprints::load_characters(&data).unwrap_or_default();
        let who = match req.mode {
            CharacterMode::Auto => "auto".to_string(),
            CharacterMode::Union => "any".to_string(),
            CharacterMode::Manual => req
                .character
                .clone()
                .ok_or_else(|| err(ErrorCode::Invalid, "pick a character"))?,
        };
        let value = match Choice::parse(Some(&who), &chars) {
            Ok(Choice::Auto) => None,
            Ok(Choice::Any) => Some("any".to_string()),
            Ok(Choice::Character(g)) => Some(g),
            Err(e) => return Err(err(ErrorCode::Invalid, e.to_string())),
        };
        // One setting for LIVE and HOTFIX (LIVE's `channel.toml`).
        blueprints::set_active_setting(&data, value).map_err(io)?;
        for d in blueprints::store_data_dirs(&data) {
            apply::forget_one_off_character(&d).map_err(io)?;
        }
        for name in blueprints::store_channels(&ch.name) {
            if let Ok(other) = f.channel(&name) {
                self.forget_tables(&f, other);
            }
        }
        self.characters_view(&f, ch)
    }

    fn owned_blueprints(&self, req: CharacterRequest) -> CmdResult<Vec<OwnedBlueprint>> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        if f.id.is_none() {
            return Ok(Vec::new());
        }
        let data = self.data_dir(&f, ch);
        let set =
            blueprints::load_set(&data, &req.character).map_err(|e| err(ErrorCode::Invalid, e))?;
        let mut out: Vec<OwnedBlueprint> = set
            .listed()
            .into_iter()
            .map(|e| OwnedBlueprint {
                acquired: e.received().map(str::to_string),
                sources: e.sources.iter().map(|s| s.kind.clone()).collect(),
                name: e.name,
                ambiguous: e.ambiguous,
                favorite: e.favorite,
            })
            .collect();
        out.sort_by_key(|b| b.name.to_lowercase());
        Ok(out)
    }

    fn blueprint_finder(&self, req: BlueprintFinderRequest) -> CmdResult<BlueprintFinder> {
        let f = self.find(&req.install)?;
        let names: Vec<String> = f.install.channels.iter().map(|c| c.name.clone()).collect();
        // One channel asked for = the screen's channel; in "All" the one Blueprints lists.
        let single = req.channels.len() == 1;
        let inputs = crate::contract::finder::pick(&names, &req.channels)?
            .into_iter()
            .map(|n| {
                f.channel(n)
                    .map(|ch| self.finder_input(&f, ch, single || self.is_listed(&f, ch)))
            })
            .collect::<CmdResult<Vec<_>>>()?;
        let mut out =
            crate::contract::finder::contract(bp_finder::build(&inputs), &self.first_seen());
        out.added_refreshing = self.first_seen_refreshing();
        Ok(out)
    }

    fn import_smart_citizen(&self, req: ImportRequest) -> CmdResult<ImportReport> {
        let file = match self.reuse_export(&req)? {
            Some(p) => p,
            None => {
                let d = self
                    .cfg
                    .dialogs
                    .get()
                    .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
                // Downloads, or the folder of the last export we imported here.
                let start = self.last_export_dir(&req);
                d.pick_file_in(
                    "Owned-blueprints export (JSON)",
                    JSON_FILTER,
                    start.as_deref(),
                )
                .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?
            }
        };
        if req.dry_run {
            self.mem().last_sc_pick = Some((
                (req.target.install.clone(), req.target.channel.clone()),
                file.clone(),
            ));
        }
        let bytes = fsutil::read_limited(&file, bp_import::EXPORT_LIMIT)
            .map_err(io)?
            .ok_or_else(|| err(ErrorCode::NotFound, format!("{} not found", file.display())))?;
        let export = bp_import::parse_export(&bytes).map_err(|e| err(ErrorCode::Invalid, e))?;
        let mut f = self.resolve(&req.target)?;
        if !req.dry_run {
            self.register(&mut f)?;
        }
        let ch = f.channel(&req.target.channel)?;
        let job = self.job_start(
            JobKind::Import,
            Some(&ch.name),
            1,
            "Reading blueprint names from game data",
        );
        let res = (|| {
            let loaded = self.loaded(&f, ch, true)?;
            let catalog = GameDataCatalog::new(&loaded.game_data, &loaded.stock);
            let data = self.data_dir(&f, ch);
            // Hold the lock from the scan to the write; a dry run writes nothing.
            let _lock = match (&f.id, req.dry_run) {
                (Some(id), false) => Some(self.blueprint_lock(id, ch)?),
                _ => None,
            };
            let mut store = if f.id.is_some() {
                Store::load(&data).map_err(io)?
            } else {
                Store::default()
            };
            if store.wants_known_names() {
                store.known_names = Some(blueprints::catalog::names(&catalog));
            }
            logscan::scan_if(
                self.prefs().import_game_log,
                &ch.dir,
                &data,
                &mut store,
                None,
            );
            let geid = store
                .characters
                .resolve(&req.character)
                .map_err(|e| match e {
                    blueprints::ResolveError::Ambiguous(..) => {
                        err(ErrorCode::NeedsDecision, e.to_string())
                    }
                    _ => err(ErrorCode::NotFound, e.to_string()),
                })?;
            let set = store.set_mut(&data, &geid).map_err(io)?;
            let rep =
                bp_import::merge_with(&export, &catalog as &dyn BlueprintCatalog, set, req.replace);
            if !req.dry_run && !rep.empty_catalog && rep.before_reset.is_none() {
                store.save(&data).map_err(io)?;
                self.after_merge(&ch.name, &store);
                self.mem().last_sc_pick = None;
                let abs = fsutil::canonicalize(&file).unwrap_or_else(|_| file.clone());
                if let Err(e) = bp_import::save_last_import(&data, &abs) {
                    self.log(
                        LogLevel::Warn,
                        Some(JobKind::Import),
                        Some(&ch.name),
                        &format!("could not remember the export for a re-import: {e}"),
                    );
                }
            }
            Ok::<_, AppError>(rep)
        })();
        let rep = match res {
            Ok(r) => r,
            Err(e) => {
                self.job_end(job, JobPhase::Failed, &e.message, None);
                return Err(e);
            }
        };
        self.forget_tables(&f, ch);
        self.log(
            LogLevel::Info,
            Some(JobKind::Import),
            Some(&ch.name),
            &format!(
                "Smart Citizen {}{}: {} new, {} known, {} removed, {} unmatched, {} ambiguous",
                if req.replace { "re-import" } else { "import" },
                if req.dry_run { " (dry run)" } else { "" },
                rep.imported.len(),
                rep.known.len(),
                rep.removed.len(),
                rep.unmatched.len(),
                rep.ambiguous.len()
            ),
        );
        self.job_end(job, JobPhase::Done, "Done", None);
        Ok(ImportReport {
            file: file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            exported_at: rep.exported_at,
            dry_run: req.dry_run,
            total: rep.total as u32,
            not_completed: rep.not_completed as u32,
            duplicates: rep.duplicates as u32,
            imported: rep.imported,
            known: rep.known,
            unmatched: rep.unmatched,
            ambiguous: rep
                .ambiguous
                .into_iter()
                .map(|a| AmbiguousName {
                    name: a.name,
                    candidates: a.candidates,
                })
                .collect(),
            empty_catalog: rep.empty_catalog,
            removed: rep.removed,
            before_reset: rep.before_reset,
        })
    }

    fn rescan_logs(&self, req: RescanRequest) -> CmdResult<RescanReport> {
        let mut f = self.resolve(&req.target)?;
        if !req.dry_run {
            self.register(&mut f)?;
        }
        let ch = f.channel(&req.target.channel)?;
        if !self.prefs().import_game_log {
            return Err(err(
                ErrorCode::Invalid,
                "Reading Game.log is off (Settings, Blueprints from Game.log); no log was read.",
            ));
        }
        let data = self.data_dir(&f, ch);
        let _lock = match (&f.id, req.dry_run) {
            (Some(id), false) => Some(self.blueprint_lock(id, ch)?),
            _ => None,
        };
        let mut store = if f.id.is_some() {
            Store::load(&data).map_err(io)?
        } else {
            Store::default()
        };
        // Settled before the report, so a name another text mod wrote is not told as a change.
        store.mod_names = f.id.as_deref().and_then(|id| self.store_resolver(id, ch));
        let rep = bp_repair::rebuild_from_logs(&ch.dir, &data, &mut store, req.replace, None)
            .map_err(io)?;
        let refused = rep.replace_refusal();
        if !req.dry_run
            && let Some(why) = &refused
        {
            return Err(err(ErrorCode::Invalid, why.clone()));
        }
        if !req.dry_run && f.id.is_some() {
            store.save(&data).map_err(io)?;
            self.after_merge(&ch.name, &store);
            self.forget_tables(&f, ch);
        }
        let changes = rep
            .characters
            .iter()
            .map(|c| c.added.len() + c.removed.len())
            .sum::<usize>();
        self.log(
            LogLevel::Info,
            Some(JobKind::Import),
            Some(&ch.name),
            &format!(
                "Re-scan of the game logs{}: {} files read, {changes} blueprint changes, {} characters merged",
                if req.dry_run { " (dry run)" } else { "" },
                rep.scan.files_read,
                rep.scan.merged.len()
            ),
        );
        Ok(RescanReport {
            channel: ch.name.clone(),
            dry_run: req.dry_run,
            replace: req.replace,
            files_read: rep.scan.files_read as u32,
            merged: rep.scan.merged.len() as u32,
            warnings: rep.scan.warnings.clone(),
            replace_refused: refused,
            characters: rep
                .characters
                .into_iter()
                .map(|c| CharacterChange {
                    id: c.id,
                    name: c.name,
                    before: c.before as u32,
                    after: c.after as u32,
                    added: c.added,
                    removed: c.removed,
                })
                .collect(),
        })
    }

    fn forget_character(&self, req: CharacterRequest) -> CmdResult<CharactersView> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let id =
            f.id.clone()
                .ok_or_else(|| err(ErrorCode::NotFound, "no characters for this install"))?;
        let _l = self.blueprint_lock(&id, ch)?;
        let data = self.data_dir(&f, ch);
        let mut chars = blueprints::load_characters(&data).map_err(io)?;
        if chars.characters.remove(&req.character).is_none() {
            return Err(err(ErrorCode::NotFound, "no such character"));
        }
        // Validates the id (alphanumeric) before it becomes a file name.
        blueprints::load_set(&data, &req.character).map_err(|e| err(ErrorCode::Invalid, e))?;
        let set = blueprints::dir(&data).join(format!("{}.json", req.character));
        match std::fs::remove_file(&set) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io(e)),
        }
        blueprints::save_characters(&data, &chars).map_err(io)?;
        // The shared setting goes back to auto, marked as set, so an older HOTFIX pick does not
        // take over; HOTFIX's own value (kept for a downgrade) drops it too.
        if blueprints::active_setting(&data).map_err(io)?.as_deref() == Some(req.character.as_str())
        {
            blueprints::set_active_setting(&data, None).map_err(io)?;
        }
        for name in blueprints::store_channels(&ch.name) {
            let d = self.dirs().channel_dir(&id, &name);
            let mut st = ChannelState::load(&d).map_err(io)?;
            if st.active_character.as_deref() == Some(req.character.as_str()) {
                st.active_character = None;
                st.save(&d).map_err(io)?;
            }
            if let Ok(other) = f.channel(&name) {
                self.forget_tables(&f, other);
            }
        }
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            "Forgot a character and its owned blueprints",
        );
        drop(_l);
        self.characters_view(&f, ch)
    }

    fn reset_character(&self, req: ResetCharacterRequest) -> CmdResult<ResetReport> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let id =
            f.id.clone()
                .ok_or_else(|| err(ErrorCode::NotFound, "no characters for this install"))?;
        let at = match req
            .before
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(t) => bp_repair::parse_reset_time(t)
                .ok_or_else(|| err(ErrorCode::Invalid, "Give a date like 2026-05-01."))?,
            None => fsutil::rfc3339(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            ),
        };
        let _l = if req.dry_run {
            None
        } else {
            Some(self.blueprint_lock(&id, ch)?)
        };
        let data = self.data_dir(&f, ch);
        let mut store = Store::load(&data).map_err(io)?;
        if !store.characters.characters.contains_key(&req.character) {
            return Err(err(ErrorCode::NotFound, "no such character"));
        }
        let rep = bp_repair::reset_character(&data, &mut store, &req.character, &at).map_err(io)?;
        if !req.dry_run {
            store.save(&data).map_err(io)?;
            self.forget_tables(&f, ch);
            self.log(
                LogLevel::Info,
                None,
                Some(&ch.name),
                &format!(
                    "Reset a character's owned blueprints: {} removed, {} kept",
                    rep.removed.len(),
                    rep.after
                ),
            );
        }
        drop(_l);
        Ok(ResetReport {
            channel: ch.name.clone(),
            dry_run: req.dry_run,
            character: rep.id,
            name: rep.name,
            at: rep.at,
            before: rep.before as u32,
            after: rep.after as u32,
            removed: rep.removed,
        })
    }

    fn set_blueprint_owned(
        &self,
        req: SetBlueprintOwnedRequest,
    ) -> CmdResult<SetBlueprintOwnedResult> {
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?;
        let id =
            f.id.clone()
                .ok_or_else(|| err(ErrorCode::NotFound, "no characters for this install"))?;
        // The build as read before; never extracts. Taking a mark back works without it.
        let build = self.bp_catalog(&f, ch, true);
        let item = build.as_ref().and_then(|c| {
            c.iter().find(|i| {
                i.id.eq_ignore_ascii_case(&req.blueprint)
                    || i.record.eq_ignore_ascii_case(&req.blueprint)
            })
        });
        if req.owned && item.is_none() {
            return Err(match build {
                None => err(
                    ErrorCode::NotFound,
                    format!("The blueprints of {} are not read yet.", ch.name),
                ),
                Some(_) => err(
                    ErrorCode::NotFound,
                    format!("This blueprint is not in {}'s build.", ch.name),
                ),
            });
        }
        let key = item.map_or(req.blueprint.as_str(), |i| i.id.as_str());
        // The finder joins a character merged on any channel (All channels): this store may
        // know it by its older id.
        let merges: Vec<blueprints::Characters> = f
            .install
            .channels
            .iter()
            .filter_map(|c| blueprints::load_characters(&self.data_dir(&f, c)).ok())
            .collect();
        let merges = blueprints::Characters::merges(&merges);
        // A scan of the logs in this app ends first; another process with the store is busy.
        let _one = self.scans_lock();
        let _l = self.blueprint_lock(&id, ch)?;
        let data = self.data_dir(&f, ch);
        let mut store = Store::load(&data).map_err(io)?;
        let asked = merges.canonical(&store.characters.canonical(&req.character));
        // Every id of that character here, the one to write to first: the kept id, else the
        // one seen last.
        let mut ids: Vec<(String, blueprints::Character)> = store
            .characters
            .characters
            .iter()
            .filter(|(g, _)| merges.canonical(g) == asked)
            .map(|(g, c)| (g.clone(), c.clone()))
            .collect();
        ids.sort_by(|a, b| ((b.0 == asked), &b.1.last_seen).cmp(&((a.0 == asked), &a.1.last_seen)));
        let Some((who, character_name)) = ids.first().map(|(g, c)| (g.clone(), c.name.clone()))
        else {
            return Err(err(ErrorCode::NotFound, "no such character"));
        };
        let mut sets = Vec::new();
        for (g, _) in &ids {
            sets.push((g, blueprints::load_set(&data, g).map_err(io)?));
        }
        let name = item
            .map(|i| i.name.clone())
            .or_else(|| {
                sets.iter()
                    .flat_map(|(_, s)| s.entries.values())
                    .find(|e| e.ids.iter().any(|i| i.eq_ignore_ascii_case(key)))
                    .map(|e| e.name.clone())
            })
            .unwrap_or_else(|| key.to_string());
        let mut changed = false;
        if req.owned {
            if !sets.iter().any(|(_, s)| s.is_marked(key)) {
                let (g, set) = &mut sets[0];
                changed = set.mark(key, &name, &fsutil::rfc3339(fsutil::unix_now()));
                *store.set_mut(&data, g).map_err(io)? = set.clone();
            }
        } else {
            for (g, set) in &mut sets {
                if set.unmark(key) {
                    changed = true;
                    *store.set_mut(&data, g).map_err(io)? = set.clone();
                }
            }
        }
        // As the finder tells an owner: by id, else by a name only this blueprint has.
        let norm = blueprints::normalize(&name);
        let alone = build.as_ref().is_none_or(|c| {
            c.iter()
                .filter(|i| blueprints::normalize(&i.name) == norm)
                .count()
                <= 1
        });
        let owned = sets.iter().any(|(_, set)| {
            set.is_marked(key)
                || set.entries.iter().any(|(k, e)| {
                    !e.ambiguous
                        && (e.ids.iter().any(|i| i.eq_ignore_ascii_case(key))
                            || (alone && *k == norm))
                })
        });
        if changed {
            store.save(&data).map_err(io)?;
            for name in blueprints::store_channels(&ch.name) {
                if let Ok(c) = f.channel(&name) {
                    self.forget_tables(&f, c);
                }
            }
            self.mem().mission_owned = None;
            self.log(
                LogLevel::Info,
                None,
                Some(&ch.name),
                if req.owned {
                    "Marked a blueprint as owned by hand"
                } else {
                    "Removed a blueprint's mark as owned by hand"
                },
            );
        }
        Ok(SetBlueprintOwnedResult {
            channel: ch.name.clone(),
            character: who,
            character_name,
            name,
            owned,
            changed,
        })
    }

    fn fleet_view(&self, req: FleetViewRequest) -> CmdResult<FleetView> {
        let mut f = self.resolve(&req.target)?;
        if req.read_game_data {
            self.register(&mut f)?;
        }
        let ch = f.channel(&req.target.channel)?;
        let cat = if req.read_game_data {
            let job = self.job_start(
                JobKind::Extract,
                Some(&ch.name),
                1,
                "Reading ship names from game data",
            );
            match self.hull_catalog(&f, ch, true) {
                Ok(c) => {
                    self.job_end(job, JobPhase::Done, "Done", None);
                    c
                }
                Err(e) => {
                    self.job_end(job, JobPhase::Failed, &e.message, None);
                    return Err(e);
                }
            }
        } else {
            self.hull_catalog(&f, ch, false)?
        };
        self.fleet_view_of(&f, ch, cat.as_ref())
    }

    fn fleet_import(&self, req: FleetImportRequest) -> CmdResult<FleetImportReport> {
        let (file, bytes) = match &req.source {
            FleetSource::Text { text } => (None, text.as_bytes().to_vec()),
            FleetSource::Last => {
                let (n, b) = self.mem().last_fleet.clone().ok_or_else(|| {
                    err(
                        ErrorCode::NotFound,
                        "Choose the file again: it is no longer in memory.",
                    )
                })?;
                (Some(n), b)
            }
            FleetSource::StarOrg => (
                Some("StarOrg Tools hangar".to_string()),
                self.starorg_hangar_bytes()?,
            ),
            FleetSource::File => {
                let d = self
                    .cfg
                    .dialogs
                    .get()
                    .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
                let path = d
                    .pick_file(
                        "Fleet export (RSI+, FleetYards, FleetView) or a list of ships",
                        FLEET_FILTER,
                    )
                    .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
                let b = fsutil::read_limited(&path, fleet_import::IMPORT_LIMIT)
                    .map_err(|e| err(ErrorCode::Invalid, e.to_string()))?
                    .ok_or_else(|| {
                        err(ErrorCode::NotFound, format!("{} not found", path.display()))
                    })?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.mem().last_fleet = Some((name.clone(), b.clone()));
                (Some(name), b)
            }
        };
        let parsed = super::fleet::parse(&bytes)?;
        let mut f = self.resolve(&req.target)?;
        if !req.dry_run {
            self.register(&mut f)?;
        }
        let ch = f.channel(&req.target.channel)?;
        let cat = self
            .hull_catalog(&f, ch, f.id.is_some())?
            .unwrap_or_default();
        let _lock = if req.dry_run {
            None
        } else {
            Some(self.fleet_lock()?)
        };
        let fleet = FleetFile::load(self.dirs()).map_err(io)?;
        let mut out = fleet_import::run(&parsed, &cat, &fleet, req.merge);
        super::fleet::check_prune(&req, &out)?;
        let mut appended = 0;
        let mut removed = None;
        if req.dry_run && req.prune && !out.report.empty_catalog {
            let mut s = fleet_store::load_shared(self.dirs()).map_err(io)?;
            removed = Some(super::fleet::prune_order(&mut s, &out, &cat));
        }
        if !req.dry_run && !out.report.empty_catalog {
            out.fleet.imported_at = Some(now());
            out.fleet.save(self.dirs()).map_err(io)?;
            if req.prune {
                removed = Some(self.prune_shared_order(&out, &cat)?);
            }
            appended = self.append_to_order(&out.added)?;
            self.forget_tables(&f, ch);
            if !req.dry_run {
                self.mem().last_fleet = None;
            }
        }
        let r = &out.report;
        self.log(
            LogLevel::Info,
            Some(JobKind::Import),
            Some(&ch.name),
            &format!(
                "Fleet import{}: {} hulls, {} unmatched, {} ambiguous",
                if req.dry_run { " (dry run)" } else { "" },
                r.hulls.len(),
                r.unmatched.len(),
                r.ambiguous.len()
            ),
        );
        Ok(super::fleet::report(
            &out,
            file,
            req.dry_run,
            appended,
            removed,
        ))
    }

    fn fleet_match(&self, req: FleetMatchRequest) -> CmdResult<FleetView> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        let cat = self.hull_catalog(&f, ch, false)?.ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                format!("Read the game data of {} first.", ch.name),
            )
        })?;
        let target = super::fleet::match_target(&cat, req.hull.as_deref())?;
        {
            let _lock = self.fleet_lock()?;
            let mut fleet = FleetFile::load(self.dirs()).map_err(io)?;
            let added = fleet_import::hand_match(&mut fleet, &req.name, target);
            fleet.save(self.dirs()).map_err(io)?;
            self.append_to_order(added.as_slice())?;
        }
        self.forget_tables(&f, ch);
        self.fleet_view_of(&f, ch, Some(&cat))
    }

    fn save_ship_names(&self, req: SaveShipNamesRequest) -> CmdResult<FleetView> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        let new = super::fleet::to_core(&req.settings)?;
        let data = self.data_dir(&f, ch);
        let scope = super::fleet::core_scope(req.scope);
        {
            // The whole load, change and save: lights are saved into the same file. Before the
            // fleet lock, which nothing takes first and then this one.
            let l = self.profile_lock(&f, ch);
            let _held = l.lock().unwrap_or_else(|e| e.into_inner());
            let mut profile = self.profile_file_held(&f, ch)?;
            let before = profile.clone();
            let _lock = self.fleet_lock()?;
            if scope == fleet_store::Scope::Shared {
                // An unreadable file is moved aside (`.bad-<stamp>`), never overwritten.
                let (mut shared, _backup) =
                    fleet_store::load_shared_for_save(self.dirs()).map_err(io)?;
                shared.merge_from(&new);
                fleet_store::save_shared(self.dirs(), &shared).map_err(io)?;
            }
            fleet_store::set_channel(&mut profile, scope, Some(&new));
            if profile != before {
                profile.save(&data).map_err(io)?;
            }
        }
        self.forget_tables(&f, ch);
        let cat = self.hull_catalog(&f, ch, false)?;
        self.fleet_view_of(&f, ch, cat.as_ref())
    }

    fn fleet_clear(&self, req: ChannelRef) -> CmdResult<FleetView> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?;
        {
            let _lock = self.fleet_lock()?;
            let mut fleet = FleetFile::load(self.dirs()).map_err(io)?;
            fleet.hulls.clear();
            fleet.pending.clear();
            fleet.imported_at = None;
            fleet.format = None;
            fleet.save(self.dirs()).map_err(io)?;
        }
        let cat = self.hull_catalog(&f, ch, false)?;
        self.fleet_view_of(&f, ch, cat.as_ref())
    }

    fn starorg_status(&self, channel: String) -> CmdResult<StarOrgStatus> {
        self.starorg_view(&channel)
    }

    fn starorg_login(&self, channel: String) -> CmdResult<StarOrgStatus> {
        self.starorg_login_impl(&channel)
    }

    fn starorg_cancel_login(&self) -> CmdResult<()> {
        self.starorg_cancel_login_impl();
        Ok(())
    }

    fn starorg_logout(&self, channel: String) -> CmdResult<StarOrgStatus> {
        self.starorg_logout_impl(&channel)
    }

    fn set_starorg_guild(&self, req: StarOrgGuildRequest) -> CmdResult<StarOrgStatus> {
        self.set_starorg_guild_impl(&req)
    }

    fn set_sync_characters(&self, req: SyncCharactersRequest) -> CmdResult<StarOrgStatus> {
        let mut a = self.app_file();
        a.set_sync_ticks(&req.channel, req.ticked);
        self.save_app_file(&a)?;
        self.starorg_view(&req.channel)
    }

    fn starorg_pull(&self, req: StarOrgPullRequest) -> CmdResult<SyncReport> {
        self.starorg_pull_impl(&req)
    }

    fn starorg_push(&self, channel: String) -> CmdResult<SyncReport> {
        self.starorg_push_impl(&channel)
    }

    fn starorg_sync(&self, channel: String) -> CmdResult<SyncRun> {
        self.starorg_sync_impl(&channel)
    }

    fn hooks_status(&self) -> CmdResult<HooksStatus> {
        Ok(self.hooks_view())
    }

    fn hooks_install(&self) -> CmdResult<HooksStatus> {
        self.hooks_edit(true)
    }

    fn hooks_uninstall(&self) -> CmdResult<HooksStatus> {
        self.hooks_edit(false)
    }

    fn doctor(&self) -> CmdResult<DoctorReport> {
        Ok(diag::doctor(self))
    }

    fn export_diagnostics(&self) -> CmdResult<Diagnostics> {
        Ok(diag::diagnostics(self))
    }

    fn save_diagnostics(&self) -> CmdResult<Option<String>> {
        let d = diag::diagnostics(self);
        let Some(dialogs) = self.cfg.dialogs.get() else {
            return Ok(None);
        };
        let Some(to) = dialogs.save_file("Save diagnostics", &d.file_name, TEXT_FILTER) else {
            return Ok(None);
        };
        fsutil::write_atomic(&to, d.text.as_bytes()).map_err(io)?;
        let shown = diag::redact(self, &path_text(&to)).0;
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!("Saved diagnostics to {shown}"),
        );
        Ok(Some(path_text(&to)))
    }

    fn update_status(&self) -> CmdResult<UpdateStatus> {
        self.update.status(self.updates_on())
    }

    fn check_for_updates(&self, req: UpdateCheckRequest) -> CmdResult<UpdateStatus> {
        let on = self.updates_on();
        let before = self.update.status(on)?.last_checked;
        let s = self.update.check(on, req.force)?;
        // Log only checks that made a request.
        if s.last_checked != before {
            let what = match &s.check {
                UpdateCheck::Available { release } => format!("{} is available", release.version),
                UpdateCheck::UpToDate => "up to date".into(),
                UpdateCheck::Failed { message, .. } => message.clone(),
                UpdateCheck::NotChecked if s.install == UpdateInstall::Store => {
                    crate::update::store_unknown_text(self.update.store_error_code())
                }
                UpdateCheck::NotChecked => "not checked".into(),
                UpdateCheck::StoreUpdate => "an update is waiting in the Microsoft Store".into(),
            };
            self.log(LogLevel::Info, None, None, &format!("Update check: {what}"));
        }
        Ok(s)
    }

    fn set_update_prefs(&self, req: UpdatePrefs) -> CmdResult<UpdateStatus> {
        self.update.set_prefs(self.updates_on(), req)
    }

    fn skip_update(&self, version: String) -> CmdResult<UpdateStatus> {
        self.update.skip(self.updates_on(), version)
    }

    fn open_release_page(&self) -> CmdResult<()> {
        self.update.open_release_page()
    }

    fn open_link(&self, link: ExternalLink) -> CmdResult<()> {
        if link.url().is_empty() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "This link has no address in this version.",
            ));
        }
        open::that_detached(link.url()).map_err(|e| {
            let what = match link {
                ExternalLink::StoreUpdates => "the Microsoft Store",
                _ => "the browser",
            };
            AppError::new(ErrorCode::Internal, format!("cannot open {what}: {e}"))
        })?;
        self.log(LogLevel::Info, None, None, &link.opened_text());
        Ok(())
    }

    fn open_lab(&self, req: LabRequest) -> CmdResult<()> {
        let url = req.checked_url()?;
        open::that_detached(&url).map_err(|e| {
            AppError::new(
                ErrorCode::Internal,
                format!("cannot open the browser: {e}. The page is {url}"),
            )
        })?;
        self.log(
            LogLevel::Info,
            None,
            None,
            "Opened StarOrg Lab in the browser",
        );
        Ok(())
    }

    fn palette_search(&self, req: PaletteSearchRequest) -> CmdResult<PaletteSearch> {
        self.palette_search_of(req)
    }

    fn patch_news(&self, req: ChannelRef) -> CmdResult<PatchNews> {
        self.patch_news_of(req)
    }

    fn lab_item(&self, req: LabItemRequest) -> CmdResult<Option<LabTarget>> {
        use starorg_core::lab;
        if lab::channel(&req.target.channel).is_none() {
            return Ok(None);
        }
        let f = self.resolve(&req.target)?;
        let ch = f.channel(&req.target.channel)?.clone();
        // GameData as cached; nothing is extracted for a link.
        let Ok(d) = self.loaded(&f, &ch, false) else {
            return Ok(None);
        };
        let class = lab::item_class(&d.game_data, &req.record);
        Ok(lab::item(&d.game_data, &d.stock, &class).map(|i| LabTarget::of_item(i, class)))
    }

    fn install_update(&self) -> CmdResult<UpdateStatus> {
        self.log(LogLevel::Info, None, None, "Installing an update");
        self.update.install(self.updates_on())
    }

    fn mcp_status(&self) -> CmdResult<McpStatus> {
        self.mcp_to_log();
        Ok(self.with_design_drafts(self.mcp.status()))
    }

    fn set_mcp_design_drafts(&self, req: McpToggle) -> CmdResult<McpStatus> {
        {
            let _cfg = self.config_lock();
            starorg_core::config::update_mcp_design_drafts(self.dirs(), req.enabled)
                .map_err(|e| AppError::new(ErrorCode::Internal, e))?;
        }
        self.log(
            LogLevel::Info,
            Some(JobKind::Mcp),
            None,
            if req.enabled {
                "An assistant may read cockpit designs and hand in drafts"
            } else {
                "An assistant may no longer read cockpit designs or hand in drafts"
            },
        );
        if !req.enabled {
            self.design_drafts_housekeeping();
        }
        self.mcp_status()
    }

    /// The first install the app shows; datasets are extracted by this binary started as
    /// `mcp-extract-worker` (`crate::worker_main`), into the app cache folder.
    fn set_mcp_enabled(&self, req: McpToggle) -> CmdResult<McpStatus> {
        let st = if req.enabled {
            self.mcp.enable(|| {
                let exe = starorg_core::selfexe::own_exe()?;
                let installs = self.installs();
                Ok(starorg_mcp::config_for(
                    installs.first().map(|f| &f.install),
                    self.dirs(),
                    Arc::new(
                        // MCP clients extract without anyone clicking: background work.
                        starorg_mcp::worker::ProcessExtractor::new(exe)
                            .with_limit(self.mcp_limit())
                            .with_priority(starorg_core::background::Priority::Background),
                    ),
                ))
            })
        } else {
            self.mcp.disable()
        };
        self.mcp_to_log();
        // The Plugins list's row follows (a no-op on the host's own thread).
        self.plugins.host().refresh();
        Ok(self.with_design_drafts(st))
    }

    fn mcp_switch(&self) -> crate::mcp::McpSwitch {
        self.mcp.switch()
    }

    fn memory_status(&self) -> CmdResult<MemoryStatus> {
        Ok(self.memory_view())
    }

    fn set_memory_limit(&self, req: MemoryLimitRequest) -> CmdResult<MemoryStatus> {
        self.save_memory_limit(req)
    }

    fn storage_status(&self) -> CmdResult<StorageStatus> {
        Ok(self.storage_view())
    }

    fn storage_measure(&self) -> CmdResult<StorageStatus> {
        Ok(self.storage_measure_now())
    }

    fn storage_clear_assets(&self) -> CmdResult<StorageStatus> {
        self.storage_clear_asset_cache()
    }

    fn storage_old_caches(&self) -> CmdResult<OldCaches> {
        Ok(self.storage_old_cache_list())
    }

    fn storage_clean_old_caches(&self, req: CleanOldCachesRequest) -> CmdResult<OldCachesCleaned> {
        Ok(self.storage_clean_old(&req))
    }

    fn window_settings(&self) -> CmdResult<WindowSettings> {
        let cfg = Config::load(self.dirs()).unwrap_or_default();
        Ok(WindowSettings::of(
            config::window_prefs(&cfg),
            self.tray.available(),
        ))
    }

    fn set_window_settings(&self, req: WindowSettingsRequest) -> CmdResult<WindowSettings> {
        let prefs = req.prefs();
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        if config::window_prefs(&cfg) != prefs {
            config::set_window_prefs(&mut cfg, prefs);
            cfg.save(self.dirs()).map_err(io)?;
        }
        let available = self.tray.apply(prefs);
        Ok(WindowSettings::of(prefs, available))
    }

    fn autostart_status(&self) -> CmdResult<AutostartStatus> {
        Ok(self.autostart.status())
    }

    fn set_autostart(&self, req: AutostartRequest) -> CmdResult<AutostartStatus> {
        self.autostart
            .set(req.on)
            .map_err(|m| err(ErrorCode::Invalid, m))
    }
}

impl RealBackend {
    /// `st` with the saved switch for an assistant's drafts.
    fn with_design_drafts(&self, st: McpStatus) -> McpStatus {
        McpStatus {
            design_drafts: starorg_mcp::designs::allowed(self.dirs()),
            ..st
        }
    }

    fn mcp_to_log(&self) {
        for (level, msg) in self.mcp.take_log() {
            self.log(level, Some(JobKind::Mcp), None, &msg);
        }
    }

    /// A dataset store's notes go to Activity (taken there by [`Self::store_to_log`]): the
    /// stores behind the screens are built without a window to talk to.
    pub(super) fn store_notify(&self) -> starorg_mcp::store::Notify {
        let notes = self.store_notes.clone();
        Arc::new(move |m: String| {
            notes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(m);
        })
    }

    fn store_to_log(&self) {
        let notes = std::mem::take(
            &mut *self
                .store_notes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for msg in notes {
            self.log(LogLevel::Info, None, None, &msg);
        }
    }

    fn relay_to_log(&self) {
        for (level, msg) in self.relay.take_log() {
            self.log(level, None, None, &msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{check_profile, convert, migration_note, user_patch_id};
    use crate::contract::types::Preset;
    use starorg_core::state::Migration;

    /// StarOrg push ticks follow the blueprint store: HOTFIX reads LIVE's; LIVE's list wins
    /// over one an older version kept under HOTFIX, which is adopted when LIVE has none.
    #[test]
    fn sync_ticks_are_kept_per_store() {
        let mut a = super::AppFile::default();
        assert_eq!(a.sync_ticks("HOTFIX"), None, "none: every character");
        a.sync.insert("HOTFIX".into(), vec!["2".into()]);
        assert_eq!(
            a.sync_ticks("LIVE"),
            Some(&vec!["2".to_string()]),
            "adopted"
        );
        a.sync.insert("LIVE".into(), vec!["1".into()]);
        assert_eq!(
            a.sync_ticks("HOTFIX"),
            Some(&vec!["1".to_string()]),
            "LIVE wins"
        );
        a.sync_ticks_mut("HOTFIX").unwrap().push("3".into());
        assert!(!a.sync.contains_key("HOTFIX"));
        assert_eq!(a.sync["LIVE"], ["1", "3"]);
        a.set_sync_ticks("HOTFIX", vec![]);
        assert_eq!(a.sync_ticks("LIVE"), Some(&Vec::new()));
        a.set_sync_ticks("PTU", vec!["9".into()]);
        assert_eq!(a.sync_ticks("PTU"), Some(&vec!["9".to_string()]));
        assert_eq!(a.sync_ticks("LIVE"), Some(&Vec::new()));
        // Only HOTFIX had a list: moved under LIVE on the first change.
        let mut b = super::AppFile::default();
        b.sync.insert("HOTFIX".into(), vec!["2".into()]);
        b.sync_ticks_mut("LIVE").unwrap().clear();
        assert_eq!(b.sync.keys().collect::<Vec<_>>(), ["LIVE"]);
    }

    /// The block calls the found CLI by its absolute path; `PATH` only when none was found.
    #[cfg(unix)]
    #[test]
    fn hook_block_names_the_found_cli() {
        use super::block_opts_for;
        use starorg_core::hooks;
        let cli = std::path::Path::new("/opt/starorg/bin/starorg-codex");
        let b = hooks::block(hooks::Kind::Prelaunch, &block_opts_for(Some(cli)));
        assert!(
            b.contains("if [ -x /opt/starorg/bin/starorg-codex ]; then"),
            "{b}"
        );
        assert!(!b.contains("command -v"), "{b}");
        let b = hooks::block(hooks::Kind::Prelaunch, &block_opts_for(None));
        assert!(b.contains("command -v starorg-codex"), "{b}");
        let rel = block_opts_for(Some(std::path::Path::new("bin/starorg-codex")));
        assert_eq!(rel.bin, None);
    }

    #[test]
    fn migration_note_claims_a_change_only_for_changed_values() {
        let v = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let both = Migration {
            from: 1,
            followed: v(&["enhance.mission.owned_em"]),
            unpinned: v(&["enhance.ships", "enhance.mission.max_list"]),
        };
        assert_eq!(
            migration_note(&both),
            "Profile updated: owned_em now follows the current default (it was saved at the old one); removed 2 saved defaults (no change); a backup is in profile.toml.bak-schema1"
        );
        let only = Migration {
            from: 2,
            followed: Vec::new(),
            unpinned: v(&["enhance.ships"]),
        };
        let s = migration_note(&only);
        assert!(s.contains("removed 1 saved default (no change)"), "{s}");
        assert!(s.ends_with("profile.toml.bak-schema2"), "{s}");
        assert!(!s.contains("now follow"), "{s}");
        let two = Migration {
            from: 1,
            followed: v(&["enhance.mission.owned_em", "enhance.mission.label_em"]),
            unpinned: Vec::new(),
        };
        assert!(
            migration_note(&two).contains("owned_em, label_em now follow the current defaults")
        );
    }

    #[test]
    fn presets_pass_the_profile_check_and_junk_does_not() {
        for p in [Preset::Recommended, Preset::Minimal, Preset::Everything] {
            check_profile(&convert::preset(p)).unwrap();
        }
        let base = convert::preset(Preset::Recommended);
        let mut p = base.clone();
        p.lines_off = vec!["bogus.line".into()];
        assert!(check_profile(&p).is_err());
        let mut p = base.clone();
        p.tags.components.elements.push("bogus".into());
        assert!(check_profile(&p).is_err());
        let mut p = base.clone();
        p.mission.max_list = u32::MAX;
        assert!(check_profile(&p).is_err());
        let mut p = base;
        p.header = "x".repeat(5000);
        assert!(check_profile(&p).is_err());
    }

    #[test]
    fn user_patch_ids_do_not_collapse() {
        assert_eq!(user_patch_id("Fix Rifle", "fix-rifle"), "user-fix-rifle");
        let a = user_patch_id("!!!", "");
        assert!(a.starts_with("user-") && a.len() == 13, "{a}");
        assert_ne!(a, user_patch_id("???", ""));
        let b = user_patch_id("Ünï çødé", "n-d");
        assert!(b.starts_with("user-n-d-"), "{b}");
        assert_ne!(b, user_patch_id("Ñnï çødé", "n-d"));
    }
}
