//! `config.toml` (installs and their ids, default channel) and `outputs.json` (every output
//! we ever wrote), spec 4.2.
//!
//! **Install id.** A random id created when an install is first seen, stored with its last
//! known canonical path. It is not derived from the path, so moving or remounting a prefix
//! does not orphan the profile, overrides and backups.
//!
//! **Re-link.** When discovery finds an install at an unknown path and a stored install's path
//! no longer exists, the two are matched if a loose `global.ini` there is in `outputs.json`
//! (the CLI re-links by itself only on this match), or, weaker, when the channel names and
//! change numbers equal the stored ones (the GUI asks first; [`weak_relink_candidates`]).

use crate::appdirs::AppDirs;
use crate::discovery::Install;
use crate::fsutil::{self, read_json, write_json};
use crate::paths::find_existing_ci;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Newest entries kept in `outputs.json`.
pub const OUTPUTS_KEEP: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_channel: Option<String>,
    #[serde(default)]
    pub installs: Vec<InstallEntry>,
    /// StarOrg Tools environment and what to sync (`[sync]`, [`crate::starorg`]).
    #[serde(default)]
    pub sync: crate::starorg::SyncPrefs,
    /// Patch repos (`[patch_repos]`): the download switch, the official repo's switch and the
    /// added repos. Changed only under [`AppDirs::patch_repos_lock`].
    #[serde(default, skip_serializing_if = "PatchRepos::is_default")]
    pub patch_repos: PatchRepos,
    /// Keys a newer app version wrote; kept on write.
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstallEntry {
    pub id: String,
    /// Last known canonical library root.
    pub path: PathBuf,
    /// Channel name -> change number at last sight (for the weak re-link match).
    #[serde(default)]
    pub channels: BTreeMap<String, u64>,
}

impl Config {
    pub fn load(dirs: &AppDirs) -> std::io::Result<Self> {
        match fsutil::read_limited(&dirs.config_toml(), 1 << 20)? {
            None => Ok(Self::default()),
            Some(b) => {
                let s = String::from_utf8(b).map_err(std::io::Error::other)?;
                toml::from_str(&s).map_err(|e| {
                    std::io::Error::other(format!("{}: {e}", dirs.config_toml().display()))
                })
            }
        }
    }

    /// Write `config.toml` with every table but `[patch_repos]`, `[relay]`, `[relay_plugin]`
    /// ([`crate::relay_plugin`]) and `[mcp]`, which are kept as they are on disk: they change only through
    /// [`update_config`](crate::source::patch_repo::update_config), [`update_relay_prefs`] and
    /// [`update_mcp_design_drafts`], so a copy loaded before someone added or switched a repo,
    /// stopped sharing with the relay, or turned an assistant's drafts off, cannot undo that.
    /// Holds the patch-repos lock.
    pub fn save(&self, dirs: &AppDirs) -> std::io::Result<()> {
        crate::source::patch_repo::with_lock(dirs, || {
            let mut out = self.clone();
            let disk = Self::load(dirs);
            if disk.is_err()
                && let Some(toml::Value::Table(t)) = out.extra.get_mut(MCP)
            {
                // Nobody can tell what the player last chose: off, never on again from an old copy.
                t.remove("design_drafts");
            }
            if let Ok(disk) = disk {
                out.patch_repos = disk.patch_repos;
                for key in [RELAY, MCP, crate::relay_plugin::RELAY_PLUGIN] {
                    match disk.extra.get(key) {
                        Some(r) => {
                            out.extra.insert(key.into(), r.clone());
                        }
                        None => {
                            out.extra.remove(key);
                        }
                    }
                }
            }
            out.write_locked(dirs).map_err(|e| e.to_string())
        })
        .map_err(std::io::Error::other)
    }

    /// Write `config.toml` as it is, `[patch_repos]` included. Call only under the
    /// patch-repos lock, with a copy loaded under it.
    pub(crate) fn write_locked(&self, dirs: &AppDirs) -> std::io::Result<()> {
        let s = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        fsutil::write_atomic(&dirs.config_toml(), s.as_bytes())
    }

    pub fn find_by_path(&self, root: &Path) -> Option<&InstallEntry> {
        self.installs.iter().find(|i| i.path == root)
    }
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// `[patch_repos]` in `config.toml` (spec patch-repos, Settings and storage). The two
/// switches are on by default and written only when off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchRepos {
    /// The master switch: off means no request for any repo. Pinned content keeps applying.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub download: bool,
    /// The official repo's switch: off, its patches are not applied (nor requested).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub official: bool,
    /// Added repos, in list order (the order between them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repo: Vec<RepoEntry>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl Default for PatchRepos {
    fn default() -> Self {
        Self {
            download: true,
            official: true,
            repo: Vec::new(),
            extra: toml::Table::new(),
        }
    }
}

/// One added repo, `[[patch_repos.repo]]`. A new one starts switched off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepoEntry {
    pub url: String,
    #[serde(default)]
    pub enabled: bool,
    /// A private repo: the app reads it with the access token it keeps in the system keyring.
    /// Only this flag is stored here, never the token.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl PatchRepos {
    /// Whether the added repo `addr` is read with an access token.
    pub fn is_private(&self, addr: &crate::source::patch_repo::RepoAddr) -> bool {
        use crate::source::patch_repo::RepoAddr;
        self.repo
            .iter()
            .any(|e| e.private && RepoAddr::parse(&e.url).is_ok_and(|a| a == *addr))
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The added repos whose address checks, in list order, with their switch. An address
    /// that fails, repeats an earlier key, is the official repo, or comes after the first
    /// [`MAX_ADDED_REPOS`](crate::source::patch_repo::MAX_ADDED_REPOS) is left out (it is
    /// never requested) and reported with its error.
    pub fn added(
        &self,
    ) -> (
        Vec<(crate::source::patch_repo::RepoAddr, bool)>,
        Vec<crate::patch::PatchFileError>,
    ) {
        use crate::source::patch_repo::{MAX_ADDED_REPOS, RepoAddr};
        let mut ok: Vec<(RepoAddr, bool)> = Vec::new();
        let mut bad = Vec::new();
        for e in &self.repo {
            let error = match RepoAddr::parse(&e.url) {
                Err(error) => error,
                Ok(a) if a.is_official() => "already there as the official repository".into(),
                Ok(a) if ok.iter().any(|(b, _)| *b == a) => "already in the list".into(),
                Ok(_) if ok.len() >= MAX_ADDED_REPOS => {
                    format!("more than {MAX_ADDED_REPOS} added repositories; this one is ignored")
                }
                Ok(a) => {
                    ok.push((a, e.enabled));
                    continue;
                }
            };
            bad.push(crate::patch::PatchFileError::new(e.url.clone(), error));
        }
        (ok, bad)
    }
}

fn channel_changes(install: &Install) -> BTreeMap<String, u64> {
    install
        .channels
        .iter()
        .filter_map(|c| Some((c.name.clone(), c.build.as_ref()?.change?)))
        .collect()
}

/// How an install id was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IdOrigin {
    Known,
    /// Matched a stored install whose path is gone, by a loose file in `outputs.json`.
    Relinked {
        old_path: PathBuf,
    },
    New,
}

/// Look up the id of `install` without changing anything. Returns the id (or `None` for an
/// install never seen) and, when it would be re-linked, the stored entry it matches.
pub fn lookup_install(
    config: &Config,
    outputs: &Outputs,
    install: &Install,
) -> Option<(String, IdOrigin)> {
    if let Some(e) = config.find_by_path(&install.root) {
        return Some((e.id.clone(), IdOrigin::Known));
    }
    // Re-link on an outputs.json match only.
    let gone: Vec<&InstallEntry> = config
        .installs
        .iter()
        .filter(|e| !e.path.exists())
        .collect();
    if gone.is_empty() {
        return None;
    }
    for ch in &install.channels {
        let Ok(Some(ini)) = find_existing_ci(&ch.dir, LOOSE_INI) else {
            continue;
        };
        let Ok(sha) = fsutil::sha256_file(&ini) else {
            continue;
        };
        let ids: Vec<&str> = outputs
            .entries
            .iter()
            .filter(|o| o.sha256 == sha)
            .map(|o| o.install_id.as_str())
            .collect();
        if let Some(e) = gone.iter().find(|e| ids.contains(&e.id.as_str())) {
            return Some((
                e.id.clone(),
                IdOrigin::Relinked {
                    old_path: e.path.clone(),
                },
            ));
        }
    }
    None
}

/// Stored installs whose path is gone and whose channel names and change numbers equal the
/// ones found now. The GUI asks "Is this the same install, moved?"; the CLI never re-links on
/// this alone.
pub fn weak_relink_candidates<'a>(config: &'a Config, install: &Install) -> Vec<&'a InstallEntry> {
    let now = channel_changes(install);
    config
        .installs
        .iter()
        .filter(|e| !e.path.exists() && !e.channels.is_empty() && e.channels == now)
        .collect()
}

/// Find or create the id of `install` and save the config. Used by commands that write.
pub fn register_install(
    dirs: &AppDirs,
    config: &mut Config,
    outputs: &Outputs,
    install: &Install,
) -> std::io::Result<(String, IdOrigin)> {
    let (id, origin) = match lookup_install(config, outputs, install) {
        Some(found) => found,
        None => (fsutil::random_id(8), IdOrigin::New),
    };
    let changes = channel_changes(install);
    let before = config.clone();
    match config.installs.iter_mut().find(|e| e.id == id) {
        Some(e) => {
            e.path = install.root.clone();
            e.channels = changes;
        }
        None => config.installs.push(InstallEntry {
            id: id.clone(),
            path: install.root.clone(),
            channels: changes,
        }),
    }
    // Write only when something changed: `apply --if-stale` must stay a cheap no-op.
    if *config != before || !dirs.config_toml().exists() {
        config.save(dirs)?;
    }
    Ok((id, origin))
}

/// `Data/Localization/english/global.ini`, in the spelling the game uses on Windows.
pub const LOOSE_INI: &[&str] = &["Data", "Localization", "english", "global.ini"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outputs {
    /// Newest last.
    #[serde(default)]
    pub entries: Vec<OutputEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputEntry {
    pub sha256: String,
    pub install_id: String,
    pub channel: String,
    pub change: Option<u64>,
    pub time: String,
}

impl Outputs {
    pub fn load(dirs: &AppDirs) -> std::io::Result<Self> {
        Ok(read_json(&dirs.outputs_json())?.unwrap_or_default())
    }

    pub fn contains(&self, sha256: &str) -> bool {
        self.entries.iter().any(|e| e.sha256 == sha256)
    }

    /// Add an entry (moving an existing equal hash to the end) and keep the newest 200.
    pub fn add(&mut self, entry: OutputEntry) {
        self.entries.retain(|e| {
            !(e.sha256 == entry.sha256
                && e.install_id == entry.install_id
                && e.channel == entry.channel)
        });
        self.entries.push(entry);
        if self.entries.len() > OUTPUTS_KEEP {
            let drop = self.entries.len() - OUTPUTS_KEEP;
            self.entries.drain(..drop);
        }
    }

    pub fn save(&self, dirs: &AppDirs) -> std::io::Result<()> {
        write_json(&dirs.outputs_json(), self)
    }
}

/// `[data] prebuilt_dumps` in `config.toml`: Settings -> Game data -> "Download prebuilt
/// game data" (on unless set to false). The app downloads with it; the command-line tool and
/// the MCP server read it only to know whether a dataset the app downloaded may be served.
pub fn prebuilt_dumps(cfg: &Config) -> bool {
    cfg.extra
        .get("data")
        .and_then(|t| t.as_table())
        .and_then(|t| t.get("prebuilt_dumps"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(true)
}

/// Set `[data] prebuilt_dumps` (the default, on, is stored as no key).
pub fn set_prebuilt_dumps(cfg: &mut Config, on: bool) {
    let t = cfg
        .extra
        .entry("data")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    if on {
        t.remove("prebuilt_dumps");
    } else {
        t.insert("prebuilt_dumps".into(), toml::Value::Boolean(false));
    }
    if t.is_empty() {
        cfg.extra.remove("data");
    }
}

/// `[window]` in `config.toml`: Settings -> Window in the app (the command-line tool never
/// reads it). Every switch is off unless set to true; off is stored as no key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowPrefs {
    /// `close_to_tray`: closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// `minimize_to_tray`: minimizing the window hides it to the tray.
    pub minimize_to_tray: bool,
    /// `start_minimized`: the app starts without showing its window.
    pub start_minimized: bool,
    /// `start_to_taskbar`: with `start_minimized`, the window starts on the taskbar, not in the
    /// tray. Off (the tray where there is one) is what it did before this key.
    pub start_to_taskbar: bool,
}

impl WindowPrefs {
    /// Any switch that uses the tray is on: the app keeps a tray icon. Starting on the taskbar
    /// needs none.
    pub fn any(&self) -> bool {
        self.close_to_tray
            || self.minimize_to_tray
            || (self.start_minimized && !self.start_to_taskbar)
    }

    fn keys(&self) -> [(&'static str, bool); 4] {
        [
            ("close_to_tray", self.close_to_tray),
            ("minimize_to_tray", self.minimize_to_tray),
            ("start_minimized", self.start_minimized),
            ("start_to_taskbar", self.start_to_taskbar),
        ]
    }
}

/// The `[window]` switches (a missing or non-boolean key is off).
pub fn window_prefs(cfg: &Config) -> WindowPrefs {
    let t = cfg.extra.get("window").and_then(|t| t.as_table());
    let on = |k: &str| {
        t.and_then(|t| t.get(k))
            .and_then(toml::Value::as_bool)
            .unwrap_or(false)
    };
    WindowPrefs {
        close_to_tray: on("close_to_tray"),
        minimize_to_tray: on("minimize_to_tray"),
        start_minimized: on("start_minimized"),
        start_to_taskbar: on("start_to_taskbar"),
    }
}

/// Set the `[window]` switches; other keys in the table stay.
pub fn set_window_prefs(cfg: &mut Config, p: WindowPrefs) {
    let t = cfg
        .extra
        .entry("window")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    for (k, on) in p.keys() {
        if on {
            t.insert(k.into(), toml::Value::Boolean(true));
        } else {
            t.remove(k);
        }
    }
    if t.is_empty() {
        cfg.extra.remove("window");
    }
}

/// The `[plugins]` table's key in [`Config::extra`]: one sub-table per plugin id
/// (`[plugins."tools.starorg.devtools"]`), its options as booleans (v2-plugin-host.md,
/// "Options"). Only the app reads it.
pub const PLUGINS: &str = "plugins";

/// The saved options of plugin `id`; `None` when it has no table (nothing was ever saved).
pub fn plugin_options(cfg: &Config, id: &str) -> Option<BTreeMap<String, bool>> {
    let t = cfg.extra.get(PLUGINS)?.as_table()?.get(id)?.as_table()?;
    Some(
        t.iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_bool()?)))
            .collect(),
    )
}

/// The saved choices of plugin `id` (its text values); empty when it has none.
pub fn plugin_choices(cfg: &Config, id: &str) -> BTreeMap<String, String> {
    let Some(t) = cfg
        .extra
        .get(PLUGINS)
        .and_then(toml::Value::as_table)
        .and_then(|all| all.get(id))
        .and_then(toml::Value::as_table)
    else {
        return BTreeMap::new();
    };
    t.iter()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
        .collect()
}

/// Save one choice of plugin `id`; its other keys and other plugins' tables stay.
pub fn set_plugin_choice(cfg: &mut Config, id: &str, key: &str, value: &str) {
    plugin_table(cfg, id).insert(key.into(), toml::Value::String(value.into()));
}

/// Save options of plugin `id`; its other keys and other plugins' tables stay.
pub fn set_plugin_options(cfg: &mut Config, id: &str, values: &[(&str, bool)]) {
    let t = plugin_table(cfg, id);
    for (k, on) in values {
        t.insert((*k).into(), toml::Value::Boolean(*on));
    }
}

/// Plugin `id`'s table, made when missing (or not a table).
fn plugin_table<'a>(cfg: &'a mut Config, id: &str) -> &'a mut toml::Table {
    let all = cfg
        .extra
        .entry(PLUGINS)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !all.is_table() {
        *all = toml::Value::Table(toml::Table::new());
    }
    let all = all.as_table_mut().expect("table");
    let t = all
        .entry(id)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    t.as_table_mut().expect("table")
}

/// The data groups of `[relay.groups]`, every one off unless set to true. Plain switches: what
/// each group sends is decided by the app (the CLI and the MCP server never read `[relay]`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelayGroupPrefs {
    pub ship: bool,
    pub pilot: bool,
    pub flight: bool,
    pub location: bool,
    pub crime: bool,
    pub contract: bool,
}

impl RelayGroupPrefs {
    fn keys(&self) -> [(&'static str, bool); 6] {
        [
            ("ship", self.ship),
            ("pilot", self.pilot),
            ("flight", self.flight),
            ("location", self.location),
            ("crime", self.crime),
            ("contract", self.contract),
        ]
    }
}

/// `[relay]` in `config.toml`: Settings -> Live telemetry -> "Share with a relay" in the app
/// (docs/plans/specs/telemetry-relay.md). An absent section is everything off: the switch off,
/// no address, no room, every group off. No secret is ever stored here: the relay token and
/// the room password or invite live in the OS keyring (the app's `tokens.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelayPrefs {
    /// `plugin`: the Telemetry relay is part of the user's app (its switch in the Plugins list).
    /// Off, also for every 1.x file: nothing of the relay runs, asks the keyring or shows.
    pub plugin: bool,
    /// `enabled`: the user's own switch for sharing (off unless set to true).
    pub enabled: bool,
    /// `consent`: the version of the question the user answered with Start sharing
    /// ([`RELAY_CONSENT`]); 0: none. Written only with `enabled`, gone when it is off. 1.x never
    /// wrote it, so a switch left on there does not count here ([`RelayPrefs::sharing`]).
    pub consent: u32,
    /// `was_on`: sharing was on before an update and was switched off for it; the app asks once
    /// whether to start it again.
    pub was_on: bool,
    /// `address`: the relay origin the user typed (validated by the app); empty: none.
    pub address: String,
    /// `room`: the room name; empty: none.
    pub room: String,
    /// `room_id`: the id the relay gave [`Self::room`] at the last join (32 lowercase hex; not a
    /// secret; only from relays with room ids). Dropped whenever the address or the room
    /// changes. `None`: not known (an older relay, or not joined since).
    pub room_id: Option<String>,
    /// `member_name`: the name shown in the room; `None`: the name in the sign-in.
    pub member_name: Option<String>,
    /// `team`: See my team, the user's own switch, apart from sharing (off unless set to true).
    pub team: bool,
    /// `[relay.groups]`.
    pub groups: RelayGroupPrefs,
    /// `on_start`: what the app does at launch with a room that was on when it last closed.
    pub on_start: RelayOnStart,
    /// `leave_after_min`: leave the room once the game has been closed this long.
    pub leave_after: RelayLeaveAfter,
    /// `resume`: what was on before the app switched it off by itself (at launch, or after the
    /// game was closed for [`Self::leave_after`]); what "Reconnect" turns on again.
    pub resume: RelayResume,
}

/// `[relay] on_start`: `"ask"` (the default, also for a missing or unknown value) or
/// `"reconnect"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RelayOnStart {
    /// Sharing and See my team left on are switched off at launch; the app asks.
    #[default]
    Ask,
    /// What was on connects again by itself (the behaviour before 2.1).
    Reconnect,
}

/// `[relay] leave_after_min`: minutes, 5 to 15 (a value outside is clamped when read; the file
/// is not rewritten for it), or 0 for never. Missing: [`Self::DEFAULT_MIN`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelayLeaveAfter(Option<u32>);

impl Default for RelayLeaveAfter {
    fn default() -> Self {
        Self(Some(Self::DEFAULT_MIN))
    }
}

impl RelayLeaveAfter {
    pub const DEFAULT_MIN: u32 = 10;
    pub const MIN: u32 = 5;
    pub const MAX: u32 = 15;
    /// Never leave by itself.
    pub const NEVER: Self = Self(None);

    /// `minutes` clamped to 5..=15; 0: never.
    pub fn minutes(minutes: u32) -> Self {
        match minutes {
            0 => Self::NEVER,
            m => Self(Some(m.clamp(Self::MIN, Self::MAX))),
        }
    }

    /// The minutes, `None` for never.
    pub fn get(self) -> Option<u32> {
        self.0
    }
}

/// A relay room id: exactly 32 lowercase hex characters (sc-tel-relay `welcome.room_id`).
pub fn relay_room_id_ok(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `[relay] resume`: `["share", "team"]`, either or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelayResume {
    pub share: bool,
    pub team: bool,
}

impl RelayResume {
    pub fn any(self) -> bool {
        self.share || self.team
    }
}

/// What [`RelayPrefs::consent`] must be for sharing to run: 2, the 2.x Start sharing.
pub const RELAY_CONSENT: u32 = 2;

impl RelayPrefs {
    /// Sharing is on by the user's own Start sharing in this major version.
    pub fn sharing(&self) -> bool {
        self.enabled && self.consent >= RELAY_CONSENT
    }

    /// Switched on or off by the user: on carries the consent, off ends it.
    pub fn switched(self, on: bool) -> Self {
        Self {
            enabled: on,
            consent: if on { RELAY_CONSENT } else { 0 },
            was_on: false,
            ..self
        }
    }
}

/// The `[relay]` settings (a missing or mistyped key is off or empty).
pub fn relay_prefs(cfg: &Config) -> RelayPrefs {
    let t = cfg.extra.get(RELAY).and_then(|t| t.as_table());
    let get = |k: &str| t.and_then(|t| t.get(k));
    let text = |k: &str| {
        get(k)
            .and_then(toml::Value::as_str)
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    let g = get("groups").and_then(|g| g.as_table());
    let on = |k: &str| {
        g.and_then(|g| g.get(k))
            .and_then(toml::Value::as_bool)
            .unwrap_or(false)
    };
    let member = text("member_name");
    let room_id = Some(text("room_id")).filter(|s| relay_room_id_ok(s));
    let resume = get("resume").and_then(toml::Value::as_array);
    let resumes = |k: &str| resume.is_some_and(|a| a.iter().any(|v| v.as_str() == Some(k)));
    RelayPrefs {
        room_id,
        on_start: match get("on_start").and_then(toml::Value::as_str) {
            Some("reconnect") => RelayOnStart::Reconnect,
            _ => RelayOnStart::Ask,
        },
        leave_after: match get("leave_after_min") {
            None => RelayLeaveAfter::default(),
            Some(v) => match v.as_integer() {
                Some(0) => RelayLeaveAfter::NEVER,
                // Out of range: clamped (below 0 to the shortest, never to "never").
                Some(n) => RelayLeaveAfter::minutes(u32::try_from(n.max(1)).unwrap_or(u32::MAX)),
                // `false` is never too; any other type: the default.
                None if v.as_bool() == Some(false) => RelayLeaveAfter::NEVER,
                None => RelayLeaveAfter::default(),
            },
        },
        resume: RelayResume {
            share: resumes("share"),
            team: resumes("team"),
        },
        enabled: get("enabled")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        consent: get("consent")
            .and_then(toml::Value::as_integer)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0),
        plugin: get("plugin")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        was_on: get("was_on")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        team: get("team").and_then(toml::Value::as_bool).unwrap_or(false),
        address: text("address"),
        room: text("room"),
        member_name: (!member.is_empty()).then_some(member),
        groups: RelayGroupPrefs {
            ship: on("ship"),
            pilot: on("pilot"),
            flight: on("flight"),
            location: on("location"),
            crime: on("crime"),
            contract: on("contract"),
        },
    }
}

/// The `[relay]` table's key in [`Config::extra`].
const RELAY: &str = "relay";

/// Change `[relay]` in `config.toml`: read, change, write under the patch-repos lock (the
/// lock [`Config::save`] holds). Only `[relay]` is written, from a copy read under the lock;
/// nothing is written when `f` changed nothing. A `Config::save` of a copy loaded earlier keeps
/// what this wrote.
pub fn update_relay_prefs<T>(
    dirs: &AppDirs,
    f: impl FnOnce(&mut RelayPrefs) -> T,
) -> Result<T, String> {
    crate::source::patch_repo::with_lock(dirs, || {
        let mut cfg = Config::load(dirs).map_err(|e| e.to_string())?;
        let before = relay_prefs(&cfg);
        let mut prefs = before.clone();
        let out = f(&mut prefs);
        if prefs != before {
            set_relay_prefs(&mut cfg, &prefs);
            cfg.write_locked(dirs).map_err(|e| e.to_string())?;
        }
        Ok(out)
    })
}

/// Set the `[relay]` settings in `cfg`. Off and empty values are stored as no key; keys the
/// app does not know stay; a section left empty is removed. [`Config::save`] never writes them:
/// `config.toml` gets them through [`update_relay_prefs`].
pub fn set_relay_prefs(cfg: &mut Config, p: &RelayPrefs) {
    let t = cfg
        .extra
        .entry(RELAY)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    let mut put_text = |k: &str, v: &str| {
        if v.trim().is_empty() {
            t.remove(k);
        } else {
            t.insert(k.into(), toml::Value::String(v.trim().to_string()));
        }
    };
    put_text("address", &p.address);
    put_text("room", &p.room);
    put_text("member_name", p.member_name.as_deref().unwrap_or(""));
    if p.enabled {
        t.insert("enabled".into(), toml::Value::Boolean(true));
    } else {
        t.remove("enabled");
    }
    if p.enabled && p.consent > 0 {
        t.insert("consent".into(), toml::Value::Integer(i64::from(p.consent)));
    } else {
        t.remove("consent");
    }
    if p.plugin {
        t.insert("plugin".into(), toml::Value::Boolean(true));
    } else {
        t.remove("plugin");
    }
    if p.was_on {
        t.insert("was_on".into(), toml::Value::Boolean(true));
    } else {
        t.remove("was_on");
    }
    if p.team {
        t.insert("team".into(), toml::Value::Boolean(true));
    } else {
        t.remove("team");
    }
    match p.on_start {
        RelayOnStart::Reconnect => {
            t.insert("on_start".into(), toml::Value::String("reconnect".into()));
        }
        RelayOnStart::Ask => {
            t.remove("on_start");
        }
    }
    if p.leave_after == RelayLeaveAfter::default() {
        t.remove("leave_after_min");
    } else {
        let m = p.leave_after.get().unwrap_or(0);
        t.insert("leave_after_min".into(), toml::Value::Integer(i64::from(m)));
    }
    match p.room_id.as_deref().filter(|s| relay_room_id_ok(s)) {
        Some(id) => {
            t.insert("room_id".into(), toml::Value::String(id.into()));
        }
        None => {
            t.remove("room_id");
        }
    }
    let resume: Vec<toml::Value> = [("share", p.resume.share), ("team", p.resume.team)]
        .into_iter()
        .filter(|(_, on)| *on)
        .map(|(k, _)| toml::Value::String(k.into()))
        .collect();
    if resume.is_empty() {
        t.remove("resume");
    } else {
        t.insert("resume".into(), toml::Value::Array(resume));
    }
    let g = t
        .entry("groups")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !g.is_table() {
        *g = toml::Value::Table(toml::Table::new());
    }
    let gt = g.as_table_mut().expect("table");
    for (k, on) in p.groups.keys() {
        if on {
            gt.insert(k.into(), toml::Value::Boolean(true));
        } else {
            gt.remove(k);
        }
    }
    if gt.is_empty() {
        t.remove("groups");
    }
    if t.is_empty() {
        cfg.extra.remove(RELAY);
    }
}

/// The `[mcp]` table's key in [`Config::extra`].
const MCP: &str = "mcp";

/// `[mcp] design_drafts` in `config.toml`: "Let an assistant draft cockpit designs", on the
/// Local MCP server's page (docs/plans/specs/mcp-cockpit-designs.md). Off unless set to true.
/// Both transports of the MCP server read it at every tool list and call.
pub fn mcp_design_drafts(cfg: &Config) -> bool {
    cfg.extra
        .get(MCP)
        .and_then(|t| t.get("design_drafts"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}

/// Set `[mcp] design_drafts` in `config.toml` (off is stored as no key), from a copy read under
/// the lock [`Config::save`] holds; a save of a copy loaded earlier keeps what this wrote.
pub fn update_mcp_design_drafts(dirs: &AppDirs, on: bool) -> Result<(), String> {
    crate::source::patch_repo::with_lock(dirs, || {
        let mut cfg = Config::load(dirs).map_err(|e| e.to_string())?;
        if mcp_design_drafts(&cfg) == on {
            return Ok(());
        }
        let mut t = match cfg.extra.remove(MCP) {
            Some(toml::Value::Table(t)) => t,
            _ => toml::Table::new(),
        };
        if on {
            t.insert("design_drafts".into(), toml::Value::Boolean(true));
        } else {
            t.remove("design_drafts");
        }
        if !t.is_empty() {
            cfg.extra.insert(MCP.into(), toml::Value::Table(t));
        }
        cfg.write_locked(dirs).map_err(|e| e.to_string())
    })
}

/// The port the telemetry bridge listens on unless `[bridge] port` says otherwise (the one the
/// sc-telemetry bridge and its two consumers use).
pub const BRIDGE_PORT: u16 = 8765;

/// `[bridge]` in `config.toml`: Settings -> Experimental -> "Telemetry bridge" in the app
/// (docs/plans/specs/sc-telemetry-port.md, track D). The app reads it; the command-line tool
/// and the MCP server never do. An absent section is the bridge off on [`BRIDGE_PORT`] with
/// key presses refused. Defaults are stored as no key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgePrefs {
    /// `enabled`: the user's own switch (off unless set to true). Saved once turned on.
    pub enabled: bool,
    /// `port`: the loopback port (1-65535; a missing, zero or mistyped value is
    /// [`BRIDGE_PORT`]).
    pub port: u16,
    /// `allow_triggers`: key presses from bridge clients (off unless set to true; the game
    /// actions switch must be on as well).
    pub allow_triggers: bool,
    /// `approved`: the dangerous actions the user lets bridge clients press (each still sent
    /// with the client's own confirmation). Empty unless set; sorted, no repeats, only names
    /// of 1-64 characters of a-z, 0-9 and _ (the app keeps only its dangerous ones).
    pub approved: Vec<String>,
}

impl Default for BridgePrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            port: BRIDGE_PORT,
            allow_triggers: false,
            approved: Vec::new(),
        }
    }
}

/// A game action name as the game spells them (`^[a-z0-9_]{1,64}$`, or its one name with
/// capitals): the rule of `starorg_telemetry::trigger::valid_action_name`.
fn action_name_ok(n: &str) -> bool {
    n == "toggleEquipHelmet"
        || ((1..=64).contains(&n.len())
            && n.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
}

/// Sorted, without repeats or names that are not action names.
fn clean_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = names
        .into_iter()
        .filter(|n| action_name_ok(n))
        .map(str::to_owned)
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The `[bridge]` settings (a missing or mistyped key is its default).
pub fn bridge_prefs(cfg: &Config) -> BridgePrefs {
    let t = cfg.extra.get("bridge").and_then(|t| t.as_table());
    let get = |k: &str| t.and_then(|t| t.get(k));
    let on = |k: &str| get(k).and_then(toml::Value::as_bool).unwrap_or(false);
    BridgePrefs {
        enabled: on("enabled"),
        port: get("port")
            .and_then(toml::Value::as_integer)
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .unwrap_or(BRIDGE_PORT),
        allow_triggers: on("allow_triggers"),
        approved: clean_names(
            get("approved")
                .and_then(toml::Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(toml::Value::as_str),
        ),
    }
}

/// Set the `[bridge]` settings. Defaults are stored as no key (a port of 0 is the default);
/// keys the app does not know stay; a section left empty is removed.
pub fn set_bridge_prefs(cfg: &mut Config, p: &BridgePrefs) {
    let t = cfg
        .extra
        .entry("bridge")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    for (k, on) in [("enabled", p.enabled), ("allow_triggers", p.allow_triggers)] {
        if on {
            t.insert(k.into(), toml::Value::Boolean(true));
        } else {
            t.remove(k);
        }
    }
    let approved = clean_names(p.approved.iter().map(String::as_str));
    if approved.is_empty() {
        t.remove("approved");
    } else {
        t.insert(
            "approved".into(),
            toml::Value::Array(approved.into_iter().map(toml::Value::String).collect()),
        );
    }
    if p.port == BRIDGE_PORT || p.port == 0 {
        t.remove("port");
    } else {
        t.insert("port".into(), toml::Value::Integer(i64::from(p.port)));
    }
    if t.is_empty() {
        cfg.extra.remove("bridge");
    }
}

/// The LAN view's default port (`[lan] port`); the bridge's is [`BRIDGE_PORT`].
pub const LAN_PORT: u16 = 8766;

/// `config.toml` `[lan]`: the LAN view (docs/plans/specs/telemetry-lan-view.md). Read by the
/// desktop app only. An absent section is LAN view off on [`LAN_PORT`], address automatic. No
/// secret and no paired device is ever in this file (the devices are `lan-devices.json`, the
/// one secret is in the OS keyring).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanPrefs {
    /// `enabled`: the user's own switch (off unless set to true).
    pub enabled: bool,
    /// `bind`: a typed private IPv4 address to listen on, as text. `None` (no key): automatic,
    /// the app finds this PC's address at every start. A typed address is checked again
    /// before every start; one that is gone is never replaced by another one.
    pub bind: Option<String>,
    /// `port`: 1-65535 (a missing, zero or mistyped value is [`LAN_PORT`]).
    pub port: u16,
}

impl Default for LanPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            bind: None,
            port: LAN_PORT,
        }
    }
}

/// The `[lan]` settings (a missing or mistyped key is its default).
pub fn lan_prefs(cfg: &Config) -> LanPrefs {
    let t = cfg.extra.get("lan").and_then(|t| t.as_table());
    let get = |k: &str| t.and_then(|t| t.get(k));
    LanPrefs {
        enabled: get("enabled")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        bind: get("bind")
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 45)
            .map(str::to_owned),
        port: get("port")
            .and_then(toml::Value::as_integer)
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .unwrap_or(LAN_PORT),
    }
}

/// Set the `[lan]` settings. Defaults are stored as no key; keys the app does not know stay;
/// a section left empty is removed.
pub fn set_lan_prefs(cfg: &mut Config, p: &LanPrefs) {
    let t = cfg
        .extra
        .entry("lan")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    if p.enabled {
        t.insert("enabled".into(), toml::Value::Boolean(true));
    } else {
        t.remove("enabled");
    }
    match p.bind.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(b) => {
            t.insert("bind".into(), toml::Value::String(b.to_owned()));
        }
        None => {
            t.remove("bind");
        }
    }
    if p.port == LAN_PORT || p.port == 0 {
        t.remove("port");
    } else {
        t.insert("port".into(), toml::Value::Integer(i64::from(p.port)));
    }
    if t.is_empty() {
        cfg.extra.remove("lan");
    }
}

/// The stream overlay's default port (`[overlay] port`); never moves on its own.
pub const OVERLAY_PORT: u16 = 8768;
/// OBS's own WebSocket server's default port (`[overlay] obs_port`, "Add to OBS").
pub const OBS_WEBSOCKET_PORT: u16 = 4455;

/// `config.toml` `[overlay]`: the stream overlay for OBS (docs/plans/specs/obs-overlay.md).
/// Read by the desktop app only. An absent section is the overlay off on [`OVERLAY_PORT`]
/// with every overlay at its preset. No secret is ever in this section (the overlay has none;
/// OBS's WebSocket password is never written here).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayPrefs {
    /// `enabled`: the user's own switch (off unless set to true).
    pub enabled: bool,
    /// `port`: 1-65535 on 127.0.0.1 (a missing, zero or mistyped value is [`OVERLAY_PORT`]).
    pub port: u16,
    /// `[overlay.views.<id>]`: per overlay, only the keys that differ from its preset. The
    /// app reads and checks them (`crate::overlay` in the app); kept here as written.
    pub views: toml::Table,
    /// `obs_port`: OBS's WebSocket server on 127.0.0.1 for "Add to OBS" (a missing, zero or
    /// mistyped value is [`OBS_WEBSOCKET_PORT`]).
    pub obs_port: u16,
}

impl Default for OverlayPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            port: OVERLAY_PORT,
            views: toml::Table::new(),
            obs_port: OBS_WEBSOCKET_PORT,
        }
    }
}

/// The `[overlay]` settings (a missing or mistyped key is its default).
pub fn overlay_prefs(cfg: &Config) -> OverlayPrefs {
    let t = cfg.extra.get("overlay").and_then(|t| t.as_table());
    let get = |k: &str| t.and_then(|t| t.get(k));
    OverlayPrefs {
        enabled: get("enabled")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        port: get("port")
            .and_then(toml::Value::as_integer)
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .unwrap_or(OVERLAY_PORT),
        views: get("views")
            .and_then(toml::Value::as_table)
            .cloned()
            .unwrap_or_default(),
        obs_port: get("obs_port")
            .and_then(toml::Value::as_integer)
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .unwrap_or(OBS_WEBSOCKET_PORT),
    }
}

/// Set the `[overlay]` settings. Defaults are stored as no key; an empty view table is
/// removed; keys the app does not know stay; a section left empty is removed.
pub fn set_overlay_prefs(cfg: &mut Config, p: &OverlayPrefs) {
    let t = cfg
        .extra
        .entry("overlay")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    if p.enabled {
        t.insert("enabled".into(), toml::Value::Boolean(true));
    } else {
        t.remove("enabled");
    }
    if p.port == OVERLAY_PORT || p.port == 0 {
        t.remove("port");
    } else {
        t.insert("port".into(), toml::Value::Integer(i64::from(p.port)));
    }
    if p.obs_port == OBS_WEBSOCKET_PORT || p.obs_port == 0 {
        t.remove("obs_port");
    } else {
        t.insert(
            "obs_port".into(),
            toml::Value::Integer(i64::from(p.obs_port)),
        );
    }
    let views: toml::Table = p
        .views
        .iter()
        .filter(|(_, v)| v.as_table().is_some_and(|t| !t.is_empty()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if views.is_empty() {
        t.remove("views");
    } else {
        t.insert("views".into(), toml::Value::Table(views));
    }
    if t.is_empty() {
        cfg.extra.remove("overlay");
    }
}

/// How a design's canvas goes on the monitor (`[game_overlay] fit`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameOverlayFit {
    /// The canvas stays together, put on the monitor by [`GameOverlayAnchor`].
    #[default]
    Keep,
    /// Each part keeps its size and its distance from the nearest edges of the monitor.
    Spread,
}

/// Where the canvas goes on a monitor of another shape (`[game_overlay] anchor`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameOverlayAnchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// `config.toml` `[game_overlay]`: one overlay design over the running game
/// (docs/plans/specs/game-overlay.md). Read by the desktop app only. An absent section is the
/// game overlay off. No value from the game is ever in this section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameOverlayPrefs {
    pub enabled: bool,
    /// The design shown, `overlay-1` to `overlay-8`; none: nothing shows.
    pub design: Option<String>,
    /// The chosen monitor, by name and origin in physical px. No origin: the primary monitor.
    pub monitor_name: Option<String>,
    pub monitor_x: Option<i64>,
    pub monitor_y: Option<i64>,
    /// 0.25 to 2.0, on top of the size that fits the monitor.
    pub scale: f64,
    /// 0.2 to 1.0.
    pub opacity: f64,
    pub fit: GameOverlayFit,
    pub anchor: GameOverlayAnchor,
    /// Show CrimeStat, whatever the design says for a stream.
    pub crime_stat: bool,
    /// Only while the game is in front, where the system can tell.
    pub front_only: bool,
}

impl Default for GameOverlayPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            design: None,
            monitor_name: None,
            monitor_x: None,
            monitor_y: None,
            scale: 1.0,
            opacity: 1.0,
            fit: GameOverlayFit::Keep,
            anchor: GameOverlayAnchor::Center,
            crime_stat: false,
            front_only: true,
        }
    }
}

impl GameOverlayPrefs {
    pub const KEYS: [&str; 11] = [
        "enabled",
        "design",
        "monitor_name",
        "monitor_x",
        "monitor_y",
        "scale",
        "opacity",
        "fit",
        "anchor",
        "crime_stat",
        "front_only",
    ];

    /// These settings with `key` set (`None`: its default). `None` for an unknown key and for a
    /// value the key cannot have.
    pub fn with(&self, key: &str, value: Option<toml::Value>) -> Option<Self> {
        if !Self::KEYS.contains(&key) {
            return None;
        }
        let mut t = toml::Table::try_from(self).ok()?;
        match value {
            Some(v) => t.insert(key.to_owned(), v),
            None => t.remove(key),
        };
        let mut p: Self = t.try_into().ok()?;
        let slot = |d: &str| matches!(d.strip_prefix("overlay-"), Some(n) if n.len() == 1 && ("1"..="8").contains(&n));
        // NaN is in no range.
        let ok = p.design.as_deref().is_none_or(slot)
            && (0.25..=2.0).contains(&p.scale)
            && (0.2..=1.0).contains(&p.opacity)
            && p.monitor_name.as_ref().is_none_or(|n| n.len() <= 256);
        let cents = |v: f64| (v * 100.0).round() / 100.0;
        (p.scale, p.opacity) = (cents(p.scale), cents(p.opacity));
        ok.then_some(p)
    }

    /// The chosen monitor's origin, when one is chosen.
    pub fn monitor_at(&self) -> Option<(i64, i64)> {
        self.monitor_x.zip(self.monitor_y)
    }
}

/// The `[game_overlay]` settings (a missing key, or a value it cannot have, is its default).
pub fn game_overlay_prefs(cfg: &Config) -> GameOverlayPrefs {
    let t = cfg.extra.get("game_overlay").and_then(|t| t.as_table());
    GameOverlayPrefs::KEYS
        .iter()
        .filter_map(|k| Some((k, t?.get(*k)?)))
        .fold(GameOverlayPrefs::default(), |p, (k, v)| {
            p.with(k, Some(v.clone())).unwrap_or(p)
        })
}

/// Set the `[game_overlay]` settings. Defaults are stored as no key; keys the app does not know
/// stay; a section left empty is removed.
pub fn set_game_overlay_prefs(cfg: &mut Config, p: &GameOverlayPrefs) {
    let table = |p: &GameOverlayPrefs| toml::Table::try_from(p).expect("plain settings");
    let (now, default) = (table(p), table(&GameOverlayPrefs::default()));
    let t = cfg
        .extra
        .entry("game_overlay")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    for k in GameOverlayPrefs::KEYS {
        match now.get(k) {
            Some(v) if default.get(k) != Some(v) => t.insert(k.to_owned(), v.clone()),
            _ => t.remove(k),
        };
    }
    if t.is_empty() {
        cfg.extra.remove("game_overlay");
    }
}

/// `config.toml` `[hotkeys]`: the app's global keys (docs/plans/specs/hotkeys.md). Read by the
/// desktop app only; an absent section is off. The app checks the names and the keys: this keeps
/// text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotkeyPrefs {
    pub enabled: bool,
    /// The player's own key by action; empty text: none. An action without an entry has its default.
    pub keys: BTreeMap<String, String>,
}

/// The `[hotkeys]` settings (a value of the wrong kind is its default).
pub fn hotkey_prefs(cfg: &Config) -> HotkeyPrefs {
    let t = cfg.extra.get("hotkeys").and_then(|t| t.as_table());
    HotkeyPrefs {
        enabled: t
            .and_then(|t| t.get("enabled")?.as_bool())
            .unwrap_or_default(),
        keys: t
            .and_then(|t| t.get("keys")?.as_table())
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect(),
    }
}

/// Set the `[hotkeys]` settings. Defaults are stored as no key; keys the app does not know stay; a
/// section left empty is removed.
pub fn set_hotkey_prefs(cfg: &mut Config, p: &HotkeyPrefs) {
    let mut t = match cfg.extra.remove("hotkeys") {
        Some(toml::Value::Table(t)) => t,
        _ => toml::Table::new(),
    };
    t.remove("keys");
    t.remove("enabled");
    if p.enabled {
        t.insert("enabled".into(), true.into());
    }
    if !p.keys.is_empty() {
        let keys = p.keys.iter().map(|(k, v)| (k.clone(), v.clone().into()));
        t.insert("keys".into(), toml::Value::Table(keys.collect()));
    }
    if !t.is_empty() {
        cfg.extra.insert("hotkeys".into(), toml::Value::Table(t));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_overlay_prefs_are_off_and_keep_only_what_differs() {
        let mut c = Config::default();
        let d = game_overlay_prefs(&c);
        assert_eq!(d, GameOverlayPrefs::default());
        assert!(!d.enabled && !d.crime_stat && d.front_only && d.design.is_none());
        let p = GameOverlayPrefs {
            enabled: true,
            design: Some("overlay-3".into()),
            monitor_name: Some("MOCK-WIDE".into()),
            monitor_x: Some(-1920),
            monitor_y: Some(0),
            scale: 1.25,
            opacity: 0.8,
            fit: GameOverlayFit::Spread,
            anchor: GameOverlayAnchor::BottomRight,
            crime_stat: true,
            front_only: false,
        };
        set_game_overlay_prefs(&mut c, &p);
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("anchor = \"bottom-right\""), "{text}");
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(game_overlay_prefs(&back), p);
        assert_eq!(p.monitor_at(), Some((-1920, 0)));
        // A key this version does not know stays; the rest goes with the defaults.
        let mut c: Config = toml::from_str("[game_overlay]\nenabled = true\nlater = 1\n").unwrap();
        set_game_overlay_prefs(&mut c, &GameOverlayPrefs::default());
        let left = c.extra["game_overlay"].as_table().unwrap();
        assert_eq!(left.keys().collect::<Vec<_>>(), ["later"]);
        let mut c = back;
        set_game_overlay_prefs(&mut c, &GameOverlayPrefs::default());
        assert!(!c.extra.contains_key("game_overlay"));
    }

    #[test]
    fn hotkey_prefs_are_off_and_keep_what_they_do_not_know() {
        let mut c = Config::default();
        assert_eq!(hotkey_prefs(&c), HotkeyPrefs::default());
        let p = HotkeyPrefs {
            enabled: true,
            keys: [("overlay-toggle", "Ctrl+Alt+P"), ("overlay-build", "")]
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .into(),
        };
        set_hotkey_prefs(&mut c, &p);
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("[hotkeys.keys]"), "{text}");
        assert_eq!(hotkey_prefs(&toml::from_str(&text).unwrap()), p);
        set_hotkey_prefs(&mut c, &HotkeyPrefs::default());
        assert!(!c.extra.contains_key("hotkeys"));
        let mut odd: Config = toml::from_str(
            "[hotkeys]\nenabled = 1\nlater = 2\n[hotkeys.keys]\na = 3\nb = \"F13\"\n",
        )
        .unwrap();
        let p = hotkey_prefs(&odd);
        assert!(!p.enabled);
        assert_eq!(p.keys.keys().collect::<Vec<_>>(), ["b"]);
        set_hotkey_prefs(&mut odd, &HotkeyPrefs::default());
        let left = odd.extra["hotkeys"].as_table().unwrap();
        assert_eq!(left.keys().collect::<Vec<_>>(), ["later"]);
    }

    /// One bad value never takes the good ones with it.
    #[test]
    fn game_overlay_values_out_of_range_are_their_default() {
        let odd: Config = toml::from_str(
            "[game_overlay]\nenabled = 1\ndesign = \"overlay-9\"\nscale = 3\nopacity = 0.1\n\
             fit = \"stretch\"\nanchor = 4\nmonitor_x = \"left\"\ncrime_stat = true\n",
        )
        .unwrap();
        let p = game_overlay_prefs(&odd);
        let want = GameOverlayPrefs {
            crime_stat: true,
            ..Default::default()
        };
        assert_eq!(p, want);
        // A whole number is a number.
        let p = p.with("scale", Some(toml::Value::Integer(2))).unwrap();
        assert_eq!(p.scale, 2.0);
        assert_eq!(p.with("scale", None).unwrap().scale, 1.0);
        assert!(
            p.with("scale", Some(toml::Value::Float(f64::NAN)))
                .is_none()
        );
        assert!(p.with("no_such_key", None).is_none());
        for d in ["overlay-0", "overlay-12", "overlay-", "panel-1", ""] {
            assert!(p.with("design", Some(d.into())).is_none(), "{d}");
        }
    }

    #[test]
    fn overlay_prefs_are_off_on_8768_unless_set() {
        let mut c = Config::default();
        let d = overlay_prefs(&c);
        assert!(!d.enabled && d.port == 8768 && d.views.is_empty() && d.obs_port == 4455);
        let mut views = toml::Table::new();
        let mut ship = toml::Table::new();
        ship.insert("bg".into(), toml::Value::Integer(40));
        views.insert("ship-bar".into(), toml::Value::Table(ship));
        views.insert("alerts".into(), toml::Value::Table(toml::Table::new()));
        let p = OverlayPrefs {
            enabled: true,
            port: 8800,
            views,
            obs_port: 4466,
        };
        set_overlay_prefs(&mut c, &p);
        let back = overlay_prefs(&c);
        assert!(back.enabled && back.port == 8800 && back.obs_port == 4466);
        assert!(back.views.contains_key("ship-bar") && !back.views.contains_key("alerts"));
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("[overlay.views.ship-bar]"), "{text}");
        set_overlay_prefs(&mut c, &OverlayPrefs::default());
        assert!(
            !c.extra.contains_key("overlay"),
            "defaults leave no section"
        );
        let odd: Config =
            toml::from_str("[overlay]\nenabled = 1\nport = 0\nviews = 3\nobs_port = \"x\"\n")
                .unwrap();
        let o = overlay_prefs(&odd);
        assert!(!o.enabled && o.port == 8768 && o.views.is_empty() && o.obs_port == 4455);
    }

    #[test]
    fn lan_prefs_are_off_on_8766_without_an_address_unless_set() {
        let mut c = Config::default();
        assert_eq!(lan_prefs(&c), LanPrefs::default());
        let p = LanPrefs {
            enabled: true,
            bind: Some("192.168.1.20".into()),
            port: 8800,
        };
        set_lan_prefs(&mut c, &p);
        assert_eq!(lan_prefs(&c), p);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[lan]") && text.contains("bind = \"192.168.1.20\""),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(lan_prefs(&back), p);
        set_lan_prefs(&mut c, &LanPrefs::default());
        assert!(!c.extra.contains_key("lan"), "defaults leave no section");
        let odd: Config = toml::from_str("[lan]\nenabled = \"yes\"\nport = 0\nbind = 7\n").unwrap();
        assert_eq!(lan_prefs(&odd), LanPrefs::default());
    }

    #[test]
    fn bridge_prefs_are_off_on_8765_unless_set() {
        let mut c = Config::default();
        let d = bridge_prefs(&c);
        assert_eq!(d, BridgePrefs::default());
        assert!(!d.enabled && !d.allow_triggers && d.port == 8765);
        let p = BridgePrefs {
            enabled: true,
            port: 8766,
            allow_triggers: false,
            approved: Vec::new(),
        };
        set_bridge_prefs(&mut c, &p);
        assert_eq!(bridge_prefs(&c), p);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[bridge]")
                && text.contains("enabled = true")
                && text.contains("port = 8766")
                && !text.contains("allow_triggers"),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(bridge_prefs(&back), p);
        let all = BridgePrefs {
            allow_triggers: true,
            approved: vec!["v_eject".into(), "v_self_destruct".into()],
            ..p.clone()
        };
        set_bridge_prefs(&mut c, &all);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains(r#"approved = ["v_eject", "v_self_destruct"]"#),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(bridge_prefs(&back), all);
        // Approvals are cleaned on the way in and out: sorted, no repeats, no odd names.
        let hand: Config = toml::from_str(
            "[bridge]\napproved = [\"v_self_destruct\", \"V-Eject\", 5, \"v_eject\", \"v_eject\"]\n",
        )
        .unwrap();
        assert_eq!(bridge_prefs(&hand).approved, ["v_eject", "v_self_destruct"]);
        let hand: Config = toml::from_str("[bridge]\napproved = \"v_eject\"\n").unwrap();
        assert!(bridge_prefs(&hand).approved.is_empty());
        // Defaults: no section at all (the default port is no key).
        set_bridge_prefs(&mut c, &BridgePrefs::default());
        assert!(c.extra.is_empty(), "{:?}", c.extra);
        set_bridge_prefs(
            &mut c,
            &BridgePrefs {
                port: 0,
                ..BridgePrefs::default()
            },
        );
        assert!(c.extra.is_empty(), "port 0 is the default");
        // Hand edits: a mistyped or out-of-range value is its default, an unknown key stays.
        for bad in ["port = 0", "port = 70000", "port = -1", "port = \"8770\""] {
            let hand: Config =
                toml::from_str(&format!("[bridge]\nenabled = \"yes\"\n{bad}\n")).unwrap();
            assert_eq!(bridge_prefs(&hand), BridgePrefs::default(), "{bad}");
        }
        let mut hand: Config =
            toml::from_str("[bridge]\nenabled = true\nport = 9000\nfuture = 1\n").unwrap();
        assert_eq!(bridge_prefs(&hand).port, 9000);
        set_bridge_prefs(&mut hand, &BridgePrefs::default());
        let t = hand.extra["bridge"].as_table().unwrap();
        assert_eq!(t.keys().collect::<Vec<_>>(), ["future"], "{t:?}");
    }

    /// 1.x wrote `enabled` and no consent, and kept keys it did not know.
    #[test]
    fn only_a_consent_of_this_version_makes_the_relay_switch_count() {
        let of = |t: &str| relay_prefs(&toml::from_str::<Config>(t).unwrap());
        for (text, sharing) in [
            ("[relay]\nenabled = true\n", false),
            ("[relay]\nenabled = true\nconsent = 1\n", false),
            ("[relay]\nenabled = true\nconsent = \"2\"\n", false),
            ("[relay]\nenabled = true\nconsent = -2\n", false),
            ("[relay]\nconsent = 2\n", false),
            ("[relay]\nenabled = true\nconsent = 2\n", true),
        ] {
            assert_eq!(of(text).sharing(), sharing, "{text}");
        }
        // Off ends the consent in the file too: a 1.x build that switches it on again later
        // leaves none behind.
        let mut c = toml::from_str("[relay]\nenabled = true\nconsent = 2\n").unwrap();
        let off = relay_prefs(&c).switched(false);
        set_relay_prefs(&mut c, &off);
        assert!(!toml::to_string(&c).unwrap().contains("consent"));
        assert!(off.switched(true).sharing());
        // See my team is its own switch: sharing never moves it.
        let seeing = RelayPrefs {
            team: true,
            ..RelayPrefs::default()
        };
        assert!(seeing.clone().switched(true).team && seeing.switched(false).team);
        assert!(!RelayPrefs::default().switched(true).team);
    }

    #[test]
    fn relay_prefs_are_off_and_empty_unless_set() {
        let mut c = Config::default();
        assert_eq!(relay_prefs(&c), RelayPrefs::default());
        let p = RelayPrefs {
            enabled: true,
            consent: RELAY_CONSENT,
            plugin: true,
            was_on: false,
            team: true,
            address: "https://relay.example.org".into(),
            room: "alpha".into(),
            room_id: Some("0123456789abcdef0123456789abcdef".into()),
            member_name: Some("Test Pilot".into()),
            groups: RelayGroupPrefs {
                ship: true,
                location: true,
                ..RelayGroupPrefs::default()
            },
            on_start: RelayOnStart::Reconnect,
            leave_after: RelayLeaveAfter::minutes(15),
            resume: RelayResume {
                share: false,
                team: true,
            },
        };
        set_relay_prefs(&mut c, &p);
        assert_eq!(relay_prefs(&c), p);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[relay]")
                && text.contains("enabled = true")
                && text.contains("address = \"https://relay.example.org\"")
                && text.contains("[relay.groups]")
                && text.contains("ship = true")
                && text.contains("team = true")
                && !text.contains("pilot"),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(relay_prefs(&back), p);
        // Everything off and empty: no section at all.
        set_relay_prefs(&mut c, &RelayPrefs::default());
        assert!(c.extra.is_empty(), "{:?}", c.extra);
        // Hand edits: a mistyped key is off or empty, an unknown key stays.
        let mut hand: Config = toml::from_str(
            "[relay]\nenabled = \"yes\"\nteam = 1\naddress = 5\nmember_name = \"  \"\nfuture = 1\n[relay.groups]\nship = 1\npilot = true\n",
        )
        .unwrap();
        let p = relay_prefs(&hand);
        assert!(!p.enabled && !p.team && p.address.is_empty() && p.member_name.is_none());
        assert_eq!(
            p.groups,
            RelayGroupPrefs {
                pilot: true,
                ..RelayGroupPrefs::default()
            }
        );
        set_relay_prefs(&mut hand, &RelayPrefs::default());
        let text = toml::to_string(&hand).unwrap();
        assert!(
            text.contains("future = 1") && !text.contains("pilot"),
            "{text}"
        );
    }

    #[test]
    fn relay_start_and_leave_choices_default_and_clamp() {
        let of = |text: &str| relay_prefs(&toml::from_str(text).unwrap());
        // No key (every file before 2.1): ask, 10 minutes, nothing to resume.
        let none = of("[relay]\nenabled = true\n");
        assert_eq!(none.on_start, RelayOnStart::Ask);
        assert_eq!(none.leave_after.get(), Some(10));
        assert!(!none.resume.any());
        for (text, start) in [
            ("on_start = \"reconnect\"", RelayOnStart::Reconnect),
            ("on_start = \"ask\"", RelayOnStart::Ask),
            ("on_start = \"sometimes\"", RelayOnStart::Ask),
            ("on_start = true", RelayOnStart::Ask),
        ] {
            assert_eq!(of(&format!("[relay]\n{text}\n")).on_start, start, "{text}");
        }
        for (text, min) in [
            ("leave_after_min = 5", Some(5)),
            ("leave_after_min = 7", Some(7)),
            ("leave_after_min = 15", Some(15)),
            ("leave_after_min = 0", None),
            ("leave_after_min = false", None),
            ("leave_after_min = 1", Some(5)),
            ("leave_after_min = -3", Some(5)),
            ("leave_after_min = 60", Some(15)),
            ("leave_after_min = 99999999999", Some(15)),
            ("leave_after_min = \"ten\"", Some(10)),
        ] {
            assert_eq!(
                of(&format!("[relay]\n{text}\n")).leave_after.get(),
                min,
                "{text}"
            );
        }
        let r = of("[relay]\nresume = [\"team\", \"other\", 3]\n").resume;
        assert!(r.team && !r.share);
        // The defaults write no key; the others round-trip.
        let mut c = Config::default();
        set_relay_prefs(
            &mut c,
            &RelayPrefs {
                room: "alpha".into(),
                ..RelayPrefs::default()
            },
        );
        let text = toml::to_string(&c).unwrap();
        assert!(
            !text.contains("on_start") && !text.contains("leave_after") && !text.contains("resume"),
            "{text}"
        );
        let never = RelayPrefs {
            leave_after: RelayLeaveAfter::NEVER,
            resume: RelayResume {
                share: true,
                team: true,
            },
            ..RelayPrefs::default()
        };
        set_relay_prefs(&mut c, &never);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("leave_after_min = 0") && text.contains("resume = [\"share\", \"team\"]"),
            "{text}"
        );
        assert_eq!(relay_prefs(&toml::from_str(&text).unwrap()), never);
    }

    #[test]
    fn the_room_id_is_kept_only_when_well_formed() {
        let of = |text: &str| relay_prefs(&toml::from_str(text).unwrap());
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            of(&format!("[relay]\nroom_id = \"{id}\"\n"))
                .room_id
                .as_deref(),
            Some(id)
        );
        for bad in [
            "\"\"",
            "\"0123\"",
            "\"0123456789ABCDEF0123456789ABCDEF\"",
            "7",
        ] {
            assert_eq!(
                of(&format!("[relay]\nroom_id = {bad}\n")).room_id,
                None,
                "{bad}"
            );
        }
        assert_eq!(of("[relay]\nroom = \"alpha\"\n").room_id, None);
        let mut c = Config::default();
        let p = RelayPrefs {
            room: "alpha".into(),
            room_id: Some(id.into()),
            ..RelayPrefs::default()
        };
        set_relay_prefs(&mut c, &p);
        let text = toml::to_string(&c).unwrap();
        assert_eq!(relay_prefs(&toml::from_str(&text).unwrap()), p);
        set_relay_prefs(&mut c, &RelayPrefs { room_id: None, ..p });
        assert!(!toml::to_string(&c).unwrap().contains("room_id"));
    }

    #[test]
    fn an_out_of_range_leave_time_is_not_written_back_by_itself() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        std::fs::create_dir_all(&dirs.config).unwrap();
        let path = dirs.config.join("config.toml");
        std::fs::write(&path, "[relay]\nroom = \"alpha\"\nleave_after_min = 40\n").unwrap();
        // Read as 15; a change that changes nothing writes nothing.
        let read = update_relay_prefs(&dirs, |p| p.leave_after.get()).unwrap();
        assert_eq!(read, Some(15));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("leave_after_min = 40")
        );
    }

    #[test]
    fn prebuilt_dumps_is_on_unless_turned_off() {
        let mut c = Config::default();
        assert!(prebuilt_dumps(&c));
        set_prebuilt_dumps(&mut c, false);
        assert!(!prebuilt_dumps(&c));
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[data]") && text.contains("prebuilt_dumps = false"),
            "{text}"
        );
        set_prebuilt_dumps(&mut c, true);
        assert!(prebuilt_dumps(&c) && c.extra.is_empty());
    }

    #[test]
    fn save_keeps_the_patch_repos_on_disk() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        // A copy loaded before `repos add` (another window, the command-line tool) ...
        let mut stale = Config::load(&dirs).unwrap();
        crate::source::patch_repo::update_config(&dirs, |p| {
            p.download = false;
            p.repo.push(RepoEntry {
                url: "https://github.com/someorg/their-patches".into(),
                enabled: false,
                private: false,
                extra: toml::Table::new(),
            });
            Ok(())
        })
        .unwrap();
        // ... saved after it keeps that change, and still writes its own.
        stale.default_channel = Some("PTU".into());
        stale.save(&dirs).unwrap();
        let now = Config::load(&dirs).unwrap();
        assert_eq!(now.default_channel.as_deref(), Some("PTU"));
        assert_eq!(now.patch_repos.repo.len(), 1);
        assert!(!now.patch_repos.download);
        // `save` never writes a `[patch_repos]` of its own.
        let mut c = now.clone();
        c.patch_repos = PatchRepos::default();
        c.save(&dirs).unwrap();
        assert_eq!(Config::load(&dirs).unwrap().patch_repos, now.patch_repos);
    }

    #[test]
    fn a_stale_save_never_undoes_a_relay_change_nor_the_reverse() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        let on = RelayPrefs {
            enabled: true,
            consent: RELAY_CONSENT,
            plugin: true,
            was_on: false,
            team: true,
            address: "https://relay.example.org".into(),
            room: "alpha".into(),
            member_name: None,
            groups: RelayGroupPrefs {
                ship: true,
                ..RelayGroupPrefs::default()
            },
            ..RelayPrefs::default()
        };
        update_relay_prefs(&dirs, |p| *p = on.clone()).unwrap();
        // A copy loaded while sharing was on (another settings command, mid-way) ...
        let mut stale = Config::load(&dirs).unwrap();
        // ... then Stop sharing ...
        update_relay_prefs(&dirs, |p| p.enabled = false).unwrap();
        // ... then the copy is saved: sharing stays off, the copy's own change is kept.
        stale.default_channel = Some("PTU".into());
        stale.save(&dirs).unwrap();
        let now = Config::load(&dirs).unwrap();
        assert_eq!(now.default_channel.as_deref(), Some("PTU"));
        assert_eq!(
            relay_prefs(&now),
            RelayPrefs {
                enabled: false,
                consent: 0,
                ..on.clone()
            }
        );
        // `save` never writes a `[relay]` of its own, nor removes the one on disk.
        let mut c = now.clone();
        set_relay_prefs(&mut c, &on);
        c.save(&dirs).unwrap();
        assert!(!relay_prefs(&Config::load(&dirs).unwrap()).enabled);
        set_relay_prefs(&mut c, &RelayPrefs::default());
        c.save(&dirs).unwrap();
        assert_eq!(relay_prefs(&Config::load(&dirs).unwrap()).room, "alpha");
        // The reverse: a relay change writes only `[relay]`, never a stale copy of the rest.
        let mut other = Config::load(&dirs).unwrap();
        other.default_channel = Some("LIVE".into());
        other.save(&dirs).unwrap();
        update_relay_prefs(&dirs, |p| p.groups.pilot = true).unwrap();
        let now = Config::load(&dirs).unwrap();
        assert_eq!(now.default_channel.as_deref(), Some("LIVE"));
        assert!(relay_prefs(&now).groups.pilot);
        // Nothing changed: nothing written.
        std::fs::remove_file(dirs.config_toml()).unwrap();
        update_relay_prefs(&dirs, |_| ()).unwrap();
        assert!(!dirs.config_toml().exists());
    }

    #[test]
    fn an_assistants_drafts_are_off_unless_turned_on_and_a_stale_save_never_changes_that() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        let now = || mcp_design_drafts(&Config::load(&dirs).unwrap());
        assert!(!now());
        for wrong in [
            "mcp = 1",
            "[mcp]\ndesign_drafts = \"true\"",
            "[mcp]\ndesign_drafts = 1",
        ] {
            assert!(
                !mcp_design_drafts(&toml::from_str(wrong).unwrap()),
                "{wrong}"
            );
        }
        // Off when it is off: nothing written.
        update_mcp_design_drafts(&dirs, false).unwrap();
        assert!(!dirs.config_toml().exists());
        update_mcp_design_drafts(&dirs, true).unwrap();
        assert!(now());
        // Turned off while another settings command holds an older copy.
        let mut stale = Config::load(&dirs).unwrap();
        update_mcp_design_drafts(&dirs, false).unwrap();
        stale.default_channel = Some("PTU".into());
        stale.save(&dirs).unwrap();
        assert!(!now());
        let text = std::fs::read_to_string(dirs.config_toml()).unwrap();
        assert!(text.contains("PTU") && !text.contains("[mcp]"), "{text}");
        // The file cannot be read when an old copy is saved over it: off, not on again.
        update_mcp_design_drafts(&dirs, true).unwrap();
        let stale = Config::load(&dirs).unwrap();
        assert!(mcp_design_drafts(&stale));
        std::fs::write(dirs.config_toml(), "[broken").unwrap();
        stale.save(&dirs).unwrap();
        assert!(!now());
        // Keys this version does not know stay.
        std::fs::write(dirs.config_toml(), "[mcp]\nlater = 5\n").unwrap();
        update_mcp_design_drafts(&dirs, true).unwrap();
        update_mcp_design_drafts(&dirs, false).unwrap();
        assert!(
            std::fs::read_to_string(dirs.config_toml())
                .unwrap()
                .contains("later = 5")
        );
    }

    #[test]
    fn patch_repos_switches_are_on_unless_turned_off() {
        let mut c = Config::default();
        assert!(c.patch_repos.download && c.patch_repos.official);
        let text = toml::to_string(&c).unwrap();
        assert!(!text.contains("patch_repos"), "{text}");
        c.patch_repos.download = false;
        c.patch_repos.repo.push(RepoEntry {
            url: "https://github.com/someorg/their-patches".into(),
            enabled: false,
            private: false,
            extra: toml::Table::new(),
        });
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[patch_repos]")
                && text.contains("download = false")
                && !text.contains("official"),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, c);
        // Keys a newer app wrote survive, in the table and in an entry.
        let newer: Config = toml::from_str(
            "[patch_repos]\nlater = 1\n[[patch_repos.repo]]\nurl = \"https://github.com/a/b\"\nnote = \"x\"\n",
        )
        .unwrap();
        let text = toml::to_string(&newer).unwrap();
        assert!(
            text.contains("later = 1") && text.contains("note = \"x\""),
            "{text}"
        );
        assert!(!newer.patch_repos.repo[0].enabled, "a new repo starts off");
    }

    #[test]
    fn added_repos_drop_bad_repeated_and_official_addresses() {
        let entry = |url: &str| RepoEntry {
            url: url.into(),
            enabled: true,
            private: false,
            extra: toml::Table::new(),
        };
        let mut r = PatchRepos::default();
        for u in [
            "https://github.com/A-B/c",
            "https://github.com/a/b-c.git",
            "https://gitlab.com/a/b",
            "https://github.com/a-b/C/",
            "https://github.com/voidput/starorg-codex-patches",
        ] {
            r.repo.push(entry(u));
        }
        let (ok, bad) = r.added();
        let keys: Vec<String> = ok.iter().map(|(a, _)| a.key()).collect();
        assert_eq!(keys, ["a-b/c", "a/b-c"]);
        let errors: Vec<&str> = bad.iter().map(|e| e.error.as_str()).collect();
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert_eq!(errors[1], "already in the list");
        assert_eq!(errors[2], "already there as the official repository");
        // The cap.
        let mut many = PatchRepos::default();
        for i in 0..25 {
            many.repo.push(entry(&format!("https://github.com/o/r{i}")));
        }
        let (ok, bad) = many.added();
        assert_eq!((ok.len(), bad.len()), (20, 5));
    }

    #[test]
    fn window_prefs_are_off_unless_turned_on() {
        let mut c = Config::default();
        assert_eq!(window_prefs(&c), WindowPrefs::default());
        assert!(!window_prefs(&c).any());
        let on = WindowPrefs {
            close_to_tray: true,
            minimize_to_tray: false,
            start_minimized: true,
            start_to_taskbar: false,
        };
        set_window_prefs(&mut c, on);
        assert_eq!(window_prefs(&c), on);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[window]")
                && text.contains("close_to_tray = true")
                && text.contains("start_minimized = true")
                && !text.contains("minimize_to_tray")
                && !text.contains("start_to_taskbar"),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(window_prefs(&back), on);
        set_window_prefs(&mut c, WindowPrefs::default());
        assert!(c.extra.is_empty());
        // Hand edits: a non-boolean is off, a key the app does not know stays.
        let mut hand: Config =
            toml::from_str("[window]\nclose_to_tray = \"yes\"\nfuture = 1\n").unwrap();
        assert!(!window_prefs(&hand).any());
        set_window_prefs(&mut hand, WindowPrefs::default());
        assert!(toml::to_string(&hand).unwrap().contains("future = 1"));
    }

    #[test]
    fn starting_on_the_taskbar_is_its_own_key_and_needs_no_icon() {
        // A config from before the key: the tray, as it was.
        let old: Config = toml::from_str("[window]\nstart_minimized = true\n").unwrap();
        assert!(!window_prefs(&old).start_to_taskbar);
        assert!(window_prefs(&old).any());
        let mut c = old;
        let taskbar = WindowPrefs {
            start_minimized: true,
            start_to_taskbar: true,
            ..Default::default()
        };
        assert!(!taskbar.any());
        set_window_prefs(&mut c, taskbar);
        let back: Config = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
        assert_eq!(window_prefs(&back), taskbar);
        // Another switch still wants the icon.
        assert!(
            WindowPrefs {
                close_to_tray: true,
                ..taskbar
            }
            .any()
        );
    }

    #[test]
    fn config_keeps_unknown_keys() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        std::fs::create_dir_all(&dirs.config).unwrap();
        std::fs::write(
            dirs.config_toml(),
            "future_switch = true\n[[installs]]\nid = \"abc\"\npath = \"/x\"\n",
        )
        .unwrap();
        let c = Config::load(&dirs).unwrap();
        assert_eq!(c.installs[0].id, "abc");
        c.save(&dirs).unwrap();
        let again = std::fs::read_to_string(dirs.config_toml()).unwrap();
        assert!(again.contains("future_switch = true"), "{again}");
    }

    #[test]
    fn outputs_keep_newest_200() {
        let mut o = Outputs::default();
        for i in 0..250 {
            o.add(OutputEntry {
                sha256: format!("{i}"),
                install_id: "a".into(),
                channel: "LIVE".into(),
                change: None,
                time: String::new(),
            });
        }
        assert_eq!(o.entries.len(), 200);
        assert!(o.contains("249") && !o.contains("49"));
    }
}

#[cfg(test)]
mod plugin_options_tests {
    use super::*;

    #[test]
    fn plugin_options_round_trip_and_keep_other_keys() {
        let mut cfg: Config = toml::from_str(
            "[plugins.\"com.example.other\"]\nx = true\n[plugins.\"tools.starorg.devtools\"]\nnote = \"kept\"\n",
        )
        .unwrap();
        assert_eq!(plugin_options(&cfg, "com.example.none"), None);
        set_plugin_options(
            &mut cfg,
            "tools.starorg.devtools",
            &[("model_exports", true), ("sound_exports", false)],
        );
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        let o = plugin_options(&back, "tools.starorg.devtools").unwrap();
        assert_eq!(o.get("model_exports"), Some(&true));
        assert_eq!(o.get("sound_exports"), Some(&false));
        // A non-boolean key is not an option, and stays in the file.
        assert_eq!(o.get("note"), None);
        assert!(text.contains("note = \"kept\""));
        assert_eq!(
            plugin_options(&back, "com.example.other").unwrap().get("x"),
            Some(&true)
        );
        // A choice is text in the same table; options and choices keep each other.
        let mut cfg = back;
        set_plugin_choice(&mut cfg, "tools.starorg.devtools", "near", "1 km");
        let back: Config = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        let c = plugin_choices(&back, "tools.starorg.devtools");
        assert_eq!(c.get("near").map(String::as_str), Some("1 km"));
        assert_eq!(c.get("note").map(String::as_str), Some("kept"));
        let o = plugin_options(&back, "tools.starorg.devtools").unwrap();
        assert_eq!((o.get("model_exports"), o.get("near")), (Some(&true), None));
        assert!(plugin_choices(&back, "com.example.none").is_empty());
    }
}
