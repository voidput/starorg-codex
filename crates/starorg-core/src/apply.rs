//! Apply, status, remove and restore (spec 7).
//!
//! The apply sequence (spec 7.1): lock -> recover -> guards -> load -> build -> validate ->
//! preflight -> back up -> `user.cfg` -> journal -> write -> verify -> record -> report.
//! Validation and preflight happen before anything is written, so a normal failure leaves
//! the game directory untouched; the verify step covers I/O faults only.
//!
//! **Journal.** `intent.json` closes the gap between writing the file and recording it. On
//! the next run of any command for the channel ([`recover`]):
//!
//! | Found | Action |
//! |---|---|
//! | Game file hash equals the intent's output hash | Write `applied.json` and `outputs.json`, delete the intent |
//! | Otherwise (temp file or nothing written) | Delete the temp file, undo the `user.cfg` change if one was made, delete the intent |

use crate::appdirs::AppDirs;
use crate::backup::{self, FileOrigin, Reason};
use crate::blueprints;
use crate::build::BuildInfo;
use crate::cache::{self, KeyInputs};
use crate::config::{LOOSE_INI, OutputEntry, Outputs};
use crate::discovery::{Channel, Fingerprint, Install};
use crate::fsutil::{self, read_json, write_json};
use crate::ini::StockIni;
use crate::lock::{self, LockError};
use crate::merge::{self, Counts};
use crate::patch::{self, EntryOutcome, PatchOutcome, PatchSet};
use crate::paths::resolve_ci;
use crate::running;
use crate::source::{Budget, GameSource, SourceError, Warning};
use crate::state::{self, APPLIED_JSON, ChannelState, INTENT_JSON, Profile};
use crate::usercfg::{self, CfgTarget, LanguageLine, Ledger, Plan, UndoOutcome};
use crate::validate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Exit codes (spec 8). The CLI re-exports these.
pub mod exit {
    pub const OK: u8 = 0;
    pub const ERROR: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const SKIPPED: u8 = 3;
    pub const NOT_FOUND: u8 = 4;
    pub const WARNINGS: u8 = 5;
    pub const NEEDS_DECISION: u8 = 6;

    /// Most serious first: 1, then 6, 4, 3, 5, 0 (spec 8, `--all`).
    pub fn worst(codes: impl IntoIterator<Item = u8>) -> u8 {
        const ORDER: [u8; 7] = [
            ERROR,
            USAGE,
            NEEDS_DECISION,
            NOT_FOUND,
            SKIPPED,
            WARNINGS,
            OK,
        ];
        let codes: Vec<u8> = codes.into_iter().collect();
        ORDER
            .iter()
            .copied()
            .find(|c| codes.contains(c))
            .unwrap_or(OK)
    }
}

/// Name of the temp file beside the real `global.ini`.
pub const INI_TMP: &str = "global.ini.starorg-tmp";

/// Settings shared by every command.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub dirs: AppDirs,
    pub app_version: String,
    /// StarBreaker commit, part of the cache key.
    pub starbreaker_commit: String,
    /// `base.ini` must have at least this many keys (spec 4.2).
    pub min_stock_keys: usize,
    /// Gap between the two `Data.p4k` reads of the "being written" guard (500 ms).
    pub p4k_settle: Duration,
    /// Use the extraction cache.
    pub use_cache: bool,
    /// How long to wait for another run to let go of a channel before giving up. Zero (the
    /// default, and what the launch hook uses) answers at once; the app waits a little, so a
    /// background data refresh that is nearly done does not fail an Apply.
    pub lock_wait: Duration,
    /// Test hook: sleep this long between the write and the record (to kill the process
    /// there).
    pub pause_after_write: Option<Duration>,
    /// Test hook: sleep this long before the `user.cfg` step (to let another channel change
    /// a shared `user.cfg` in between).
    pub pause_before_cfg: Option<Duration>,
    /// Test hook: before the `user.cfg` step, create `<path>.reached`, then wait (up to 120 s)
    /// until `<path>` exists. Deterministic version of `pause_before_cfg` for slow CI runners.
    pub pause_before_cfg_until: Option<std::path::PathBuf>,
}

impl Ctx {
    pub fn new(dirs: AppDirs, app_version: &str, starbreaker_commit: &str) -> Self {
        Self {
            dirs,
            app_version: app_version.to_string(),
            starbreaker_commit: starbreaker_commit.to_string(),
            min_stock_keys: cache::MIN_STOCK_KEYS,
            p4k_settle: Duration::from_millis(500),
            use_cache: true,
            lock_wait: Duration::ZERO,
            pause_after_write: None,
            pause_before_cfg: None,
            pause_before_cfg_until: None,
        }
    }
}

/// One channel of one install, with its id.
#[derive(Debug, Clone)]
pub struct Target<'a> {
    pub install: &'a Install,
    /// `None` for an install never registered (read-only commands).
    pub install_id: Option<String>,
    pub channel: &'a Channel,
    /// Wine prefix holding the install (from discovery, or found by walking up).
    pub prefix: Option<PathBuf>,
}

impl<'a> Target<'a> {
    pub fn new(install: &'a Install, install_id: Option<String>, channel: &'a Channel) -> Self {
        let prefix = install
            .prefix
            .clone()
            .or_else(|| running::enclosing_prefix(&install.root));
        Self {
            install,
            install_id,
            channel,
            prefix,
        }
    }

    pub fn name(&self) -> &str {
        &self.channel.name
    }

    fn id(&self) -> &str {
        self.install_id.as_deref().unwrap_or("unregistered")
    }

    pub fn data_dir(&self, dirs: &AppDirs) -> PathBuf {
        dirs.channel_dir(self.id(), &self.channel.name)
    }

    /// `<install-id>/<CHANNEL>`, as stored in `user.cfg` ledgers.
    pub fn channel_ref(&self) -> String {
        format!("{}/{}", self.id(), self.channel.name.to_ascii_uppercase())
    }

    pub fn build(&self) -> Option<&BuildInfo> {
        self.channel.build.as_ref()
    }
}

/// Fingerprint as stored in manifests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FpRecord {
    pub change: Option<u64>,
    pub p4k_size: u64,
    pub p4k_mtime_ns: u128,
}

impl From<&Fingerprint> for FpRecord {
    fn from(f: &Fingerprint) -> Self {
        Self {
            change: f.change,
            p4k_size: f.p4k_size,
            p4k_mtime_ns: f.p4k_mtime_ns,
        }
    }
}

/// `applied.json` (spec 7.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Applied {
    pub branch: Option<String>,
    pub game_version: Option<String>,
    pub change: Option<u64>,
    pub version: Option<String>,
    pub fingerprint: FpRecord,
    pub cache_key: String,
    pub profile_hash: String,
    /// [`PatchSet::output_hash`] (records before 1.13 hold [`PatchSet::hash`], which status
    /// also accepts).
    pub patch_set_hash: String,
    /// [`PatchSet::applied_versions`] of the apply, so status can count the patches that
    /// changed since. Older records lack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patches: Option<std::collections::BTreeMap<String, String>>,
    pub overrides_hash: String,
    /// Hash of the owned-blueprint names used (empty when none; older records lack it).
    #[serde(default)]
    pub owned_hash: String,
    /// How many owned blueprints the apply marked (status: "now N, M at the last apply").
    /// Older records lack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_count: Option<u32>,
    /// Hash of the effective ship-name settings (addendum §6.4); empty when off. Older
    /// records lack it and read as empty, so nobody goes stale on upgrade.
    #[serde(default)]
    pub ship_names_hash: String,
    /// The app that wrote the record; information only (status does not compare it).
    pub app_version: String,
    /// [`crate::OUTPUT_VERSION`] of the generator that wrote the output. Records from 0.1.0
    /// lack it and read as 1, the version 0.1.0 generated, so nobody goes stale on upgrade.
    #[serde(default = "output_version_0_1")]
    pub output_version: u32,
    pub output_sha256: String,
    pub time: String,
    pub backup: Option<String>,
    pub warnings: Vec<Warning>,
    pub real_target: PathBuf,
    pub user_cfg_changed: bool,
    /// `apply --character X` (one-off): the pick, and the channel's `active_character`
    /// setting at that time. While that setting is unchanged, later runs without
    /// `--character` (status, hooks) keep using the pick instead of flipping back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_choice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_setting: Option<String>,
}

fn output_version_0_1() -> u32 {
    1
}

/// `intent.json`: the journal of an apply in progress.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Intent {
    output_sha256: String,
    real_target: PathBuf,
    temp: PathBuf,
    backup: Option<String>,
    /// Set when step 9 changed `user.cfg`.
    user_cfg: Option<CfgTarget>,
    applied: Applied,
    output: OutputEntry,
}

/// The inputs status compares with `applied.json`.
#[derive(Debug, Clone)]
pub struct Inputs {
    pub fingerprint: Option<Fingerprint>,
    pub profile: Profile,
    pub profile_hash: String,
    /// The `profile_hash` 0.1.0 recorded for this profile (status accepts either).
    pub profile_legacy_hash: String,
    pub patches: PatchSet,
    /// [`PatchSet::applied_versions`] for the channel's build, and their hash: what status
    /// compares and an apply records.
    pub patch_versions: std::collections::BTreeMap<String, String>,
    pub patches_hash: String,
    pub overrides_bytes: Vec<u8>,
    pub overrides: Vec<state::Override>,
    pub overrides_bad: Vec<String>,
    pub overrides_hash: String,
    /// Owned blueprints for `[Owned]` markers (addendum §3).
    pub owned: blueprints::Selection,
    /// The one-off character pick in force (`--character`, or kept from the last apply).
    pub owned_choice: Option<String>,
    /// The channel's `active_character` setting.
    pub owned_setting: Option<String>,
    /// Ship-name settings after the channel scope is resolved (addendum §6.4).
    pub ship_names: crate::fleet::store::Effective,
    pub ship_names_hash: String,
    /// The `ship_names_hash` 0.1.0 recorded (status accepts either).
    pub ship_names_legacy_hash: String,
}

/// Read the current inputs of a channel. `profile_file` replaces `profile.toml`; `character`
/// replaces the channel's `active_character` setting.
pub fn current_inputs(
    ctx: &Ctx,
    t: &Target<'_>,
    profile_file: Option<&Path>,
    character: Option<&str>,
) -> Result<Inputs, String> {
    let data = t.data_dir(&ctx.dirs);
    let profile_path = profile_file
        .map(Path::to_path_buf)
        .unwrap_or_else(|| Profile::path(&data));
    let profile = Profile::load_file(&profile_path).map_err(|e| e.to_string())?;
    let patches = patch::load_patches(
        &ctx.dirs,
        patch::PatchSwitches {
            disabled: &profile.disabled_patches(),
            enabled: &profile.enabled_patches(),
        },
        t.build(),
    );
    let (overrides_bytes, overrides, overrides_bad) =
        state::load_overrides(&data).map_err(|e| e.to_string())?;
    let setting = blueprints::active_setting(&data).map_err(|e| e.to_string())?;
    let one_off = match character {
        Some(c) => Some(c.to_string()),
        // A one-off pick from the last apply holds while the channel setting is unchanged.
        None => read_json::<Applied>(&data.join(APPLIED_JSON))
            .ok()
            .flatten()
            .filter(|a| a.owned_choice.is_some() && a.owned_setting == setting)
            .and_then(|a| a.owned_choice),
    };
    let choice = one_off.clone().or_else(|| setting.clone());
    // A stored choice naming a forgotten character falls back to auto; a typed one must exist.
    let owned = match character {
        Some(_) => blueprints::select(&data, choice.as_deref())?,
        None => blueprints::select_setting(&data, choice.as_deref())?,
    };
    let ship_names = crate::fleet::store::effective(&ctx.dirs, &profile);
    let patch_versions = patches.applied_versions(t.build());
    Ok(Inputs {
        patches_hash: patch::output_hash_of(&patch_versions),
        patch_versions,
        ship_names_hash: ship_names.hash(),
        ship_names_legacy_hash: ship_names.legacy_hash(),
        ship_names,
        owned,
        owned_choice: one_off,
        owned_setting: setting,
        fingerprint: t.channel.fingerprint().ok(),
        profile_hash: profile.hash(),
        profile_legacy_hash: profile.legacy_hash(),
        profile,
        patches,
        overrides_hash: fsutil::sha256_hex(&overrides_bytes),
        overrides_bytes,
        overrides,
        overrides_bad,
    })
}

/// Drop a one-off `apply --character` pick from `applied.json` (after `blueprints use`), so
/// status and the hooks go back to the channel setting.
pub fn forget_one_off_character(channel_data: &Path) -> Result<(), String> {
    let p = channel_data.join(APPLIED_JSON);
    match read_json::<Applied>(&p) {
        Ok(Some(mut a)) if a.owned_choice.is_some() => {
            a.owned_choice = None;
            a.owned_setting = None;
            write_json(&p, &a).map_err(|e| format!("{}: {e}", p.display()))
        }
        Ok(_) => Ok(()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// Where the loose `global.ini` is.
#[derive(Debug, Clone, Serialize)]
pub struct IniTarget {
    /// In the channel directory, with on-disk casing (spec 10.3).
    pub path: PathBuf,
    pub exists: bool,
    /// After following links.
    pub real: PathBuf,
    /// The path leaves the channel folder through a link.
    pub is_link: bool,
}

pub fn locate_ini(channel_dir: &Path) -> Result<IniTarget, String> {
    let r = resolve_ci(channel_dir, LOOSE_INI).map_err(|e| e.to_string())?;
    let link_meta = std::fs::symlink_metadata(&r.path).ok();
    let exists = r.path.exists();
    let real = if exists {
        fsutil::canonicalize(&r.path).map_err(|e| format!("{}: {e}", r.path.display()))?
    } else if link_meta.is_some_and(|m| m.file_type().is_symlink()) {
        // A link to a missing file (as `remove` leaves a linked global.ini): follow it by
        // hand and write the file it names; the link itself is never replaced (spec 7.4).
        let target =
            std::fs::read_link(&r.path).map_err(|e| format!("{}: {e}", r.path.display()))?;
        let target = if target.is_absolute() {
            target
        } else {
            r.path.parent().unwrap_or(channel_dir).join(target)
        };
        let real = fsutil::canonical_lenient(&target);
        if !real.parent().is_some_and(Path::is_dir) {
            return Err(format!(
                "{} links to {}, whose folder is missing; refusing to replace the link",
                r.path.display(),
                real.display()
            ));
        }
        real
    } else {
        fsutil::canonical_lenient(&r.path)
    };
    let canon_dir = fsutil::canonicalize(channel_dir).unwrap_or_else(|_| channel_dir.to_path_buf());
    let rel = r.path.strip_prefix(channel_dir).unwrap_or(&r.path);
    let is_link = real != canon_dir.join(rel);
    Ok(IniTarget {
        path: r.path,
        exists,
        real,
        is_link,
    })
}

/// Name the tool that wrote a foreign file, when we can tell (spec 7.5).
pub fn foreign_tool(bytes: &[u8], channel_dir: &Path) -> Option<String> {
    let ini = StockIni::parse(bytes.to_vec());
    if let Ok(line) = ini.find("Frontend_PU_Version")
        && ini
            .value_at(line)
            .is_some_and(|v| v.to_ascii_lowercase().contains("smart citizen"))
    {
        return Some("Smart Citizen".into());
    }
    if matches!(resolve_ci(channel_dir, &[".starstrings_version"]), Ok(r) if r.exists()) {
        return Some("StarStrings".into());
    }
    None
}

// ---------------------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum State {
    Applied,
    Stale { reasons: Vec<String> },
    ChangedByAnotherTool { tool: Option<String> },
    NotApplied,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub channel: String,
    pub set_up: bool,
    #[serde(flatten)]
    pub state: State,
    /// With a stale state: what changed, for [`explain_stale`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale: Option<StaleDetail>,
    pub file: Option<IniTarget>,
    pub sha256: Option<String>,
    pub interrupted_apply: bool,
    pub applied: Option<Applied>,
}

/// Whether the channel's settings show owned blueprints anywhere; an invalid profile counts
/// as yes (status must not hide a change it cannot rule out).
fn uses_owned(inp: &Inputs) -> bool {
    inp.profile.enhance().map_or(true, |p| p.uses_owned())
}

/// Why a channel whose game file is ours needs re-applying (empty = up to date). Reasons:
/// `build`, `game data`, `profile`, `patches`, `overrides`, `owned blueprints`,
/// `ship names`, `enhancer update`, `where to get` ([`STALE_OBTAIN`]). The app version is not one: a release that leaves the
/// output alone must not ask for a re-apply ([`crate::OUTPUT_VERSION`] covers the rest).
/// Each one is a change in what the text is made of; [`explain_stale`] says it in words.
fn stale_reasons(a: &Applied, inp: &Inputs) -> Vec<String> {
    let mut r = Vec::new();
    match &inp.fingerprint {
        Some(fp) if FpRecord::from(fp) == a.fingerprint => {}
        Some(fp) if fp.change != a.fingerprint.change => r.push("build".into()),
        _ => r.push("game data".into()),
    }
    if inp.profile_hash != a.profile_hash && inp.profile_legacy_hash != a.profile_hash {
        r.push("profile".into());
    }
    // Only the patches an apply runs (`patches_hash`); a record from before 1.13 holds the
    // full set hash, accepted while that set is unchanged.
    if inp.patches_hash != a.patch_set_hash && inp.patches.hash() != a.patch_set_hash {
        r.push("patches".into());
    }
    if inp.overrides_hash != a.overrides_hash {
        r.push("overrides".into());
    }
    // A new owned set changes text only where a marker shows it (`Profile::uses_owned`):
    // with every marker off, or missions off, the same text would be written.
    if inp.owned.hash != a.owned_hash && uses_owned(inp) {
        r.push("owned blueprints".into());
    }
    if inp.ship_names_hash != a.ship_names_hash && inp.ship_names_legacy_hash != a.ship_names_hash {
        r.push("ship names".into());
    }
    if a.output_version != crate::OUTPUT_VERSION {
        r.push("enhancer update".into());
    }
    // The WHERE TO GET lines were left out for lack of time (a launch hook) or because the
    // datasets were not built yet: apply again once they are.
    if a.warnings.iter().any(left_for_later) {
        r.push(STALE_OBTAIN.into());
    }
    r
}

/// One short id of everything an apply would be made from: the game files (build, size and
/// time of `Data.p4k`), the settings, the patches, the edits, the owned blueprints, the ship
/// names and the generator version. Two equal keys mean the same apply would be made again;
/// the app's "apply automatically" tries each key at most once, so a failing apply cannot
/// loop. Not stored anywhere; not compared across app versions.
pub fn change_key(inp: &Inputs) -> String {
    let fp = inp.fingerprint.as_ref().map_or_else(String::new, |f| {
        format!(
            "{}:{}:{}",
            f.change.map(|c| c.to_string()).unwrap_or_default(),
            f.p4k_size,
            f.p4k_mtime_ns
        )
    });
    let parts = [
        fp,
        inp.profile_hash.clone(),
        inp.patches_hash.clone(),
        inp.overrides_hash.clone(),
        if uses_owned(inp) {
            inp.owned.hash.clone()
        } else {
            String::new()
        },
        inp.ship_names_hash.clone(),
        crate::OUTPUT_VERSION.to_string(),
    ]
    .join("\n");
    let mut h = fsutil::sha256_hex(parts.as_bytes());
    h.truncate(16);
    h
}

/// In an `obtain-hints` warning: the lines it names were left for a later run (out of
/// time, or the datasets not built yet), so the output goes stale with [`STALE_OBTAIN`].
pub const OBTAIN_LATER: &str = "left for the next run";
/// Whether a warning says WHERE TO GET or item-fact lines were left for a later run.
pub fn left_for_later(w: &Warning) -> bool {
    matches!(w.kind.as_str(), "obtain-hints" | "item-facts") && w.detail.contains(OBTAIN_LATER)
}
/// The stale reason of an output whose WHERE TO GET lines were left for later.
pub const STALE_OBTAIN: &str = "where to get";

/// The stale reason of a file of ours that is not the last apply's output (a restored backup).
pub const STALE_OLD_OUTPUT: &str = "not the last recorded output";

/// How many [`crate::OUTPUT_NOTES`] lines status carries; the rest are counted.
pub const WHATS_NEW_MAX: usize = 5;

/// What status can say about its stale reasons beyond their names (all from `applied.json`
/// and the current inputs; nothing is read for it). [`explain_stale`] puts it in words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleDetail {
    /// Build change numbers and game versions (the `Data.Version` when the branch has none)
    /// of the last apply and now.
    pub build_was: Option<u64>,
    pub build_now: Option<u64>,
    pub game_was: Option<String>,
    pub game_now: Option<String>,
    /// `game data`: the game files could not be read at all (rather than changed).
    pub game_files_unread: bool,
    /// [`crate::OUTPUT_VERSION`] of the last apply and of this app.
    pub output_version_was: u32,
    pub output_version_now: u32,
    /// What is new in the text since the recorded version ([`crate::output_notes_capped`]),
    /// newest first, at most [`WHATS_NEW_MAX`] lines cut between versions; `whats_new_more`
    /// counts the rest.
    pub whats_new: Vec<String>,
    pub whats_new_more: u32,
    /// Patches added, changed and removed since the last apply (`None`: the record is older
    /// than the list).
    pub patches: Option<patch::PatchChanges>,
    /// Owned blueprints at the last apply (`None`: an older record) and now.
    pub owned_was: Option<u32>,
    pub owned_now: u32,
}

/// [`StaleDetail`] of a record and the current inputs.
pub fn stale_detail(a: &Applied, inp: &Inputs, build: Option<&BuildInfo>) -> StaleDetail {
    let (notes, more) =
        crate::output_notes_capped(a.output_version, crate::OUTPUT_VERSION, WHATS_NEW_MAX);
    StaleDetail {
        build_was: a.change,
        build_now: build
            .and_then(|b| b.change)
            .or(inp.fingerprint.as_ref().and_then(|f| f.change)),
        game_was: a.game_version.clone().or_else(|| a.version.clone()),
        game_now: build.and_then(|b| {
            b.game_version
                .map(|v| v.to_string())
                .or_else(|| (!b.version.is_empty()).then(|| b.version.clone()))
        }),
        game_files_unread: inp.fingerprint.is_none(),
        output_version_was: a.output_version,
        output_version_now: crate::OUTPUT_VERSION,
        whats_new_more: more as u32,
        whats_new: notes.into_iter().map(str::to_string).collect(),
        patches: a
            .patches
            .as_ref()
            .map(|was| patch::PatchChanges::between(was, &inp.patch_versions)),
        owned_was: a.owned_count,
        owned_now: inp.owned.count as u32,
    }
}

/// One stale reason in words: what changed and why the text needs making again, with lines
/// under it (what is new in the text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleLine {
    pub reason: String,
    pub text: String,
    pub notes: Vec<String>,
}

/// A stale status in words: a title, one line per reason, and a closing sentence. The app
/// says the same (`app/src/lib/messages.ts` `staleExplain`; a test keeps the two equal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleText {
    pub title: String,
    pub lines: Vec<StaleLine>,
    pub closing: String,
}

/// Reasons that are something the player did (settings, edits, ship names).
pub const OWN_REASONS: [&str; 3] = ["profile", "overrides", "ship names"];

fn build_words(game: Option<&str>, change: Option<u64>) -> Option<String> {
    match (game, change) {
        (Some(v), Some(c)) => Some(format!("{v} (build {c})")),
        (Some(v), None) => Some(v.to_string()),
        (None, Some(c)) => Some(format!("build {c}")),
        (None, None) => None,
    }
}

/// Both build numbers known and the current one higher: an update (not a rollback).
fn newer_build(d: &StaleDetail) -> bool {
    matches!((d.build_was, d.build_now), (Some(w), Some(n)) if n > w)
}

fn reason_line(reason: &str, d: &StaleDetail) -> StaleLine {
    let mut notes = Vec::new();
    let text = match reason {
        "build" => {
            let now = build_words(d.game_now.as_deref(), d.build_now);
            let was = build_words(d.game_was.as_deref(), d.build_was)
                .unwrap_or_else(|| "an older build".into());
            match now {
                Some(now) if newer_build(d) => format!(
                    "The game updated to {now}; your text was made for {was}, so what the update added or changed shows stock text."
                ),
                Some(now) => format!(
                    "The game build changed: it is now {now}; your text was made for {was}, so what changed shows stock text."
                ),
                None => format!(
                    "The game build changed; your text was made for {was}, so what changed shows stock text."
                ),
            }
        }
        "game data" | "cache" if d.game_files_unread => {
            "The game files could not be read, so it is not known whether your text still matches them.".into()
        }
        "game data" | "cache" if d.build_now.is_some() && d.build_now == d.build_was => {
            "The game files changed on disk with the same build number (for example after a launcher repair or verify).".into()
        }
        "game data" | "cache" => {
            "The game files changed on disk (for example after a launcher repair or verify).".into()
        }
        "profile" => "You changed your enhancement settings.".into(),
        "overrides" => "You changed your own text edits.".into(),
        "ship names" => "Your ship names changed (the Ships screen, or ships a fleet import added).".into(),
        "patches" => match d.patches {
            Some(c) if c != patch::PatchChanges::default() => {
                let mut parts = Vec::new();
                for (n, w) in [(c.added, "added"), (c.changed, "updated"), (c.removed, "removed")] {
                    if n > 0 {
                        parts.push(format!("{n} {w}"));
                    }
                }
                format!("The text fixes (patches) changed: {}.", parts.join(", "))
            }
            _ => "The text fixes (patches) changed: updated, added, removed or switched on or off.".into(),
        },
        "owned blueprints" | "owned" | "blueprints" => {
            let count = match d.owned_was {
                Some(w) => format!("{} now, {w} at the last apply", d.owned_now),
                None => format!("{} now", d.owned_now),
            };
            format!(
                "Your owned blueprints changed ({count}), so the [Owned], [Missing] and [BP Owned] tags may change."
            )
        }
        "enhancer update" => {
            notes = d.whats_new.clone();
            if d.whats_new_more > 0 {
                notes.push(format!("and {} more", d.whats_new_more));
            }
            if d.output_version_was > d.output_version_now {
                format!(
                    "This app version writes different text (text version {}; yours is version {}, from a newer app).",
                    d.output_version_now, d.output_version_was
                )
            } else if notes.is_empty() {
                format!(
                    "This app version writes different text (text version {}; yours is version {}).",
                    d.output_version_now, d.output_version_was
                )
            } else {
                format!(
                    "This app version writes different text (text version {}; yours is version {}). New since then:",
                    d.output_version_now, d.output_version_was
                )
            }
        }
        STALE_OBTAIN => "The WHERE TO GET lines were not ready at the last apply (the game data was still being read).".into(),
        STALE_OLD_OUTPUT => "The game has an older text file from this app in place, not the one it applied last (a backup was restored or the file was copied back).".into(),
        other => format!("Changed since the last apply: {other}."),
    };
    StaleLine {
        reason: reason.to_string(),
        text,
        notes,
    }
}

/// A stale status in words ([`StaleText`]). The title says "your changes" only when one of the
/// reasons is the player's own ([`OWN_REASONS`]); otherwise it names what did change.
pub fn explain_stale(reasons: &[String], d: &StaleDetail) -> StaleText {
    let has = |r: &str| reasons.iter().any(|x| x == r);
    let mut lines: Vec<StaleLine> = Vec::new();
    for r in reasons {
        let l = reason_line(r, d);
        if !lines.iter().any(|x| x.text == l.text) {
            lines.push(l);
        }
    }
    let only_obtain = !reasons.is_empty() && reasons.iter().all(|r| r == STALE_OBTAIN);
    let title = if OWN_REASONS.iter().any(|r| has(r)) {
        "Re-apply to use your changes".to_string()
    } else if has("build") {
        match d.build_now {
            Some(c) if newer_build(d) => format!("Re-apply: the game updated to build {c}"),
            Some(c) => format!("Re-apply: the game build is now {c}"),
            None => "Re-apply: the game build changed".into(),
        }
    } else if has("game data") || has("cache") {
        "Re-apply: the game files changed".into()
    } else if has("enhancer update") {
        "Re-apply: this version writes new text".into()
    } else if has("patches") {
        "Re-apply: text fixes changed".into()
    } else if has("owned blueprints") || has("owned") || has("blueprints") {
        "Re-apply: your owned blueprints changed".into()
    } else if has(STALE_OBTAIN) {
        "Re-apply to add the WHERE TO GET lines".into()
    } else if has(STALE_OLD_OUTPUT) {
        "Re-apply: an older text file is in place".into()
    } else {
        "Re-apply to update the game text".into()
    };
    let closing = if only_obtain {
        "The rest of your text is in place; re-apply to add them."
    } else {
        "The game shows the old text until you re-apply."
    };
    StaleText {
        title,
        lines,
        closing: closing.into(),
    }
}

/// Status of a channel. Needs no extraction: hashes one file and reads small state files.
pub fn status(ctx: &Ctx, t: &Target<'_>, inputs: &Inputs) -> Result<Status, String> {
    let data = t.data_dir(&ctx.dirs);
    let set_up = t.install_id.is_some()
        && ChannelState::load(&data)
            .map(|s| s.consent)
            .unwrap_or(false);
    let applied: Option<Applied> =
        read_json(&data.join(APPLIED_JSON)).map_err(|e| e.to_string())?;
    let interrupted_apply = data.join(INTENT_JSON).exists();
    let ini = locate_ini(&t.channel.dir)?;
    if !ini.exists {
        return Ok(Status {
            channel: t.channel.name.clone(),
            set_up,
            state: State::NotApplied,
            stale: None,
            file: Some(ini),
            sha256: None,
            interrupted_apply,
            applied,
        });
    }
    let sha = fsutil::sha256_file_cached(&ini.real)
        .map_err(|e| format!("{}: {e}", ini.real.display()))?;
    let outputs = Outputs::load(&ctx.dirs).map_err(|e| e.to_string())?;
    let state = match &applied {
        Some(a) if a.output_sha256 == sha => {
            let reasons = stale_reasons(a, inputs);
            if reasons.is_empty() {
                State::Applied
            } else {
                State::Stale { reasons }
            }
        }
        _ if outputs.contains(&sha) => State::Stale {
            reasons: vec![STALE_OLD_OUTPUT.into()],
        },
        _ => {
            // Only a file we did not write is read whole (to name the tool).
            let bytes =
                std::fs::read(&ini.real).map_err(|e| format!("{}: {e}", ini.real.display()))?;
            State::ChangedByAnotherTool {
                tool: foreign_tool(&bytes, &t.channel.dir),
            }
        }
    };
    let stale = match (&state, &applied) {
        (State::Stale { .. }, Some(a)) => Some(stale_detail(a, inputs, t.build())),
        _ => None,
    };
    Ok(Status {
        channel: t.channel.name.clone(),
        set_up,
        state,
        stale,
        file: Some(ini),
        sha256: Some(sha),
        interrupted_apply,
        applied,
    })
}

// ---------------------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Applied,
    UpToDate,
    Skipped,
    Failed,
    DryRun,
    NeedsSetup,
    NeedsDecision,
    Removed,
    Restored,
    NothingToDo,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BuildJson {
    pub branch: Option<String>,
    pub game_version: Option<String>,
    pub change: Option<u64>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct UserCfgReport {
    pub changed: bool,
    pub path: Option<PathBuf>,
    pub link_target: Option<PathBuf>,
    /// Other channels (of any install) whose `user.cfg` is the same real file.
    pub shared_with: Vec<String>,
    pub action: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub channel: String,
    pub result: Outcome,
    pub reason: Option<String>,
    #[serde(skip)]
    pub code: u8,
    pub build: BuildJson,
    pub counts: serde_json::Value,
    pub patches: Vec<PatchOutcome>,
    pub patch_entries: Vec<EntryOutcome>,
    pub warnings: Vec<Warning>,
    pub user_cfg: UserCfgReport,
    pub backup: Option<String>,
    pub target: Option<PathBuf>,
    pub target_is_link: bool,
    pub output_sha256: Option<String>,
    pub recovered: Option<String>,
    /// Owned blueprints used for `[Owned]` markers (addendum §3).
    pub owned: Option<blueprints::Selection>,
    /// Obtain hints (spec obtain-hints), when the profile asked for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obtain: Option<ObtainStats>,
    pub duration_ms: u64,
}

impl Report {
    fn new(t: &Target<'_>) -> Self {
        let b = t.build();
        Self {
            channel: t.channel.name.clone(),
            result: Outcome::Failed,
            reason: None,
            code: exit::ERROR,
            build: BuildJson {
                branch: b.map(|b| b.branch.clone()),
                game_version: b.and_then(|b| b.game_version).map(|v| v.to_string()),
                change: b.and_then(|b| b.change),
                version: b.map(|b| b.version.clone()),
            },
            counts: counts_json(&Counts::default(), &crate::enhance::Generated::default()),
            patches: Vec::new(),
            patch_entries: Vec::new(),
            warnings: Vec::new(),
            user_cfg: UserCfgReport::default(),
            backup: None,
            target: None,
            target_is_link: false,
            output_sha256: None,
            recovered: None,
            owned: None,
            obtain: None,
            duration_ms: 0,
        }
    }

    fn end(mut self, result: Outcome, code: u8, reason: Option<String>, started: Instant) -> Self {
        self.result = result;
        self.code = code;
        self.reason = reason;
        self.duration_ms = started.elapsed().as_millis() as u64;
        self
    }
}

/// `counts` in the shape of spec 8. Categories stay 0 until the M2 generators exist.
/// Per-category counts are what the generators offered; `changed`, `dropped` and the patch
/// and override counts are after the merge.
fn counts_json(c: &Counts, g: &crate::enhance::Generated) -> serde_json::Value {
    use crate::enhance::Category as C;
    let n = |cs: &[C]| cs.iter().map(|&x| g.count(x)).sum::<usize>();
    serde_json::json!({
        "changed": c.changed,
        "ships": n(&[C::Ships]),
        "components": n(&[C::Components, C::ComponentTags]),
        "ship_weapons": n(&[C::ShipWeapons, C::ShipWeaponTags]),
        "fps_weapons": n(&[C::FpsWeapons]),
        "missiles": n(&[C::Missiles, C::MissileTags]),
        "missions": n(&[C::MissionTitles, C::MissionDescriptions]),
        "ship_names": n(&[C::ShipNames]),
        "obtain_hints": n(&[C::ObtainHints]),
        "item_facts": n(&[C::ItemFacts]),
        "missing_names": n(&[C::MissingNames]),
        "generated": c.generated,
        "loc_patches": c.loc_patches,
        "overrides": c.overrides, "dropped": c.dropped,
    })
}

// ---------------------------------------------------------------------------------------
// Recovery
// ---------------------------------------------------------------------------------------

/// Finish or undo an interrupted apply (the journal table above). `Ok(None)` when there was
/// nothing to recover.
pub fn recover(ctx: &Ctx, t: &Target<'_>) -> Result<Option<String>, String> {
    let data = t.data_dir(&ctx.dirs);
    let intent_path = data.join(INTENT_JSON);
    let intent: Intent = match read_json(&intent_path) {
        Ok(Some(i)) => i,
        Ok(None) => return Ok(None),
        Err(e) => return Err(format!("unreadable journal {}: {e}", intent_path.display())),
    };
    let cur = fsutil::sha256_file(&intent.real_target).ok();
    let msg = if cur.as_deref() == Some(intent.output_sha256.as_str()) {
        write_json(&data.join(APPLIED_JSON), &intent.applied).map_err(|e| e.to_string())?;
        add_output(ctx, intent.output.clone())?;
        let _ = std::fs::remove_file(&intent.temp);
        "an interrupted apply had finished writing; recorded it".to_string()
    } else {
        let _ = std::fs::remove_file(&intent.temp);
        let mut m = "an interrupted apply had not written the file; undid it".to_string();
        if let Some(cfg) = &intent.user_cfg {
            let _l = wait_lock(&usercfg::lock_path(&ctx.dirs, &cfg.real), CFG_LOCK_WAIT)
                .map_err(|e| e.to_string())?;
            match usercfg::release(&ctx.dirs, cfg, &t.channel_ref()) {
                Ok(o) => m.push_str(&format!(" (user.cfg: {o:?})")),
                Err(e) => return Err(format!("undo user.cfg: {e}")),
            }
        }
        m
    };
    std::fs::remove_file(&intent_path).map_err(|e| e.to_string())?;
    Ok(Some(msg))
}

/// Run journal recovery for read-only commands (`status`, `doctor`): only for a registered
/// install, only when the channel lock is free. `None` when it did not run.
pub fn recover_if_idle(ctx: &Ctx, t: &Target<'_>) -> Option<Result<Option<String>, String>> {
    t.install_id.as_ref()?;
    if !t.data_dir(&ctx.dirs).join(INTENT_JSON).exists() {
        return None;
    }
    let _l = lock::try_lock(&ctx.dirs.channel_lock(t.id(), &t.channel.name)).ok()?;
    Some(recover(ctx, t))
}

fn add_output(ctx: &Ctx, entry: OutputEntry) -> Result<(), String> {
    // outputs.json is shared by all channels: serialise writers.
    let _l =
        wait_lock(&ctx.dirs.outputs_lock(), Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let mut o = Outputs::load(&ctx.dirs).map_err(|e| e.to_string())?;
    o.add(entry);
    o.save(&ctx.dirs).map_err(|e| e.to_string())
}

/// How long a run waits for the shared `user.cfg` lock. The critical section is a read, a
/// small edit and a rename, so a short wait beats skipping the whole channel (exit 3).
pub const CFG_LOCK_WAIT: Duration = Duration::from_secs(10);

fn wait_lock(path: &Path, max: Duration) -> Result<lock::Lock, LockError> {
    let start = Instant::now();
    loop {
        match lock::try_lock(path) {
            Ok(l) => return Ok(l),
            Err(LockError::Held(_)) if start.elapsed() < max => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

fn cfg_action(plan: &Plan) -> String {
    match plan {
        Plan::Nothing => "nothing (line already right)",
        Plan::Append => "append g_language = english",
        Plan::Replace { .. } => "replace the language line with english",
        Plan::NeedsDecision { .. } => "needs decision",
    }
    .into()
}

/// The real target must be ours to edit (or creatable) when the plan writes.
fn cfg_writable(cfg: &CfgTarget, plan: &Plan, channel_dir: &Path) -> Result<(), String> {
    if *plan == Plan::Nothing {
        return Ok(());
    }
    if cfg.exists {
        fsutil::owned_regular_file(&cfg.real)
    } else {
        write_probe(cfg.real.parent().unwrap_or(channel_dir))
    }
}

// ---------------------------------------------------------------------------------------
// Guards shared by apply, remove and restore
// ---------------------------------------------------------------------------------------

enum Guard {
    Pass(Vec<Warning>),
    Stop(Outcome, u8, String),
}

fn run_guards(ctx: &Ctx, t: &Target<'_>, check_p4k: bool) -> Guard {
    let mut warnings = Vec::new();
    if fsutil::elevation_blocks_apply() {
        return Guard::Stop(
            Outcome::Failed,
            exit::ERROR,
            "refusing to run as root or elevated".into(),
        );
    }
    if let Some(seen) = running::game_running(t.prefix.as_deref(), &t.channel.name, &t.channel.dir)
    {
        return Guard::Stop(
            Outcome::Skipped,
            exit::SKIPPED,
            format!(
                "the game is running for {} (pid {}); try again after it exits",
                t.channel.name, seen.pid
            ),
        );
    }
    if running::launcher_running() {
        warnings.push(Warning::new(
            "launcher-running",
            "the RSI Launcher is running",
        ));
    }
    if check_p4k {
        let logs = crate::discovery::launcher_logs(t.prefix.as_deref());
        if running::pipeline_running(&logs, &t.channel.name) {
            return Guard::Stop(
                Outcome::Skipped,
                exit::SKIPPED,
                format!("the launcher is installing {}", t.channel.name),
            );
        }
        if running::p4k_changing(&t.channel.p4k, ctx.p4k_settle) {
            return Guard::Stop(
                Outcome::Skipped,
                exit::SKIPPED,
                "Data.p4k is being written".into(),
            );
        }
    }
    let _ = ctx;
    Guard::Pass(warnings)
}

fn take_channel_lock(ctx: &Ctx, t: &Target<'_>) -> Result<lock::Lock, (Outcome, u8, String)> {
    let p = ctx.dirs.channel_lock(t.id(), &t.channel.name);
    let deadline = std::time::Instant::now() + ctx.lock_wait;
    loop {
        match lock::try_lock(&p) {
            Ok(l) => return Ok(l),
            Err(LockError::Held(_)) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(LockError::Held(_)) => {
                return Err((
                    Outcome::Skipped,
                    exit::SKIPPED,
                    format!(
                        "another StarOrg Codex run is working on {} (often the game-data \
                         refresh that starts with the launcher; it ends by itself within a \
                         few minutes). Try again shortly",
                        t.channel.name
                    ),
                ));
            }
            Err(other) => return Err((Outcome::Failed, exit::ERROR, other.to_string())),
        }
    }
}

/// Create and delete a temp file in `dir` (or its deepest existing ancestor).
fn write_probe(dir: &Path) -> Result<(), String> {
    let mut d = dir;
    while !d.is_dir() {
        d = d
            .parent()
            .ok_or_else(|| format!("no existing folder above {}", dir.display()))?;
    }
    let probe = d.join(format!(".starorg-probe-{}", std::process::id()));
    std::fs::write(&probe, b"").map_err(|e| {
        format!(
            "cannot write in {}: {e}{}",
            d.display(),
            if cfg!(windows) {
                format!(
                    " (grant your user write access, e.g. icacls \"{}\" /grant \"%USERNAME%\":(OI)(CI)M)",
                    d.display()
                )
            } else {
                String::new()
            }
        )
    })?;
    fsutil::remove_retry(&probe).map_err(|e| e.to_string())
}

/// Channels (other than `t`) whose `user.cfg` resolves to `real`.
fn sharing_channels(t: &Target<'_>, real: &Path) -> Vec<String> {
    t.install
        .channels
        .iter()
        .filter(|c| c.name != t.channel.name)
        .filter(|c| usercfg::locate(&c.dir).is_ok_and(|x| x.exists && x.real == real))
        .map(|c| c.name.clone())
        .collect()
}

// ---------------------------------------------------------------------------------------
// Apply
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ApplyOpts {
    pub if_stale: bool,
    pub dry_run: bool,
    pub budget: Budget,
    pub profile_file: Option<PathBuf>,
    /// `--character <name|geid|auto|any>` for `[Owned]` markers.
    pub character: Option<String>,
    /// Where the obtain hints come from (spec obtain-hints), asked only when the profile has
    /// `obtain` on. `None`: no WHERE TO GET blocks beyond what `GameData` alone gives.
    pub obtain: Option<ObtainProvider>,
}

/// What an obtain-hints source answered for one channel.
#[derive(Debug, Clone, Default)]
pub struct ObtainFetch {
    /// `None` when nothing could be read; the blocks are then left out.
    pub hints: Option<crate::model::ObtainHints>,
    /// One line per dataset group that failed (its lines are left out).
    pub warnings: Vec<String>,
    /// Lines left out for a reason that is not a failure (a dataset not read yet): said in
    /// the apply's summary, not as a warning.
    pub notes: Vec<String>,
}

/// A source of obtain hints: the caller that can run the dataset workers (the CLI and the
/// app, over `starorg-mcp`). Core never names the datasets.
pub trait ObtainSource: Send + Sync {
    fn fetch(&self, channel: &str) -> ObtainFetch;
    /// Whether a [`Self::fetch`] now would give the hints whole (none left for later). An
    /// `--if-stale` apply whose only reason is [`STALE_OBTAIN`] waits until it does.
    fn ready(&self, _channel: &str) -> bool {
        true
    }
    /// The item facts asked for (spec item-text-data), and one warning per kind left out.
    fn facts(
        &self,
        _channel: &str,
        _want: crate::model::FactsWanted,
    ) -> (crate::model::ItemFacts, Vec<String>) {
        Default::default()
    }
    /// [`Self::ready`] for [`Self::facts`].
    fn facts_ready(&self, _channel: &str, _want: crate::model::FactsWanted) -> bool {
        true
    }
}

/// A shared [`ObtainSource`], for [`ApplyOpts`].
#[derive(Clone)]
pub struct ObtainProvider(pub std::sync::Arc<dyn ObtainSource>);

impl std::fmt::Debug for ObtainProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ObtainProvider")
    }
}

/// How the obtain hints of an apply went: time spent (dataset extraction on the first
/// apply of a build, then the cache) and how many classes have a source.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ObtainStats {
    pub ms: u64,
    pub items: usize,
    /// [`ObtainFetch::notes`]: why some lines are missing (not a warning).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// The obtain hints for `gd` under `profile`: asked from `source` only when the profile
/// has `obtain` on, with `desc` filled from `gd` (the build's own description keys). The
/// item facts of `profile` come with them ([`ObtainHints::facts`]), also with `obtain` off. A
/// failure never stops the caller: it comes back as `obtain-hints` warnings and the
/// blocks it feeds are left out.
pub fn obtain_hints(
    gd: &crate::model::GameData,
    profile: &crate::enhance::profile::Profile,
    source: Option<&ObtainProvider>,
    channel: &str,
) -> (
    Option<crate::model::ObtainHints>,
    Vec<Warning>,
    Option<ObtainStats>,
) {
    let want = profile.facts_wanted();
    let Some(src) = source.filter(|_| profile.obtain || want.any()) else {
        return (None, Vec::new(), None);
    };
    let t = Instant::now();
    let mut fetched = if profile.obtain {
        src.0.fetch(channel)
    } else {
        ObtainFetch::default()
    };
    let mut fact_warnings = Vec::new();
    if want.any() {
        let (facts, left) = src.0.facts(channel, want);
        fact_warnings = left;
        if !facts.is_empty() {
            fetched.hints.get_or_insert_default().facts = facts;
        }
    }
    let mut warnings: Vec<Warning> = fetched
        .warnings
        .iter()
        .map(|w| Warning::new("obtain-hints", w.clone()))
        .chain(
            fact_warnings
                .iter()
                .map(|w| Warning::new("item-facts", w.clone())),
        )
        .collect();
    let hints = fetched.hints.map(|mut h| {
        h.fill_descs(gd);
        h
    });
    if hints.is_some() && gd.item_descs.is_empty() && gd.resource_descs.is_empty() {
        warnings.push(Warning::new(
            "obtain-hints",
            "the game data has no description keys (an older extraction); WHERE TO GET left out",
        ));
    }
    let stats = ObtainStats {
        ms: t.elapsed().as_millis() as u64,
        items: hints.as_ref().map_or(0, |h| h.items.len()),
        notes: fetched.notes.clone(),
    };
    (hints, warnings, profile.obtain.then_some(stats))
}

/// Whether everything `profile` asks of `source` can be had now ([`ObtainSource::ready`]).
fn obtain_ready(
    source: &ObtainProvider,
    profile: &crate::enhance::profile::Profile,
    channel: &str,
) -> bool {
    let want = profile.facts_wanted();
    (!profile.obtain || source.0.ready(channel))
        && (!want.any() || source.0.facts_ready(channel, want))
}

enum LoadErr {
    Skip(String),
    Fail(String),
}

fn load_stock(
    ctx: &Ctx,
    t: &Target<'_>,
    inputs: Option<&KeyInputs>,
    source: &dyn GameSource,
    budget: &Budget,
    warnings: &mut Vec<Warning>,
    fresh: bool,
) -> Result<crate::source::Loaded, LoadErr> {
    let cache_dir = ctx.dirs.channel_cache(t.id(), &t.channel.name);
    if ctx.use_cache
        && !fresh
        && let Some(inp) = inputs
    {
        match cache::load(&cache_dir, inp, ctx.min_stock_keys) {
            Ok(l) => return Ok(l),
            Err(cache::Miss::Absent) => {}
            Err(cache::Miss::Rejected(why)) => {
                warnings.push(Warning::new(
                    "cache",
                    format!("cache entry rejected: {why}"),
                ));
            }
        }
    }
    // One extraction at a time on the machine (about 890 MB at peak).
    let _x = lock::try_lock(&ctx.dirs.extract_lock()).map_err(|e| match e {
        LockError::Held(_) => LoadErr::Skip("another extraction is running".into()),
        other => LoadErr::Fail(other.to_string()),
    })?;
    let loaded = source.load(t.channel, budget).map_err(|e| match e {
        SourceError::Timeout(d) => LoadErr::Skip(format!(
            "out of time after {:.1} s during extraction",
            d.as_secs_f64()
        )),
        other => LoadErr::Fail(other.to_string()),
    })?;
    if ctx.use_cache
        && let Some(inp) = inputs
    {
        match cache::store(&cache_dir, inp, &loaded, ctx.min_stock_keys) {
            Err(e) => warnings.push(Warning::new("cache", format!("not cached: {e}"))),
            // The cache folder's cap; this channel's new entry is in use.
            Ok(()) => {
                crate::storage::enforce_configured(&ctx.dirs, &[cache::entry_dir(&cache_dir, inp)]);
            }
        }
    }
    Ok(loaded)
}

/// Stock text and `GameData` of a channel's current build: from the cache, or extracted
/// (one extraction at a time) and cached. With `ctx.use_cache` off it neither reads nor
/// writes the cache.
pub fn load_channel(
    ctx: &Ctx,
    t: &Target<'_>,
    source: &dyn GameSource,
    budget: &Budget,
    warnings: &mut Vec<Warning>,
) -> Result<crate::source::Loaded, String> {
    let key_inputs = t
        .channel
        .fingerprint()
        .ok()
        .map(|fp| KeyInputs::local(&fp, &ctx.starbreaker_commit));
    load_stock(ctx, t, key_inputs.as_ref(), source, budget, warnings, false).map_err(|e| match e {
        LoadErr::Skip(w) | LoadErr::Fail(w) => w,
    })
}

/// [`load_channel`] that ignores a cached entry: extracts again and replaces the entry. The
/// app uses it to add the loc-reference pass to an entry a launch hook wrote (addendum 8.2).
pub fn reload_channel(
    ctx: &Ctx,
    t: &Target<'_>,
    source: &dyn GameSource,
    budget: &Budget,
    warnings: &mut Vec<Warning>,
) -> Result<crate::source::Loaded, String> {
    let key_inputs = t
        .channel
        .fingerprint()
        .ok()
        .map(|fp| KeyInputs::local(&fp, &ctx.starbreaker_commit));
    load_stock(ctx, t, key_inputs.as_ref(), source, budget, warnings, true).map_err(|e| match e {
        LoadErr::Skip(w) | LoadErr::Fail(w) => w,
    })
}

/// Apply one channel (spec 7.1).
pub fn apply(ctx: &Ctx, t: &Target<'_>, opts: &ApplyOpts, source: &dyn GameSource) -> Report {
    let started = Instant::now();
    let mut r = Report::new(t);
    let fail = |r: Report, why: String| r.end(Outcome::Failed, exit::ERROR, Some(why), started);

    if t.install_id.is_none() {
        return r.end(
            Outcome::NeedsSetup,
            exit::NEEDS_DECISION,
            Some(setup_hint(t)),
            started,
        );
    }
    // 1. Lock.
    let _lock = match take_channel_lock(ctx, t) {
        Ok(l) => l,
        Err((o, c, why)) => return r.end(o, c, Some(why), started),
    };
    // 2. Recover (a restore of the game file: a hook's watchdog waits for it).
    let recovered = {
        let _writing = crate::background::critical();
        recover(ctx, t)
    };
    match recovered {
        Ok(m) => r.recovered = m,
        Err(e) => return fail(r, e),
    }
    // 3. Guards: set-up and language first; they need a decision, not a retry.
    let data = t.data_dir(&ctx.dirs);
    let cstate = match ChannelState::load(&data) {
        Ok(s) => s,
        Err(e) => return fail(r, e.to_string()),
    };
    if !cstate.consent {
        return r.end(
            Outcome::NeedsSetup,
            exit::NEEDS_DECISION,
            Some(setup_hint(t)),
            started,
        );
    }
    let cfg = match usercfg::locate(&t.channel.dir) {
        Ok(c) => c,
        Err(e) => return fail(r, e.to_string()),
    };
    let cfg_text = match usercfg::read(&cfg) {
        Ok(t) => t,
        Err(e) => return fail(r, e.to_string()),
    };
    let lang = match &cfg_text {
        None => LanguageLine::NoFile,
        Some(text) => usercfg::inspect(text),
    };
    let plan = usercfg::plan(&lang, cstate.switch_language);
    if let Plan::NeedsDecision { value } = &plan {
        return r.end(
            Outcome::NeedsDecision,
            exit::NEEDS_DECISION,
            Some(format!(
                "the game language in {} is {value}; v1 writes English only. Run `starorg-codex setup --channel {} --switch-language --yes` to switch it",
                cfg.path.display(),
                t.channel.name
            )),
            started,
        );
    }
    let inputs = match current_inputs(
        ctx,
        t,
        opts.profile_file.as_deref(),
        opts.character.as_deref(),
    ) {
        Ok(i) => i,
        Err(e) => return fail(r, e),
    };
    r.owned = Some(inputs.owned.clone());
    for w in &inputs.owned.warnings {
        let code = if w.starts_with(blueprints::SETTING_GONE) {
            "owned-setting-unknown"
        } else {
            "owned-unread"
        };
        r.warnings.push(Warning::new(code, w.clone()));
    }
    if inputs.owned.ambiguous > 0 {
        r.warnings.push(Warning::new(
            "owned-ambiguous",
            format!(
                "{} owned blueprint name(s) match several blueprints; not marked [Owned] (`blueprints list` shows them)",
                inputs.owned.ambiguous
            ),
        ));
    }
    // --if-stale: nothing to do when Applied (no extraction, no Data.p4k open).
    if opts.if_stale {
        match status(ctx, t, &inputs) {
            Ok(s) if s.state == State::Applied => {
                r.output_sha256 = s.sha256;
                r.target = s.file.map(|f| f.real);
                return r.end(Outcome::UpToDate, exit::OK, None, started);
            }
            // Only the WHERE TO GET lines were left for later, and they are still not ready:
            // applying again would write the same text.
            Ok(Status {
                state: State::Stale { reasons },
                sha256,
                file,
                ..
            }) if reasons == [STALE_OBTAIN]
                && opts.obtain.as_ref().is_some_and(|o| {
                    let p = inputs.profile.enhance();
                    p.is_ok_and(|p| !obtain_ready(o, &p, &t.channel.name))
                }) =>
            {
                r.output_sha256 = sha256;
                r.target = file.map(|f| f.real);
                r.warnings.push(Warning::new(
                    "obtain-hints",
                    format!("WHERE TO GET lines not ready yet; {OBTAIN_LATER}"),
                ));
                return r.end(Outcome::UpToDate, exit::OK, None, started);
            }
            Ok(_) => {}
            Err(e) => return fail(r, e),
        }
    }
    match run_guards(ctx, t, true) {
        Guard::Pass(w) => r.warnings.extend(w),
        Guard::Stop(o, c, why) => return r.end(o, c, Some(why), started),
    }
    if opts.budget.expired() {
        return r.end(
            Outcome::Skipped,
            exit::SKIPPED,
            Some("out of time".into()),
            started,
        );
    }

    // 4. Load.
    let key_inputs = inputs
        .fingerprint
        .as_ref()
        .map(|fp| KeyInputs::local(fp, &ctx.starbreaker_commit));
    let loaded = match load_stock(
        ctx,
        t,
        key_inputs.as_ref(),
        source,
        &opts.budget,
        &mut r.warnings,
        false,
    ) {
        Ok(l) => l,
        Err(LoadErr::Skip(why)) => {
            return r.end(Outcome::Skipped, exit::SKIPPED, Some(why), started);
        }
        Err(LoadErr::Fail(why)) => return fail(r, why),
    };
    r.warnings.extend(loaded.warnings.iter().cloned());

    // 5. Build: data patches -> generators -> merge -> loc patches -> overrides.
    let stock = StockIni::parse(loaded.base_ini);
    for b in &inputs.overrides_bad {
        r.warnings.push(Warning::new("override-ignored", b.clone()));
    }
    for (k, lines) in stock.collisions() {
        r.warnings.push(Warning::new(
            "key-collision",
            format!("{k} folds to the same key on lines {lines:?}; left out"),
        ));
    }
    let enhance_profile = match inputs.profile.enhance_checked() {
        Ok((p, unknown)) => {
            r.warnings
                .extend(unknown.iter().map(|k| unknown_key_warning(k)));
            p
        }
        Err(e) => return fail(r, format!("profile.toml: {e}")),
    };
    // Data patches are an overlay for the generators; merge evaluates them on the original.
    let patched = patch::data_overlay(&inputs.patches, &loaded.game_data, t.build());
    r.warnings
        .extend(inputs.ship_names.warnings.iter().cloned());
    let gd = patched.as_ref().unwrap_or(&loaded.game_data);
    let (hints, obtain_warnings, obtain_stats) =
        obtain_hints(gd, &enhance_profile, opts.obtain.as_ref(), &t.channel.name);
    r.warnings.extend(obtain_warnings);
    r.obtain = obtain_stats;
    // Curated names from the same patch set merge applies (spec missing-names, tier 1).
    let curated = patch::curated_names(&inputs.patches, &loaded.game_data, t.build());
    // Owned names another text mod wrote into the log, for a store no scan has matched yet.
    let mut owned = inputs.owned.clone();
    owned.resolve_names(&blueprints::catalog::Resolver::new(
        blueprints::catalog::BlueprintCatalog::blueprints(
            &blueprints::catalog::GameDataCatalog::new(&loaded.game_data, &stock),
        ),
    ));
    let generated = crate::enhance::generate_named(
        gd,
        &stock,
        &enhance_profile,
        &owned,
        inputs.ship_names.active(),
        hints.as_ref(),
        &curated,
    );
    r.warnings.extend(generated.warnings.iter().cloned());
    let gen_edits = merge::gen_edits(&generated);
    let merged = merge::merge(
        &stock,
        &loaded.game_data,
        t.build(),
        &gen_edits,
        &inputs.patches,
        &inputs.overrides,
    );
    r.counts = counts_json(&merged.counts, &generated);
    r.patches = patch::summarise(&inputs.patches, &merged.patch_outcomes);
    r.patch_entries = merged.patch_outcomes.clone();
    r.warnings.extend(merged.warnings.iter().cloned());

    // 6. Validate the whole file.
    let out = stock.render(&merged.edits);
    if let Err(e) = validate::check_file_with(&stock, &out, merged.edits.added_len()) {
        return fail(r, format!("whole-file validation failed (writer bug): {e}"));
    }
    let out_sha = fsutil::sha256_hex(&out);
    r.output_sha256 = Some(out_sha.clone());

    // 7. Preflight.
    let ini = match locate_ini(&t.channel.dir) {
        Ok(i) => i,
        Err(e) => return fail(r, e),
    };
    r.target = Some(ini.real.clone());
    r.target_is_link = ini.is_link;
    if ini.exists
        && let Err(e) = fsutil::owned_regular_file(&ini.real)
    {
        return fail(r, e);
    }
    let real_dir = ini.real.parent().map(Path::to_path_buf).unwrap_or_default();
    if let Err(e) = write_probe(&real_dir) {
        return fail(r, e);
    }
    r.user_cfg.path = Some(cfg.path.clone());
    r.user_cfg.link_target = cfg.is_link.then(|| cfg.real.clone());
    r.user_cfg.shared_with = sharing_channels(t, &cfg.real);
    r.user_cfg.action = Some(cfg_action(&plan));
    if let Err(e) = cfg_writable(&cfg, &plan, &t.channel.dir) {
        return fail(r, e);
    }
    let cur_bytes = if ini.exists {
        match std::fs::read(&ini.real) {
            Ok(b) => Some(b),
            Err(e) => return fail(r, format!("{}: {e}", ini.real.display())),
        }
    } else {
        None
    };
    let outputs = match Outputs::load(&ctx.dirs) {
        Ok(o) => o,
        Err(e) => return fail(r, e.to_string()),
    };
    let cur_sha = cur_bytes.as_deref().map(fsutil::sha256_hex);
    let (origin, tool) = match (&cur_bytes, &cur_sha) {
        (Some(b), Some(s)) if !outputs.contains(s) => {
            (FileOrigin::Foreign, foreign_tool(b, &t.channel.dir))
        }
        (Some(_), _) => (FileOrigin::Ours, None),
        _ => (FileOrigin::None, None),
    };
    if origin == FileOrigin::Foreign {
        r.warnings.push(Warning::new(
            "foreign-file",
            format!(
                "replacing a global.ini from {} (kept as a backup); do not run two tools on one channel",
                tool.as_deref().unwrap_or("another tool")
            ),
        ));
    }
    if opts.dry_run {
        return finish_code(r, Outcome::DryRun, started);
    }
    if opts.budget.expired() {
        return r.end(
            Outcome::Skipped,
            exit::SKIPPED,
            Some("out of time before writing".into()),
            started,
        );
    }
    // From here on the writes run to the end: a hook's watchdog waits for them.
    let _writing = crate::background::critical();

    // 8. Back up.
    let all = backup::list(&data);
    let reason = if all.iter().any(|b| b.pinned()) {
        Reason::BeforeApply
    } else {
        Reason::PreExisting
    };
    let cur = backup::Current {
        real_path: &ini.real,
        bytes: cur_bytes.as_deref(),
        origin,
        foreign_tool: tool,
    };
    match backup::create(&data, reason, &ctx.app_version, t.build(), &cur) {
        Ok(Some(b)) => r.backup = Some(b.id),
        Ok(None) => r.backup = all.last().map(|b| b.id.clone()),
        Err(e) => return fail(r, format!("backup failed: {e}")),
    }
    if let Err(e) = backup::prune(&data) {
        r.warnings
            .push(Warning::new("backup", format!("retention: {e}")));
    }

    if let Some(p) = ctx.pause_before_cfg {
        eprintln!(
            "starorg-codex: test pause before user.cfg ({} ms)",
            p.as_millis()
        );
        std::thread::sleep(p);
    }
    if let Some(go) = &ctx.pause_before_cfg_until {
        let mut reached = go.clone().into_os_string();
        reached.push(".reached");
        let _ = std::fs::write(&reached, b"");
        eprintln!(
            "starorg-codex: test pause before user.cfg until {}",
            go.display()
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        while !go.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    // 9. user.cfg, before global.ini. The file may be shared with another channel whose run
    // changed it since step 3: re-read and re-plan under the lock, never write stale text.
    let _cfg_lock = match wait_lock(&usercfg::lock_path(&ctx.dirs, &cfg.real), CFG_LOCK_WAIT) {
        Ok(l) => l,
        Err(LockError::Held(_)) => {
            return r.end(
                Outcome::Skipped,
                exit::SKIPPED,
                Some(format!("{} is locked by another run", cfg.real.display())),
                started,
            );
        }
        Err(e) => return fail(r, e.to_string()),
    };
    let cfg = match usercfg::locate(&t.channel.dir) {
        Ok(c) => c,
        Err(e) => return fail(r, e.to_string()),
    };
    let cfg_text = match usercfg::read(&cfg) {
        Ok(t) => t,
        Err(e) => return fail(r, e.to_string()),
    };
    let plan = usercfg::plan(
        &match &cfg_text {
            None => LanguageLine::NoFile,
            Some(text) => usercfg::inspect(text),
        },
        cstate.switch_language,
    );
    if let Plan::NeedsDecision { value } = &plan {
        return r.end(
            Outcome::NeedsDecision,
            exit::NEEDS_DECISION,
            Some(format!(
                "the game language in {} changed to {value} while this run worked; nothing written",
                cfg.path.display()
            )),
            started,
        );
    }
    r.user_cfg.action = Some(cfg_action(&plan));
    if let Err(e) = cfg_writable(&cfg, &plan, &t.channel.dir) {
        return fail(r, e);
    }
    let cfg_changed = match update_user_cfg(ctx, t, &cfg, cfg_text.as_deref(), &plan) {
        Ok(c) => c,
        Err(e) => return fail(r, format!("user.cfg: {e}")),
    };
    r.user_cfg.changed = cfg_changed;
    let undo_cfg = |ctx: &Ctx| {
        if cfg_changed {
            let _ = usercfg::release(&ctx.dirs, &cfg, &t.channel_ref());
        }
    };

    // 10. Journal.
    let fp = inputs.fingerprint.clone().unwrap_or(Fingerprint {
        change: None,
        p4k_size: 0,
        p4k_mtime_ns: 0,
    });
    let now = fsutil::unix_now();
    let mut warnings_for_record = r.warnings.clone();
    warnings_for_record.dedup();
    let applied = Applied {
        branch: r.build.branch.clone(),
        game_version: r.build.game_version.clone(),
        change: r.build.change,
        version: r.build.version.clone(),
        fingerprint: (&fp).into(),
        cache_key: key_inputs.as_ref().map(KeyInputs::key).unwrap_or_default(),
        profile_hash: inputs.profile_hash.clone(),
        owned_hash: inputs.owned.hash.clone(),
        owned_count: Some(inputs.owned.count as u32),
        ship_names_hash: inputs.ship_names_hash.clone(),
        patch_set_hash: inputs.patches_hash.clone(),
        patches: Some(inputs.patch_versions.clone()),
        overrides_hash: inputs.overrides_hash.clone(),
        app_version: ctx.app_version.clone(),
        output_version: crate::OUTPUT_VERSION,
        output_sha256: out_sha.clone(),
        time: fsutil::rfc3339(now),
        backup: r.backup.clone(),
        warnings: warnings_for_record,
        real_target: ini.real.clone(),
        user_cfg_changed: cfg_changed,
        owned_choice: inputs.owned_choice.clone(),
        owned_setting: inputs
            .owned_choice
            .as_ref()
            .and(inputs.owned_setting.clone()),
    };
    let output = OutputEntry {
        sha256: out_sha.clone(),
        install_id: t.id().to_string(),
        channel: t.channel.name.to_ascii_uppercase(),
        change: r.build.change,
        time: fsutil::rfc3339(now),
    };
    let tmp = real_dir.join(INI_TMP);
    let intent = Intent {
        output_sha256: out_sha.clone(),
        real_target: ini.real.clone(),
        temp: tmp.clone(),
        backup: r.backup.clone(),
        user_cfg: cfg_changed.then(|| cfg.clone()),
        applied: applied.clone(),
        output: output.clone(),
    };
    let intent_path = data.join(INTENT_JSON);
    if let Err(e) = write_json(&intent_path, &intent) {
        undo_cfg(ctx);
        return fail(r, format!("journal: {e}"));
    }

    // 11. Write.
    let write =
        std::fs::create_dir_all(&real_dir).and_then(|()| fsutil::write_via(&tmp, &ini.real, &out));
    if let Err(e) = write {
        undo_cfg(ctx);
        let _ = std::fs::remove_file(&intent_path);
        return fail(r, format!("cannot write {}: {e}", ini.real.display()));
    }
    if let Some(p) = ctx.pause_after_write {
        eprintln!(
            "starorg-codex: test pause after write ({} ms)",
            p.as_millis()
        );
        std::thread::sleep(p);
    }

    // 12. Verify.
    if fsutil::sha256_file(&ini.real).ok().as_deref() != Some(out_sha.as_str()) {
        let restore = match &cur_bytes {
            Some(b) => fsutil::write_via(&tmp, &ini.real, b),
            None => fsutil::remove_retry(&ini.real),
        };
        undo_cfg(ctx);
        let _ = std::fs::remove_file(&intent_path);
        return fail(
            r,
            format!(
                "read-back of {} differs from what was written; previous state {}",
                ini.real.display(),
                if restore.is_ok() {
                    "put back"
                } else {
                    "could NOT be put back"
                }
            ),
        );
    }

    // 13. Record.
    if let Err(e) = write_json(&data.join(APPLIED_JSON), &applied) {
        return fail(
            r,
            format!("record: {e} (the journal will finish this on the next run)"),
        );
    }
    if let Err(e) = add_output(ctx, output) {
        return fail(
            r,
            format!("record outputs.json: {e} (the journal will finish this on the next run)"),
        );
    }
    let _ = std::fs::remove_file(&intent_path);

    // 14. Report.
    finish_code(r, Outcome::Applied, started)
}

/// Warning kinds that are shown but do not make the result "applied with warnings" (exit 5):
/// they say nothing about missing text.
pub const INFO_KINDS: &[&str] = &[
    "launcher-running",
    "cache",
    "foreign-file",
    "link-kept",
    "owned-ambiguous",
];

fn finish_code(r: Report, outcome: Outcome, started: Instant) -> Report {
    let code = if r
        .warnings
        .iter()
        .any(|w| !INFO_KINDS.contains(&w.kind.as_str()))
    {
        exit::WARNINGS
    } else {
        exit::OK
    };
    r.end(outcome, code, None, started)
}

fn setup_hint(t: &Target<'_>) -> String {
    format!(
        "channel {} is not set up; run `starorg-codex setup --channel {} --preset recommended --yes`",
        t.channel.name, t.channel.name
    )
}

/// Step 9: change `user.cfg` if the plan says so and keep the ledger. Returns whether the
/// file was written.
fn update_user_cfg(
    ctx: &Ctx,
    t: &Target<'_>,
    cfg: &CfgTarget,
    text: Option<&str>,
    plan: &Plan,
) -> std::io::Result<bool> {
    let me = t.channel_ref();
    let mut ledger = usercfg::load_ledger(&ctx.dirs, &cfg.real)?;
    match plan {
        Plan::Nothing | Plan::NeedsDecision { .. } => {
            // The line may be ours from another channel sharing the file: rely on it too.
            if let Some(l) = ledger.as_mut()
                && text.is_some_and(|tx| tx.lines().any(|x| x.trim_end_matches('\r') == l.written))
                && !l.channels.contains(&me)
            {
                l.channels.push(me);
                usercfg::save_ledger(&ctx.dirs, l)?;
            }
            Ok(false)
        }
        Plan::Append | Plan::Replace { .. } => {
            let before = text.unwrap_or("");
            let (new_text, added_newline) = usercfg::edit(before, plan);
            let reference_copy = if text.is_some() {
                let p = ctx
                    .dirs
                    .cfg_dir()
                    .join(format!("{}.before.cfg", usercfg::path_hash(&cfg.real)));
                if !p.exists() {
                    fsutil::write_atomic(&p, usercfg::reference_text(before).as_bytes())?;
                }
                Some(p)
            } else {
                None
            };
            // Channels on an old ledger still rely on the line (someone removed it by hand):
            // keep them, so undo waits for all of them.
            let mut channels: Vec<String> = ledger.map(|l| l.channels).unwrap_or_default();
            if !channels.contains(&me) {
                channels.push(me);
            }
            // Ledger first: if we die after the file write, undo can still find it.
            let new_ledger = Ledger {
                real_path: cfg.real.clone(),
                previous: match plan {
                    Plan::Replace { previous } => Some(previous.clone()),
                    _ => None,
                },
                written: usercfg::OUR_LINE.to_string(),
                added_newline,
                channels,
                reference_copy,
                created: text.is_none(),
            };
            usercfg::save_ledger(&ctx.dirs, &new_ledger)?;
            if let Err(e) = usercfg::write(cfg, &new_text) {
                let _ = usercfg::delete_ledger(&ctx.dirs, &cfg.real);
                return Err(e);
            }
            Ok(true)
        }
    }
}

// ---------------------------------------------------------------------------------------
// Remove and restore (spec 7.6)
// ---------------------------------------------------------------------------------------

/// Remove StarOrg changes (back to stock).
pub fn remove(ctx: &Ctx, t: &Target<'_>, yes: bool) -> Report {
    let started = Instant::now();
    let mut r = Report::new(t);
    let fail = |r: Report, why: String| r.end(Outcome::Failed, exit::ERROR, Some(why), started);
    let _lock = match take_channel_lock(ctx, t) {
        Ok(l) => l,
        Err((o, c, why)) => return r.end(o, c, Some(why), started),
    };
    match recover(ctx, t) {
        Ok(m) => r.recovered = m,
        Err(e) => return fail(r, e),
    }
    match run_guards(ctx, t, false) {
        Guard::Pass(w) => r.warnings.extend(w),
        Guard::Stop(o, c, why) => return r.end(o, c, Some(why), started),
    }
    let data = t.data_dir(&ctx.dirs);
    let set_up = t.install_id.is_some()
        && ChannelState::load(&data)
            .map(|s| s.consent)
            .unwrap_or(false);
    let ini = match locate_ini(&t.channel.dir) {
        Ok(i) => i,
        Err(e) => return fail(r, e),
    };
    r.target = Some(ini.real.clone());
    r.target_is_link = ini.is_link;
    let mut removed_file = false;
    if ini.exists {
        let bytes = match std::fs::read(&ini.real) {
            Ok(b) => b,
            Err(e) => return fail(r, e.to_string()),
        };
        let sha = fsutil::sha256_hex(&bytes);
        let outputs = Outputs::load(&ctx.dirs).unwrap_or_default();
        let ours = outputs.contains(&sha);
        if !ours {
            if !set_up {
                return r.end(
                    Outcome::NeedsSetup,
                    exit::NEEDS_DECISION,
                    Some(format!(
                        "the loose global.ini is not ours and {} is not set up; nothing removed",
                        t.channel.name
                    )),
                    started,
                );
            }
            let tool = foreign_tool(&bytes, &t.channel.dir);
            if !yes {
                return r.end(
                    Outcome::NeedsDecision,
                    exit::NEEDS_DECISION,
                    Some(format!(
                        "the loose global.ini is from {}; pass --yes to back it up and remove it",
                        tool.as_deref().unwrap_or("another tool")
                    )),
                    started,
                );
            }
            let reason = if backup::list(&data).iter().any(|b| b.pinned()) {
                Reason::Manual
            } else {
                Reason::PreExisting
            };
            let cur = backup::Current {
                real_path: &ini.real,
                bytes: Some(&bytes),
                origin: FileOrigin::Foreign,
                foreign_tool: tool.clone(),
            };
            match backup::create(&data, reason, &ctx.app_version, t.build(), &cur) {
                Ok(b) => r.backup = b.map(|b| b.id),
                Err(e) => return fail(r, format!("backup failed: {e}")),
            }
            r.warnings.push(Warning::new(
                "foreign-file",
                format!(
                    "removed a global.ini from {} (backed up)",
                    tool.as_deref().unwrap_or("another tool")
                ),
            ));
        }
        if let Err(e) = fsutil::remove_retry(&ini.real) {
            return fail(r, format!("cannot delete {}: {e}", ini.real.display()));
        }
        if ini.is_link {
            r.warnings.push(Warning::new(
                "link-kept",
                format!(
                    "{} is a link; deleted the file it points to ({}) and kept the link, so the game reads stock text. The next apply writes through it again",
                    ini.path.display(),
                    ini.real.display()
                ),
            ));
        }
        if let Some(d) = ini.real.parent() {
            let _ = fsutil::fsync_dir(d);
        }
        removed_file = true;
    }
    // user.cfg by the ledger rule.
    if t.install_id.is_some()
        && let Ok(cfg) = usercfg::locate(&t.channel.dir)
    {
        r.user_cfg.path = Some(cfg.path.clone());
        r.user_cfg.link_target = cfg.is_link.then(|| cfg.real.clone());
        match wait_lock(&usercfg::lock_path(&ctx.dirs, &cfg.real), CFG_LOCK_WAIT) {
            Ok(_l) => match usercfg::release(&ctx.dirs, &cfg, &t.channel_ref()) {
                Ok(o) => {
                    r.user_cfg.changed = o == UndoOutcome::Reverted;
                    if o == UndoOutcome::ChangedSince {
                        r.warnings.push(Warning::new(
                            "user-cfg",
                            "our g_language line was changed since; left alone",
                        ));
                    }
                    if let UndoOutcome::StillUsed { channels } = &o {
                        r.user_cfg.shared_with = channels.clone();
                    }
                    r.user_cfg.action = Some(o.kebab().to_string());
                }
                Err(e) => return fail(r, format!("user.cfg: {e}")),
            },
            Err(LockError::Held(_)) => {
                return r.end(
                    Outcome::Skipped,
                    exit::SKIPPED,
                    Some("user.cfg is locked by another run".into()),
                    started,
                );
            }
            Err(e) => return fail(r, e.to_string()),
        }
    }
    let _ = std::fs::remove_file(data.join(APPLIED_JSON));
    let outcome = if removed_file || r.user_cfg.changed {
        Outcome::Removed
    } else {
        Outcome::NothingToDo
    };
    finish_code(r, outcome, started)
}

/// Restore a backup.
pub fn restore(ctx: &Ctx, t: &Target<'_>, backup_id: &str, allow_build_mismatch: bool) -> Report {
    let started = Instant::now();
    let mut r = Report::new(t);
    let fail = |r: Report, why: String| r.end(Outcome::Failed, exit::ERROR, Some(why), started);
    if t.install_id.is_none() {
        return r.end(
            Outcome::NeedsSetup,
            exit::NEEDS_DECISION,
            Some(setup_hint(t)),
            started,
        );
    }
    let _lock = match take_channel_lock(ctx, t) {
        Ok(l) => l,
        Err((o, c, why)) => return r.end(o, c, Some(why), started),
    };
    match recover(ctx, t) {
        Ok(m) => r.recovered = m,
        Err(e) => return fail(r, e),
    }
    let data = t.data_dir(&ctx.dirs);
    if !ChannelState::load(&data)
        .map(|s| s.consent)
        .unwrap_or(false)
    {
        return r.end(
            Outcome::NeedsSetup,
            exit::NEEDS_DECISION,
            Some(setup_hint(t)),
            started,
        );
    }
    match run_guards(ctx, t, false) {
        Guard::Pass(w) => r.warnings.extend(w),
        Guard::Stop(o, c, why) => return r.end(o, c, Some(why), started),
    }
    let Some(b) = backup::find(&data, backup_id) else {
        return r.end(
            Outcome::Failed,
            exit::USAGE,
            Some(format!("no backup {backup_id} for {}", t.channel.name)),
            started,
        );
    };
    let now_change = t.build().and_then(|b| b.change);
    if b.manifest.build.change != now_change && !allow_build_mismatch {
        return r.end(
            Outcome::NeedsDecision,
            exit::NEEDS_DECISION,
            Some(format!(
                "backup {} was made for build {} and the game is now build {}; new text would show as raw @keys. Pass --allow-build-mismatch to restore anyway",
                b.id,
                b.manifest.build.change.map_or("unknown".into(), |c| c.to_string()),
                now_change.map_or("unknown".into(), |c| c.to_string()),
            )),
            started,
        );
    }
    let ini = match locate_ini(&t.channel.dir) {
        Ok(i) => i,
        Err(e) => return fail(r, e),
    };
    r.target = Some(ini.real.clone());
    let real_dir = ini.real.parent().map(Path::to_path_buf).unwrap_or_default();
    if let Err(e) = write_probe(&real_dir) {
        return fail(r, e);
    }
    let want: Option<Vec<u8>> = if b.manifest.file.existed {
        match b.read_ini() {
            Ok(bytes) if Some(fsutil::sha256_hex(&bytes)) == b.manifest.file.sha256 => Some(bytes),
            Ok(_) => return fail(r, format!("backup {} is damaged (hash mismatch)", b.id)),
            Err(e) => return fail(r, format!("backup {}: {e}", b.id)),
        }
    } else {
        None
    };
    // Keep what is there now.
    if ini.exists {
        let bytes = match std::fs::read(&ini.real) {
            Ok(b) => b,
            Err(e) => return fail(r, e.to_string()),
        };
        let outputs = Outputs::load(&ctx.dirs).unwrap_or_default();
        let origin = if outputs.contains(&fsutil::sha256_hex(&bytes)) {
            FileOrigin::Ours
        } else {
            FileOrigin::Foreign
        };
        let cur = backup::Current {
            real_path: &ini.real,
            bytes: Some(&bytes),
            foreign_tool: (origin == FileOrigin::Foreign)
                .then(|| foreign_tool(&bytes, &t.channel.dir))
                .flatten(),
            origin,
        };
        match backup::create(
            &data,
            Reason::BeforeRestore,
            &ctx.app_version,
            t.build(),
            &cur,
        ) {
            Ok(nb) => r.backup = nb.map(|x| x.id),
            Err(e) => return fail(r, format!("backup failed: {e}")),
        }
        let _ = backup::prune(&data);
    }
    let result = match &want {
        Some(bytes) => std::fs::create_dir_all(&real_dir)
            .and_then(|()| fsutil::write_via(&real_dir.join(INI_TMP), &ini.real, bytes)),
        None if ini.exists => std::fs::remove_file(&ini.real),
        None => Ok(()),
    };
    if let Err(e) = result {
        return fail(r, format!("cannot restore {}: {e}", ini.real.display()));
    }
    if let Some(bytes) = &want
        && fsutil::sha256_file(&ini.real).ok() != Some(fsutil::sha256_hex(bytes))
    {
        return fail(r, "read-back after restore differs".into());
    }
    // Status recomputes from the file; the old record no longer describes it.
    let _ = std::fs::remove_file(data.join(APPLIED_JSON));
    r.reason = Some(format!("restored backup {}", b.id));
    let reason = r.reason.clone();
    let mut rep = finish_code(r, Outcome::Restored, started);
    rep.reason = reason;
    rep
}

/// A `profile.toml` key this build does not know (written by a newer one): ignored.
pub fn unknown_key_warning(key: &str) -> Warning {
    Warning::new(
        "profile-unknown-key",
        format!("profile.toml: {key} is not known to this version and was ignored"),
    )
}

#[cfg(test)]
mod tests {
    use super::exit::worst;

    #[test]
    fn exit_code_severity() {
        assert_eq!(worst([0, 5, 3]), 3);
        assert_eq!(worst([0, 6, 1]), 1);
        assert_eq!(worst([5, 4, 6]), 6);
        assert_eq!(worst([5, 0]), 5);
        assert_eq!(worst([]), 0);
    }

    #[test]
    fn obtain_hints_are_asked_only_when_on_and_get_their_desc_keys() {
        use super::{ObtainFetch, ObtainProvider, ObtainSource, obtain_hints};
        use crate::model::{GameData, ItemObtain, ObtainHints};
        struct Fixed(Option<ObtainHints>, Vec<String>, Vec<String>);
        impl ObtainSource for Fixed {
            fn fetch(&self, _: &str) -> ObtainFetch {
                ObtainFetch {
                    hints: self.0.clone(),
                    warnings: self.1.clone(),
                    notes: self.2.clone(),
                }
            }
        }
        let gd = GameData {
            item_descs: [("gun".to_string(), "@item_DescGun".to_string())].into(),
            ..Default::default()
        };
        let hints = ObtainHints {
            items: [("gun".to_string(), ItemObtain::default())].into(),
            ..Default::default()
        };
        let src = ObtainProvider(std::sync::Arc::new(Fixed(Some(hints), vec![], vec![])));
        let mut p = crate::enhance::profile::Profile {
            obtain: true,
            ..Default::default()
        };
        let (h, w, s) = obtain_hints(&gd, &p, Some(&src), "LIVE");
        assert!(w.is_empty());
        assert_eq!(h.unwrap().desc["gun"], "@item_DescGun");
        assert_eq!(s.unwrap().items, 1);
        // Off: not asked at all.
        p.obtain = false;
        assert_eq!(obtain_hints(&gd, &p, Some(&src), "LIVE").2, None);
        // A failing source: warnings only.
        p.obtain = true;
        let bad = ObtainProvider(std::sync::Arc::new(Fixed(
            None,
            vec!["x failed".into()],
            vec![],
        )));
        let (h, w, _) = obtain_hints(&gd, &p, Some(&bad), "LIVE");
        assert!(h.is_none());
        assert_eq!(w[0].kind, "obtain-hints");
        // A note is said in the stats, never as a warning.
        let noted = ObtainProvider(std::sync::Arc::new(Fixed(
            Some(ObtainHints::default()),
            vec![],
            vec!["carried-by lines left out".into()],
        )));
        let (_, w, s) = obtain_hints(&gd, &p, Some(&noted), "LIVE");
        assert_eq!(s.unwrap().notes, ["carried-by lines left out"]);
        assert!(w.iter().all(|w| !w.detail.contains("carried-by")), "{w:?}");
        // Hints but a GameData without description keys (an old cache entry).
        let (_, w, _) = obtain_hints(&GameData::default(), &p, Some(&src), "LIVE");
        assert!(w[0].detail.contains("no description keys"), "{w:?}");
    }

    fn inputs() -> super::Inputs {
        use crate::discovery::Fingerprint;
        use crate::fleet::store::{Effective, Scope};
        super::Inputs {
            fingerprint: Some(Fingerprint {
                change: Some(10),
                p4k_size: 100,
                p4k_mtime_ns: 5,
            }),
            profile: Default::default(),
            profile_hash: "p1".into(),
            profile_legacy_hash: "legacy".into(),
            patches: Default::default(),
            patch_versions: Default::default(),
            patches_hash: crate::patch::output_hash_of(&Default::default()),
            overrides_bytes: Vec::new(),
            overrides: Vec::new(),
            overrides_bad: Vec::new(),
            overrides_hash: "o1".into(),
            owned: Default::default(),
            owned_choice: None,
            owned_setting: None,
            ship_names: Effective {
                scope: Scope::Shared,
                settings: Default::default(),
                warnings: Vec::new(),
                invalid: false,
            },
            ship_names_hash: "s1".into(),
            ship_names_legacy_hash: String::new(),
        }
    }

    /// The record an apply of `inp` would write (output and time aside).
    fn applied_of(inp: &super::Inputs) -> super::Applied {
        super::Applied {
            branch: None,
            game_version: Some("4.10.0".into()),
            change: inp.fingerprint.as_ref().and_then(|f| f.change),
            version: None,
            fingerprint: inp.fingerprint.as_ref().unwrap().into(),
            cache_key: String::new(),
            profile_hash: inp.profile_hash.clone(),
            patch_set_hash: inp.patches_hash.clone(),
            patches: Some(inp.patch_versions.clone()),
            overrides_hash: inp.overrides_hash.clone(),
            owned_hash: inp.owned.hash.clone(),
            owned_count: Some(inp.owned.count as u32),
            ship_names_hash: inp.ship_names_hash.clone(),
            app_version: "1.12.0".into(),
            output_version: crate::OUTPUT_VERSION,
            output_sha256: "x".into(),
            time: "2026-12-01T00:00:00Z".into(),
            backup: None,
            warnings: Vec::new(),
            real_target: Default::default(),
            user_cfg_changed: false,
            owned_choice: None,
            owned_setting: None,
        }
    }

    #[test]
    fn up_to_date_when_nothing_changed() {
        let inp = inputs();
        assert!(super::stale_reasons(&applied_of(&inp), &inp).is_empty());
    }

    /// A new owned set is a reason only where the settings show it: Minimal (missions off) or
    /// every marker off writes the same text, so no re-apply is asked for.
    #[test]
    fn owned_blueprints_are_a_reason_only_when_a_marker_shows_them() {
        let mut inp = inputs();
        let a = applied_of(&inp);
        inp.owned.hash = "new set".into();
        inp.owned.count = 3;
        assert_eq!(super::stale_reasons(&a, &inp), ["owned blueprints"]);
        inp.profile = crate::state::Profile::preset("minimal").unwrap();
        inp.profile_hash = a.profile_hash.clone();
        assert!(
            super::stale_reasons(&a, &inp).is_empty(),
            "Minimal shows no [Owned]"
        );
        let mut off = crate::state::Profile::preset("recommended").unwrap();
        off.table.insert(
            "enhance".into(),
            toml::toml! { [mission]
                owned_marker = false
                missing_marker = false
                title_owned = false
            }
            .into(),
        );
        inp.profile = off.clone();
        assert!(
            super::stale_reasons(&a, &inp).is_empty(),
            "every marker off"
        );
        // List markers off and no [BP] title tag, but `title_owned` on (its default): the
        // bullets still track ownership (pools that differ only in what is owned stay apart),
        // so the text can change and the reason stands.
        let mut tracked = crate::state::Profile::preset("recommended").unwrap();
        tracked.table.insert(
            "enhance".into(),
            toml::toml! { [mission]
                owned_marker = false
                missing_marker = false
                title_blueprint = false
            }
            .into(),
        );
        inp.profile = tracked;
        assert_eq!(super::stale_reasons(&a, &inp), ["owned blueprints"]);
        inp.profile = off;
        // The change key follows: the same apply would be made.
        let mut before = inp.clone();
        before.owned.hash = a.owned_hash.clone();
        assert_eq!(super::change_key(&before), super::change_key(&inp));
    }

    /// Patches: the hash of what an apply runs. A record from before it (the full set hash)
    /// still reads as up to date while that set is unchanged.
    #[test]
    fn patches_compare_what_an_apply_runs_and_accept_the_older_record() {
        let inp = inputs();
        let mut a = applied_of(&inp);
        a.patch_set_hash = inp.patches.hash();
        a.patches = None;
        assert!(super::stale_reasons(&a, &inp).is_empty());
        a.patch_set_hash = "something else".into();
        assert_eq!(super::stale_reasons(&a, &inp), ["patches"]);
        let d = super::stale_detail(&a, &inp, None);
        assert_eq!(d.patches, None, "an older record cannot count them");
    }

    #[test]
    fn stale_detail_carries_builds_versions_counts_and_notes() {
        let mut inp = inputs();
        let mut a = applied_of(&inp);
        a.change = Some(9);
        a.output_version = 1;
        a.owned_count = Some(2);
        inp.owned.count = 5;
        let mut was = std::collections::BTreeMap::new();
        was.insert("gone".to_string(), "h:0".to_string());
        a.patches = Some(was);
        inp.patch_versions
            .insert("new".to_string(), "h:0".to_string());
        let d = super::stale_detail(&a, &inp, None);
        assert_eq!((d.build_was, d.build_now), (Some(9), Some(10)));
        assert_eq!(d.game_was.as_deref(), Some("4.10.0"));
        assert_eq!((d.owned_was, d.owned_now), (Some(2), 5));
        let c = d.patches.unwrap();
        assert_eq!((c.added, c.changed, c.removed), (1, 0, 1));
        assert_eq!(d.output_version_was, 1);
        assert!(d.whats_new.len() <= super::WHATS_NEW_MAX);
        assert_eq!(
            d.whats_new.len() + d.whats_new_more as usize,
            crate::output_notes(1, crate::OUTPUT_VERSION).len()
        );
        assert_eq!(
            d.whats_new[0],
            crate::output_notes(crate::OUTPUT_VERSION - 1, crate::OUTPUT_VERSION)[0],
            "newest first"
        );
        assert!(!d.game_files_unread);
    }

    #[test]
    fn explain_stale_titles_name_what_changed() {
        use super::{StaleDetail, explain_stale};
        let r = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = StaleDetail {
            build_was: Some(9),
            build_now: Some(10),
            game_was: Some("4.10.0".into()),
            game_now: Some("4.10.1".into()),
            output_version_was: 18,
            output_version_now: 20,
            whats_new: crate::output_notes(18, 20)
                .into_iter()
                .map(str::to_string)
                .collect(),
            patches: Some(crate::patch::PatchChanges {
                added: 2,
                changed: 1,
                removed: 0,
            }),
            owned_was: Some(3),
            owned_now: 5,
            ..Default::default()
        };
        // An app update alone: not "your changes".
        let t = explain_stale(&r(&["enhancer update"]), &d);
        assert_eq!(t.title, "Re-apply: this version writes new text");
        assert_eq!(
            t.lines[0].text,
            "This app version writes different text (text version 20; yours is version 18). New since then:"
        );
        assert_eq!(t.lines[0].notes.len(), 4);
        assert_eq!(t.closing, "The game shows the old text until you re-apply.");
        // A game update.
        let t = explain_stale(&r(&["build", "enhancer update"]), &d);
        assert_eq!(t.title, "Re-apply: the game updated to build 10");
        assert_eq!(
            t.lines[0].text,
            "The game updated to 4.10.1 (build 10); your text was made for 4.10.0 (build 9), so what the update added or changed shows stock text."
        );
        // A rollback (lower build) or an unknown build is not called an update.
        let back = StaleDetail {
            build_was: Some(11),
            ..d.clone()
        };
        let t = explain_stale(&r(&["build"]), &back);
        assert_eq!(t.title, "Re-apply: the game build is now 10");
        assert!(
            t.lines[0]
                .text
                .starts_with("The game build changed: it is now 4.10.1 (build 10);")
        );
        let unknown = StaleDetail {
            build_now: None,
            game_now: None,
            ..d.clone()
        };
        assert_eq!(
            explain_stale(&r(&["build"]), &unknown).title,
            "Re-apply: the game build changed"
        );
        // The player's own change among others.
        let t = explain_stale(&r(&["build", "profile", "patches", "owned blueprints"]), &d);
        assert_eq!(t.title, "Re-apply to use your changes");
        let texts: Vec<&str> = t.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts[1..],
            [
                "You changed your enhancement settings.",
                "The text fixes (patches) changed: 2 added, 1 updated.",
                "Your owned blueprints changed (5 now, 3 at the last apply), so the [Owned], [Missing] and [BP Owned] tags may change.",
            ]
        );
        // WHERE TO GET alone.
        let t = explain_stale(&r(&[super::STALE_OBTAIN]), &d);
        assert_eq!(t.title, "Re-apply to add the WHERE TO GET lines");
        assert_eq!(
            t.closing,
            "The rest of your text is in place; re-apply to add them."
        );
        // Capped notes.
        let many = StaleDetail {
            whats_new: vec!["a".into(); 5],
            whats_new_more: 7,
            output_version_was: 1,
            output_version_now: 20,
            ..Default::default()
        };
        let t = explain_stale(&r(&["enhancer update"]), &many);
        assert_eq!(t.lines[0].notes.last().unwrap(), "and 7 more");
        assert_eq!(t.lines[0].notes.len(), 6);
    }

    #[test]
    fn change_key_follows_the_game_files_and_the_settings_only() {
        use super::change_key;
        let inp = inputs();
        let k = change_key(&inp);
        assert_eq!(k.len(), 16);
        assert_eq!(k, change_key(&inp.clone()), "same inputs, same key");
        // Information only (not what is written): same key.
        let mut same = inp.clone();
        same.profile_legacy_hash = "other".into();
        assert_eq!(change_key(&same), k);
        // A game update, a settings change, an edit: a new key each.
        let mut patched = inp.clone();
        patched.fingerprint.as_mut().unwrap().p4k_mtime_ns = 6;
        let mut settings = inp.clone();
        settings.profile_hash = "p2".into();
        let mut edits = inp.clone();
        edits.overrides_hash = "o2".into();
        for other in [&patched, &settings, &edits] {
            assert_ne!(change_key(other), k);
        }
    }
}
