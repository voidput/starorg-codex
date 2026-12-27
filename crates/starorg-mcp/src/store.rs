//! Datasets per channel and build, loaded lazily and cached on disk.
//!
//! A tool asks for the datasets it needs by name. The first time a build needs one it is
//! extracted by a worker process ([`crate::worker`]) into
//! `<cache>/<CHANNEL>/<build>-<fingerprint>/by-code/<dataset>.<key>.json`, one file per
//! version of the code ([`crate::stamps`]; the layout before keys is taken over when its stamp
//! names this code) (or, in the app with the setting
//! on, taken from a verified prebuilt dump of the same build, [`crate::prebuilt`]);
//! afterwards it is read from there. The fingerprint covers the archive entries the datasets
//! read ([`crate::identity`]) and the cache format, so a patch that changes one of them gets a
//! folder of its own, and one that changes only other files (audio, textures), or a new
//! modification time, keeps the one it has. A dataset read while the archive changed under
//! the worker is not kept.
//! The code that wrote each dataset is in its stamp ([`crate::stamps`]): a dataset is served
//! only while its stamp names this app's code for it, so an app update extracts again only
//! the datasets whose code changed and keeps the rest. Parsed datasets stay in memory for
//! the two most recently used builds (a diff needs two). `measurements.json` in each build
//! folder keeps what each extraction cost.
//!
//! After a dataset is written the channel's cache is tidied once per run ([`Store::tidy`]):
//! other folders of the same build (an older archive, or the layout before stamps), datasets
//! of other code in the current folder, and builds older than the previous one once unused for
//! [`OLD_BUILD_UNUSED`] go. Once per run the other channels this store knows are judged the
//! same way ([`old_caches`]). A channel no store of this process knows (another install's, or
//! one no longer installed) is never judged automatically: Settings > Storage's "Clean up old
//! game data caches", which knows every install, removes its folders, and the old folders of
//! every channel, once unused for [`RECENT_USE`] ([`Sweep::Now`]).

use crate::identity;
use crate::stamps;
use crate::worker::{Extractor, Measurement};
use serde_json::Value;
use starorg_gamedata::search_index;
use std::any::Any;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Bumped when the cached layout or a dataset's meaning changes. 2: per-dataset stamps; the
/// folder fingerprint no longer carries the dataset code.
pub const CACHE_FORMAT: u32 = 2;

/// Builds kept on disk per channel: the current one and the previous one (older ones are
/// removed; the app cache folder's cap, `starorg_core::storage`, can remove more).
pub const KEEP_BUILDS: usize = 2;

/// A dataset with no stamp is left alone this long before tidying removes it (another
/// process may have just written it and not stamped it yet).
const UNSTAMPED_GRACE: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Another version's datasets and hints in a build folder (another version of the app, its
/// launch-hook CLI or an MCP server sharing the cache folder) always stay while used this
/// recently (served, or the stored hints built from them served:
/// [`Store::mark_datasets_used`]). A launch hook runs only when the game starts, so a day is
/// too short.
pub const OTHER_CODE_UNUSED: std::time::Duration = KEEP_UNUSED;

/// Per dataset, this many of other versions' copies (the most recently used) stay for
/// [`OTHER_CODE_UNUSED`]; more go once unused for [`OTHER_CODE_SPARE_UNUSED`]. Bounds the
/// copies a series of dev builds or updates leaves behind without evicting one in use.
pub const KEEP_OTHER_CODES: usize = 5;

/// Beyond [`KEEP_OTHER_CODES`] per dataset, another version's copy goes once unused this long.
pub const OTHER_CODE_SPARE_UNUSED: std::time::Duration =
    std::time::Duration::from_secs(48 * 60 * 60);

/// Another folder of the current build (another install of it) stays while used this
/// recently.
pub const KEEP_UNUSED: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

/// A channel's folders stay this long unused once the channel is no longer installed (a
/// PTU or tech preview wave can pause for weeks; reading again costs minutes).
pub const CHANNEL_GONE_UNUSED: std::time::Duration =
    std::time::Duration::from_secs(4 * 7 * 24 * 60 * 60);

/// "Clean up old game data caches" (and nothing else) leaves a folder used this recently: it
/// may belong to another copy of the app reading it right now.
pub const RECENT_USE: std::time::Duration = UNSTAMPED_GRACE;

/// Tidying ([`Sweep::Auto`]) leaves a build older than the previous one while used this
/// recently: another install with the same channel at that build, or a server started
/// before a patch, may be reading or extracting into it.
pub const OLD_BUILD_UNUSED: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Parsed builds kept in memory.
const MEM_BUILDS: usize = 2;

/// The UEX files a store reads ([`Store::uex`]), as the app's "Fetch now" writes them
/// (`starorg_net::uex::FILES`).
pub const UEX_FILES: &[&str] = &[
    "uex-item-prices.json",
    "uex-commodity-prices.json",
    "uex-terminals.json",
];

/// What a file looked like on disk: modified time and size (`None` when missing). A
/// replaced file (Fetch now writes a temp file and renames it) has a new stamp.
pub type FileStamp = Option<(Option<std::time::SystemTime>, u64)>;

fn file_stamp(path: &Path) -> FileStamp {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some((m.modified().ok(), m.len()))
}

/// The stamps of every [`UEX_FILES`] entry, in that order: a value derived from UEX files
/// is current while the stamp it was built under equals [`Store::uex_stamp`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UexStamp(pub Vec<FileStamp>);

/// One channel the server can answer for.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelSource {
    /// `LIVE`, `PTU`, ...
    pub name: String,
    pub p4k: PathBuf,
    /// Game version from `build_manifest.id`, e.g. `4.10.200.58746`.
    pub build: Option<String>,
    /// The channel folder in the game install (read only: the loose `global.ini`).
    pub dir: PathBuf,
    /// The app's data folder for this channel (owned blueprints); `None` before the
    /// install is registered.
    pub data_dir: Option<PathBuf>,
    /// A channel with no game install (`mcp --online` standalone): its datasets come from
    /// the published dumps only, nothing is extracted, and a dump's redacted prose stays
    /// out (no local string table to fill it from). `p4k` and `dir` are empty.
    pub dump_only: bool,
}

/// The note a dump-only channel's answers carry once: what the dumps leave out.
pub const DUMP_ONLY_NOTE: &str = "no game install: data from the published dumps, without item and mission descriptions (the dumps carry no CIG prose)";

/// A tool failure the client sees as `isError` text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError(pub String);

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for ToolError {
    fn from(s: String) -> Self {
        Self(s)
    }
}

pub type ToolResult<T> = Result<T, ToolError>;

pub fn tool_err<T>(msg: impl Into<String>) -> ToolResult<T> {
    Err(ToolError(msg.into()))
}

/// Everything the server knows about where data comes from.
pub struct StoreConfig {
    pub channels: Vec<ChannelSource>,
    /// The app's default channel; else LIVE, else the first.
    pub default_channel: Option<String>,
    /// `<app cache>/mcp`.
    pub cache_dir: PathBuf,
    /// Optional UEX price files (`uex-item-prices.json`, `uex-terminals.json`): downloaded by
    /// the app when the user turns that on, or put there by the user; never fetched here.
    pub uex_dir: Option<PathBuf>,
    /// SHA-256 of every `global.ini` StarOrg Codex wrote (`outputs.json`), to tell our
    /// applied text from another tool's.
    pub our_outputs: Vec<String>,
    pub extractor: Arc<dyn Extractor>,
    /// The app cache folder's cap (`starorg_core::storage::enforce` on the folder above
    /// `cache_dir`, after each extraction); `None`: no cap (tests).
    pub cache_cap: Option<u64>,
    /// Prebuilt datasets tried before an extraction (the app, while its setting is on);
    /// `None`: always extract (the CLI, the MCP server, tests).
    pub prebuilt: Option<Arc<dyn crate::prebuilt::Prebuilt>>,
    /// Serve datasets an earlier run took from a dump (the user's setting, `config.toml`
    /// `[data] prebuilt_dumps`), when `prebuilt` is `None`; with a `prebuilt` its switch
    /// decides. Off: they are extracted locally.
    pub serve_dumps: bool,
    /// The published dump builds (`mcp --online`): the `builds` tool, and `diff` with a
    /// build not cached here. `None`: offline, those parts say so.
    pub published: Option<Arc<dyn crate::online::Published>>,
    /// UEX Corp's API (`mcp --online`): the uex_* tools. `None`: those tools are not listed.
    pub uex_api: Option<Arc<dyn crate::online::uex::UexApi>>,
    /// The wikis (`mcp --online`): the wiki_* tools. `None`: those tools are not listed.
    pub wiki_api: Option<Arc<dyn crate::online::wiki::WikiApi>>,
    /// The app folders, for the cockpit design tools ([`crate::designs`]): the player's designs,
    /// the drafts folder and the switch, read at every list and call. `None`: no such tools.
    pub designs: Option<starorg_core::appdirs::AppDirs>,
}

type Typed = Arc<dyn Any + Send + Sync>;

#[derive(Default)]
struct Mem {
    json: HashMap<(PathBuf, String), Arc<Value>>,
    typed: HashMap<(PathBuf, &'static str), Typed>,
    /// The UEX stamp each [`Store::typed_uex`] value was built under.
    typed_uex: HashMap<(PathBuf, &'static str), UexStamp>,
    /// The dataset stamps each [`Store::typed_files`] value was built under.
    typed_files: HashMap<(PathBuf, &'static str), Vec<FileStamp>>,
    /// Build folders, most recent last.
    recent: Vec<PathBuf>,
    /// Modified time of each UEX file in `json` when it was read.
    uex_modified: HashMap<(PathBuf, String), FileStamp>,
    /// Dataset files whose stamp was checked in full: their size and SHA-256 then.
    verified: HashMap<PathBuf, (u64, Option<std::time::SystemTime>, String)>,
    /// Build folders tidied in this run ([`Store::tidy`]).
    tidied: HashSet<PathBuf>,
    /// The other channels' folders were judged in this run ([`Store::tidy`]).
    swept: bool,
    /// Lines said once per run (no dump published for a build, ...).
    said: HashSet<String>,
    /// Datasets found not to be the file their stamp describes ([`Store::refused`]), by the
    /// file's and its stamp's size and modified time then.
    refusals: HashMap<PathBuf, (RefusalSeen, Refusal)>,
    /// Stamp files read for the dump check, by their size and modified time then.
    stamps: HashMap<PathBuf, (u64, Option<std::time::SystemTime>, stamps::Stamp)>,
    /// The prebuilt source's [`crate::prebuilt::Prebuilt::generation`] last looked at.
    dump_generation: u64,
}

/// Called with a line worth showing in the app's Activity (extractions).
pub type Notify = Arc<dyn Fn(String) + Send + Sync>;

/// What the store is doing with one dataset that was not ready, for a progress display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStep {
    /// Asking the prebuilt dumps for it.
    Downloading,
    /// Extracting it from the game files.
    Extracting,
    /// Ready (downloaded or extracted).
    Done,
    /// It could not be extracted.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadEvent {
    pub channel: String,
    pub dataset: String,
    pub step: ReadStep,
}

/// Called as a dataset that was not ready is downloaded or extracted. A dataset served from
/// the cache makes no call.
pub type OnRead = Arc<dyn Fn(ReadEvent) + Send + Sync>;

pub struct Store {
    pub cfg: StoreConfig,
    mem: Mutex<Mem>,
    extracting: Mutex<()>,
    notify: Option<Notify>,
    on_read: Option<OnRead>,
}

/// A download filled and written to a temp file, waiting to be swapped in.
struct Downloaded {
    tag: String,
    revision: String,
    tag_ref: String,
    /// `dump:<tag>@<revision>`.
    source: String,
    tmp: PathBuf,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Letters, digits, `.`, `-`, `_` only (a path segment that cannot escape the cache).
fn segment(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut cleaned = cleaned.trim_matches('.').to_string();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", ".");
    }
    if cleaned.is_empty() {
        "unknown".into()
    } else {
        cleaned
    }
}

/// Suffix of a cached build folder's reading lock, a file beside the folder
/// (`<CHANNEL>/<folder>.reading.lock`): readers hold it shared while they read files there,
/// pruning takes it exclusively. Beside, not inside, so taking it never changes the folder
/// (its time orders [`Store::cached_builds`]) and the folder stays as written.
pub const READING_LOCK: &str = ".reading.lock";

/// The reading lock file of a cached build folder.
pub fn reading_lock(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(READING_LOCK);
    dir.with_file_name(name)
}

/// Take a shared reading lock of a cached build folder, `None` when the folder is gone or
/// is being pruned. Any number of readers hold it at once; pruning leaves a held folder
/// alone. Never creates the folder.
pub fn hold_build(dir: &Path) -> Option<starorg_core::lock::Lock> {
    if !dir.is_dir() {
        return None;
    }
    let held = starorg_core::lock::try_lock_shared(&reading_lock(dir)).ok()?;
    // Pruned between the check and the lock: nothing left to protect.
    dir.is_dir().then_some(held)
}

/// Mark a cached build folder as used now, for the storage cap (which goes by a folder's
/// newest file): its keyed `measurements.json`, else its first keyed dataset file, else the
/// same of the layout before keys ([`stamps::DIR`]).
pub fn mark_used(dir: &Path) {
    let keyed = stamps::data_dir(dir).join("measurements.json");
    let legacy = dir.join("measurements.json");
    // Never another version's dataset: its time is that version's sign of use.
    let f = if keyed.is_file() {
        Some(keyed)
    } else if let Some(f) = stamps::datasets()
        .into_iter()
        .map(|d| stamps::file(dir, d))
        .find(|f| f.is_file())
    {
        Some(f)
    } else if legacy.is_file() {
        Some(legacy)
    } else {
        stamps::datasets()
            .into_iter()
            .filter(|d| stamps::legacy_keyed(dir, d).is_some())
            .map(|d| stamps::legacy_file(dir, d))
            .find(|f| f.is_file())
    };
    if let Some(f) = f {
        touch_file(&f);
    }
}

/// Set a file's modified time to now (marks it used).
pub fn touch_file(f: &Path) {
    starorg_core::fsutil::touch(f);
}

/// The dataset and key of a keyed dataset file name (`game-loot.<16 hex>.json`), not the
/// search index.
fn keyed_dataset(name: &str) -> Option<(&str, &str)> {
    let (d, key) = keyed_name(name, ".json")?;
    (d.starts_with("game-") && d != search_index::NAME).then_some((d, key))
}

/// `<name>.<16 hex><ext>` -> (`name`, key).
fn keyed_name<'a>(file: &'a str, ext: &str) -> Option<(&'a str, &'a str)> {
    let (name, key) = file.strip_suffix(ext)?.rsplit_once('.')?;
    (!name.is_empty() && key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((name, key))
}

/// The game version of a build folder name (`<build>-<fingerprint>`): the name without its
/// 8-hex fingerprint, e.g. `4.10.200.58746-0a1b2c3d` -> `4.10.200.58746`, or without `-dump`
/// (a dump-only channel's folder).
pub fn build_version(folder: &str) -> &str {
    match folder.rsplit_once('-') {
        Some((v, fp))
            if !v.is_empty()
                && (fp == "dump" || fp.len() == 8 && fp.bytes().all(|b| b.is_ascii_hexdigit())) =>
        {
            v
        }
        _ => folder,
    }
}

/// Dotted numbers compared as numbers (`4.10` after `4.9`); a part that is not a number
/// counts as 0.
fn version_key(v: &str) -> Vec<u64> {
    v.split(['.', '-', '_'])
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// A dataset file of a build folder in the layout before keys: `game-*.json`, not the derived
/// search index.
pub fn is_dataset_file(name: &str) -> bool {
    name.strip_suffix(".json")
        .is_some_and(|n| n.starts_with("game-") && n != search_index::NAME)
}

/// Why a cached build folder is not complete, `None` when it is: a dataset this code's
/// measurements say was extracted whose file is gone, or no dataset at all (of any version).
pub fn incomplete(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return Some("the cache folder is gone".into());
    }
    let missing: Vec<String> = Store::measurements(dir)
        .into_iter()
        .filter(|(k, m)| *k == stamps::stem(&m.dataset))
        .map(|(_, m)| m.dataset)
        .filter(|d| d != search_index::NAME && !stamps::file(dir, d).is_file())
        .map(|d| format!("{d}.json"))
        .collect();
    if !missing.is_empty() {
        return Some(format!(
            "{} {} missing from the cache (removed after it was read)",
            missing.join(", "),
            if missing.len() == 1 { "is" } else { "are" }
        ));
    }
    let names = |d: &Path| {
        std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect::<Vec<_>>()
    };
    let any = names(dir).iter().any(|n| is_dataset_file(n))
        || names(&stamps::data_dir(dir))
            .iter()
            .any(|n| keyed_dataset(n).is_some());
    (!any).then(|| "nothing was extracted for this build before it was replaced".into())
}

/// `<cache>/<CHANNEL>` of a channel.
pub fn channel_cache_in(cache_dir: &Path, ch: &ChannelSource) -> PathBuf {
    cache_dir.join(segment(&ch.name.to_ascii_uppercase()))
}

/// `<cache>/<CHANNEL>/<build>-<fingerprint>` for the channel's current archive.
pub fn build_dir_in(cache_dir: &Path, ch: &ChannelSource) -> PathBuf {
    let build = segment(ch.build.as_deref().unwrap_or("unknown"));
    // A dump-only channel has no archive to fingerprint: a folder of its own, never one
    // an install's extraction uses.
    let id = if ch.dump_only {
        "dump".to_string()
    } else {
        identity::of(Some(cache_dir), &ch.p4k).id
    };
    channel_cache_in(cache_dir, ch).join(format!("{build}-{id}"))
}

/// A dataset's and its stamp's size and modified time.
type RefusalSeen = (
    u64,
    Option<std::time::SystemTime>,
    Option<u64>,
    Option<std::time::SystemTime>,
);

/// Why a cached dataset is not served ([`Store::refused`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// No stamp beside it.
    NoStamp,
    /// Its stamp names other extraction code: another version of the app read it.
    OtherCode,
    /// Taken from a prebuilt dump while that setting is off.
    PrebuiltOff,
    /// Taken from a prebuilt dump known to be bad.
    KnownBad { tag: String, why: String },
    /// Not the file its stamp describes.
    Changed(String),
    /// Its stamp and file disagree for a moment: it is being written now.
    Replacing,
}

impl Refusal {
    /// Reading the game data again is what it takes (all but [`Self::Replacing`], which
    /// passes by itself).
    pub fn needs_reading(&self) -> bool {
        !matches!(self, Self::Replacing)
    }

    /// For Activity and the tools' answers.
    pub fn describe(&self, dataset: &str) -> String {
        match self {
            Self::NoStamp => format!("{dataset} has no stamp; read the game data again"),
            Self::OtherCode => format!(
                "{dataset} was made by other code: another version of StarOrg Codex read it \
                 (the installed app or its game-launch hook, say); read the game data again for \
                 this version"
            ),
            Self::PrebuiltOff => format!(
                "{dataset} came from the prebuilt game data, which is off; read the game data again"
            ),
            Self::KnownBad { tag, why } => {
                format!("{dataset}: the prebuilt dump {tag} is not used ({why})")
            }
            Self::Changed(why) => format!("{why}; read the game data again"),
            Self::Replacing => format!("{dataset} is being replaced; try again in a moment"),
        }
    }
}

/// How long [`old_caches`] waits before a folder counts as old.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sweep {
    /// Tidying: another copy of a build stays while used in the last [`KEEP_UNUSED`], a
    /// build older than the previous one for [`OLD_BUILD_UNUSED`], a channel no longer
    /// installed for [`CHANNEL_GONE_UNUSED`].
    Auto,
    /// Asked for ("Clean up old game data caches"): all go once unused for [`RECENT_USE`].
    Now,
}

/// What stays in the dataset cache: each installed channel's current build folders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keep {
    /// Channel folder name (`LIVE`) -> the current build folder of each install that has
    /// the channel; `None`: its build is not known, so the channel is left alone.
    pub current: BTreeMap<String, Vec<Option<PathBuf>>>,
    /// A game install is known (not only published dumps): the folders of a channel not in
    /// `current` may go.
    pub installs_known: bool,
}

impl Keep {
    /// From the channels of every install the caller knows.
    pub fn of<'a>(cache_dir: &Path, channels: impl IntoIterator<Item = &'a ChannelSource>) -> Self {
        let mut k = Keep::default();
        for ch in channels {
            let dir = channel_cache_in(cache_dir, ch);
            let name = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let cur = (ch.build.is_some() || ch.dump_only).then(|| build_dir_in(cache_dir, ch));
            k.current.entry(name).or_default().push(cur);
            k.installs_known |= !ch.dump_only;
        }
        k
    }
}

/// A dataset cache folder that can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldCache {
    /// Its channel folder (`LIVE`).
    pub channel: String,
    /// `<build>-<fingerprint>`.
    pub folder: String,
    pub path: PathBuf,
    pub bytes: u64,
    /// Why it can go, for Activity ("older than the previous build", ...).
    pub why: &'static str,
}

/// The channel folders of the dataset cache: upper-case names (`LIVE`, `PTU`); never `uex`,
/// `online` or anything else kept there.
fn channel_dirs(cache_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(cache_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .filter(|(n, _)| {
            !n.is_empty()
                && segment(&n.to_ascii_uppercase()) == *n
                && n.bytes().any(|b| b.is_ascii_uppercase())
        })
        .collect();
    v.sort();
    v
}

/// The `<build>-<fingerprint>` folders of a channel folder (no temp folders, nothing else),
/// newest version first, within a version most recently used first: `(last used, name,
/// path)`.
fn build_folders(chan_dir: &Path) -> Vec<(std::time::SystemTime, String, PathBuf)> {
    let mut v: Vec<(std::time::SystemTime, String, PathBuf)> = std::fs::read_dir(chan_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .filter(|(n, _)| !n.contains(".tmp-") && build_version(n) != n)
        .map(|(n, p)| (Store::last_used(&p), n, p))
        .collect();
    v.sort_by(|a, b| {
        version_key(build_version(&b.1))
            .cmp(&version_key(build_version(&a.1)))
            .then(b.0.cmp(&a.0))
    });
    v
}

/// A reader holds the folder's reading lock now ([`hold_build`]). Creates no lock file.
fn held(dir: &Path) -> bool {
    let lock = reading_lock(dir);
    lock.is_file() && starorg_core::lock::try_lock(&lock).is_err()
}

/// The old folders of one installed channel folder, around its current build folders:
///
/// - another folder of a current build goes when it holds no stamp (the layout before
///   stamps; once unused for [`UNSTAMPED_GRACE`], as another process may be filling it), or
///   when unused for [`KEEP_UNUSED`] ([`Sweep::Auto`]) or [`RECENT_USE`] ([`Sweep::Now`]):
///   another install of the same build keeps its folder while in use;
/// - of the other builds, the most recently used folder stays (the previous build, which
///   Developer mode's Diff and "what changed" compare against) and the rest go once unused
///   for [`OLD_BUILD_UNUSED`] ([`Sweep::Auto`]) or [`RECENT_USE`] ([`Sweep::Now`]).
fn plan_channel(
    channel: &str,
    chan_dir: &Path,
    currents: &[PathBuf],
    sweep: Sweep,
) -> Vec<OldCache> {
    let versions: Vec<String> = currents
        .iter()
        .filter_map(|c| c.file_name())
        .map(|n| build_version(&n.to_string_lossy()).to_string())
        .collect();
    let (unused, old_unused) = match sweep {
        Sweep::Auto => (KEEP_UNUSED, OLD_BUILD_UNUSED),
        Sweep::Now => (RECENT_USE, RECENT_USE),
    };
    let mut others: Vec<(std::time::SystemTime, String, PathBuf)> = build_folders(chan_dir)
        .into_iter()
        .filter(|(_, _, p)| !currents.contains(p))
        .collect();
    // Stable: within one time the newest version first.
    others.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut kept_previous = false;
    let mut out = Vec::new();
    for (used, n, p) in others {
        let why = if versions.iter().any(|v| v == build_version(&n)) {
            let stamped = [p.clone(), stamps::data_dir(&p)].iter().any(|d| {
                std::fs::read_dir(d)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|e| e.file_name().to_string_lossy().ends_with(stamps::EXT))
            });
            if !stamped {
                // Another process may be writing its first dataset there right now.
                if !Store::older_than(used, UNSTAMPED_GRACE) {
                    continue;
                }
                "an older copy of this build"
            } else if Store::older_than(used, unused) {
                "another copy of this build, unused"
            } else {
                continue;
            }
        } else if !kept_previous {
            kept_previous = true;
            continue;
        } else if Store::older_than(used, old_unused) {
            "older than the previous build"
        } else {
            continue;
        };
        out.push(OldCache {
            channel: channel.to_string(),
            folder: n,
            path: p,
            bytes: 0,
            why,
        });
    }
    out
}

/// The folders of a channel no longer installed, once unused for [`CHANNEL_GONE_UNUSED`]
/// ([`Sweep::Auto`]) or [`RECENT_USE`] ([`Sweep::Now`]).
fn plan_gone(channel: &str, chan_dir: &Path, sweep: Sweep) -> Vec<OldCache> {
    let unused = match sweep {
        Sweep::Auto => CHANNEL_GONE_UNUSED,
        Sweep::Now => RECENT_USE,
    };
    build_folders(chan_dir)
        .into_iter()
        .filter(|(used, _, _)| Store::older_than(*used, unused))
        .map(|(_, n, p)| OldCache {
            channel: channel.to_string(),
            folder: n,
            path: p,
            bytes: 0,
            why: "channel no longer installed",
        })
        .collect()
}

/// Every old dataset cache folder under `cache_dir` (`<app cache>/mcp`), with its size:
/// [`plan_channel`]'s for each installed channel (one whose build is not known is left
/// alone) and [`plan_gone`]'s for a channel folder no install has (only when an install is
/// known). `skip`: a channel folder judged already. Folders a reader holds now are left out.
/// Never the UEX folder, `online/`, files, or folders not named `<build>-<fingerprint>`.
pub fn old_caches(
    cache_dir: &Path,
    keep: &Keep,
    sweep: Sweep,
    skip: Option<&Path>,
) -> Vec<OldCache> {
    let mut out = Vec::new();
    for (name, dir) in channel_dirs(cache_dir) {
        if skip == Some(dir.as_path()) {
            continue;
        }
        let found = match keep.current.get(&name) {
            Some(cur) => {
                let Some(cur) = cur.iter().cloned().collect::<Option<Vec<PathBuf>>>() else {
                    continue;
                };
                plan_channel(&name, &dir, &cur, sweep)
            }
            None if keep.installs_known => plan_gone(&name, &dir, sweep),
            None => continue,
        };
        out.extend(found.into_iter().filter(|o| !held(&o.path)));
    }
    for o in &mut out {
        o.bytes = starorg_core::storage::usage(&o.path).bytes;
    }
    out
}

/// What [`remove_old_caches`] or [`remove_confirmed`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub removed: Vec<OldCache>,
    /// Old folders a reader took meanwhile: they stay until the next time.
    pub skipped: Vec<OldCache>,
    /// [`remove_confirmed`]: old now, but not in the list the user confirmed (it became old
    /// since): they stay until the next time.
    pub unconfirmed: Vec<OldCache>,
    /// [`remove_confirmed`]: confirmed (`channel`, `folder`), but no longer old (used since,
    /// or now a current or previous build): they stay.
    pub not_old: Vec<(String, String)>,
}

/// Remove [`old_caches`] (each only while no reader holds it), then reading locks left
/// without their folder, then the channel folders left empty.
pub fn remove_old_caches(
    cache_dir: &Path,
    keep: &Keep,
    sweep: Sweep,
    skip: Option<&Path>,
) -> Cleaned {
    remove_planned(cache_dir, keep, old_caches(cache_dir, keep, sweep, skip))
}

/// "Clean up old game data caches" after the user confirmed a list (`channel`, `folder`)
/// shown earlier: a fresh [`old_caches`] ([`Sweep::Now`]) is made, and only the folders in
/// both go; the list can be minutes old, so nothing it did not name is removed.
pub fn remove_confirmed(cache_dir: &Path, keep: &Keep, confirmed: &[(String, String)]) -> Cleaned {
    let (go, unconfirmed): (Vec<OldCache>, Vec<OldCache>) =
        old_caches(cache_dir, keep, Sweep::Now, None)
            .into_iter()
            .partition(|o| {
                confirmed
                    .iter()
                    .any(|(ch, f)| *ch == o.channel && *f == o.folder)
            });
    let not_old = confirmed
        .iter()
        .filter(|(ch, f)| !go.iter().any(|o| o.channel == *ch && o.folder == *f))
        .cloned()
        .collect();
    Cleaned {
        unconfirmed,
        not_old,
        ..remove_planned(cache_dir, keep, go)
    }
}

fn remove_planned(cache_dir: &Path, keep: &Keep, plan: Vec<OldCache>) -> Cleaned {
    let mut c = Cleaned::default();
    for o in plan {
        if Store::remove_build(&o.path) {
            c.removed.push(o);
        } else {
            c.skipped.push(o);
        }
    }
    remove_orphan_locks(cache_dir);
    for (name, dir) in channel_dirs(cache_dir) {
        if !keep.current.contains_key(&name) {
            // Only when empty.
            let _ = std::fs::remove_dir(&dir);
        }
    }
    c
}

/// Reading locks (`<CHANNEL>/<folder>.reading.lock`) whose folder is gone (removed by the
/// storage cap, say) and that no reader holds, in every channel folder. A lock beside a
/// folder that still exists stays even when free: removing it could let a reader and a
/// pruner lock two different files for one folder.
pub fn remove_orphan_locks(cache_dir: &Path) {
    for (_, chan) in channel_dirs(cache_dir) {
        for e in std::fs::read_dir(&chan).into_iter().flatten().flatten() {
            let lock = e.path();
            let Some(folder) = e
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(READING_LOCK))
                .map(|n| lock.with_file_name(n))
            else {
                continue;
            };
            if lock.is_file()
                && !folder.exists()
                && let Ok(h) = starorg_core::lock::try_lock(&lock)
            {
                drop(h);
                let _ = std::fs::remove_file(&lock);
            }
        }
    }
}

impl Store {
    pub fn new(cfg: StoreConfig) -> Self {
        Self {
            cfg,
            mem: Mutex::default(),
            extracting: Mutex::new(()),
            notify: None,
            on_read: None,
        }
    }

    pub fn with_on_read(mut self, on_read: OnRead) -> Self {
        self.on_read = Some(on_read);
        self
    }

    fn reading(&self, ch: &ChannelSource, dataset: &str, step: ReadStep) {
        if let Some(f) = &self.on_read {
            f(ReadEvent {
                channel: ch.name.clone(),
                dataset: dataset.to_string(),
                step,
            });
        }
    }

    pub fn with_notify(mut self, notify: Notify) -> Self {
        self.notify = Some(notify);
        self
    }

    fn say(&self, msg: String) {
        if let Some(n) = &self.notify {
            n(msg);
        }
    }

    pub fn channel_names(&self) -> Vec<String> {
        self.cfg.channels.iter().map(|c| c.name.clone()).collect()
    }

    pub fn default_channel(&self) -> Option<&ChannelSource> {
        let by = |n: &str| {
            self.cfg
                .channels
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(n))
        };
        self.cfg
            .default_channel
            .as_deref()
            .and_then(by)
            .or_else(|| by("LIVE"))
            .or_else(|| self.cfg.channels.first())
    }

    /// The named channel, or the default one.
    pub fn channel(&self, name: Option<&str>) -> ToolResult<&ChannelSource> {
        match name.map(str::trim).filter(|n| !n.is_empty()) {
            None => self
                .default_channel()
                .ok_or_else(|| ToolError("no Star Citizen channel found on this machine; start the server with --game-dir <the folder that holds LIVE>, or with --online to answer from the published data without the game".into())),
            Some(n) => self
                .cfg
                .channels
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(n))
                .ok_or_else(|| {
                    ToolError(format!(
                        "no channel {n} (have: {})",
                        self.channel_names().join(", ")
                    ))
                }),
        }
    }

    /// `<cache>/<CHANNEL>`.
    pub fn channel_cache(&self, ch: &ChannelSource) -> PathBuf {
        channel_cache_in(&self.cfg.cache_dir, ch)
    }

    /// What tidying keeps: this store's channels' current build folders.
    pub fn keep(&self) -> Keep {
        Keep::of(&self.cfg.cache_dir, &self.cfg.channels)
    }

    /// The archive's identity over the files the datasets read ([`crate::identity`]), nothing
    /// remembered on disk. The code that writes each dataset is in its stamp, not here
    /// ([`crate::stamps`]).
    pub fn fingerprint(p4k: &Path) -> String {
        identity::of(None, p4k).id
    }

    /// `<cache>/<CHANNEL>/<build>-<fingerprint>` for the channel's current archive.
    pub fn build_dir(&self, ch: &ChannelSource) -> PathBuf {
        build_dir_in(&self.cfg.cache_dir, ch)
    }

    /// Build folders cached for a channel, newest first: `(folder name, path)`.
    pub fn cached_builds(&self, ch: &ChannelSource) -> Vec<(String, PathBuf)> {
        let mut v: Vec<(std::time::SystemTime, String, PathBuf)> =
            std::fs::read_dir(self.channel_cache(ch))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| {
                    let t = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    (t, e.file_name().to_string_lossy().into_owned(), e.path())
                })
                .collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        v.into_iter().map(|(_, n, p)| (n, p)).collect()
    }

    /// The channel's cached builds other than its current one ([`Self::build_dir`]), newest
    /// version first (folders of one version: most recently written first). Read only:
    /// nothing is extracted into them.
    pub fn older_builds(&self, ch: &ChannelSource) -> Vec<(String, PathBuf)> {
        let current = self.build_dir(ch);
        let mut v: Vec<(String, PathBuf)> = self
            .cached_builds(ch)
            .into_iter()
            .filter(|(n, p)| *p != current && !n.contains(".tmp-"))
            .collect();
        // Stable: within one version the newest-written order of `cached_builds` stays.
        v.sort_by_key(|(n, _)| std::cmp::Reverse(version_key(build_version(n))));
        v
    }

    /// Remove a cached build folder unless a reader holds it (an older build in the app's
    /// Diff: it stays until the next tidy). `true` when it went.
    fn remove_build(p: &Path) -> bool {
        // Held across the removal, so no reader starts meanwhile.
        let lock = reading_lock(p);
        let Ok(held) = starorg_core::lock::try_lock(&lock) else {
            return false;
        };
        let removed = std::fs::remove_dir_all(p).is_ok();
        // Released first: Windows does not delete a file that is still open. A reader that
        // locks it meanwhile finds the folder gone (`hold_build` checks again).
        drop(held);
        if removed {
            let _ = std::fs::remove_file(&lock);
        }
        removed
    }

    /// When a build folder was last written or read: the newest of the folder, its files and
    /// its keyed folder's files (reading marks a file used, [`mark_used`]).
    fn last_used(dir: &Path) -> std::time::SystemTime {
        let t = |m: std::io::Result<std::fs::Metadata>| {
            m.and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH)
        };
        let newest = |d: &Path| {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| t(e.metadata()))
                .fold(t(std::fs::metadata(d)), std::cmp::max)
        };
        std::cmp::max(newest(dir), newest(&stamps::data_dir(dir)))
    }

    fn older_than(t: std::time::SystemTime, age: std::time::Duration) -> bool {
        t.elapsed().is_ok_and(|e| e > age)
    }

    /// Tidy the channel's dataset cache around `current` (its current build folder), once
    /// per run, under the extraction lock:
    ///
    /// - the channel's old build folders ([`plan_channel`], [`Sweep::Auto`]): other folders
    ///   of the same build with no stamp or unused for [`KEEP_UNUSED`], and builds older than
    ///   the previous one (the most recently used other build stays, for Diff);
    /// - in `current`, other versions' datasets and hints by the rules of
    ///   [`Self::tidy_folder`] (kept while used within [`OTHER_CODE_UNUSED`]; stamped files
    ///   of the layout before keys never on their own), unstamped ones and leftover temp
    ///   files after an hour;
    /// - once per run, the other channels of this store the same way ([`old_caches`]); never
    ///   a channel it does not know (another install's, or one no longer installed: the
    ///   store knows one install, so it cannot tell them apart);
    /// - reading locks left without their folder.
    ///
    /// Folders being read are skipped. Only `<CHANNEL>/<build>-<fingerprint>` folders of this
    /// cache are touched: never the UEX folder or anything else. Says what it removed.
    pub fn tidy(&self, ch: &ChannelSource, current: &Path) {
        if !lock(&self.mem).tidied.insert(current.to_path_buf()) {
            return;
        }
        let _g = lock(&self.extracting);
        let label = |n: &str| format!("{} {n}", ch.name);
        let cur_name = current
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let chan_dir = self.channel_cache(ch);
        let mut gone: Vec<String> = Vec::new();
        for o in plan_channel(&ch.name, &chan_dir, &[current.to_path_buf()], Sweep::Auto) {
            if Self::remove_build(&o.path) {
                gone.push(format!("{} ({})", label(&o.folder), o.why));
            }
        }
        let (legacy, keyed) = Self::tidy_folder(current);
        if !legacy.is_empty() {
            gone.push(format!(
                "{} from {} (the layout before code keys, unused)",
                legacy.join(", "),
                label(&cur_name)
            ));
        }
        if !keyed.is_empty() {
            gone.push(format!(
                "{} from {} (other app versions' copies, unused)",
                keyed.join(", "),
                label(&cur_name)
            ));
        }
        let first = !std::mem::replace(&mut lock(&self.mem).swept, true);
        if first {
            // Only this store's channels are judged: a channel it does not know may be
            // another install's.
            let keep = Keep {
                installs_known: false,
                ..self.keep()
            };
            let c = remove_old_caches(&self.cfg.cache_dir, &keep, Sweep::Auto, Some(&chan_dir));
            for o in &c.removed {
                gone.push(format!("{} {} ({})", o.channel, o.folder, o.why));
            }
        } else {
            remove_orphan_locks(&self.cfg.cache_dir);
        }
        for g in &gone {
            self.say(format!("Dataset cache: removed {g}"));
        }
    }

    /// Modified time of a file (now when it cannot be read: never judged old).
    fn modified(f: &Path) -> std::time::SystemTime {
        std::fs::metadata(f)
            .and_then(|m| m.modified())
            .unwrap_or_else(|_| std::time::SystemTime::now())
    }

    /// Tidy the files of one build folder ([`Self::tidy`]). The layout before keys, in the
    /// folder itself (the files of versions up to 1.12.0, before [`stamps::DIR`]): temp files
    /// and an unstamped dataset after an hour, stamps without their dataset; a stamped
    /// dataset never (those versions never mark a dataset used when their hooks read the
    /// stored hints, so there is no sign of use: it goes with the folder). The keyed folder:
    /// this code's files never; another version's dataset or hints once unused for
    /// [`OTHER_CODE_UNUSED`], beyond the newest [`KEEP_OTHER_CODES`] per dataset once unused
    /// for [`OTHER_CODE_SPARE_UNUSED`]; an unstamped one, a temp file or an extraction's
    /// staging folder after an hour; stamps without their dataset. Returns what went: (layout
    /// before keys, keyed).
    fn tidy_folder(current: &Path) -> (Vec<String>, Vec<String>) {
        let names = |d: &Path| -> Vec<String> {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .collect()
        };
        let remove = |p: &Path| {
            if p.is_dir() {
                std::fs::remove_dir_all(p).is_ok()
            } else {
                std::fs::remove_file(p).is_ok()
            }
        };
        // The layout before keys.
        let mut legacy: Vec<String> = Vec::new();
        let top = names(current);
        for n in &top {
            let file = current.join(n);
            if n.contains(".tmp-") {
                if file.is_file() && Self::older_than(Self::modified(&file), UNSTAMPED_GRACE) {
                    let _ = std::fs::remove_file(&file);
                }
                continue;
            }
            let Some(d) = n.strip_suffix(".json").filter(|d| d.starts_with("game-")) else {
                continue;
            };
            if stamps::legacy_path(current, d).is_file() {
                continue;
            }
            if Self::older_than(Self::modified(&file), UNSTAMPED_GRACE)
                && std::fs::remove_file(&file).is_ok()
            {
                legacy.push(d.to_string());
            }
        }
        for n in &top {
            if let Some(d) = n.strip_suffix(stamps::EXT)
                && !stamps::legacy_file(current, d).exists()
            {
                let _ = std::fs::remove_file(current.join(n));
            }
        }
        if !legacy.is_empty() {
            let mut all = Self::measurements_in(current);
            all.retain(|k, _| !legacy.contains(k));
            Self::write_measurements_in(current, &all);
        }
        // The keyed folder.
        let keyed_dir = stamps::data_dir(current);
        let inside = names(&keyed_dir);
        let hints = stamps::hints_key();
        // Other versions' files per dataset (or `obtain-hints`): (last used, stem, file).
        let mut others: BTreeMap<String, Vec<(std::time::SystemTime, String, PathBuf)>> =
            BTreeMap::new();
        let mut keyed: Vec<String> = Vec::new();
        for n in &inside {
            let file = keyed_dir.join(n);
            if n.contains(".tmp-") {
                // A staging folder's time is its last file's: its newest entry counts.
                if Self::older_than(Self::last_used(&file), UNSTAMPED_GRACE) {
                    remove(&file);
                }
                continue;
            }
            let Some((name, key)) = keyed_name(n, ".json") else {
                continue;
            };
            let mine = if name == "obtain-hints" {
                key == hints
            } else {
                stamps::file_key(name) == key
            };
            if mine {
                continue;
            }
            let stem = format!("{name}.{key}");
            let stamped = name == "obtain-hints"
                || keyed_dir.join(format!("{stem}{}", stamps::EXT)).is_file();
            let used = Self::modified(&file);
            if !stamped {
                if Self::older_than(used, UNSTAMPED_GRACE) && std::fs::remove_file(&file).is_ok() {
                    keyed.push(stem);
                }
                continue;
            }
            others
                .entry(name.to_string())
                .or_default()
                .push((used, stem, file));
        }
        for (_, mut copies) in others {
            copies.sort_by_key(|c| std::cmp::Reverse(c.0));
            for (i, (used, stem, file)) in copies.into_iter().enumerate() {
                let grace = if i < KEEP_OTHER_CODES {
                    OTHER_CODE_UNUSED
                } else {
                    OTHER_CODE_SPARE_UNUSED
                };
                if Self::older_than(used, grace) && std::fs::remove_file(&file).is_ok() {
                    let _ = std::fs::remove_file(keyed_dir.join(format!("{stem}{}", stamps::EXT)));
                    keyed.push(stem);
                }
            }
        }
        for n in &inside {
            if let Some(stem) = n.strip_suffix(stamps::EXT)
                && !keyed_dir.join(format!("{stem}.json")).exists()
            {
                let _ = std::fs::remove_file(keyed_dir.join(n));
            }
        }
        if !keyed.is_empty() {
            Self::forget_measurements(current, &keyed);
        }
        keyed.sort();
        (legacy, keyed)
    }

    fn touch(&self, dir: &Path) {
        let mut m = lock(&self.mem);
        m.recent.retain(|d| d != dir);
        m.recent.push(dir.to_path_buf());
        while m.recent.len() > MEM_BUILDS {
            let old = m.recent.remove(0);
            m.json.retain(|(d, _), _| *d != old);
            m.typed.retain(|(d, _), _| *d != old);
            m.typed_uex.retain(|(d, _), _| *d != old);
            m.typed_files.retain(|(d, _), _| *d != old);
        }
    }

    /// What each extraction of a build folder cost, by file stem (`<dataset>.<key>`,
    /// [`stamps::stem`]; every version sharing the folder records its own): the keyed
    /// folder's `measurements.json`.
    pub fn measurements(dir: &Path) -> BTreeMap<String, Measurement> {
        Self::measurements_in(&stamps::data_dir(dir))
    }

    /// `<folder>/measurements.json`.
    fn measurements_in(folder: &Path) -> BTreeMap<String, Measurement> {
        std::fs::read(folder.join("measurements.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn write_measurements_in(folder: &Path, all: &BTreeMap<String, Measurement>) {
        // Temp file and rename: a run stopped half-way never leaves a torn file.
        if let Ok(text) = serde_json::to_string_pretty(all) {
            let tmp = folder.join(format!("measurements.json.tmp-{}", std::process::id()));
            if std::fs::write(&tmp, text).is_err()
                || starorg_core::fsutil::rename_retry(&tmp, &folder.join("measurements.json"))
                    .is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }

    fn record_measurement(dir: &Path, m: &Measurement) {
        Self::record_measurement_as(dir, &stamps::stem(&m.dataset), m);
    }

    /// Record `m` under the file stem `stem`.
    fn record_measurement_as(dir: &Path, stem: &str, m: &Measurement) {
        let folder = stamps::data_dir(dir);
        if std::fs::create_dir_all(&folder).is_err() {
            return;
        }
        let mut all = Self::measurements_in(&folder);
        all.insert(stem.to_string(), m.clone());
        Self::write_measurements_in(&folder, &all);
    }

    /// Drop file `stems` from a build folder's measurements (their files were removed).
    fn forget_measurements(dir: &Path, stems: &[String]) {
        let folder = stamps::data_dir(dir);
        let mut all = Self::measurements_in(&folder);
        let before = all.len();
        all.retain(|k, _| !stems.contains(k));
        if all.len() != before {
            Self::write_measurements_in(&folder, &all);
        }
    }

    /// Whether datasets taken from a dump may be served: the prebuilt source's switch, else
    /// the configured one ([`StoreConfig::serve_dumps`]).
    pub fn dumps_allowed(&self) -> bool {
        match &self.cfg.prebuilt {
            Some(p) => p.enabled(),
            None => self.cfg.serve_dumps,
        }
    }

    /// This code's file of a dataset in build folder `dir` ([`stamps::file`]) may be served:
    /// its stamp's key is the one expected now and it describes this file
    /// ([`stamps::current`]); a dataset taken from a dump also needs the prebuilt setting on
    /// and its tag not [`crate::prebuilt::known_bad`]. A file checked in full once in this run
    /// is checked by size, modified time and stamp after that.
    pub fn is_current(&self, dir: &Path, dataset: &str) -> bool {
        let file = stamps::file(dir, dataset);
        let Some(s) = stamps::keyed(dir, dataset) else {
            return false;
        };
        if let Some(tag) = s.dump_tag()
            && (!self.dumps_allowed() || crate::prebuilt::known_bad(tag, dataset).is_some())
        {
            return false;
        }
        let Some(meta) = std::fs::metadata(&file)
            .ok()
            .filter(std::fs::Metadata::is_file)
        else {
            return false;
        };
        if meta.len() != s.bytes {
            return false;
        }
        let mtime = meta.modified().ok();
        if lock(&self.mem).verified.get(&file) == Some(&(s.bytes, mtime, s.sha256.clone())) {
            return true;
        }
        match stamps::current(dir, dataset) {
            Ok(s) => {
                lock(&self.mem)
                    .verified
                    .insert(file, (s.bytes, mtime, s.sha256));
                true
            }
            Err(_) => false,
        }
    }

    /// The stamp beside a dataset as written, parsed once per version of the stamp file (its
    /// size and modified time).
    fn stamp_of(&self, dir: &Path, dataset: &str) -> Option<stamps::Stamp> {
        let path = stamps::path(dir, dataset);
        let meta = std::fs::metadata(&path).ok()?;
        let (len, mtime) = (meta.len(), meta.modified().ok());
        if let Some((l, t, s)) = lock(&self.mem).stamps.get(&path)
            && *l == len
            && *t == mtime
        {
            return Some(s.clone());
        }
        let s = stamps::read(dir, dataset)?;
        lock(&self.mem).stamps.insert(path, (len, mtime, s.clone()));
        Some(s)
    }

    /// A dataset taken from a dump whose tag holds another revision now (a republish):
    /// `Some("<tag> <old> -> <new>")`. Never waits on the network
    /// ([`crate::prebuilt::Prebuilt::head`] asks in the background): `None` while that is
    /// not known (being asked, offline, no prebuilt source, the switch off), so the cached
    /// copy is served until it is. The same revision under a new ref (the tag pushed again)
    /// only updates the stamp's ref.
    fn dump_outdated(&self, dir: &Path, dataset: &str) -> Option<String> {
        let p = self.cfg.prebuilt.as_ref()?;
        let s = self.stamp_of(dir, dataset)?;
        let tag = s.dump_tag()?;
        let head = p.head(tag, s.dump_ref.as_deref())?;
        if s.dump_ref.as_deref() == Some(head.tag_ref.as_str()) {
            return None;
        }
        let now = head.revision?;
        let was = s.dump_revision();
        if was == Some(now.as_str()) {
            let _ = stamps::set_dump_ref(dir, dataset, &head.tag_ref);
            return None;
        }
        Some(format!("{tag} {} -> {now}", was.unwrap_or("(no revision)")))
    }

    /// After a background dump check answered: datasets held in memory that a republish made
    /// outdated (and the values built from their folder) are dropped, so the next read takes
    /// them again.
    fn refresh_dumps(&self) {
        let Some(p) = &self.cfg.prebuilt else {
            return;
        };
        let generation = p.generation();
        let keys: Vec<(PathBuf, String)> = {
            let mut m = lock(&self.mem);
            if m.dump_generation == generation {
                return;
            }
            m.dump_generation = generation;
            m.json.keys().cloned().collect()
        };
        let stale: Vec<(PathBuf, String)> = keys
            .into_iter()
            .filter(|(d, n)| self.dump_outdated(d, n).is_some())
            .collect();
        if stale.is_empty() {
            return;
        }
        let mut m = lock(&self.mem);
        for (d, n) in stale {
            m.json.remove(&(d.clone(), n));
            m.typed.retain(|(x, _), _| *x != d);
            m.typed_uex.retain(|(x, _), _| *x != d);
            m.typed_files.retain(|(x, _), _| *x != d);
        }
    }

    /// Mark this version's dataset files of build folder `dir` used (they keep their check):
    /// a value built from them (the stored WHERE TO GET hints, all a launch hook reads) was
    /// served, so another version's tidying ([`Self::tidy_folder`]) must not take them for
    /// unused. A touch per file (a few dozen), cheaper than having tidying parse every other
    /// version's hints file to learn which datasets it was built from.
    pub fn mark_datasets_used(&self, dir: &Path) {
        for d in stamps::datasets() {
            let f = stamps::file(dir, d);
            if f.is_file() {
                self.mark_file_used(&f);
            }
        }
    }

    /// Mark a served dataset file used (the storage cap's LRU order), keeping its check.
    fn mark_file_used(&self, path: &Path) {
        starorg_core::fsutil::touch(path);
        let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if let Some(v) = lock(&self.mem).verified.get_mut(path) {
            v.1 = mtime;
        }
    }

    /// Where a cached dataset came from (its stamp's `source`: `local`,
    /// `dump:<tag>@<revision>`, `derived`), while it is current.
    pub fn source_of(&self, dir: &Path, dataset: &str) -> Option<String> {
        self.is_current(dir, dataset)
            .then(|| stamps::keyed(dir, dataset).map(|s| s.source))
            .flatten()
    }

    /// Remember a stamp just written as checked in full.
    fn verified(&self, dir: &Path, dataset: &str, s: &stamps::Stamp) {
        let file = stamps::file(dir, dataset);
        let mtime = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        lock(&self.mem)
            .verified
            .insert(file, (s.bytes, mtime, s.sha256.clone()));
    }

    /// Give a local extraction its `_schema` (`starorg_gamedata::schemas::stamp`), as published
    /// dumps carry it, before it is stamped and put in place. Done here and not by the worker
    /// so the stamp is not part of any dataset's code key (`build.rs`): adding it extracts
    /// nothing again. A file laid out otherwise is left as it is (it reads as version 1).
    fn stamp_schema(dataset: &str, staged: &Path) -> Result<(), String> {
        let text =
            std::fs::read_to_string(staged).map_err(|e| format!("{}: {e}", staged.display()))?;
        if let Some(stamped) = starorg_gamedata::schemas::stamp(dataset, &text) {
            std::fs::write(staged, stamped).map_err(|e| format!("{}: {e}", staged.display()))?;
        }
        Ok(())
    }

    /// Put `staged` (a finished file in the keyed folder) in place as this code's file of
    /// `dataset` with its stamp from `source`, as one pair ([`stamps::swap`]); `expect`: the
    /// SHA-256 the writer reported (anything else is refused and removed).
    fn put_in_place(
        &self,
        dir: &Path,
        dataset: &str,
        staged: &Path,
        source: &str,
        expect: Option<&str>,
    ) -> Result<stamps::Stamp, String> {
        if let Some(e) = expect {
            let (sha, _) =
                stamps::file_sum(staged).map_err(|x| format!("{}: {x}", staged.display()))?;
            if sha != e {
                let _ = std::fs::remove_file(staged);
                return Err("the file written is not the one the worker reported".into());
            }
        }
        if source == stamps::LOCAL {
            Self::stamp_schema(dataset, staged)?;
        }
        let s = stamps::swap(dir, dataset, staged, source, None)
            .map_err(|e| format!("putting it in place: {e}"))?;
        self.verified(dir, dataset, &s);
        Ok(s)
    }

    /// The search index built from this code's item-tags and ships files of `dir`, written
    /// to a temp file in the keyed folder (as `search_index::write_search_index` builds it
    /// from a folder of the layout before keys).
    fn write_search_index(&self, dir: &Path) -> Result<PathBuf, String> {
        let read = |d: &str| Self::read_json(&stamps::file(dir, d)).map_err(|e| e.0);
        let (tags, ships) = (read("game-item-tags")?, read("game-ships")?);
        let items = tags.get("items").and_then(Value::as_array);
        let vehicles = ships.get("vehicles").and_then(Value::as_array);
        let (Some(items), Some(vehicles)) = (items, vehicles) else {
            return Err("item-tags or ships holds no items or vehicles".into());
        };
        // `tags._build ?? ships._build`.
        let build = tags
            .get("_build")
            .filter(|b| !b.is_null())
            .or_else(|| ships.get("_build"))
            .cloned();
        let doc = search_index::build_search_index(items, vehicles, build);
        let body = search_index::serialize(&doc);
        let tmp = stamps::data_dir(dir).join(format!(
            "{}.json.tmp-{}",
            stamps::stem(search_index::NAME),
            std::process::id()
        ));
        std::fs::write(&tmp, body).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", tmp.display())
        })?;
        Ok(tmp)
    }

    /// Take over this dataset's file of the layout before keys when its stamp names this code
    /// and it may be served ([`stamps::adopt`]: a hard link or a copy; the earlier version
    /// keeps its own). Its measurement comes along. `true` when this code's file is current
    /// now.
    fn adopt(&self, ch: &ChannelSource, dir: &Path, dataset: &str) -> bool {
        let Ok(s) = stamps::legacy_current(dir, dataset) else {
            return false;
        };
        if let Some(tag) = s.dump_tag()
            && (!self.dumps_allowed() || crate::prebuilt::known_bad(tag, dataset).is_some())
        {
            return false;
        }
        let _g = lock(&self.extracting);
        if self.is_current(dir, dataset) {
            return true;
        }
        let Ok(new) = stamps::adopt(dir, dataset, &s) else {
            return false;
        };
        self.verified(dir, dataset, &new);
        if let Some(m) = Self::measurements_in(dir).get(dataset) {
            Self::record_measurement(dir, m);
        }
        self.say_once(
            format!("adopted:{}", dir.display()),
            format!(
                "MCP: {} {}: kept the datasets an earlier version read for this code (older cache layout)",
                ch.name,
                dir.file_name().unwrap_or_default().to_string_lossy()
            ),
        );
        self.is_current(dir, dataset)
    }

    pub(crate) fn say_once(&self, key: String, msg: String) {
        if lock(&self.mem).said.insert(key) {
            self.say(msg);
        }
    }

    /// Make sure a current `<dir>/<dataset>.json` exists for the channel's current build:
    /// taken from a prebuilt dump when one is configured and has it, else extracted.
    fn ensure(&self, ch: &ChannelSource, dir: &Path, dataset: &str) -> ToolResult<()> {
        let r = self.ensure_file(ch, dir, dataset);
        if r.is_ok() {
            self.tidy(ch, dir);
        }
        r
    }

    /// A downloaded dataset, filled, in a temp file of `dir` beside the served one (which is
    /// not touched). Redacted prose is filled from the build's own string table (extracted
    /// locally, never from a dump); without it the download is not used.
    fn finish_download(
        &self,
        ch: &ChannelSource,
        dir: &Path,
        dataset: &str,
        fetched: crate::prebuilt::Fetched,
    ) -> Result<Downloaded, String> {
        let crate::prebuilt::Fetched {
            tag,
            revision,
            tag_ref,
            bytes,
        } = fetched;
        let mut doc: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        // A dump-only channel has no string table to fill from: served as published.
        let text = if ch.dump_only || crate::prebuilt::redacted(&doc).is_none() {
            drop(doc);
            bytes
        } else {
            drop(bytes);
            let strings = self
                .json_in(ch, dir, starorg_gamedata::strings::NAME, true)
                .map_err(|e| format!("the string table to fill its descriptions: {e}"))?;
            let mut loc = starorg_gamedata::localization::Localization::new();
            for (k, v) in strings
                .get("strings")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                if let Some(v) = v.as_str() {
                    loc.set(k, v);
                }
            }
            drop(strings);
            crate::prebuilt::fill_prose(&mut doc, dataset, &loc);
            starorg_gamedata::output::to_js_json(&doc).into_bytes()
        };
        static N: AtomicUsize = AtomicUsize::new(0);
        let keyed_dir = stamps::data_dir(dir);
        std::fs::create_dir_all(&keyed_dir).map_err(|e| format!("{}: {e}", keyed_dir.display()))?;
        let tmp = keyed_dir.join(format!(
            "{}.json.tmp-dump-{}-{}",
            stamps::stem(dataset),
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::write(&tmp, &text).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", tmp.display())
        })?;
        Ok(Downloaded {
            source: stamps::dump_source(&tag, &revision),
            tag,
            revision,
            tag_ref,
            tmp,
        })
    }

    fn ensure_file(&self, ch: &ChannelSource, dir: &Path, dataset: &str) -> ToolResult<()> {
        if dataset == search_index::NAME {
            // Its inputs first (each taken again when a republish made it outdated), so it
            // is never kept over, or built from, older ones.
            self.ensure_file(ch, dir, "game-item-tags")?;
            self.ensure_file(ch, dir, "game-ships")?;
            if self.is_current(dir, dataset) || self.adopt(ch, dir, dataset) {
                return Ok(());
            }
            let _g = lock(&self.extracting);
            if !self.is_current(dir, dataset) {
                let staged = self
                    .write_search_index(dir)
                    .map_err(|e| ToolError(format!("building the search index: {e}")))?;
                self.put_in_place(dir, dataset, &staged, stamps::DERIVED, None)
                    .map_err(|e| ToolError(format!("{dataset}: {e}")))?;
            }
            return Ok(());
        }
        // Kept by an earlier version for this very code: taken over.
        if !self.is_current(dir, dataset) && self.adopt(ch, dir, dataset) {
            return Ok(());
        }
        // A dump republished since: taken again from its new revision.
        let mut outdated = None;
        if self.is_current(dir, dataset) {
            outdated = self.dump_outdated(dir, dataset);
            match &outdated {
                None => return Ok(()),
                Some(what) => self.say(format!(
                    "MCP: the prebuilt dump of {dataset} was republished ({what}); taking it again"
                )),
            }
        }
        let keyed_dir = stamps::data_dir(dir);
        std::fs::create_dir_all(&keyed_dir).map_err(|e| {
            ToolError(format!(
                "cannot write the data cache {}: {e}",
                keyed_dir.display()
            ))
        })?;
        let build = ch.build.as_deref().unwrap_or("unknown build");
        // A prebuilt copy first, outside the extraction lock (a slow download never holds up
        // another dataset's extraction), into a temp file: the served copy stays until the
        // new one is accepted and filled.
        let started = std::time::Instant::now();
        let mut dump = None;
        // Never the string table: published with name keys only, and what fills a download.
        if let (Some(p), Some(b)) = (&self.cfg.prebuilt, ch.build.as_deref())
            && dataset != starorg_gamedata::strings::NAME
            && p.enabled()
        {
            self.reading(ch, dataset, ReadStep::Downloading);
            match p
                .fetch(&ch.name, b, dataset)
                .and_then(|f| self.finish_download(ch, dir, dataset, f))
            {
                Ok(got) => dump = Some(got),
                Err(why) if ch.dump_only => {
                    // Nothing to fall back to: a cached copy serves, else the tool says why.
                    if self.is_current(dir, dataset) {
                        return Ok(());
                    }
                    return tool_err(format!(
                        "{dataset}: not in the published dumps for {} {build} ({why})",
                        ch.name
                    ));
                }
                Err(why) => self.say_once(
                    format!("prebuilt:{}:{build}", ch.name),
                    format!(
                        "MCP: prebuilt game data for {} {build} not used ({dataset}: {why}); reading Data.p4k",
                        ch.name
                    ),
                ),
            }
        } else if ch.dump_only && !self.is_current(dir, dataset) {
            return tool_err(format!(
                "{dataset}: {} has no game install and this dataset is not taken from the dumps",
                ch.name
            ));
        }
        let _g = lock(&self.extracting);
        if let Some(d) = dump {
            // Taken meanwhile by another thread: done.
            if self.is_current(dir, dataset)
                && stamps::keyed(dir, dataset).is_some_and(|s| s.source == d.source)
            {
                let _ = std::fs::remove_file(&d.tmp);
                return Ok(());
            }
            // The file and its stamp as one pair: a crash leaves the old pair or the new.
            let s = stamps::swap(dir, dataset, &d.tmp, &d.source, Some(&d.tag_ref))
                .map_err(|e| ToolError(format!("{dataset}: putting the download in place: {e}")))?;
            self.verified(dir, dataset, &s);
            let m = Measurement {
                dataset: dataset.to_string(),
                seconds: (started.elapsed().as_secs_f64() * 100.0).round() / 100.0,
                peak_rss_bytes: None,
                bytes: s.bytes,
                warnings: 0,
                sha256: Some(s.sha256.clone()),
            };
            self.say(format!(
                "MCP: {dataset} for {} ({build}) downloaded from the prebuilt dump {} ({}) in {:.1} s",
                ch.name, d.tag, d.revision, m.seconds
            ));
            self.recorded(dir, &m);
            self.reading(ch, dataset, ReadStep::Done);
            return Ok(());
        }
        // Current, and not (or no longer known to be) of an older revision: a download that
        // failed on the network leaves the tag unasked for a while, so the cached copy stays.
        if self.is_current(dir, dataset) && self.dump_outdated(dir, dataset).is_none() {
            if outdated.is_some() {
                self.say(format!(
                    "MCP: {dataset}: the new dump revision could not be downloaded; serving the cached dump copy"
                ));
            }
            return Ok(());
        }
        let seen = identity::Seen::of(&ch.p4k);
        self.say(format!(
            "MCP: extracting {dataset} for {} ({build}), once per build",
            ch.name
        ));
        self.reading(ch, dataset, ReadStep::Extracting);
        // The worker writes `<staging>/<dataset>.json`, a folder of its own beside this code's
        // file; the file and its stamp are then put in place as a pair.
        static N: AtomicUsize = AtomicUsize::new(0);
        let staging = keyed_dir.join(format!(
            "{}.tmp-x{}-{}",
            stamps::stem(dataset),
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::create_dir_all(&staging);
        // The folder may have been asked for before a patch; it takes only its own archive's.
        let result = if self.build_dir(ch) == dir {
            self.cfg.extractor.extract(&ch.p4k, dataset, &staging)
        } else {
            Err(Self::archive_changed(ch))
        };
        let staged = staging.join(format!("{dataset}.json"));
        let placed = result.and_then(|m| {
            if !staged.is_file() {
                return Err("the worker wrote no file".to_string());
            }
            // The worker checked every file it read against the archive's directory; this
            // checks that the directory still is the one `dir` is named after.
            if !self.same_archive(ch, dir, seen) {
                return Err(Self::archive_changed(ch));
            }
            self.put_in_place(dir, dataset, &staged, stamps::LOCAL, m.sha256.as_deref())
                .map(|_| m)
        });
        let _ = std::fs::remove_dir_all(&staging);
        let m = match placed {
            Ok(m) => m,
            // The new revision refused and no extraction: the older one still holds.
            Err(e) if outdated.is_some() && self.is_current(dir, dataset) => {
                self.say(format!(
                    "MCP: {dataset}: {e}; serving the cached copy of the earlier dump revision"
                ));
                return Ok(());
            }
            Err(mut e) => {
                self.reading(ch, dataset, ReadStep::Failed);
                // A checksum error in the worker, say: the patch is the reason to give.
                if self.build_dir(ch) != dir {
                    e = Self::archive_changed(ch);
                }
                return tool_err(format!("{dataset}: {e}"));
            }
        };
        self.say(format!(
            "MCP: {dataset} ready in {:.1} s{}",
            m.seconds,
            m.peak_rss_bytes
                .map(|b| format!(", worker peak {} MB", b / (1 << 20)))
                .unwrap_or_default()
        ));
        self.recorded(dir, &m);
        self.reading(ch, dataset, ReadStep::Done);
        Ok(())
    }

    /// The archive's directory, read again, still gives the folder `dir`. Where only the
    /// archive's end could be read, its size and modification time must be as `seen` too.
    fn same_archive(&self, ch: &ChannelSource, dir: &Path, seen: Option<identity::Seen>) -> bool {
        let now = identity::again(Some(&self.cfg.cache_dir), &ch.p4k);
        let named = dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with(&format!("-{}", now.id)));
        named && (now.whole || identity::Seen::of(&ch.p4k) == seen)
    }

    fn archive_changed(ch: &ChannelSource) -> String {
        format!(
            "Data.p4k of {} changed while it was read (the launcher is updating the game?), so \
             nothing was kept; ask again when the update is done",
            ch.name
        )
    }

    /// A dataset just put in place: its measurement, then the storage cap.
    fn recorded(&self, dir: &Path, m: &Measurement) {
        Self::record_measurement(dir, m);
        if let (Some(cap), Some(app_cache)) = (self.cfg.cache_cap, self.cfg.cache_dir.parent()) {
            let e = starorg_core::storage::enforce(app_cache, cap, &[dir.to_path_buf()]);
            if !e.removed.is_empty() {
                self.say(format!(
                    "Storage cap {} MB: removed {} older folder(s), {} MB",
                    cap >> 20,
                    e.removed.len(),
                    (e.before - e.after) >> 20
                ));
            }
        }
    }

    fn read_json(path: &Path) -> ToolResult<Arc<Value>> {
        let bytes =
            std::fs::read(path).map_err(|e| ToolError(format!("{}: {e}", path.display())))?;
        serde_json::from_slice(&bytes)
            .map(Arc::new)
            .map_err(|e| ToolError(format!("{}: {e}", path.display())))
    }

    /// A dataset of the channel's current build, extracted on first use.
    pub fn json(&self, ch: &ChannelSource, dataset: &str) -> ToolResult<Arc<Value>> {
        let dir = self.build_dir(ch);
        self.json_in(ch, &dir, dataset, true)
    }

    /// A dataset in a given build folder. `extract`: fill it when missing (current build
    /// only; an older cached build has only what was extracted then).
    pub fn json_in(
        &self,
        ch: &ChannelSource,
        dir: &Path,
        dataset: &str,
        extract: bool,
    ) -> ToolResult<Arc<Value>> {
        self.touch(dir);
        self.refresh_dumps();
        let key = (dir.to_path_buf(), dataset.to_string());
        if let Some(v) = lock(&self.mem).json.get(&key) {
            return Ok(v.clone());
        }
        let path = self.served(ch, dir, dataset, extract)?;
        let v = Self::read_json(&path)?;
        // Last used, for the storage cap's LRU order.
        self.mark_file_used(&path);
        lock(&self.mem).json.insert(key, v.clone());
        Ok(v)
    }

    /// The file of a dataset in a given build folder, filled first when missing and
    /// `extract` ([`Self::json_in`]), but not parsed or kept in memory: for a big dataset
    /// read once into a typed value ([`Self::typed`]).
    pub fn file_in(
        &self,
        ch: &ChannelSource,
        dir: &Path,
        dataset: &str,
        extract: bool,
    ) -> ToolResult<PathBuf> {
        self.touch(dir);
        let path = self.served(ch, dir, dataset, extract)?;
        self.mark_file_used(&path);
        Ok(path)
    }

    /// The path of a dataset that may be served from `dir`: made current first when
    /// `extract`, else only when its stamp is current already (an older build's folder holds
    /// what was extracted then, by code that may since have changed).
    fn served(
        &self,
        ch: &ChannelSource,
        dir: &Path,
        dataset: &str,
        extract: bool,
    ) -> ToolResult<PathBuf> {
        if extract {
            self.ensure(ch, dir, dataset)?;
        } else if !self.is_current(dir, dataset) {
            // Read only (an older build's folder): kept by an earlier version for this code.
            self.adopt(ch, dir, dataset);
        }
        let path = stamps::file(dir, dataset);
        let folder = dir.file_name().unwrap_or_default().to_string_lossy();
        if !path.is_file() && !stamps::legacy_file(dir, dataset).is_file() {
            return tool_err(format!("{dataset} is not cached for {folder}"));
        }
        if let Some(why) = self.refused(dir, dataset).map(|r| r.describe(dataset)) {
            // Said once per folder, dataset and reason: a screen asks on every refresh.
            if dir == self.build_dir(ch) {
                self.say_once(
                    format!("refused:{}:{dataset}:{why}", dir.display()),
                    format!("MCP: {dataset} of {} {folder} is not used: {why}", ch.name),
                );
            }
            return tool_err(format!("{dataset} of {folder} is not used: {why}"));
        }
        Ok(path)
    }

    /// Why `<dir>/<dataset>.json`, which is there, may not be served ([`Self::is_current`]);
    /// `None` when it may, or when it is not there at all (not read yet). A cache folder is
    /// shared by every copy of the app on this computer (an installed release, its game-launch
    /// hook, a test build): a dataset another one wrote with other extraction code is not used
    /// here until it is read again. A file found not to be the one its stamp describes is
    /// remembered by its and its stamp's size and modified time, so asking again (a screen
    /// refresh) does not hash it again.
    pub fn refused(&self, dir: &Path, dataset: &str) -> Option<Refusal> {
        // This code's file; without one, the file of the layout before keys (another
        // version's, or this code's not taken over yet).
        let keyed_file = stamps::file(dir, dataset);
        let legacy = !keyed_file.is_file();
        let (file, stamp_file) = if legacy {
            (
                stamps::legacy_file(dir, dataset),
                stamps::legacy_path(dir, dataset),
            )
        } else {
            (keyed_file, stamps::path(dir, dataset))
        };
        let meta = std::fs::metadata(&file).ok().filter(|m| m.is_file())?;
        let stamp_meta = std::fs::metadata(&stamp_file).ok();
        let seen = (
            meta.len(),
            meta.modified().ok(),
            stamp_meta.as_ref().map(std::fs::Metadata::len),
            stamp_meta.and_then(|m| m.modified().ok()),
        );
        if let Some((k, r)) = lock(&self.mem).refusals.get(&file)
            && *k == seen
        {
            return Some(r.clone());
        }
        if !legacy && self.is_current(dir, dataset) {
            return None;
        }
        let read = if legacy {
            stamps::read_legacy(dir, dataset)
        } else {
            stamps::read(dir, dataset)
        };
        let Some(stamp) = read else {
            return Some(Refusal::NoStamp);
        };
        let named = if legacy {
            stamps::legacy_keyed(dir, dataset)
        } else {
            stamps::keyed(dir, dataset)
        };
        if named.is_none() {
            return Some(Refusal::OtherCode);
        }
        if let Some(tag) = stamp.dump_tag() {
            if !self.dumps_allowed() {
                return Some(Refusal::PrebuiltOff);
            }
            if let Some(bad) = crate::prebuilt::known_bad(tag, dataset) {
                return Some(Refusal::KnownBad {
                    tag: tag.to_string(),
                    why: bad.to_string(),
                });
            }
        }
        let current = if legacy {
            stamps::legacy_current(dir, dataset)
        } else {
            stamps::current(dir, dataset)
        };
        match current {
            Err(why) => {
                let r = Refusal::Changed(why);
                lock(&self.mem).refusals.insert(file, (seen, r.clone()));
                Some(r)
            }
            // An earlier version's file stamped for this code: taken over when read.
            Ok(_) if legacy => None,
            Ok(_) => Some(Refusal::Replacing),
        }
    }

    /// A value derived from datasets, built once per build folder.
    pub fn typed<T: Any + Send + Sync>(
        &self,
        dir: &Path,
        name: &'static str,
        build: impl FnOnce() -> ToolResult<T>,
    ) -> ToolResult<Arc<T>> {
        self.touch(dir);
        self.refresh_dumps();
        let key = (dir.to_path_buf(), name);
        if let Some(v) = lock(&self.mem).typed.get(&key)
            && let Ok(t) = v.clone().downcast::<T>()
        {
            return Ok(t);
        }
        let v = Arc::new(build()?);
        lock(&self.mem).typed.insert(key, v.clone());
        Ok(v)
    }

    /// The current [`UexStamp`] (file metadata only; empty without a UEX folder).
    pub fn uex_stamp(&self) -> UexStamp {
        match self.cfg.uex_dir.as_ref() {
            Some(dir) => UexStamp(UEX_FILES.iter().map(|f| file_stamp(&dir.join(f))).collect()),
            None => UexStamp::default(),
        }
    }

    /// [`Self::typed`] for a value derived from UEX files (shop rows, obtain hints, a shops
    /// index): built again once any UEX file changed since ([`Self::uex_stamp`]), so a
    /// "Fetch now" while this store runs counts at the next call, no restart needed.
    pub fn typed_uex<T: Any + Send + Sync>(
        &self,
        dir: &Path,
        name: &'static str,
        build: impl FnOnce() -> ToolResult<T>,
    ) -> ToolResult<Arc<T>> {
        let stamp = self.uex_stamp();
        let key = (dir.to_path_buf(), name);
        let current = lock(&self.mem).typed_uex.get(&key) == Some(&stamp);
        if !current {
            let mut m = lock(&self.mem);
            m.typed.remove(&key);
            m.typed_uex.remove(&key);
        }
        let v = self.typed(dir, name, build)?;
        lock(&self.mem).typed_uex.insert(key, stamp);
        Ok(v)
    }

    /// [`Self::typed`] for a value derived from some of the build's datasets that may be
    /// extracted (or extracted again) while this store runs: built again once any of
    /// `datasets` (`game-mining`, ...) appeared, went or changed (modified time and size)
    /// in `dir` since.
    pub fn typed_files<T: Any + Send + Sync>(
        &self,
        dir: &Path,
        name: &'static str,
        datasets: &[&str],
        build: impl FnOnce() -> ToolResult<T>,
    ) -> ToolResult<Arc<T>> {
        let stamp: Vec<FileStamp> = datasets
            .iter()
            .map(|d| file_stamp(&stamps::file(dir, d)))
            .collect();
        let key = (dir.to_path_buf(), name);
        let current = lock(&self.mem).typed_files.get(&key) == Some(&stamp);
        if !current {
            let mut m = lock(&self.mem);
            m.typed.remove(&key);
            m.typed_files.remove(&key);
        }
        let v = self.typed(dir, name, build)?;
        lock(&self.mem).typed_files.insert(key, stamp);
        Ok(v)
    }

    /// [`Self::typed_uex`] that is also built again once any of `datasets` appeared, went or
    /// changed in `dir` since (as [`Self::typed_files`]): obtain hints, which a dataset
    /// extracted later (the NPC loadouts) adds lines to.
    pub fn typed_uex_files<T: Any + Send + Sync>(
        &self,
        dir: &Path,
        name: &'static str,
        datasets: &[&str],
        build: impl FnOnce() -> ToolResult<T>,
    ) -> ToolResult<Arc<T>> {
        let stamp: Vec<FileStamp> = datasets
            .iter()
            .map(|d| file_stamp(&stamps::file(dir, d)))
            .collect();
        let key = (dir.to_path_buf(), name);
        let current = lock(&self.mem).typed_files.get(&key) == Some(&stamp);
        if !current {
            let mut m = lock(&self.mem);
            m.typed.remove(&key);
            m.typed_files.remove(&key);
        }
        let v = self.typed_uex(dir, name, build)?;
        lock(&self.mem).typed_files.insert(key, stamp);
        Ok(v)
    }

    /// Optional UEX file ([`UEX_FILES`]), never fetched here. The app may replace it while
    /// this store runs (Settings -> "Download UEX market prices"), so a file whose modified
    /// time or size changed is read again.
    pub fn uex(&self, file: &str) -> Option<Arc<Value>> {
        let dir = self.cfg.uex_dir.as_ref()?;
        let path = dir.join(file);
        let modified = file_stamp(&path);
        modified?;
        let key = (dir.clone(), file.to_string());
        {
            let m = lock(&self.mem);
            if let Some(v) = m.json.get(&key)
                && m.uex_modified.get(&key) == Some(&modified)
            {
                return Some(v.clone());
            }
        }
        let v = Self::read_json(&path).ok()?;
        let mut m = lock(&self.mem);
        m.json.insert(key.clone(), v.clone());
        m.uex_modified.insert(key, modified);
        Some(v)
    }

    /// Datasets parsed in memory right now (for `status`).
    pub fn loaded(&self) -> Vec<String> {
        let m = lock(&self.mem);
        let mut v: Vec<String> = m
            .json
            .keys()
            .map(|(d, n)| {
                format!(
                    "{}/{n}",
                    d.file_name().unwrap_or_default().to_string_lossy()
                )
            })
            .collect();
        v.sort();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Set a folder's modified time. Windows opens a folder only with write access and
    /// `FILE_FLAG_BACKUP_SEMANTICS`; a plain `File::open` is refused there (os error 5).
    fn set_dir_mtime(dir: &Path, t: std::time::SystemTime) {
        let mut o = std::fs::File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.write(true).custom_flags(0x0200_0000);
        }
        #[cfg(not(windows))]
        o.read(true);
        o.open(dir).unwrap().set_modified(t).unwrap();
    }

    struct Fake(AtomicUsize);
    impl Extractor for Fake {
        fn extract(&self, _p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            std::fs::write(out.join(format!("{dataset}.json")), r#"{"x": 1}"#).unwrap();
            Ok(Measurement {
                dataset: dataset.into(),
                seconds: 0.1,
                peak_rss_bytes: Some(1 << 20),
                bytes: 8,
                warnings: 0,
                sha256: None,
            })
        }
    }

    /// A worker during whose run the launcher patches the archive.
    struct Patched(Vec<u8>);
    impl Extractor for Patched {
        fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
            std::fs::write(p4k, &self.0).unwrap();
            Fake(AtomicUsize::new(0)).extract(p4k, dataset, out)
        }
    }

    #[test]
    fn a_dataset_read_while_the_archive_changes_is_not_kept() {
        use starorg_data::directory::synthetic::archive;
        let dcb = ("Data\\Game2.dcb", &b"one"[..]);
        let sound = ("Data\\Libs\\GameAudio\\a.xml", &b"<s/>"[..]);
        let before = archive(&[dcb, sound], 0);
        let run = |after: Vec<u8>, before: &[u8]| {
            let dir = tempfile::tempdir().unwrap();
            let mut s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
            s.cfg.extractor = Arc::new(Patched(after));
            let live = s.channel(Some("LIVE")).unwrap().clone();
            std::fs::write(&live.p4k, before).unwrap();
            let folder = s.build_dir(&live);
            let got = s.json(&live, "game-loot").map(|_| ());
            let kept = stamps::file(&folder, "game-loot").exists();
            // A folder asked for before the patch is never filled from the patched archive.
            let late = s.json_in(&live, &folder, "game-weapons", true).is_ok();
            (got, kept, late)
        };
        // The DataCore was replaced.
        let (got, kept, late) = run(archive(&[(dcb.0, b"two"), sound], 0), &before);
        assert!(got.unwrap_err().0.contains("changed while"));
        assert!(!kept && !late);
        // Only a sound was: the dataset holds.
        let (got, kept, late) = run(archive(&[dcb, (sound.0, b"<t/>")], 9), &before);
        assert!(got.is_ok() && kept && late, "{got:?}");
        // An archive whose directory cannot be read: any change counts.
        let (got, kept, _) = run(b"other".to_vec(), b"p4k");
        assert!(got.is_err() && !kept);
    }

    fn store(dir: &Path, fake: Arc<Fake>) -> Store {
        let p4k = dir.join("LIVE/Data.p4k");
        std::fs::create_dir_all(p4k.parent().unwrap()).unwrap();
        // Written once: a second store over the same dir must see the same archive.
        if !p4k.exists() {
            std::fs::write(&p4k, b"p4k").unwrap();
        }
        Store::new(StoreConfig {
            channels: vec![
                ChannelSource {
                    name: "LIVE".into(),
                    p4k: p4k.clone(),
                    build: Some("4.10.200.58746".into()),
                    dir: p4k.parent().unwrap().into(),
                    data_dir: None,
                    dump_only: false,
                },
                ChannelSource {
                    name: "PTU".into(),
                    p4k,
                    build: Some("../../evil".into()),
                    dir: dir.into(),
                    data_dir: None,
                    dump_only: false,
                },
            ],
            default_channel: Some("PTU".into()),
            cache_dir: dir.join("cache"),
            uex_dir: None,
            our_outputs: vec![],
            extractor: fake,
            cache_cap: None,
            prebuilt: None,
            serve_dumps: true,
            published: None,
            uex_api: None,
            wiki_api: None,
            designs: None,
        })
    }

    /// A worker writing a dataset as the real one does (`to_js_json`, header first), with the
    /// SHA-256 it reports.
    struct Pretty;
    impl Extractor for Pretty {
        fn extract(&self, _p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
            let text = starorg_gamedata::output::to_js_json(&serde_json::json!({
                "_source": "Star Citizen game files via StarBreaker",
                "_extracted": "2026-12-27T00:00:00.000Z",
                "_build": "4.10.200.58746",
                "vehicles": [{"name": "Gladius", "flight": {"scmSpeed": 220}}],
                "summary": {"vehicles": 1}
            }));
            std::fs::write(out.join(format!("{dataset}.json")), &text).unwrap();
            Ok(Measurement {
                dataset: dataset.into(),
                seconds: 0.1,
                peak_rss_bytes: None,
                bytes: text.len() as u64,
                warnings: 0,
                sha256: Some(stamps::sha256(text.as_bytes())),
            })
        }
    }

    #[test]
    fn a_local_extraction_carries_its_schema_without_changing_its_code_key() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        s.cfg.extractor = Arc::new(Pretty);
        let live = s.channel(Some("LIVE")).unwrap().clone();
        let v = s.json(&live, "game-ships").unwrap();
        assert_eq!(v["_schema"], "game-ships@1");
        let d = s.build_dir(&live);
        let text = std::fs::read_to_string(stamps::file(&d, "game-ships")).unwrap();
        // Where sc-gamedata writes it; the rest of the file is the worker's, byte for byte.
        assert!(text.contains(
            "\"_build\": \"4.10.200.58746\",\n  \"_schema\": \"game-ships@1\",\n  \"vehicles\""
        ));
        let tmp = tempfile::tempdir().unwrap();
        Pretty
            .extract(Path::new("-"), "game-ships", tmp.path())
            .unwrap();
        let worker = std::fs::read_to_string(tmp.path().join("game-ships.json")).unwrap();
        assert_eq!(
            text.replace("  \"_schema\": \"game-ships@1\",\n", ""),
            worker
        );
        // The stamp vouches for the stamped file, under the same key as before.
        let st = stamps::current(&d, "game-ships").unwrap();
        assert_eq!(st.sha256, stamps::sha256(text.as_bytes()));
        assert_eq!(
            st.code,
            stamps::expected_code(&d, "game-ships", stamps::LOCAL)
        );
    }

    #[test]
    fn only_a_dataset_whose_stamp_names_other_code_is_extracted_again() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let s = store(dir.path(), fake.clone());
        let live = s.channel(Some("LIVE")).unwrap();
        s.json(live, "game-loot").unwrap();
        s.json(live, "game-mining").unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 2);
        let d = s.build_dir(live);
        assert_eq!(stamps::read(&d, "game-loot").unwrap().source, stamps::LOCAL);
        assert_eq!(s.source_of(&d, "game-loot").as_deref(), Some("local"));
        // An app update that changed the loot code only: its stamp names the old code.
        let mut old = stamps::read(&d, "game-loot").unwrap();
        old.code = "0123456789abcdef".into();
        std::fs::write(
            stamps::path(&d, "game-loot"),
            serde_json::to_vec(&old).unwrap(),
        )
        .unwrap();
        let s2 = store(dir.path(), fake.clone());
        let live2 = s2.channel(Some("LIVE")).unwrap();
        // The old stamp is not served from an older build's read-only path either.
        assert!(
            s2.json_in(live2, &d, "game-loot", false)
                .unwrap_err()
                .0
                .contains("other code")
        );
        s2.json(live2, "game-mining").unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 2, "mining kept");
        s2.json(live2, "game-loot").unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 3, "loot extracted again");
        assert_eq!(
            stamps::read(&d, "game-loot").unwrap().code,
            stamps::code_of("game-loot")
        );
        // A file without a stamp (the layout before stamps) is never served.
        std::fs::write(d.join("game-law.json"), "{}").unwrap();
        assert!(s2.json_in(live2, &d, "game-law", false).is_err());
        s2.json(live2, "game-law").unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 4);
    }

    /// A dataset that is not ready reports that it is being extracted and when it is done; one
    /// served from the cache reports nothing.
    #[test]
    fn a_read_reports_each_dataset_it_extracts() {
        let dir = tempfile::tempdir().unwrap();
        let seen: Arc<Mutex<Vec<(String, String, ReadStep)>>> = Arc::default();
        let log = seen.clone();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0)))).with_on_read(Arc::new(
            move |e| log.lock().unwrap().push((e.channel, e.dataset, e.step)),
        ));
        let live = s.channel(Some("LIVE")).unwrap();
        s.json(live, "game-loot").unwrap();
        s.json(live, "game-loot").unwrap();
        let got = seen.lock().unwrap().clone();
        let want = |step| ("LIVE".to_string(), "game-loot".to_string(), step);
        assert_eq!(got, [want(ReadStep::Extracting), want(ReadStep::Done)]);
    }

    struct FakeDump {
        calls: AtomicUsize,
        answer: Result<(), String>,
        on: std::sync::atomic::AtomicBool,
        body: Mutex<&'static str>,
        /// What the tag holds now; `None`: not known (offline, being asked).
        revision: Mutex<Option<&'static str>>,
        /// The tag's ref, when not `ref-<revision>` (the same revision pushed again).
        tag_ref: Mutex<Option<&'static str>>,
        /// The ref is known but its revision is still being resolved.
        resolving: std::sync::atomic::AtomicBool,
        /// A download fails on the network (and the head is then not known).
        offline_download: std::sync::atomic::AtomicBool,
        generation: std::sync::atomic::AtomicU64,
    }
    impl FakeDump {
        fn new(answer: Result<(), String>) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                answer,
                on: true.into(),
                body: Mutex::new(r#"{"x": 2}"#),
                revision: Mutex::new(Some("r1")),
                tag_ref: Mutex::new(None),
                resolving: false.into(),
                offline_download: false.into(),
                generation: 0.into(),
            }
        }
        fn at(revision: Option<&'static str>, body: &'static str) -> Self {
            let d = Self::new(Ok(()));
            *d.revision.lock().unwrap() = revision;
            *d.body.lock().unwrap() = body;
            d
        }
        fn tag_ref(&self) -> Option<String> {
            let r = (*self.revision.lock().unwrap())?;
            Some(
                self.tag_ref
                    .lock()
                    .unwrap()
                    .map_or(format!("ref-{r}"), str::to_string),
            )
        }
        /// A background answer landed: the tag now holds `revision` with `body`.
        fn republish(&self, revision: &'static str, body: &'static str) {
            *self.revision.lock().unwrap() = Some(revision);
            *self.body.lock().unwrap() = body;
            self.generation.fetch_add(1, Ordering::SeqCst);
        }
    }
    impl crate::prebuilt::Prebuilt for FakeDump {
        fn enabled(&self) -> bool {
            self.on.load(Ordering::SeqCst)
        }
        fn fetch(&self, _: &str, build: &str, _: &str) -> Result<crate::prebuilt::Fetched, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()?;
            if self.offline_download.load(Ordering::SeqCst) {
                *self.revision.lock().unwrap() = None;
                return Err("GitHub: connection reset".into());
            }
            let revision = (*self.revision.lock().unwrap()).ok_or("offline")?;
            Ok(crate::prebuilt::Fetched {
                tag: build.to_string(),
                revision: revision.to_string(),
                tag_ref: self.tag_ref().unwrap(),
                bytes: self.body.lock().unwrap().as_bytes().to_vec(),
            })
        }
        fn head(&self, _: &str, _: Option<&str>) -> Option<crate::prebuilt::DumpHead> {
            let tag_ref = self.tag_ref()?;
            let resolving = self.resolving.load(Ordering::SeqCst);
            Some(crate::prebuilt::DumpHead {
                tag_ref,
                revision: (!resolving).then(|| (*self.revision.lock().unwrap()).unwrap().into()),
            })
        }
        fn generation(&self) -> u64 {
            self.generation.load(Ordering::SeqCst)
        }
    }

    /// A store over `dir` with `dump` as its prebuilt source (one run of the app).
    fn run(dir: &Path, fake: &Arc<Fake>, dump: &Arc<FakeDump>) -> Store {
        let mut s = store(dir, fake.clone());
        s.cfg.prebuilt = Some(dump.clone());
        s
    }

    fn weapons(s: &Store) -> Value {
        (*s.json(s.channel(Some("LIVE")).unwrap(), "game-weapons")
            .unwrap())
        .clone()
    }

    fn weapons_source(s: &Store) -> Option<String> {
        let d = s.build_dir(s.channel(Some("LIVE")).unwrap());
        s.source_of(&d, "game-weapons")
    }

    #[test]
    fn a_republished_dump_is_taken_again_once_its_revision_changes() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let (get, source) = (weapons, weapons_source);
        // r1 taken and stamped with its revision and ref.
        let r1 = Arc::new(FakeDump::at(Some("r1-aaaaaaaaaaaa"), r#"{"x": 2}"#));
        let s = run(dir.path(), &fake, &r1);
        assert_eq!(get(&s)["x"], 2);
        assert_eq!(
            source(&s).as_deref(),
            Some("dump:4.10.200.58746@r1-aaaaaaaaaaaa")
        );
        let d = s.build_dir(s.channel(Some("LIVE")).unwrap());
        assert_eq!(
            stamps::read(&d, "game-weapons")
                .unwrap()
                .dump_ref
                .as_deref(),
            Some("ref-r1-aaaaaaaaaaaa")
        );
        // The same ref next run: served, not fetched again.
        let again = Arc::new(FakeDump::at(Some("r1-aaaaaaaaaaaa"), r#"{"x": 99}"#));
        let s = run(dir.path(), &fake, &again);
        assert_eq!(get(&s)["x"], 2);
        assert_eq!(again.calls.load(Ordering::SeqCst), 0);
        // Another ref, its revision still being resolved: served as it is meanwhile.
        let pending = Arc::new(FakeDump::at(Some("r2-bbbbbbbbbbbb"), r#"{"x": 3}"#));
        pending.resolving.store(true, Ordering::SeqCst);
        let s = run(dir.path(), &fake, &pending);
        assert_eq!(get(&s)["x"], 2);
        assert_eq!(pending.calls.load(Ordering::SeqCst), 0);
        // Resolved as r2 (a background answer): the next read takes it again, verified as
        // any download, and stamps r2.
        pending.resolving.store(false, Ordering::SeqCst);
        pending.generation.fetch_add(1, Ordering::SeqCst);
        assert_eq!(get(&s)["x"], 3);
        assert_eq!(pending.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            source(&s).as_deref(),
            Some("dump:4.10.200.58746@r2-bbbbbbbbbbbb")
        );
        // Once per answer, not per read.
        let _ = get(&s);
        assert_eq!(pending.calls.load(Ordering::SeqCst), 1);
        // Offline (the tag not known now): the cached copy is served.
        let offline = Arc::new(FakeDump::at(None, r#"{"x": 4}"#));
        let s = run(dir.path(), &fake, &offline);
        assert_eq!(get(&s)["x"], 3);
        assert_eq!(offline.calls.load(Ordering::SeqCst), 0);
        // A dump without a checked revision: its short commit; a new commit is taken again.
        let a = Arc::new(FakeDump::at(Some("0123456789ab"), r#"{"x": 5}"#));
        let s = run(dir.path(), &fake, &a);
        assert_eq!(get(&s)["x"], 5);
        assert_eq!(
            source(&s).as_deref(),
            Some("dump:4.10.200.58746@0123456789ab")
        );
        // Republished while the app runs: the answer lands, the next read has it.
        a.republish("89abcdef0123", r#"{"x": 6}"#);
        assert_eq!(get(&s)["x"], 6);
        assert_eq!(a.calls.load(Ordering::SeqCst), 2);
        // The same revision pushed again (another ref): only the stamp's ref moves.
        let pushed = Arc::new(FakeDump::at(Some("89abcdef0123"), r#"{"x": 66}"#));
        *pushed.tag_ref.lock().unwrap() = Some("ref-again");
        let s = run(dir.path(), &fake, &pushed);
        assert_eq!(get(&s)["x"], 6);
        assert_eq!(pushed.calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            stamps::read(&d, "game-weapons")
                .unwrap()
                .dump_ref
                .as_deref(),
            Some("ref-again")
        );
        // A new revision with the same file: swapped in, so it is not fetched every run.
        let r3 = Arc::new(FakeDump::at(Some("r3-cccccccccccc"), r#"{"x": 6}"#));
        let s = run(dir.path(), &fake, &r3);
        assert_eq!(get(&s)["x"], 6);
        assert_eq!(
            source(&s).as_deref(),
            Some("dump:4.10.200.58746@r3-cccccccccccc")
        );
        let r3b = Arc::new(FakeDump::at(Some("r3-cccccccccccc"), r#"{"x": 6}"#));
        let s = run(dir.path(), &fake, &r3b);
        let _ = get(&s);
        assert_eq!(r3b.calls.load(Ordering::SeqCst), 0);
        // A stamp of an older version names no revision or ref: taken again once known.
        stamps::write(&d, "game-weapons", "dump:4.10.200.58746", None).unwrap();
        let r3c = Arc::new(FakeDump::at(Some("r3-cccccccccccc"), r#"{"x": 7}"#));
        let s = run(dir.path(), &fake, &r3c);
        assert_eq!(get(&s)["x"], 7);
        assert_eq!(
            source(&s).as_deref(),
            Some("dump:4.10.200.58746@r3-cccccccccccc")
        );
        // The new revision refused: read from Data.p4k, as any refused download.
        let mut bad = FakeDump::at(Some("r4-dddddddddddd"), r#"{"x": 8}"#);
        bad.answer = Err("game-weapons: schema game-weapons@2 is not one this app reads".into());
        let bad = Arc::new(bad);
        let before = fake.0.load(Ordering::SeqCst);
        let s = run(dir.path(), &fake, &bad);
        assert_eq!(get(&s)["x"], 1);
        assert_eq!(fake.0.load(Ordering::SeqCst), before + 1);
        assert_eq!(source(&s).as_deref(), Some("local"));
        for folder in [d.clone(), stamps::data_dir(&d)] {
            assert!(
                std::fs::read_dir(&folder)
                    .unwrap()
                    .flatten()
                    .all(|e| !e.file_name().to_string_lossy().contains(".tmp-")),
                "no temp file left"
            );
        }
    }

    /// An extractor that always fails.
    struct Broken;
    impl Extractor for Broken {
        fn extract(&self, _: &Path, _: &str, _: &Path) -> Result<Measurement, String> {
            Err("Data.p4k is busy".into())
        }
    }

    #[test]
    fn the_earlier_revision_is_served_when_the_new_one_cannot_be_had() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let with_log = |s: Store| {
            let log = said.clone();
            s.with_notify(Arc::new(move |m| log.lock().unwrap().push(m)))
        };
        let r1 = Arc::new(FakeDump::at(Some("r1-aaaaaaaaaaaa"), r#"{"x": 2}"#));
        assert_eq!(weapons(&run(dir.path(), &fake, &r1))["x"], 2);
        // r2 published, but its download fails on the network: the head is not known any
        // more, so the cached copy is served (and said so), nothing extracted.
        let r2 = Arc::new(FakeDump::at(Some("r2-bbbbbbbbbbbb"), r#"{"x": 3}"#));
        r2.offline_download.store(true, Ordering::SeqCst);
        let s = with_log(run(dir.path(), &fake, &r2));
        assert_eq!(weapons(&s)["x"], 2);
        assert_eq!(r2.calls.load(Ordering::SeqCst), 1);
        assert_eq!(fake.0.load(Ordering::SeqCst), 0);
        assert!(
            said.lock()
                .unwrap()
                .iter()
                .any(|m| m.contains("serving the cached dump copy")),
            "{said:?}"
        );
        assert_eq!(
            weapons_source(&s).as_deref(),
            Some("dump:4.10.200.58746@r1-aaaaaaaaaaaa")
        );
        // r2 refused and the extraction failing too: the earlier copy is still served.
        let mut bad = FakeDump::at(Some("r2-bbbbbbbbbbbb"), r#"{"x": 3}"#);
        bad.answer = Err("refused".into());
        let bad = Arc::new(bad);
        let mut s = run(dir.path(), &fake, &bad);
        s.cfg.extractor = Arc::new(Broken);
        let s = with_log(s);
        assert_eq!(weapons(&s)["x"], 2);
        assert!(
            said.lock()
                .unwrap()
                .iter()
                .any(|m| m.contains("earlier dump revision")),
            "{said:?}"
        );
        // A fill that cannot be done (no string table: the extraction fails) leaves the
        // served copy as it is.
        let mut red = FakeDump::at(
            Some("r2-bbbbbbbbbbbb"),
            r#"{"_redacted": ["description"], "x": 9}"#,
        );
        red.answer = Ok(());
        let red = Arc::new(red);
        let mut s = run(dir.path(), &fake, &red);
        s.cfg.extractor = Arc::new(Broken);
        assert_eq!(weapons(&s)["x"], 2);
        assert_eq!(red.calls.load(Ordering::SeqCst), 1);
        let d = s.build_dir(s.channel(Some("LIVE")).unwrap());
        assert_eq!(
            std::fs::read_to_string(stamps::file(&d, "game-weapons")).unwrap(),
            r#"{"x": 2}"#
        );
    }

    /// LIVE on a build no dataset of which is known bad.
    fn on_201(mut s: Store) -> Store {
        s.cfg.channels[0].build = Some("4.10.201.48085".into());
        s
    }

    #[test]
    fn the_search_index_follows_a_republished_input() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        // Item tags and ships alike (one fake file serves both).
        let body = r#"{"_build": "4.10.201.48085", "items": [], "vehicles": [], "summary": {"withAmmo": 0, "tags": 0}}"#;
        let r1 = Arc::new(FakeDump::at(Some("r1-aaaaaaaaaaaa"), body));
        let s = on_201(run(dir.path(), &fake, &r1));
        let live = s.channel(Some("LIVE")).unwrap();
        let d = s.build_dir(live);
        s.json(live, search_index::NAME).unwrap();
        let index = stamps::read(&d, search_index::NAME).unwrap();
        // item-tags republished: the index is built again from the new file.
        let body2 = r#"{"_build": "4.10.201.48085", "items": [], "vehicles": [], "summary": {"withAmmo": 1, "tags": 0}}"#;
        let r2 = Arc::new(FakeDump::at(Some("r2-bbbbbbbbbbbb"), body2));
        let s = on_201(run(dir.path(), &fake, &r2));
        let live = s.channel(Some("LIVE")).unwrap();
        s.json(live, search_index::NAME).unwrap();
        assert!(
            s.source_of(&d, "game-item-tags")
                .unwrap()
                .ends_with("@r2-bbbbbbbbbbbb")
        );
        assert_ne!(
            stamps::read(&d, search_index::NAME).unwrap().code,
            index.code
        );
        assert!(s.is_current(&d, search_index::NAME));
    }

    #[test]
    fn a_prebuilt_dataset_is_stamped_as_such_and_a_refused_one_extracted() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let mut s = store(dir.path(), fake.clone());
        let dump = Arc::new(FakeDump::new(Ok(())));
        s.cfg.prebuilt = Some(dump.clone());
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let s = s.with_notify(Arc::new(move |m| log.lock().unwrap().push(m)));
        let live = s.channel(Some("LIVE")).unwrap();
        assert_eq!(s.json(live, "game-weapons").unwrap()["x"], 2);
        assert_eq!(fake.0.load(Ordering::SeqCst), 0, "not extracted");
        let d = s.build_dir(live);
        assert_eq!(
            s.source_of(&d, "game-weapons").as_deref(),
            Some("dump:4.10.200.58746@r1")
        );
        assert!(
            said.lock()
                .unwrap()
                .iter()
                .any(|m| m.contains("downloaded"))
        );
        // Refused (no dump, a bad checksum, offline): extracted locally, said once per build.
        let mut s2 = store(dir.path(), fake.clone());
        s2.cfg.prebuilt = Some(Arc::new(FakeDump::new(Err("no network".into()))));
        let log = said.clone();
        let s2 = s2.with_notify(Arc::new(move |m| log.lock().unwrap().push(m)));
        let live2 = s2.channel(Some("LIVE")).unwrap();
        assert_eq!(s2.json(live2, "game-loot").unwrap()["x"], 1);
        assert_eq!(s2.json(live2, "game-mining").unwrap()["x"], 1);
        assert_eq!(fake.0.load(Ordering::SeqCst), 2);
        assert_eq!(s2.source_of(&d, "game-loot").as_deref(), Some("local"));
        let refusals = said
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.contains("no network") && m.contains("reading Data.p4k"))
            .count();
        assert_eq!(refusals, 1, "one line per build, not per dataset");
        // The downloaded one is still served, not fetched again.
        s2.json(live2, "game-weapons").unwrap();
        assert_eq!(dump.calls.load(Ordering::SeqCst), 1);
        // The switch off: a dataset taken from a dump is not served; it is extracted.
        dump.on.store(false, Ordering::SeqCst);
        assert!(
            s.json_in(live, &d, "game-weapons", false).is_ok(),
            "in memory"
        );
        assert!(!s.is_current(&d, "game-weapons"));
        let s3 = store(dir.path(), fake.clone());
        let mut cfg_off = s3;
        cfg_off.cfg.serve_dumps = false;
        let live3 = cfg_off.channel(Some("LIVE")).unwrap();
        assert_eq!(cfg_off.json(live3, "game-weapons").unwrap()["x"], 1);
        assert_eq!(
            cfg_off.source_of(&d, "game-weapons").as_deref(),
            Some("local")
        );
    }

    #[test]
    fn a_dump_marked_bad_later_is_no_longer_served_and_redacted_prose_is_filled() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let s = store(dir.path(), fake.clone());
        let live = s.channel(Some("LIVE")).unwrap();
        let d = s.build_dir(live);
        std::fs::create_dir_all(stamps::data_dir(&d)).unwrap();
        // Taken before KNOWN_BAD named it (4.10.200.58746 game-ships).
        std::fs::write(stamps::file(&d, "game-ships"), "{}").unwrap();
        stamps::write(&d, "game-ships", "dump:4.10.200.58746", None).unwrap();
        assert!(!s.is_current(&d, "game-ships"));
        s.json(live, "game-ships").unwrap();
        assert_eq!(s.source_of(&d, "game-ships").as_deref(), Some("local"));
        // A redacted dump is filled from the locally extracted string table and marked.
        let mut s = store(dir.path(), fake.clone());
        let dump = FakeDump::new(Ok(()));
        *dump.body.lock().unwrap() =
            r#"{"_redacted": ["description"], "missions": [{"descriptionKey": "k"}]}"#;
        s.cfg.prebuilt = Some(Arc::new(dump));
        let live = s.channel(Some("LIVE")).unwrap();
        let v = s.json(live, "game-missions").unwrap();
        assert_eq!(v["_filled"]["fields"][0], "description");
        assert!(
            stamps::file(&d, "game-strings-english").is_file(),
            "read locally first"
        );
        assert!(s.is_current(&d, "game-missions"));
    }
    /// A dump-only channel (no game install): a redacted dump is served as published
    /// (no string table to fill from, none extracted), nothing is ever extracted, and a
    /// dataset the dumps cannot give is an error that says so.
    #[test]
    fn a_dump_only_channel_never_extracts_and_serves_dumps_unfilled() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let mut s = store(dir.path(), fake.clone());
        s.cfg.channels = vec![crate::online::dump_channel("LIVE", "4.10.200.58746")];
        let dump = Arc::new(FakeDump::new(Ok(())));
        *dump.body.lock().unwrap() =
            r#"{"_redacted": ["description"], "missions": [{"descriptionKey": "k"}]}"#;
        s.cfg.prebuilt = Some(dump.clone());
        let live = s.channel(Some("LIVE")).unwrap();
        let v = s.json(live, "game-missions").unwrap();
        assert!(v.get("_filled").is_none(), "served as published");
        assert_eq!(v["missions"][0]["descriptionKey"], "k");
        let d = s.build_dir(live);
        assert!(
            !stamps::file(&d, "game-strings-english").exists()
                && !stamps::legacy_file(&d, "game-strings-english").exists(),
            "no string table extracted"
        );
        assert_eq!(fake.0.load(Ordering::SeqCst), 0, "nothing extracted");
        // The string table is never taken from a dump: here it is simply not there.
        let e = s.json(live, starorg_gamedata::strings::NAME).unwrap_err();
        assert!(e.0.contains("no game install"), "{}", e.0);
        // A failed download is the tool's error, not an extraction.
        let mut s = store(dir.path(), fake.clone());
        s.cfg.channels = vec![crate::online::dump_channel("LIVE", "4.10.200.58746")];
        s.cfg.prebuilt = Some(Arc::new(FakeDump::new(Err("not in the dump".into()))));
        let live = s.channel(Some("LIVE")).unwrap();
        let e = s.json(live, "game-ships").unwrap_err();
        assert!(e.0.contains("not in the published dumps"), "{}", e.0);
        assert_eq!(fake.0.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn extracts_once_then_serves_from_disk_and_memory() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let s = store(dir.path(), fake.clone());
        let live = s.channel(Some("live")).unwrap();
        assert_eq!(s.json(live, "game-missions").unwrap()["x"], 1);
        assert_eq!(s.json(live, "game-missions").unwrap()["x"], 1);
        assert_eq!(fake.0.load(Ordering::SeqCst), 1);
        let d = s.build_dir(live);
        assert!(d.starts_with(dir.path().join("cache").join("LIVE")));
        assert!(Store::measurements(&d).contains_key(&stamps::stem("game-missions")));
        // A second store over the same cache reads the file, no new extraction.
        let s2 = store(dir.path(), fake.clone());
        s2.json(s2.channel(Some("LIVE")).unwrap(), "game-missions")
            .unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_replaced_uex_file_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let uex = dir.path().join("uex");
        std::fs::create_dir_all(&uex).unwrap();
        s.cfg.uex_dir = Some(uex.clone());
        assert!(s.uex("uex-terminals.json").is_none());
        let f = uex.join("uex-terminals.json");
        std::fs::write(&f, r#"{"n": 1}"#).unwrap();
        assert_eq!(s.uex("uex-terminals.json").unwrap()["n"], 1);
        std::fs::write(&f, r#"{"n": 2}"#).unwrap();
        // Same second on a coarse clock: set a later time so the change is seen.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(s.uex("uex-terminals.json").unwrap()["n"], 2);
    }

    #[test]
    fn uex_derived_values_are_built_again_once_a_uex_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let uex = dir.path().join("uex");
        std::fs::create_dir_all(&uex).unwrap();
        s.cfg.uex_dir = Some(uex.clone());
        let builds = AtomicUsize::new(0);
        let get = || {
            *s.typed_uex(
                dir.path(),
                "x",
                || Ok(builds.fetch_add(1, Ordering::SeqCst)),
            )
            .unwrap()
        };
        assert_eq!(get(), 0);
        assert_eq!(get(), 0, "unchanged files: kept");
        // A file appears, then is replaced: built again each time.
        let f = uex.join("uex-commodity-prices.json");
        std::fs::write(&f, "{}").unwrap();
        assert_eq!(get(), 1);
        assert_eq!(get(), 1);
        std::fs::write(&f, "{\"a\": 1}").unwrap();
        assert_eq!(get(), 2, "a new size counts even within the same second");
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(get(), 3);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(get(), 4);
        // Plain typed values do not care.
        let n = AtomicUsize::new(0);
        let plain = || {
            *s.typed(dir.path(), "y", || Ok(n.fetch_add(1, Ordering::SeqCst)))
                .unwrap()
        };
        assert_eq!(plain(), 0);
        std::fs::write(&f, "{}").unwrap();
        assert_eq!(plain(), 0);
        assert_eq!(s.uex_stamp().0.len(), UEX_FILES.len());
    }

    #[test]
    fn older_builds_leave_out_the_current_one_newest_version_first() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let current = s.build_dir(live);
        let ch = s.channel_cache(live);
        for d in [
            current.clone(),
            ch.join("4.9.0.100-0a1b2c3d"),
            ch.join("4.10.197.2878-deadbeef"),
            ch.join("x.tmp-1"),
        ] {
            std::fs::create_dir_all(&d).unwrap();
        }
        let names: Vec<String> = s.older_builds(live).into_iter().map(|b| b.0).collect();
        assert_eq!(names, ["4.10.197.2878-deadbeef", "4.9.0.100-0a1b2c3d"]);
        assert_eq!(build_version("4.10.197.2878-deadbeef"), "4.10.197.2878");
        assert_eq!(build_version("unknown"), "unknown");
        assert_eq!(build_version("a-b"), "a-b");
    }

    #[test]
    fn incomplete_says_why_and_tidying_keeps_two_builds_and_skips_one_being_read() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        assert!(incomplete(&b).unwrap().contains("nothing was extracted"));
        std::fs::write(b.join("game-ships.json"), "{}").unwrap();
        assert_eq!(incomplete(&b), None);
        Store::record_measurement(
            &b,
            &Measurement {
                dataset: "game-weapons".into(),
                seconds: 1.0,
                peak_rss_bytes: None,
                bytes: 2,
                warnings: 0,
                sha256: None,
            },
        );
        assert!(
            incomplete(&b)
                .unwrap()
                .starts_with("game-weapons.json is missing")
        );
        assert!(incomplete(&dir.path().join("gone")).is_some());
        assert!(is_dataset_file("game-ships.json"));
        assert!(!is_dataset_file("game-search-index.json"));
        assert!(!is_dataset_file("measurements.json"));
        // Held: tidying leaves it; released: it goes.
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let s = store(dir.path(), fake).with_notify(Arc::new(move |m| log.lock().unwrap().push(m)));
        let live = s.channel(Some("LIVE")).unwrap();
        let ch = s.channel_cache(live);
        let current = s.build_dir(live);
        let again = ch.join("4.10.200.58746-deadbeef");
        let prev = ch.join("4.9.0.1-00000000");
        let prev_copy = ch.join("4.9.0.1-11111111");
        let older = ch.join("4.8.0.1-00000000");
        let odd = ch.join("notes");
        let ptu = dir.path().join("cache/PTU/4.0.0.1-00000000");
        let uex = dir.path().join("cache/uex");
        // Another install of the same build, in use: stays.
        let twin = ch.join("4.10.200.58746-0badc0de");
        for d in [
            &current, &again, &prev, &prev_copy, &older, &odd, &ptu, &uex, &twin,
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::create_dir_all(stamps::data_dir(&twin)).unwrap();
        std::fs::write(stamps::file(&twin, "game-ships"), "{}").unwrap();
        stamps::write(&twin, "game-ships", stamps::LOCAL, None).unwrap();
        let ago = |s| std::time::SystemTime::now() - std::time::Duration::from_secs(s);
        set_dir_mtime(&older, ago(3 * 24 * 3600));
        set_dir_mtime(&again, ago(7200));
        set_dir_mtime(&prev_copy, ago(2 * 24 * 3600));
        set_dir_mtime(&prev, ago(3600));
        // The current folder: this code's dataset (keyed); of the layout before keys, one of
        // other code unused for 8 days, one used two days ago (another app version, its launch
        // hook, still using the folder), one unstamped for hours, one just written and not
        // stamped yet, a lone stamp, the hints file and temp files.
        std::fs::create_dir_all(stamps::data_dir(&current)).unwrap();
        std::fs::write(stamps::file(&current, "game-ships"), "{}").unwrap();
        stamps::write(&current, "game-ships", stamps::LOCAL, None).unwrap();
        legacy(&current, "game-loot", "{}", Some("ffffffffffffffff"));
        legacy(&current, "game-mining", "{}", Some("ffffffffffffffff"));
        let put = |n: &str| std::fs::write(current.join(n), "{}").unwrap();
        for n in [
            "game-law.json",
            "game-ammo.json",
            "obtain-hints.json",
            "game-cargo.json.tmp-123",
            "game-salvage.json.tmp-456",
        ] {
            put(n);
        }
        let set_age = |n: &str, secs| {
            std::fs::File::options()
                .write(true)
                .open(current.join(n))
                .unwrap()
                .set_modified(ago(secs))
                .unwrap();
        };
        // Stamped (by any code) stays, even unused for a week: versions of that layout leave
        // no sign of use when their hooks read stored hints; it goes with the folder.
        // Unstamped for hours goes. An old temp file goes, a fresh one stays.
        set_age("game-loot.json", 8 * DAY);
        set_age("game-mining.json", 2 * DAY);
        set_age("game-law.json", 2 * 3600);
        set_age("game-cargo.json.tmp-123", 2 * 3600);
        std::fs::write(stamps::legacy_path(&current, "game-gone"), "{}").unwrap();
        let m = Measurement {
            dataset: "game-loot".into(),
            seconds: 1.0,
            peak_rss_bytes: None,
            bytes: 2,
            warnings: 0,
            sha256: None,
        };
        Store::write_measurements_in(&current, &BTreeMap::from([("game-loot".to_string(), m)]));
        // A reader holds the oldest build.
        let held = hold_build(&older).unwrap();
        let second = hold_build(&older).expect("readers share the lock");
        assert!(hold_build(&dir.path().join("none")).is_none());
        assert_eq!(
            reading_lock(&older),
            ch.join("4.8.0.1-00000000.reading.lock")
        );
        assert_eq!(
            std::fs::read_dir(&older).unwrap().count(),
            0,
            "the lock is beside the folder, not in it"
        );
        s.tidy(live, &current);
        assert!(
            !again.exists(),
            "an unstamped copy of the current build goes"
        );
        assert!(
            twin.is_dir(),
            "another install's folder of this build, in use, stays"
        );
        assert!(
            current.join("game-mining.json").is_file(),
            "other code, but used two days ago"
        );
        assert!(!current.join("game-cargo.json.tmp-123").exists());
        assert!(current.join("game-salvage.json.tmp-456").exists());
        assert!(prev.is_dir(), "the previous build stays");
        assert!(
            !prev_copy.exists(),
            "one folder of the previous build is kept"
        );
        assert!(older.is_dir(), "being read");
        assert!(
            odd.is_dir() && ptu.is_dir() && uex.is_dir(),
            "not ours to remove"
        );
        assert!(stamps::file(&current, "game-ships").is_file());
        assert!(
            current.join("game-ammo.json").is_file(),
            "young, maybe not stamped yet"
        );
        assert!(current.join("obtain-hints.json").is_file());
        for gone in ["game-law.json", "game-gone.stamp"] {
            assert!(!current.join(gone).exists(), "{gone}");
        }
        assert!(
            current.join("game-loot.json").is_file() && current.join("game-loot.stamp").is_file(),
            "stamped, unused for 8 days: stays with the folder"
        );
        assert!(Store::measurements_in(&current).contains_key("game-loot"));
        {
            let said = said.lock().unwrap();
            assert!(
                said.iter()
                    .any(|m| m.contains("4.10.200.58746-deadbeef (an older copy of this build)")),
                "{said:?}"
            );
            assert!(
                said.iter()
                    .any(|m| m.contains("game-law from") && !m.contains("game-loot")),
                "{said:?}"
            );
        }
        // Once per run.
        drop(held);
        s.tidy(live, &current);
        assert!(
            older.is_dir(),
            "the second reader still holds it, and tidied already"
        );
        drop(second);
        // A child another test starts can share the just-dropped lock for an instant
        // (between fork and exec): tidy again until it is free.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            lock(&s.mem).tidied.clear();
            s.tidy(live, &current);
            if !older.exists() || std::time::Instant::now() > until {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!older.exists());
        assert_eq!(
            s.cached_builds(live).len(),
            KEEP_BUILDS + 2,
            "current, previous, the twin install's and the folder that is not a build"
        );
        let left: Vec<String> = std::fs::read_dir(&ch)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(READING_LOCK))
            .collect();
        let kept: Vec<String> = s.cached_builds(live).into_iter().map(|b| b.0).collect();
        assert!(
            left.iter()
                .all(|n| kept.iter().any(|k| *n == format!("{k}{READING_LOCK}"))),
            "the removed folder's lock goes with it: {left:?}"
        );
    }

    /// "Clean up old game data caches" removes only what the user confirmed: a folder that
    /// became old after the list was shown stays, and so does a listed one used since.
    #[test]
    fn only_the_confirmed_folders_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let cache = s.cfg.cache_dir.clone();
        let l = s.channel_cache(live);
        aged_build(&s.build_dir(live), 0);
        aged_build(&l.join("4.10.199.1-0a0a0a0a"), 60);
        let a = l.join("4.9.0.1-0b0b0b0b");
        let b = l.join("4.8.0.1-0c0c0c0c");
        aged_build(&a, 2 * DAY);
        aged_build(&b, 3 * DAY);
        let keep = s.keep();
        let shown = old_caches(&cache, &keep, Sweep::Now, None);
        assert_eq!(
            names(&shown),
            ["LIVE/4.8.0.1-0c0c0c0c", "LIVE/4.9.0.1-0b0b0b0b"]
        );
        // The user confirms only b (say the list showed b alone when it was made), plus a
        // folder that is no longer old.
        let confirmed = vec![
            ("LIVE".to_string(), "4.8.0.1-0c0c0c0c".to_string()),
            ("LIVE".to_string(), "4.10.199.1-0a0a0a0a".to_string()),
        ];
        let c = remove_confirmed(&cache, &keep, &confirmed);
        assert_eq!(names(&c.removed), ["LIVE/4.8.0.1-0c0c0c0c"]);
        assert_eq!(names(&c.unconfirmed), ["LIVE/4.9.0.1-0b0b0b0b"]);
        assert_eq!(c.not_old, vec![confirmed[1].clone()]);
        assert!(!b.exists() && a.is_dir());
        assert!(l.join("4.10.199.1-0a0a0a0a").is_dir());
        // Nothing confirmed: nothing goes.
        let c = remove_confirmed(&cache, &keep, &[]);
        assert!(c.removed.is_empty() && a.is_dir());
    }

    /// Every reason a cached dataset is refused, and that a changed file's verdict is kept
    /// by its size and modified time (a screen asks on every refresh), not hashed again.
    #[test]
    fn each_refusal_says_why_and_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let d = dir.path().join("b");
        std::fs::create_dir_all(stamps::data_dir(&d)).unwrap();
        let file = stamps::file(&d, "game-ships");
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(s.refused(&d, "game-none"), None, "not there: not read");
        assert_eq!(s.refused(&d, "game-ships"), Some(Refusal::NoStamp));
        stamps::write(&d, "game-ships", stamps::LOCAL, None).unwrap();
        assert_eq!(s.refused(&d, "game-ships"), None);
        // Same size, other bytes: not the file the stamp describes. The verdict above is kept
        // by size and modified time, and a write right after it can keep the same time (a
        // coarse file clock, as on Windows): a later time, as a real change of the file has.
        std::fs::write(&file, "[]").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let r = s.refused(&d, "game-ships").unwrap();
        assert!(matches!(r, Refusal::Changed(_)), "{r:?}");
        assert!(r.needs_reading());
        assert!(
            r.describe("game-ships")
                .ends_with("read the game data again")
        );
        assert!(lock(&s.mem).refusals.contains_key(&file), "remembered");
        // A new version of the file is judged again.
        std::fs::write(&file, "{ }").unwrap();
        stamps::write(&d, "game-ships", stamps::LOCAL, None).unwrap();
        assert_eq!(s.refused(&d, "game-ships"), None);
        // From a prebuilt dump: refused while that setting is off.
        stamps::write(
            &d,
            "game-ships",
            &stamps::dump_source("sc-4.1", "r3-1"),
            None,
        )
        .unwrap();
        assert_eq!(s.refused(&d, "game-ships"), None);
        s.cfg.serve_dumps = false;
        assert_eq!(s.refused(&d, "game-ships"), Some(Refusal::PrebuiltOff));
        assert!(!Refusal::Replacing.needs_reading());
        for r in [Refusal::NoStamp, Refusal::OtherCode, Refusal::PrebuiltOff] {
            assert!(
                r.describe("game-ships")
                    .contains("read the game data again"),
                "{r:?}"
            );
        }
    }

    /// A build folder with one stamped dataset, last used `secs` ago.
    fn aged_build(dir: &Path, secs: u64) {
        std::fs::create_dir_all(stamps::data_dir(dir)).unwrap();
        std::fs::write(stamps::file(dir, "game-ships"), "{}").unwrap();
        stamps::write(dir, "game-ships", stamps::LOCAL, None).unwrap();
        age_all(dir, secs);
    }

    const DAY: u64 = 24 * 3600;

    fn names(v: &[OldCache]) -> Vec<String> {
        let mut n: Vec<String> = v
            .iter()
            .map(|o| format!("{}/{}", o.channel, o.folder))
            .collect();
        n.sort();
        n
    }

    #[test]
    fn old_caches_follow_each_rule_and_keep_what_diff_needs() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let ptu = s.channel(Some("PTU")).unwrap();
        let cache = s.cfg.cache_dir.clone();
        let l = s.channel_cache(live);
        let p = s.channel_cache(ptu);
        let current = s.build_dir(live);
        aged_build(&current, 0);
        aged_build(&s.build_dir(ptu), 0);
        // LIVE: the previous build (Diff), an older one, and two other copies of the current
        // build: one used two hours ago, one not for 8 days.
        let previous = l.join("4.10.199.1-0a0a0a0a");
        let older = l.join("4.9.0.1-0b0b0b0b");
        let twin_recent = l.join("4.10.200.58746-0c0c0c0c");
        let twin_stale = l.join("4.10.200.58746-0d0d0d0d");
        aged_build(&previous, 30 * DAY);
        aged_build(&older, 40 * DAY);
        aged_build(&twin_recent, 2 * 3600);
        aged_build(&twin_stale, 8 * DAY);
        // Unstamped and fresh: another process may be writing its first dataset there.
        let filling = l.join("4.10.200.58746-0e0e0e0e");
        std::fs::create_dir_all(&filling).unwrap();
        // PTU: two older builds beside its current one.
        let ptu_prev = p.join("4.0.0.2-0e0e0e0e");
        let ptu_old = p.join("4.0.0.1-0f0f0f0f");
        aged_build(&ptu_prev, DAY);
        aged_build(&ptu_old, 2 * DAY);
        // HOTFIX is not installed: one folder unused for 30 days, one for a day.
        let hotfix = cache.join("HOTFIX");
        let gone_old = hotfix.join("1.0.191.1-01010101");
        let gone_new = hotfix.join("1.0.192.1-02020202");
        aged_build(&gone_old, 30 * DAY);
        aged_build(&gone_new, DAY);
        // Never ours: UEX, online, odd names, files.
        for d in [
            cache.join("uex"),
            cache.join("online/wiki"),
            l.join("notes"),
            cache.join("lower/1.0.0.1-03030303"),
        ] {
            aged_build(&d, 90 * DAY);
        }
        std::fs::write(cache.join("stray.json"), "{}").unwrap();

        let keep = s.keep();
        assert!(keep.installs_known);
        let auto = old_caches(&cache, &keep, Sweep::Auto, None);
        assert_eq!(
            names(&auto),
            [
                "HOTFIX/1.0.191.1-01010101",
                "LIVE/4.10.200.58746-0d0d0d0d",
                "LIVE/4.9.0.1-0b0b0b0b",
                "PTU/4.0.0.1-0f0f0f0f",
            ]
        );
        let why = |n: &str| auto.iter().find(|o| o.folder == n).unwrap().why;
        assert_eq!(
            why("4.10.200.58746-0d0d0d0d"),
            "another copy of this build, unused"
        );
        assert_eq!(why("4.9.0.1-0b0b0b0b"), "older than the previous build");
        assert_eq!(why("1.0.191.1-01010101"), "channel no longer installed");
        assert!(auto.iter().all(|o| o.bytes > 0), "{auto:?}");
        // Asked for: no waiting, but the previous build and the current ones still stay.
        let now = old_caches(&cache, &keep, Sweep::Now, None);
        assert_eq!(
            names(&now),
            [
                "HOTFIX/1.0.191.1-01010101",
                "HOTFIX/1.0.192.1-02020202",
                "LIVE/4.10.200.58746-0c0c0c0c",
                "LIVE/4.10.200.58746-0d0d0d0d",
                "LIVE/4.9.0.1-0b0b0b0b",
                "PTU/4.0.0.1-0f0f0f0f",
            ]
        );
        // Only published dumps known (no install): another channel's folders are not judged.
        let dumps = Keep {
            installs_known: false,
            ..keep.clone()
        };
        assert!(
            !names(&old_caches(&cache, &dumps, Sweep::Now, None))
                .iter()
                .any(|n| n.starts_with("HOTFIX/"))
        );
        // A channel whose build is not known is left alone.
        let mut unknown = keep.clone();
        unknown.current.insert("PTU".into(), vec![None]);
        assert!(
            !names(&old_caches(&cache, &unknown, Sweep::Now, None))
                .iter()
                .any(|n| n.starts_with("PTU/"))
        );

        let c = remove_old_caches(&cache, &keep, Sweep::Now, None);
        assert_eq!(names(&c.removed), names(&now));
        assert!(c.skipped.is_empty());
        assert!(!hotfix.exists(), "the emptied channel folder goes too");
        for d in [&current, &previous, &ptu_prev, &s.build_dir(ptu), &filling] {
            assert!(d.is_dir(), "{}", d.display());
        }
        for d in [
            "uex",
            "online/wiki",
            "LIVE/notes",
            "lower/1.0.0.1-03030303",
            "stray.json",
        ] {
            assert!(cache.join(d).exists(), "{d}");
        }
        // Diff still offers the previous build.
        let diff: Vec<String> = s.older_builds(live).into_iter().map(|b| b.0).collect();
        assert_eq!(
            diff,
            ["4.10.200.58746-0e0e0e0e", "4.10.199.1-0a0a0a0a", "notes"]
        );
    }

    #[test]
    fn a_folder_another_process_reads_is_never_removed() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let cache = s.cfg.cache_dir.clone();
        let l = s.channel_cache(live);
        aged_build(&s.build_dir(live), 0);
        aged_build(&l.join("4.10.199.1-0a0a0a0a"), DAY);
        let older = l.join("4.9.0.1-0b0b0b0b");
        let gone = cache.join("EPTU/4.11.0.1-01010101");
        aged_build(&older, 2 * DAY);
        aged_build(&gone, 60 * DAY);
        // Another process reading: its shared lock, taken through a handle of its own.
        let a = hold_build(&older).unwrap();
        let b = hold_build(&gone).unwrap();
        let keep = s.keep();
        assert!(
            old_caches(&cache, &keep, Sweep::Now, None).is_empty(),
            "held folders are not offered"
        );
        let c = remove_old_caches(&cache, &keep, Sweep::Now, None);
        assert!(c.removed.is_empty());
        assert!(older.is_dir() && gone.is_dir());
        assert!(reading_lock(&older).is_file(), "a held lock stays");
        // Tidying leaves them too.
        s.tidy(live, &s.build_dir(live));
        assert!(older.is_dir() && gone.is_dir());
        drop((a, b));
        let c = remove_old_caches(&cache, &keep, Sweep::Now, None);
        assert_eq!(
            names(&c.removed),
            ["EPTU/4.11.0.1-01010101", "LIVE/4.9.0.1-0b0b0b0b"]
        );
        assert!(!reading_lock(&older).exists(), "its lock goes with it");
    }

    #[test]
    fn tidying_one_channel_judges_the_others_once_per_run() {
        let dir = tempfile::tempdir().unwrap();
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))))
            .with_notify(Arc::new(move |m| log.lock().unwrap().push(m)));
        let live = s.channel(Some("LIVE")).unwrap();
        let ptu = s.channel(Some("PTU")).unwrap();
        let cache = s.cfg.cache_dir.clone();
        let p = s.channel_cache(ptu);
        aged_build(&s.build_dir(live), 0);
        aged_build(&p.join("4.0.0.2-0e0e0e0e"), DAY);
        let ptu_old = p.join("4.0.0.1-0f0f0f0f");
        aged_build(&ptu_old, 2 * DAY);
        let gone_old = cache.join("HOTFIX/1.0.191.1-01010101");
        let gone_new = cache.join("HOTFIX/1.0.192.1-02020202");
        aged_build(&gone_old, 30 * DAY);
        aged_build(&gone_new, DAY);
        // Orphan locks: free with no folder goes; held with no folder stays; beside a
        // folder stays.
        let free = p.join("4.0.0.0-00000000.reading.lock");
        std::fs::write(&free, "").unwrap();
        let busy = p.join("3.0.0.0-00000000.reading.lock");
        std::fs::write(&busy, "").unwrap();
        let holder = starorg_core::lock::try_lock_shared(&busy).unwrap();
        let beside = reading_lock(&p.join("4.0.0.2-0e0e0e0e"));
        std::fs::write(&beside, "").unwrap();
        let hot_lock = cache.join("HOTFIX/1.0.190.1-00000000.reading.lock");
        std::fs::write(&hot_lock, "").unwrap();
        s.tidy(live, &s.build_dir(live));
        assert!(!ptu_old.exists(), "PTU's build older than its previous one");
        assert!(p.join("4.0.0.2-0e0e0e0e").is_dir(), "PTU's previous build");
        // A channel this store does not know may be another install's: left to "Clean up
        // old game data caches", which knows every install.
        assert!(gone_old.is_dir() && gone_new.is_dir());
        assert!(!free.exists() && !hot_lock.exists());
        assert!(busy.exists() && beside.exists());
        {
            let said = said.lock().unwrap();
            assert!(
                said.iter()
                    .any(|m| m.contains("PTU 4.0.0.1-0f0f0f0f (older than the previous build)")),
                "{said:?}"
            );
            assert!(!said.iter().any(|m| m.contains("HOTFIX")), "{said:?}");
        }
        // Once per run: a folder made since is judged at the next run.
        let ptu_older = p.join("3.9.0.1-0a0a0a0a");
        aged_build(&ptu_older, 30 * DAY);
        lock(&s.mem).tidied.clear();
        s.tidy(live, &s.build_dir(live));
        assert!(ptu_older.is_dir());
        drop(holder);
    }

    /// Two installs with LIVE at different builds (a second library not updated yet), or a
    /// server started before a patch: one's tidying never removes a build folder the other
    /// used or wrote in the last [`OLD_BUILD_UNUSED`], though it is older than the previous
    /// build to it. Asked for, it goes once unused for [`RECENT_USE`].
    #[test]
    fn a_recently_used_older_build_is_not_tidied_away() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let l = s.channel_cache(live);
        let current = s.build_dir(live);
        aged_build(&current, 0);
        let previous = l.join("4.10.199.1-0a0a0a0a");
        let other_install = l.join("4.9.0.1-0b0b0b0b");
        let stale = l.join("4.8.0.1-0c0c0c0c");
        aged_build(&previous, 60);
        aged_build(&other_install, 2 * 3600);
        aged_build(&stale, 2 * DAY);
        s.tidy(live, &current);
        assert!(previous.is_dir() && other_install.is_dir(), "used recently");
        assert!(!stale.exists(), "unused for two days");
        let keep = s.keep();
        assert_eq!(
            names(&old_caches(&s.cfg.cache_dir, &keep, Sweep::Now, None)),
            ["LIVE/4.9.0.1-0b0b0b0b"]
        );
    }

    /// A link in the dataset cache (a channel folder or a build folder pointing elsewhere) is
    /// never followed: neither it nor what it points at is listed or removed.
    #[cfg(unix)]
    #[test]
    fn links_in_the_dataset_cache_are_never_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let cache = s.cfg.cache_dir.clone();
        let l = s.channel_cache(live);
        aged_build(&s.build_dir(live), 0);
        aged_build(&l.join("4.10.199.1-0a0a0a0a"), DAY);
        // Elsewhere: folders shaped like old builds, of a channel no longer installed too.
        let outside = dir.path().join("elsewhere");
        let target_build = outside.join("4.0.0.1-0b0b0b0b");
        let target_chan = outside.join("EPTU");
        aged_build(&target_build, 60 * DAY);
        aged_build(&target_chan.join("4.11.0.1-01010101"), 60 * DAY);
        symlink(&target_build, l.join("4.0.0.1-0b0b0b0b")).unwrap();
        symlink(&target_chan, cache.join("EPTU")).unwrap();
        let keep = s.keep();
        assert!(keep.installs_known);
        assert!(old_caches(&cache, &keep, Sweep::Now, None).is_empty());
        let c = remove_old_caches(&cache, &keep, Sweep::Now, None);
        assert!(c.removed.is_empty(), "{c:?}");
        assert!(stamps::file(&target_build, "game-ships").is_file());
        assert!(stamps::file(&target_chan.join("4.11.0.1-01010101"), "game-ships").is_file());
        assert!(l.join("4.0.0.1-0b0b0b0b").is_symlink() && cache.join("EPTU").is_symlink());
    }

    #[test]
    fn a_reading_lock_keeps_the_prune_order() {
        // Reading the older build must not make it look newer than the current one.
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        let live = s.channel(Some("LIVE")).unwrap();
        let ch = s.channel_cache(live);
        let old = ch.join("4.8.0.1-00000000");
        std::fs::create_dir_all(&old).unwrap();
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        set_dir_mtime(&old, past);
        let current = s.build_dir(live);
        std::fs::create_dir_all(&current).unwrap();
        let _held = hold_build(&old).unwrap();
        let order: Vec<PathBuf> = s.cached_builds(live).into_iter().map(|b| b.1).collect();
        assert_eq!(order, [current, old]);
    }

    #[test]
    fn mark_used_touches_a_file_with_or_without_measurements() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path().join("b");
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let mtime = |f: &Path| std::fs::metadata(f).unwrap().modified().unwrap();
        // Another version's datasets only (the layout before keys, and keyed of other code):
        // never touched, their time is that version's sign of use.
        legacy(&b, "game-ships", "{}", Some("0000000000000000"));
        let theirs = stamps::with_code_variant("other", || {
            std::fs::create_dir_all(stamps::data_dir(&b)).unwrap();
            std::fs::write(stamps::file(&b, "game-ships"), "{}").unwrap();
            stamps::file(&b, "game-ships")
        });
        age_all(&b, 3600);
        mark_used(&b);
        assert!(
            mtime(&stamps::legacy_file(&b, "game-ships"))
                <= past + std::time::Duration::from_secs(5)
        );
        assert!(mtime(&theirs) <= past + std::time::Duration::from_secs(5));
        // This version's file: touched.
        std::fs::write(stamps::file(&b, "game-ships"), "{}").unwrap();
        age_all(&b, 3600);
        mark_used(&b);
        assert!(
            mtime(&stamps::file(&b, "game-ships")) > past + std::time::Duration::from_secs(5),
            "no measurements.json: this version's dataset file is touched"
        );
        assert!(mtime(&theirs) <= past + std::time::Duration::from_secs(5));
        assert!(
            !stamps::data_dir(&b).join("measurements.json").exists()
                && !b.join("measurements.json").exists(),
            "nothing is created"
        );
    }

    /// Set the modified time of every file and folder below `dir` (and `dir`) to `secs` ago.
    fn age_all(dir: &Path, secs: u64) {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                age_all(&p, secs);
            } else {
                std::fs::File::options()
                    .write(true)
                    .open(&p)
                    .unwrap()
                    .set_modified(t)
                    .unwrap();
            }
        }
        set_dir_mtime(dir, t);
    }

    /// A dataset as a version before the keyed layout left it: `<dataset>.json` in the build
    /// folder with `<dataset>.stamp` beside it, its key `code` (`None`: this code's key).
    fn legacy(dir: &Path, dataset: &str, body: &str, code: Option<&str>) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(stamps::legacy_file(dir, dataset), body).unwrap();
        let s = stamps::Stamp {
            code: code.map_or_else(
                || stamps::expected_code(dir, dataset, stamps::LOCAL),
                str::to_string,
            ),
            source: stamps::LOCAL.into(),
            bytes: body.len() as u64,
            sha256: stamps::sha256(body.as_bytes()),
            dump_ref: None,
            next: None,
        };
        std::fs::write(
            stamps::legacy_path(dir, dataset),
            serde_json::to_vec(&s).unwrap(),
        )
        .unwrap();
    }

    /// Owner report 2026-12-22: the installed 1.11 (app and launch-hook CLI) and a newer
    /// build sharing one cache folder removed each other's datasets ("removed game-loot, ...
    /// (made by other code)"), so each re-extracted and its WHERE TO GET hints were never
    /// current. Two code versions over one folder now keep a copy each: neither removes the
    /// other's while it is used now and then, neither extracts again, and the stamps each
    /// one's hints are tagged with do not move when the other one writes.
    #[test]
    fn two_code_versions_sharing_a_cache_keep_each_others_datasets() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let runs = || fake.0.load(Ordering::SeqCst);
        let sets = ["game-loot", "game-item-sources", "game-commodities"];
        let versions = ["1.11", "1.12"];
        let read_all = |v: &str| {
            stamps::with_code_variant(v, || {
                let s = store(dir.path(), fake.clone());
                let live = s.channel(Some("LIVE")).unwrap();
                for d in sets {
                    s.json(live, d).unwrap();
                }
                s.build_dir(live)
            })
        };
        let d = read_all(versions[0]);
        assert_eq!(runs(), 3);
        let digest = |v: &str| stamps::with_code_variant(v, || stamps::digest(&d));
        let first = digest(versions[0]);
        assert_eq!(read_all(versions[1]), d, "one build folder for both");
        assert_eq!(runs(), 6, "the other version reads its own copy once");
        assert_eq!(digest(versions[0]), first, "its writes leave ours alone");
        let both = (digest(versions[0]), digest(versions[1]));
        assert_ne!(both.0, both.1);
        // Used two days ago (a launch hook runs only when the game starts): each version's
        // next runs, in turn, remove nothing of the other's and extract nothing again.
        age_all(&d, 2 * DAY);
        for _ in 0..3 {
            for v in versions {
                read_all(v);
            }
        }
        assert_eq!(runs(), 6);
        assert_eq!((digest(versions[0]), digest(versions[1])), both);
        for v in versions {
            stamps::with_code_variant(v, || {
                let s = store(dir.path(), fake.clone());
                for ds in sets {
                    assert!(s.is_current(&d, ds), "{v} {ds}");
                    assert_eq!(s.refused(&d, ds), None, "{v} {ds}");
                }
            });
        }
    }

    /// The first run of the keyed layout over a cache an earlier version filled: a dataset
    /// whose stamp names this code is taken over as it is (no extraction), and the earlier
    /// version's file stays where it is for that version. One of other code is extracted,
    /// and the other version's file is left alone too. What this cannot prove: that 1.12.0's
    /// keys equal this build's (the key format here is this build's own); that was measured
    /// by building both (docs/mcp.md), and holds only while the extraction code is unchanged.
    #[test]
    fn a_dataset_of_the_old_layout_stamped_for_this_code_is_adopted_not_extracted() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let runs = || fake.0.load(Ordering::SeqCst);
        let s = store(dir.path(), fake.clone());
        let live = s.channel(Some("LIVE")).unwrap();
        let d = s.build_dir(live);
        legacy(&d, "game-loot", r#"{"x": 7}"#, None);
        std::fs::write(
            d.join("measurements.json"),
            serde_json::to_vec(&serde_json::json!({"game-loot": {
                "dataset": "game-loot", "seconds": 1.5, "peakRssBytes": null,
                "bytes": 8, "warnings": 0}}))
            .unwrap(),
        )
        .unwrap();
        legacy(&d, "game-mining", r#"{"x": 8}"#, Some("0000000000000000"));
        // Stamped by an earlier version whose code differs (its key computed under that
        // code, not this one): refused here as other code, adopted by that version only.
        let theirs = stamps::with_code_variant("1.12.0", || {
            stamps::expected_code(&d, "game-law", stamps::LOCAL)
        });
        legacy(&d, "game-law", r#"{"x": 6}"#, Some(&theirs));
        assert_eq!(s.refused(&d, "game-law"), Some(Refusal::OtherCode));
        assert!(
            stamps::legacy_current(&d, "game-law")
                .unwrap_err()
                .contains("other code")
        );
        stamps::with_code_variant("1.12.0", || {
            assert!(stamps::legacy_current(&d, "game-law").is_ok());
        });
        // Adoptable: not refused, not "being replaced".
        assert_eq!(s.refused(&d, "game-loot"), None);
        assert_eq!(s.json(live, "game-loot").unwrap()["x"], 7);
        assert_eq!(runs(), 0, "taken over, not extracted");
        assert!(stamps::file(&d, "game-loot").is_file());
        assert!(s.is_current(&d, "game-loot"));
        assert_eq!(s.source_of(&d, "game-loot").as_deref(), Some("local"));
        assert_eq!(
            std::fs::read_to_string(stamps::legacy_file(&d, "game-loot")).unwrap(),
            r#"{"x": 7}"#,
            "the earlier version keeps its file"
        );
        assert!(stamps::legacy_path(&d, "game-loot").is_file());
        assert!(Store::measurements(&d).contains_key(&stamps::stem("game-loot")));
        // Other code: extracted for this version, the other version's file untouched.
        assert_eq!(s.json(live, "game-mining").unwrap()["x"], 1);
        assert_eq!(runs(), 1);
        assert_eq!(
            std::fs::read_to_string(stamps::legacy_file(&d, "game-mining")).unwrap(),
            r#"{"x": 8}"#
        );
        // An older build's folder (Diff) is read only: taken over too, nothing extracted.
        let old = s.channel_cache(live).join("4.9.0.1-0b0b0b0b");
        legacy(&old, "game-weapons", r#"{"x": 9}"#, None);
        legacy(&old, "game-ammo", r#"{"x": 9}"#, Some("0000000000000000"));
        assert_eq!(
            s.json_in(live, &old, "game-weapons", false).unwrap()["x"],
            9
        );
        let e = s.json_in(live, &old, "game-ammo", false).unwrap_err();
        assert!(e.0.contains("other code"), "{}", e.0);
        assert_eq!(runs(), 1);
        // The earlier version removing its file later leaves the copy taken over.
        std::fs::remove_file(stamps::legacy_file(&d, "game-loot")).unwrap();
        let s2 = store(dir.path(), fake.clone());
        assert_eq!(s2.json(live, "game-loot").unwrap()["x"], 7);
        assert_eq!(runs(), 1);
    }

    /// The keyed layout's tidying: another version's datasets and hints stay while it uses
    /// them; once unused for [`OTHER_CODE_UNUSED`] they go, and beyond the newest
    /// [`KEEP_OTHER_CODES`] per dataset once unused for [`OTHER_CODE_SPARE_UNUSED`]. The
    /// earlier layout's stamped files stay (they go with the folder). This code's files never
    /// go.
    #[test]
    fn tidying_the_keyed_layout_keeps_other_versions_in_use_and_bounds_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let s = store(dir.path(), fake.clone())
            .with_notify(Arc::new(move |m| log.lock().unwrap().push(m)));
        let live = s.channel(Some("LIVE")).unwrap();
        let d = s.build_dir(live);
        let keyed = stamps::data_dir(&d);
        // Other versions' copies of game-loot: eight of them, used 2 h to 6 h, 47 h, 3 days
        // and 8 days ago (three dev builds in a row never evict one in use); of game-ships
        // one used 2 days ago; a hints file of another version unused
        // for 8 days and one used an hour ago.
        let other = |ds: &str, key: &str, age: u64, stamped: bool| {
            let stem = format!("{ds}.{key}");
            std::fs::create_dir_all(&keyed).unwrap();
            let f = keyed.join(format!("{stem}.json"));
            std::fs::write(&f, "{}").unwrap();
            if stamped {
                std::fs::write(keyed.join(format!("{stem}{}", stamps::EXT)), "{}").unwrap();
            }
            Store::record_measurement_as(
                &d,
                &stem,
                &Measurement {
                    dataset: ds.into(),
                    seconds: 1.0,
                    peak_rss_bytes: None,
                    bytes: 2,
                    warnings: 0,
                    sha256: None,
                },
            );
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            for p in [f, keyed.join(format!("{stem}{}", stamps::EXT))] {
                if p.is_file() {
                    std::fs::File::options()
                        .write(true)
                        .open(&p)
                        .unwrap()
                        .set_modified(t)
                        .unwrap();
                }
            }
        };
        other("game-loot", "1111111111111111", 2 * 3600, true);
        other("game-loot", "2222222222222222", 3 * 3600, true);
        other("game-loot", "3333333333333333", 4 * 3600, true);
        other("game-loot", "4444444444444444", 8 * DAY, true);
        other("game-loot", "aaaa111111111111", 5 * 3600, true);
        other("game-loot", "aaaa222222222222", 6 * 3600, true);
        other("game-loot", "aaaa333333333333", 47 * 3600, true);
        other("game-loot", "aaaa444444444444", 3 * DAY, true);
        other("game-ships", "5555555555555555", 2 * DAY, true);
        // Not stamped: another process may stamp it in a moment, or it was left half-done.
        other("game-ammo", "6666666666666666", 60, false);
        other("game-armor", "7777777777777777", 2 * 3600, false);
        other("obtain-hints", "8888888888888888", 8 * DAY, false);
        other("obtain-hints", "9999999999999999", 3600, false);
        // Leftovers: an extraction's staging folder from a crash, a fresh one, a lone stamp.
        let staging_old = keyed.join("game-law.aaaaaaaaaaaaaaaa.tmp-x1-0");
        let staging_new = keyed.join("game-law.aaaaaaaaaaaaaaaa.tmp-x2-0");
        for p in [&staging_old, &staging_new] {
            std::fs::create_dir_all(p).unwrap();
            std::fs::write(p.join("game-law.json"), "{}").unwrap();
        }
        age_all(&staging_old, 2 * 3600);
        std::fs::write(keyed.join("game-gone.bbbbbbbbbbbbbbbb.stamp"), "{}").unwrap();
        // The earlier layout: a dataset of other code used 2 days ago, one unused for 8 days
        // (both stay: those versions leave no sign of use), one with no stamp for hours.
        legacy(&d, "game-cargo", "{}", Some("0000000000000000"));
        legacy(&d, "game-salvage", "{}", Some("0000000000000000"));
        std::fs::write(stamps::legacy_file(&d, "game-law"), "{}").unwrap();
        let set_age = |p: &Path, secs: u64| {
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(secs))
                .unwrap();
        };
        set_age(&stamps::legacy_file(&d, "game-cargo"), 2 * DAY);
        set_age(&stamps::legacy_file(&d, "game-salvage"), 8 * DAY);
        set_age(&stamps::legacy_file(&d, "game-law"), 2 * 3600);
        // This version reads game-loot (its own copy, then tidying).
        s.json(live, "game-loot").unwrap();
        let has = |ds: &str, key: &str| keyed.join(format!("{ds}.{key}.json")).is_file();
        assert!(stamps::file(&d, "game-loot").is_file(), "ours");
        for k in [
            "1111111111111111",
            "2222222222222222",
            "3333333333333333",
            "aaaa111111111111",
            "aaaa222222222222",
        ] {
            assert!(has("game-loot", k), "one of the newest five: {k}");
        }
        assert!(
            has("game-loot", "aaaa333333333333"),
            "beyond the newest five, but used within 48 hours"
        );
        assert!(
            !has("game-loot", "aaaa444444444444"),
            "beyond the newest five, unused for 3 days"
        );
        assert!(!has("game-loot", "4444444444444444"), "unused for 8 days");
        assert!(
            !keyed
                .join(format!("game-loot.4444444444444444{}", stamps::EXT))
                .exists()
        );
        assert!(has("game-ships", "5555555555555555"), "used two days ago");
        assert!(
            has("game-ammo", "6666666666666666"),
            "young, maybe not stamped yet"
        );
        assert!(
            !has("game-armor", "7777777777777777"),
            "unstamped for hours"
        );
        assert!(!has("obtain-hints", "8888888888888888"));
        assert!(has("obtain-hints", "9999999999999999"));
        assert!(!staging_old.exists() && staging_new.is_dir());
        assert!(!keyed.join("game-gone.bbbbbbbbbbbbbbbb.stamp").exists());
        assert!(
            stamps::legacy_file(&d, "game-cargo").is_file(),
            "used two days ago"
        );
        assert!(
            stamps::legacy_file(&d, "game-salvage").is_file()
                && stamps::legacy_path(&d, "game-salvage").is_file(),
            "stamped: goes with the folder only"
        );
        assert!(
            !stamps::legacy_file(&d, "game-law").exists(),
            "no stamp, for hours"
        );
        let m = Store::measurements(&d);
        assert!(m.contains_key("game-loot.1111111111111111"));
        assert!(!m.contains_key("game-loot.4444444444444444"));
        assert!(!m.contains_key("game-loot.aaaa444444444444"));
        assert!(m.contains_key("game-loot.3333333333333333"));
        let said = said.lock().unwrap();
        assert!(
            said.iter()
                .any(|m| m.contains("game-loot") && m.contains("other app versions")),
            "{said:?}"
        );
    }

    /// A build folder that holds only the keyed layout counts as stamped (not "an older
    /// copy of this build" an hour after its last use), its use is seen below the keyed
    /// folder, and [`mark_used`] and [`incomplete`] look there.
    #[test]
    fn a_keyed_build_folder_is_stamped_used_and_complete() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let s = store(dir.path(), fake.clone());
        let live = s.channel(Some("LIVE")).unwrap();
        let ch = s.channel_cache(live);
        // Another install of the same build, used 2 hours ago, written by this layout.
        let twin = ch.join("4.10.200.58746-0badc0de");
        let ds = stamps::file(&twin, "game-ships");
        std::fs::create_dir_all(ds.parent().unwrap()).unwrap();
        std::fs::write(&ds, "{}").unwrap();
        stamps::write(&twin, "game-ships", stamps::LOCAL, None).unwrap();
        age_all(&twin, 2 * 3600);
        assert_eq!(incomplete(&twin), None);
        let before = Store::last_used(&twin);
        mark_used(&twin);
        assert!(
            Store::last_used(&twin) > before,
            "a file below the keyed folder"
        );
        age_all(&twin, 2 * 3600);
        s.json(live, "game-loot").unwrap();
        assert!(twin.is_dir(), "stamped and used within a week: stays");
        // A measured dataset of this version gone: incomplete says which.
        Store::record_measurement(
            &twin,
            &Measurement {
                dataset: "game-weapons".into(),
                seconds: 1.0,
                peak_rss_bytes: None,
                bytes: 2,
                warnings: 0,
                sha256: None,
            },
        );
        assert!(
            incomplete(&twin)
                .unwrap()
                .starts_with("game-weapons.json is missing")
        );
        // The storage cap counts the keyed folder with its build folder.
        assert!(starorg_core::storage::usage(&twin).bytes >= 2);
    }

    #[test]
    fn default_channel_and_safe_paths() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path(), Arc::new(Fake(AtomicUsize::new(0))));
        assert_eq!(s.channel(None).unwrap().name, "PTU");
        assert!(s.channel(Some("TECH-PREVIEW")).is_err());
        let ptu = s.channel(Some("PTU")).unwrap();
        let d = s.build_dir(ptu);
        assert!(d.starts_with(dir.path().join("cache").join("PTU")));
        assert!(!d.to_string_lossy().contains(".."));
    }
}
