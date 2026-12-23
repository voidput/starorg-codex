//! Patch files and the patch engine (spec 4.5, [ADR](../../../docs/decisions/own-patch-format.md)).
//!
//! A patch describes one CIG data bug and how we correct for it: data entries change a field
//! of one `GameData` record before generators run; loc entries change an output string after
//! generators run. The engine never fails a build because of a patch; every entry gets an
//! outcome.
//!
//! - **One snapshot, no cycles.** Every loc entry reads its sources from one snapshot taken
//!   after generators and before any loc entry writes.
//! - **An order between tiers** (built-in, official repo, added repos in list order, own
//!   patches; [`LoadedPatch::rank`]): when two tiers write one key the later one takes it and
//!   the earlier entry is `overridden`. Two writers inside one tier are a `conflict`, and
//!   nothing is written. See [`run`].
//! - **Identity.** A patch is named by its qid ([`LoadedPatch::qid`]): its id for built-in
//!   and own patches, `<repo key>/<id>` for a repo patch, so one id may come from two
//!   origins.
//! - **Guards never contain CIG's text**: a guard on prose is `expect_sha256` of the stock
//!   value.
//! - **Curated names**: a loc `set` with `fill_name = true` names an item whose stock name
//!   is missing (it replaces the key Fix missing item names added) or a placeholder (it sets
//!   that line). The guard is that stock has no real name: once the game names it, the entry
//!   retires as `not-needed` and stock wins. [`curated_names`] gives the same values to the
//!   generators, so a curated base names its variants.
//! - **Added text**: a loc `add` writes a key the stock file lacks (a string CIG references
//!   but never wrote, so the game shows `@key`). Its guard is that absence: once stock has
//!   the key (`key,P` counts), the entry is `not-needed`, stock wins, and the key passes to
//!   any lower writer. Unlike `fill_name` it feeds no generator and is allowed in repo patches.

use crate::appdirs::AppDirs;
use crate::build::{BuildInfo, GameVersion};
use crate::fsutil;
use crate::ini::{StockIni, fold_key};
use crate::model::GameData;
use crate::validate::Op;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Patch files larger than this are rejected (spec 11).
pub const PATCH_LIMIT: u64 = 256 * 1024;

/// Built-in patches, embedded at build time: `(file name, TOML text)` from `patches/`.
pub const BUILTIN: &[(&str, &str)] = &[
    (
        "hockrow-p2m4-desc.patch.toml",
        include_str!("../patches/hockrow-p2m4-desc.patch.toml"),
    ),
    (
        "hockrow-recoveritem-desc.patch.toml",
        include_str!("../patches/hockrow-recoveritem-desc.patch.toml"),
    ),
    (
        "missing-names.patch.toml",
        include_str!("../patches/missing-names.patch.toml"),
    ),
    (
        "name-fixes.patch.toml",
        include_str!("../patches/name-fixes.patch.toml"),
    ),
    (
        "quest-items.patch.toml",
        include_str!("../patches/quest-items.patch.toml"),
    ),
];

/// Fields a data entry may change (spec 4.5). Items and ships: `name_key`, `short_name_key`,
/// `desc_key`; contracts: `title_key`, `description_key`.
pub const DATA_FIELDS: &[&str] = &[
    "name_key",
    "short_name_key",
    "desc_key",
    "title_key",
    "description_key",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Builds {
    #[serde(default)]
    pub game_min: String,
    #[serde(default)]
    pub game_max: String,
    #[serde(default)]
    pub change_min: u64,
    #[serde(default)]
    pub change_max: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataEntry {
    pub id: String,
    #[serde(default)]
    pub record: Option<String>,
    #[serde(default)]
    pub guid: Option<String>,
    #[serde(default)]
    pub contract: Option<String>,
    pub field: String,
    pub expect: String,
    pub set: String,
    /// Schema 2: the patch option this entry belongs to; it applies only while that option
    /// is on. `None`: whenever the patch is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocOp {
    Set,
    Append,
    Prepend,
    Replace,
    AppendFrom,
    /// Write a key the stock file lacks, with `value`. Guarded by the absence itself: takes
    /// no `expect_sha256`, `find`, `optional`, `fill_name` or `requires`.
    Add,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromPart {
    #[default]
    Generated,
    Stock,
    Final,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocEntry {
    #[serde(default)]
    pub id: Option<String>,
    pub key: String,
    pub op: LocOp,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub find: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub from_part: FromPart,
    #[serde(default)]
    pub separator: String,
    #[serde(default)]
    pub requires: Option<String>,
    #[serde(default)]
    pub expect_sha256: Option<String>,
    /// The key belongs to content a build may not have (a hint on a mission's item): when
    /// it is not in stock the entry is `not-needed`, not `missing`, and does not warn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// A curated item name where the stock name is missing or a placeholder (spec
    /// missing-names, tier 1): `set` replaces the key Fix missing item names added, or the
    /// placeholder line. A real stock name makes it `not-needed` (the game names it now);
    /// a missing key nobody added, `no-data`. Only `set`, without `expect_sha256` (the guard
    /// is the stock name being bad) or `optional`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fill_name: bool,
    /// Schema 2: the patch option this entry belongs to; it applies only while that option
    /// is on. `None`: whenever the patch is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
}

/// Schema 2: a part of a patch a person can switch on and off on its own (the patch itself
/// still has its own switch). Entries name it with `option`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchOption {
    /// Letters, digits, `-` and `_`; unique in the patch.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// On until the person switches it off.
    #[serde(default = "default_true")]
    pub default: bool,
}

fn default_true() -> bool {
    true
}

/// A patch file name: `<id>.patch.toml`, or `<id>.patch2.toml` for a file an app before
/// 1.9.0 cannot read (schema 2, `min_app`). Those apps take only the first form from a
/// repository and leave the second alone, so it never shows there as an error.
pub const PATCH_SUFFIXES: [&str; 2] = [".patch.toml", ".patch2.toml"];

/// The id part of a patch file name, `None` when the name has neither suffix.
pub fn patch_stem(name: &str) -> Option<&str> {
    PATCH_SUFFIXES.iter().find_map(|s| name.strip_suffix(s))
}

/// The start of the error of a patch made for a newer app ([`PatchFileError::newer_app`]).
pub const NEEDS_APP: &str = "needs StarOrg Codex ";

/// `1.9.0` as numbers; `None` when it is not one.
fn app_version(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    let parts: Option<Vec<u64>> = v.split('.').map(|x| x.parse().ok()).collect();
    parts.filter(|p| (1..=3).contains(&p.len()))
}

#[cfg(test)]
thread_local! {
    /// A test's stand-in for this app's version ([`with_app_version`]).
    static TEST_APP_VERSION: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// This app's version (`1.9.0`); a test can stand in another with [`with_app_version`].
pub fn this_app_version() -> String {
    #[cfg(test)]
    if let Some(v) = TEST_APP_VERSION.with(|v| v.borrow().clone()) {
        return v;
    }
    env!("CARGO_PKG_VERSION").to_string()
}

/// Run `f` as if this app were version `v` (this thread only).
#[cfg(test)]
pub(crate) fn with_app_version<T>(v: &str, f: impl FnOnce() -> T) -> T {
    let before = TEST_APP_VERSION.with(|t| t.replace(Some(v.to_string())));
    let out = f();
    TEST_APP_VERSION.with(|t| *t.borrow_mut() = before);
    out
}

/// This app's version is at least `min`.
pub fn app_at_least(min: &str) -> bool {
    match (app_version(min), app_version(&this_app_version())) {
        (Some(mut m), Some(mut have)) => {
            m.resize(3, 0);
            have.resize(3, 0);
            have >= m
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchFile {
    pub schema: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub builds: Builds,
    /// Counts up each time an official-repo copy of a built-in patch is corrected; 0 when
    /// absent. Only that rule reads it: a copy replaces the built-in when its revision is
    /// higher ([`load_patches`]).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub revision: u32,
    /// Schema 2: the oldest app version that reads this file (`1.9.0`). A newer file is
    /// skipped with a [`NEEDS_APP`] error, not applied in part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_app: Option<String>,
    /// Schema 2: parts a person switches on and off on their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<PatchOption>,
    #[serde(default)]
    pub data: Vec<DataEntry>,
    #[serde(default)]
    pub loc: Vec<LocEntry>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PatchOrigin {
    Builtin,
    User {
        path: PathBuf,
    },
    /// Read from the pinned commit of a patch repo (`key` is `official` or `<owner>/<name>`).
    Repo {
        key: String,
        commit: String,
    },
}

/// Rank of built-in patches in the order between tiers (lowest first; see [`run`]).
pub const RANK_BUILTIN: u32 = 0;
/// Rank of the official repo, and of an official copy that replaces a built-in.
pub const RANK_OFFICIAL: u32 = 1;
/// Rank of the first added repo; the one at place `i` of the list has `RANK_ADDED + i`.
pub const RANK_ADDED: u32 = 2;
/// Rank of own patches: they come last, so a person's own edit always wins.
pub const RANK_OWN: u32 = u32::MAX;

#[derive(Debug, Clone, Serialize)]
pub struct LoadedPatch {
    pub file: PatchFile,
    pub origin: PatchOrigin,
    pub sha256: String,
    pub enabled: bool,
    /// The id that names this patch everywhere: `<id>` for built-in and own patches (and an
    /// official copy that replaces a built-in), `<repo key>/<id>` for a repo patch.
    pub qid: String,
    /// Place in the order between tiers ([`RANK_BUILTIN`] .. [`RANK_OWN`]).
    pub rank: u32,
    /// An official-repo copy used in place of the built-in patch of the same id.
    pub replaces_builtin: bool,
    /// On unless the profile says otherwise: false for a repo patch its `patch-repo.toml`
    /// lists in `opt_in`.
    pub default_on: bool,
    /// The patch's options that are on ([`PatchOption::default`] unless the profile switched
    /// them, as `<qid>#<option id>`). Set by [`load_patches`]; a patch built another way has
    /// every option at its default ([`LoadedPatch::option_on`]).
    pub options_on: Option<std::collections::BTreeSet<String>>,
}

impl LoadedPatch {
    /// A built-in or own patch: its qid is its id, and it is on by default.
    pub fn local(file: PatchFile, origin: PatchOrigin, sha256: String, enabled: bool) -> Self {
        let rank = match origin {
            PatchOrigin::User { .. } => RANK_OWN,
            _ => RANK_BUILTIN,
        };
        Self {
            qid: file.id.clone(),
            file,
            origin,
            sha256,
            enabled,
            rank,
            replaces_builtin: false,
            default_on: true,
            options_on: None,
        }
    }

    /// Whether the option `id` of this patch is on: the profile's switch, else its default.
    pub fn option_on(&self, id: &str) -> bool {
        match &self.options_on {
            Some(on) => on.contains(id),
            None => self
                .file
                .options
                .iter()
                .find(|o| o.id == id)
                .is_some_and(|o| o.default),
        }
    }

    /// An entry of this patch with `option` applies: no option, or that option on.
    pub fn entry_on(&self, option: Option<&str>) -> bool {
        option.is_none_or(|o| self.option_on(o))
    }
}

/// The profile switch of a patch option: `<qid>#<option id>`, in the same lists as the
/// patches' own switches.
pub fn option_qid(qid: &str, option: &str) -> String {
    format!("{qid}#{option}")
}

/// A patch file that could not be used. It is skipped with a warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PatchFileError {
    pub name: String,
    pub error: String,
    /// The file is for a newer app ([`NEEDS_APP`]): not broken, only not for this version.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newer_app: bool,
}

impl PatchFileError {
    pub fn new(name: impl Into<String>, error: impl Into<String>) -> Self {
        let error = error.into();
        Self {
            name: name.into(),
            newer_app: error.starts_with(NEEDS_APP),
            error,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchSet {
    pub patches: Vec<LoadedPatch>,
    pub errors: Vec<PatchFileError>,
}

/// Parse and check one patch file.
pub fn parse_patch(name: &str, text: &str) -> Result<PatchFile, String> {
    // `min_app` first, from the raw table: a file for a newer app may use fields this one
    // does not know, and must say so rather than fail on them.
    if let Ok(raw) = toml::from_str::<toml::Table>(text)
        && let Some(min) = raw.get("min_app").and_then(toml::Value::as_str)
    {
        if app_version(min).is_none() {
            return Err(format!("min_app {min:?} is not a version like 1.9.0"));
        }
        if !app_at_least(min) {
            return Err(format!("{NEEDS_APP}{min} or newer"));
        }
    }
    let p: PatchFile = toml::from_str(text).map_err(|e| e.to_string())?;
    if !(1..=2).contains(&p.schema) {
        return Err(format!("unsupported schema {}", p.schema));
    }
    let schema2 = !p.options.is_empty()
        || p.min_app.is_some()
        || p.loc.iter().any(|l| l.option.is_some())
        || p.data.iter().any(|d| d.option.is_some());
    if schema2 && p.schema < 2 {
        return Err("options, option and min_app need schema = 2".into());
    }
    let mut option_ids = std::collections::BTreeSet::new();
    for o in &p.options {
        if o.id.is_empty()
            || !o
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(format!(
                "option id {:?} must be non-empty and use only letters, digits, - and _",
                o.id
            ));
        }
        if !option_ids.insert(o.id.as_str()) {
            return Err(format!("option id {:?} is used twice", o.id));
        }
        if o.title.trim().is_empty() {
            return Err(format!("option {:?} needs a title", o.id));
        }
    }
    let unknown = |opt: &Option<String>| {
        opt.as_deref()
            .filter(|o| !option_ids.contains(o))
            .map(|o| format!("names option {o:?}, which this patch does not define"))
    };
    for d in &p.data {
        if let Some(e) = unknown(&d.option) {
            return Err(format!("data {:?} {e}", d.id));
        }
    }
    for (i, l) in p.loc.iter().enumerate() {
        if let Some(e) = unknown(&l.option) {
            let name = l.id.clone().unwrap_or_else(|| format!("loc[{i}]"));
            return Err(format!("{name:?} {e}"));
        }
    }
    if p.id.is_empty()
        || !p
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("id must be non-empty and use only letters, digits, - and _".into());
    }
    if let Some(stem) = patch_stem(name)
        && stem != p.id
    {
        return Err(format!("file name {name:?} does not match id {}", p.id));
    }
    for v in [&p.builds.game_min, &p.builds.game_max] {
        if !v.is_empty() && GameVersion::from_branch(v).is_none() {
            return Err(format!("builds: {v:?} is not a game version"));
        }
    }
    // Ids and fields are the file's text (a repository's, for a repo patch): they go into
    // messages quoted (`{:?}`), so a control character is shown, not sent to a terminal.
    let mut data_ids = Vec::new();
    for d in &p.data {
        if !DATA_FIELDS.contains(&d.field.as_str()) {
            return Err(format!(
                "data {:?}: field {:?} is not one of {DATA_FIELDS:?}",
                d.id, d.field
            ));
        }
        if d.record.is_none() == d.guid.is_none() {
            return Err(format!(
                "data {:?}: give exactly one of record or guid",
                d.id
            ));
        }
        data_ids.push(d.id.as_str());
    }
    for (i, l) in p.loc.iter().enumerate() {
        let name = match &l.id {
            Some(id) => format!("{id:?}"),
            None => format!("loc[{i}]"),
        };
        let need = |what: &str, v: &Option<String>| {
            v.as_ref()
                .map(|_| ())
                .ok_or_else(|| format!("{name}: op {:?} needs {what}", l.op))
        };
        match l.op {
            LocOp::Set | LocOp::Append | LocOp::Prepend => need("value", &l.value)?,
            LocOp::Replace => {
                need("find", &l.find)?;
                need("value", &l.value)?;
                if l.find.as_deref() == Some("") {
                    return Err(format!("{name}: find must not be empty"));
                }
            }
            LocOp::AppendFrom => {
                need("from", &l.from)?;
                if l.requires.is_none() && l.expect_sha256.is_none() {
                    return Err(format!(
                        "{name}: append_from must carry requires or expect_sha256"
                    ));
                }
            }
            LocOp::Add => {
                need("value", &l.value)?;
                if l.value.as_deref() == Some("") {
                    return Err(format!("{name}: add needs a value that is not empty"));
                }
                let key = l.key.strip_prefix('@').unwrap_or(&l.key);
                if !crate::ini::is_addable_key(key) {
                    return Err(format!(
                        "{name}: add needs a plain key (letters, digits, _, - and ., no flag \
                         suffix), not {:?}",
                        l.key
                    ));
                }
                let refused: Vec<&str> = [
                    ("expect_sha256", l.expect_sha256.is_some()),
                    ("find", l.find.is_some()),
                    ("from", l.from.is_some()),
                    ("optional", l.optional),
                    ("fill_name", l.fill_name),
                    ("requires", l.requires.is_some()),
                ]
                .into_iter()
                .filter_map(|(f, set)| set.then_some(f))
                .collect();
                if !refused.is_empty() {
                    return Err(format!(
                        "{name}: add takes no {} (its guard is that stock lacks the key)",
                        refused.join(", ")
                    ));
                }
            }
        }
        if l.fill_name {
            if l.op != LocOp::Set {
                return Err(format!("{name}: fill_name works with op \"set\" only"));
            }
            if l.expect_sha256.is_some() || l.optional {
                return Err(format!(
                    "{name}: fill_name takes no expect_sha256 or optional (its guard is the stock name)"
                ));
            }
        }
        if let Some(r) = &l.requires
            && !data_ids.contains(&r.as_str())
        {
            return Err(format!(
                "{name}: requires {r:?}, which is not a data entry in this file"
            ));
        }
    }
    Ok(p)
}

/// The rules a patch file from a repository follows on top of [`parse_patch`]: text only,
/// no curated names (they feed the generators, so they reach further than one line), and
/// loc entry ids that are unique and not numbers. An entry is named `loc:<id or index>`
/// (outcomes, the review), so a repeated id, or an id like `3` beside an unnamed entry at
/// place 3, would let the review fold one entry into another and hide it. An `add` entry is
/// text only and is allowed: it writes one key stock lacks and retires once stock has it.
pub fn check_repo_patch(p: &PatchFile) -> Result<(), String> {
    if !p.data.is_empty() {
        return Err("patches from a repository may change text only".into());
    }
    if p.loc.iter().any(|l| l.fill_name) {
        return Err("fill_name is for built-in patches only".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for id in p.loc.iter().filter_map(|l| l.id.as_deref()) {
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "loc id {id:?} is a number; numbers name entries without an id by their place"
            ));
        }
        if !ids.insert(id) {
            return Err(format!("loc id {id:?} is used by two entries"));
        }
    }
    Ok(())
}

/// A channel profile's per-patch switches, by qid: `disabled` wins over `enabled`; a patch in
/// neither list has its default ([`LoadedPatch::default_on`]).
#[derive(Debug, Default, Clone, Copy)]
pub struct PatchSwitches<'a> {
    pub disabled: &'a [String],
    pub enabled: &'a [String],
}

impl PatchSwitches<'_> {
    fn on(&self, qid: &str, default_on: bool) -> bool {
        let has = |l: &[String]| l.iter().any(|x| x == qid);
        !has(self.disabled) && (has(self.enabled) || default_on)
    }
}

/// Load every patch in the order between tiers: built-in, the official repo, added repos in
/// list order, own patches. Repo patches come from their pinned commit in the store (read
/// and checked again here); `config.toml` `[patch_repos]` says which repos are on. The
/// download switch is not read: it covers requests only, pinned content keeps applying.
///
/// `build` is the channel's build: an official copy of a built-in patch replaces it only on
/// a known build inside the copy's range. Without one every built-in stays.
pub fn load_patches(dirs: &AppDirs, sw: PatchSwitches<'_>, build: Option<&BuildInfo>) -> PatchSet {
    let mut set = PatchSet::default();
    let add = |name: &str, text: &str, origin: PatchOrigin, set: &mut PatchSet| match parse_patch(
        name, text,
    ) {
        Ok(file) => {
            // Repo qids hold a `/`, ids never do: this compares built-in and own ids only.
            if set.patches.iter().any(|p| p.qid == file.id) {
                set.errors.push(PatchFileError::new(
                    name,
                    format!("duplicate patch id {}", file.id),
                ));
                return;
            }
            let enabled = sw.on(&file.id, true);
            set.patches.push(LoadedPatch::local(
                file,
                origin,
                fsutil::sha256_hex(text.as_bytes()),
                enabled,
            ));
        }
        Err(error) => set.errors.push(PatchFileError::new(name, error)),
    };
    for (name, text) in BUILTIN {
        add(name, text, PatchOrigin::Builtin, &mut set);
    }
    load_repo_patches(dirs, sw, build, &mut set);
    // (Own patches are added below; options are resolved for every patch at the end.)
    let dir = dirs.user_patches();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| is_patch_file(p))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match fsutil::read_limited(&path, PATCH_LIMIT) {
            Ok(Some(b)) => match String::from_utf8(b) {
                Ok(text) => add(
                    &name,
                    &text,
                    PatchOrigin::User { path: path.clone() },
                    &mut set,
                ),
                Err(_) => set
                    .errors
                    .push(PatchFileError::new(name, "not valid UTF-8")),
            },
            Ok(None) => {}
            Err(e) => set.errors.push(PatchFileError::new(name, e.to_string())),
        }
    }
    for p in &mut set.patches {
        if !p.file.options.is_empty() {
            p.options_on = Some(
                p.file
                    .options
                    .iter()
                    .filter(|o| sw.on(&option_qid(&p.qid, &o.id), o.default))
                    .map(|o| o.id.clone())
                    .collect(),
            );
        }
    }
    set
}

/// The patches of every switched-on repo with a pin, appended to `set` (whose built-in
/// patches are loaded already). A repo whose store fails its checks is skipped with one
/// error; its built-in twins apply.
fn load_repo_patches(
    dirs: &AppDirs,
    sw: PatchSwitches<'_>,
    build: Option<&BuildInfo>,
    set: &mut PatchSet,
) {
    use crate::source::patch_repo::{self as repo, OFFICIAL_KEY, RepoState, RepoStore};
    let cfg = match crate::config::Config::load(dirs) {
        Ok(c) => c.patch_repos,
        Err(e) => {
            set.errors
                .push(PatchFileError::new("config.toml", e.to_string()));
            return;
        }
    };
    let (added, bad) = cfg.added();
    set.errors.extend(bad);
    let mut tiers: Vec<(String, u32)> = Vec::new();
    if cfg.official {
        tiers.push((OFFICIAL_KEY.to_string(), RANK_OFFICIAL));
    }
    for (i, (addr, on)) in added.iter().enumerate() {
        if *on {
            tiers.push((addr.key(), RANK_ADDED.saturating_add(i as u32)));
        }
    }
    if tiers.is_empty() {
        return;
    }
    let state = match RepoState::load(dirs) {
        Ok(s) => s,
        Err(e) => {
            set.errors
                .push(PatchFileError::new("patch-repos.json", e.to_string()));
            return;
        }
    };
    let store = RepoStore::new(dirs);
    for (key, rank) in tiers {
        let Some(rec) = state.repos.get(&key) else {
            continue;
        };
        let Some(pin) = rec.pin.as_ref() else {
            continue;
        };
        let loaded = store.open(&key, pin).and_then(|f| repo::load_set(&f));
        let mut rs = match loaded {
            Ok(rs) => rs,
            Err(error) => {
                set.errors.push(PatchFileError::new(key, error));
                continue;
            }
        };
        // A file the accepted review did not show stays off until a review lists it.
        let held = repo::hold_unreviewed(&key, rec, &mut rs);
        set.errors.extend(
            rs.errors
                .into_iter()
                .chain(
                    held.into_iter()
                        .map(|n| PatchFileError::new(n, repo::NEEDS_REVIEW)),
                )
                .map(|e| PatchFileError::new(format!("{key}/{}", e.name), e.error)),
        );
        let origin = PatchOrigin::Repo {
            key: key.clone(),
            commit: pin.commit.clone(),
        };
        for (name, file, sha256) in rs.patches {
            if key == OFFICIAL_KEY
                && let Some(i) = set
                    .patches
                    .iter()
                    .position(|p| p.origin == PatchOrigin::Builtin && p.file.id == file.id)
            {
                // The same patch in a newer copy: used only on a known build inside its
                // range, and only when it is newer than the built-in this app ships.
                let inside = build.is_some() && in_range(&file.builds, build) == (true, None);
                let builtin = &set.patches[i].file;
                let newer = inside && file.revision > builtin.revision;
                // A repo file holds text only, so a copy of a built-in with game data edits
                // or curated names would drop them: those built-ins stay in the app.
                if newer && (!builtin.data.is_empty() || builtin.loc.iter().any(|l| l.fill_name)) {
                    set.errors.push(PatchFileError::new(
                        format!("{key}/{name}"),
                        format!(
                            "the built-in patch {} also changes game data or names items, so \
                             a repository copy cannot replace it; the built-in applies",
                            file.id
                        ),
                    ));
                    continue;
                }
                if newer {
                    let id = file.id.clone();
                    let off = sw.disabled.contains(&id)
                        || sw.disabled.contains(&format!("{OFFICIAL_KEY}/{id}"));
                    set.patches[i] = LoadedPatch {
                        file,
                        origin: origin.clone(),
                        sha256,
                        enabled: !off,
                        qid: id,
                        rank: RANK_OFFICIAL,
                        replaces_builtin: true,
                        default_on: true,
                        options_on: None,
                    };
                }
                continue;
            }
            let qid = format!("{key}/{}", file.id);
            let default_on = !rs.manifest.opt_in.contains(&file.id);
            set.patches.push(LoadedPatch {
                enabled: sw.on(&qid, default_on),
                file,
                origin: origin.clone(),
                sha256,
                qid,
                rank,
                replaces_builtin: false,
                default_on,
                options_on: None,
            });
        }
    }
}

impl PatchSet {
    /// Hash of ids, content, enabled state and, for repo patches, the pinned commit and
    /// place in the order; part of the applied manifest. A built-in or own patch adds
    /// `qid:sha256:enabled` as before repos existed, so a set without repos keeps its hash.
    pub fn hash(&self) -> String {
        let mut parts: Vec<String> = self
            .patches
            .iter()
            .map(|p| match &p.origin {
                PatchOrigin::Repo { key, commit } => format!(
                    "{}:{}:{}:{key}:{commit}:{}",
                    p.qid, p.sha256, p.enabled, p.rank
                ),
                _ => format!("{}:{}:{}", p.qid, p.sha256, p.enabled),
            })
            .zip(self.patches.iter())
            .map(|(line, p)| {
                // Options' states only for a patch that has options: a set without any keeps
                // its hash.
                if p.file.options.is_empty() {
                    return line;
                }
                let on: Vec<&str> = p
                    .file
                    .options
                    .iter()
                    .filter(|o| p.option_on(&o.id))
                    .map(|o| o.id.as_str())
                    .collect();
                format!("{line}:options={}", on.join(","))
            })
            .collect();
        parts.extend(
            self.errors
                .iter()
                .map(|e| format!("error:{}:{}", e.name, e.error)),
        );
        parts.sort();
        fsutil::sha256_hex(parts.join("\n").as_bytes())
    }

    /// The patches an apply on `build` runs (on, and inside their build range), by qid: the
    /// content hash, the place in the order and the options that are on. What the output is
    /// made of and nothing else: a repo pin that moved with no file of it changing, a patch
    /// for another build, a switched-off patch or a file that does not read leave it as it
    /// is. `applied.json` records it so status can say how many patches changed.
    pub fn applied_versions(
        &self,
        build: Option<&BuildInfo>,
    ) -> std::collections::BTreeMap<String, String> {
        self.patches
            .iter()
            .filter(|p| p.enabled && in_range(&p.file.builds, build).0)
            .map(|p| {
                let mut v = format!("{}:{}", p.sha256, p.rank);
                if !p.file.options.is_empty() {
                    let on: Vec<&str> = p
                        .file
                        .options
                        .iter()
                        .filter(|o| p.option_on(&o.id))
                        .map(|o| o.id.as_str())
                        .collect();
                    v.push_str(&format!(":options={}", on.join(",")));
                }
                (p.qid.clone(), v)
            })
            .collect()
    }

    /// Hash of [`Self::applied_versions`]: the `patch_set_hash` an apply records and status
    /// compares (it also accepts [`Self::hash`], what earlier versions recorded).
    pub fn output_hash(&self, build: Option<&BuildInfo>) -> String {
        output_hash_of(&self.applied_versions(build))
    }
}

/// [`PatchSet::output_hash`] of recorded [`PatchSet::applied_versions`].
pub fn output_hash_of(v: &std::collections::BTreeMap<String, String>) -> String {
    let lines: Vec<String> = v.iter().map(|(q, s)| format!("{q}={s}")).collect();
    fsutil::sha256_hex(format!("applied-patches\n{}", lines.join("\n")).as_bytes())
}

/// How the patches an apply runs changed between two [`PatchSet::applied_versions`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchChanges {
    pub added: u32,
    pub changed: u32,
    pub removed: u32,
}

impl PatchChanges {
    pub fn between(
        was: &std::collections::BTreeMap<String, String>,
        now: &std::collections::BTreeMap<String, String>,
    ) -> Self {
        let mut c = Self::default();
        for (q, v) in now {
            match was.get(q) {
                None => c.added += 1,
                Some(w) if w != v => c.changed += 1,
                Some(_) => {}
            }
        }
        c.removed = was.keys().filter(|q| !now.contains_key(*q)).count() as u32;
        c
    }
}

/// Outcome of one entry (spec 4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntryState {
    Applies,
    NotNeeded,
    TargetChanged,
    NothingToAdd,
    Missing,
    OutOfRange,
    Conflict,
    /// Switched off in the profile.
    Disabled,
    /// The data source carries no records of that kind (a published dump has no contracts;
    /// a test source has no `GameData`). Not a warning: nothing could be checked.
    NoData,
    /// A patch later in the order writes the same key and takes it. Not a warning.
    Overridden,
}

impl EntryState {
    /// States that make an apply "applied with warnings".
    pub fn warns(self) -> bool {
        matches!(
            self,
            EntryState::TargetChanged | EntryState::Missing | EntryState::Conflict
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryOutcome {
    pub patch: String,
    /// `data:<id>` or `loc:<id or index>`.
    pub entry: String,
    pub state: EntryState,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// Between the taker's qid and the key in an `overridden` entry's detail.
const OVERRIDDEN_BY: &str = " also writes ";

impl EntryOutcome {
    /// The qid of the patch that took the key from an `overridden` entry.
    pub fn overridden_by(&self) -> Option<&str> {
        (self.state == EntryState::Overridden)
            .then(|| self.detail.split_once(OVERRIDDEN_BY).map(|(t, _)| t))
            .flatten()
    }
}

/// Per-patch summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PatchOutcome {
    pub id: String,
    /// `applies` if any entry applies; `retired` when all are `not-needed`; otherwise the
    /// first warning state, or the common state.
    pub state: String,
}

/// What the loc engine reads: one snapshot after generators, before any loc entry writes.
pub trait Snapshot {
    fn stock(&self) -> &StockIni;
    /// What our generators added to the line (empty when nothing).
    fn generated_part(&self, line: usize) -> String;
    /// Value after generators (stock when nothing was generated).
    fn final_value(&self, line: usize) -> String;
    /// Value a generator gave a key stock lacks (`None` when no generator added it).
    fn added_value(&self, key: &str) -> Option<String>;
}

/// What a loc edit writes: a stock line, a key a generator added (by folded key), or a key
/// neither stock nor a generator has (an `add` entry; the key as written, without `@`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocTarget {
    Line(usize),
    Added(String),
    New(String),
}

/// One loc edit the engine wants to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocEdit {
    pub target: LocTarget,
    pub patch: String,
    pub value: String,
    pub op: Op,
    pub added: Vec<String>,
}

fn in_range(b: &Builds, build: Option<&BuildInfo>) -> (bool, Option<String>) {
    let Some(build) = build else {
        return (
            true,
            Some("build unknown: build ranges are not enforced".into()),
        );
    };
    let mut note = None;
    match build.game_version {
        Some(v) => {
            if let Some(min) = GameVersion::from_branch(&b.game_min)
                && v < min
            {
                return (false, None);
            }
            if let Some(max) = GameVersion::from_branch(&b.game_max)
                && v > max
            {
                return (false, None);
            }
        }
        None if !b.game_min.is_empty() || !b.game_max.is_empty() => {
            note = Some("game version unknown: build ranges are not enforced".into());
        }
        None => {}
    }
    if let Some(c) = build.change {
        if b.change_min != 0 && c < b.change_min {
            return (false, note);
        }
        if b.change_max != 0 && c > b.change_max {
            return (false, note);
        }
    }
    (true, note)
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// A loc key as a data entry spells it: no leading `@`, `""` for "no key".
fn key_text(k: Option<&String>) -> String {
    k.map(|k| k.strip_prefix('@').unwrap_or(k).to_string())
        .unwrap_or_default()
}

/// Where a data entry points: the one record (and field) it selects.
enum Slot {
    Contract(usize),
    Item(ItemSlot),
    Ship(usize),
}

#[derive(Clone, Copy)]
enum ItemSlot {
    Component(usize),
    Weapon(usize),
    Missile(usize),
}

/// The single record a data entry selects; `None` when there is none or more than one.
fn select(gd: &GameData, e: &DataEntry) -> Option<Slot> {
    let one = |v: Vec<Slot>| {
        if v.len() == 1 {
            v.into_iter().next()
        } else {
            None
        }
    };
    if let Some(c) = &e.contract {
        // A contract sits inside a generator: `record` is the generator, `guid` the contract.
        let hits = gd
            .contracts
            .iter()
            .enumerate()
            .filter(|(_, k)| same(&k.debug_name, c))
            .filter(|(_, k)| match (&e.record, &e.guid) {
                (Some(r), _) => same(&k.generator, r),
                (None, Some(g)) => same(&k.id, g),
                _ => false,
            })
            .map(|(i, _)| Slot::Contract(i))
            .collect();
        return one(hits);
    }
    let matches = |record_name: &str, id: &str| match (&e.record, &e.guid) {
        (Some(r), _) => same(crate::model::short_name(record_name), r),
        (None, Some(g)) => same(id, g),
        _ => false,
    };
    let mut hits = Vec::new();
    for (i, c) in gd.components.iter().enumerate() {
        if matches(&c.item.record_name, &c.item.id) {
            hits.push(Slot::Item(ItemSlot::Component(i)));
        }
    }
    for (i, w) in gd.weapons.iter().enumerate() {
        if matches(&w.item.record_name, &w.item.id) {
            hits.push(Slot::Item(ItemSlot::Weapon(i)));
        }
    }
    for (i, m) in gd.missiles.iter().enumerate() {
        if matches(&m.item.record_name, &m.item.id) {
            hits.push(Slot::Item(ItemSlot::Missile(i)));
        }
    }
    for (i, s) in gd.ships.iter().enumerate() {
        if matches(&s.record_name, &s.id) {
            hits.push(Slot::Ship(i));
        }
    }
    one(hits)
}

fn item_loc(gd: &GameData, s: ItemSlot) -> &crate::model::LocKeys {
    match s {
        ItemSlot::Component(i) => &gd.components[i].item.loc,
        ItemSlot::Weapon(i) => &gd.weapons[i].item.loc,
        ItemSlot::Missile(i) => &gd.missiles[i].item.loc,
    }
}

fn item_loc_mut(gd: &mut GameData, s: ItemSlot) -> &mut crate::model::LocKeys {
    match s {
        ItemSlot::Component(i) => &mut gd.components[i].item.loc,
        ItemSlot::Weapon(i) => &mut gd.weapons[i].item.loc,
        ItemSlot::Missile(i) => &mut gd.missiles[i].item.loc,
    }
}

/// Look up a data entry's field in `GameData` (`""` = the record has no key there).
/// `None` when the record or the field does not exist.
fn data_field(gd: &GameData, e: &DataEntry) -> Option<String> {
    let slot = select(gd, e)?;
    let v = match (slot, e.field.as_str()) {
        (Slot::Contract(i), "title_key") => gd.contracts[i].title_key.as_ref(),
        (Slot::Contract(i), "description_key") => gd.contracts[i].description_key.as_ref(),
        (Slot::Item(s), "name_key") => item_loc(gd, s).name.as_ref(),
        (Slot::Item(s), "short_name_key") => item_loc(gd, s).short_name.as_ref(),
        (Slot::Item(s), "desc_key") => item_loc(gd, s).desc.as_ref(),
        (Slot::Ship(i), "name_key") => gd.ships[i].loc.name.as_ref(),
        (Slot::Ship(i), "desc_key") => gd.ships[i].loc.desc.as_ref(),
        _ => return None,
    };
    Some(key_text(v))
}

fn set_field(gd: &mut GameData, e: &DataEntry) {
    let Some(slot) = select(gd, e) else { return };
    let v = (!e.set.is_empty()).then(|| format!("@{}", e.set.trim_start_matches('@')));
    let target = match (slot, e.field.as_str()) {
        (Slot::Contract(i), "title_key") => &mut gd.contracts[i].title_key,
        (Slot::Contract(i), "description_key") => &mut gd.contracts[i].description_key,
        (Slot::Item(s), "name_key") => &mut item_loc_mut(gd, s).name,
        (Slot::Item(s), "short_name_key") => &mut item_loc_mut(gd, s).short_name,
        (Slot::Item(s), "desc_key") => &mut item_loc_mut(gd, s).desc,
        (Slot::Ship(i), "name_key") => &mut gd.ships[i].loc.name,
        (Slot::Ship(i), "desc_key") => &mut gd.ships[i].loc.desc,
        _ => return,
    };
    *target = v;
}

fn data_state(gd: &GameData, d: &DataEntry) -> (EntryState, String) {
    let empty = if d.contract.is_some() {
        gd.contracts.is_empty()
    } else {
        gd.components.is_empty()
            && gd.weapons.is_empty()
            && gd.missiles.is_empty()
            && gd.ships.is_empty()
    };
    if empty {
        return (
            EntryState::NoData,
            "the game data source has no such records".to_string(),
        );
    }
    match data_field(gd, d) {
        None => (
            EntryState::Missing,
            "record or field not found in GameData (or not unique)".to_string(),
        ),
        Some(cur) if fold_key(&cur) == fold_key(&d.set) => (EntryState::NotNeeded, String::new()),
        Some(cur) if fold_key(&cur) == fold_key(&d.expect) => (EntryState::Applies, String::new()),
        Some(cur) => (EntryState::TargetChanged, format!("field is {cur}")),
    }
}

/// `GameData` with every applicable data entry applied, for the generators (spec 4.5: an
/// overlay; the cache and the loaded data are never changed). `None` when nothing applies.
/// [`run`] still evaluates the entries against the original data for the outcomes.
pub fn data_overlay(set: &PatchSet, gd: &GameData, build: Option<&BuildInfo>) -> Option<GameData> {
    let mut out: Option<GameData> = None;
    for p in set.patches.iter().filter(|p| p.enabled) {
        if !in_range(&p.file.builds, build).0 {
            continue;
        }
        for d in p
            .file
            .data
            .iter()
            .filter(|d| p.entry_on(d.option.as_deref()))
        {
            if data_state(gd, d).0 == EntryState::Applies {
                set_field(out.get_or_insert_with(|| gd.clone()), d);
            }
        }
    }
    out
}

/// One enabled, in-range loc entry after the first pass: its own state and planned edit,
/// before the order between writers of its key is applied.
struct Written {
    /// Index into the outcomes.
    outcome: usize,
    patch: usize,
    /// Index into the patch's loc entries.
    entry: usize,
    folded: String,
    edit: Planned,
    /// `no-data` from its `requires`: its own state, kept whatever the other writers do.
    fixed: bool,
    /// An `add` whose key stock has: `not-needed`, but it has no say about stock's text,
    /// so it does not take the key from a lower writer.
    passes: bool,
}

/// Run every enabled patch. Data entries are evaluated against `GameData` (as an overlay; the
/// cache is never changed); loc entries produce [`LocEdit`]s from the snapshot.
///
/// Loc entries on one key: each is first evaluated alone. Then, from the highest rank down,
/// a rank with two or more writers gets `conflict` and does not take the key; a single
/// writer whose state is `applies` or `not-needed` takes it and every lower writer is
/// `overridden`; a single writer in any other state keeps it and the key passes down. An
/// `add` that is `not-needed` because stock has the key passes it down too.
pub fn run(
    set: &PatchSet,
    game_data: &GameData,
    snap: &dyn Snapshot,
    build: Option<&BuildInfo>,
) -> (Vec<LocEdit>, Vec<EntryOutcome>, Vec<String>) {
    let stock = snap.stock();
    let mut outcomes = Vec::new();
    let mut notes = Vec::new();
    let mut written: Vec<Written> = Vec::new();

    for (pi, p) in set.patches.iter().enumerate() {
        let pid = p.qid.clone();
        let out = |entry: String, state: EntryState, detail: String| EntryOutcome {
            patch: pid.clone(),
            entry,
            state,
            detail,
        };
        let loc_name = |i: usize, l: &LocEntry| {
            format!("loc:{}", l.id.clone().unwrap_or_else(|| i.to_string()))
        };
        if !p.enabled {
            for d in &p.file.data {
                outcomes.push(out(
                    format!("data:{}", d.id),
                    EntryState::Disabled,
                    String::new(),
                ));
            }
            for (i, l) in p.file.loc.iter().enumerate() {
                outcomes.push(out(loc_name(i, l), EntryState::Disabled, String::new()));
            }
            continue;
        }
        let (ok, note) = in_range(&p.file.builds, build);
        if let Some(n) = note {
            notes.push(format!("{pid}: {n}"));
        }
        if !ok {
            for d in &p.file.data {
                outcomes.push(out(
                    format!("data:{}", d.id),
                    EntryState::OutOfRange,
                    String::new(),
                ));
            }
            for (i, l) in p.file.loc.iter().enumerate() {
                outcomes.push(out(loc_name(i, l), EntryState::OutOfRange, String::new()));
            }
            continue;
        }

        let mut data_states: BTreeMap<&str, EntryState> = BTreeMap::new();
        let off = |o: &Option<String>| format!("option {:?} is off", o.as_deref().unwrap_or(""));
        for d in &p.file.data {
            if !p.entry_on(d.option.as_deref()) {
                data_states.insert(d.id.as_str(), EntryState::Disabled);
                outcomes.push(out(
                    format!("data:{}", d.id),
                    EntryState::Disabled,
                    off(&d.option),
                ));
                continue;
            }
            let (state, detail) = data_state(game_data, d);
            data_states.insert(d.id.as_str(), state);
            outcomes.push(out(format!("data:{}", d.id), state, detail));
        }

        for (i, l) in p.file.loc.iter().enumerate() {
            if !p.entry_on(l.option.as_deref()) {
                outcomes.push(out(loc_name(i, l), EntryState::Disabled, off(&l.option)));
                continue;
            }
            let fixed = requires_no_data(l, &data_states);
            let passes = l.op == LocOp::Add && in_stock(stock, &l.key);
            let (state, detail, edit) = eval_loc(l, stock, snap, &data_states);
            written.push(Written {
                outcome: outcomes.len(),
                patch: pi,
                entry: i,
                folded: fold_key(&l.key),
                edit,
                fixed,
                passes,
            });
            outcomes.push(out(loc_name(i, l), state, detail));
        }
    }

    // The order between writers of one key.
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, w) in written.iter().enumerate() {
        by_key.entry(w.folded.as_str()).or_default().push(i);
    }
    let mut verdicts: Vec<(usize, EntryState, String)> = Vec::new();
    for members in by_key.values().filter(|m| m.len() > 1) {
        let rank = |i: &usize| set.patches[written[*i].patch].rank;
        let mut ranks: Vec<u32> = members.iter().map(rank).collect();
        ranks.sort_unstable_by(|a, b| b.cmp(a));
        ranks.dedup();
        let mut taker: Option<&str> = None;
        for r in ranks {
            let tier: Vec<usize> = members.iter().copied().filter(|i| rank(i) == r).collect();
            let key = |i: usize| &set.patches[written[i].patch].file.loc[written[i].entry];
            if let Some(t) = taker {
                for i in tier.into_iter().filter(|i| !written[*i].fixed) {
                    let detail = format!(
                        "{t}{OVERRIDDEN_BY}{} and comes later in the order",
                        key(i).key
                    );
                    verdicts.push((i, EntryState::Overridden, detail));
                }
            } else if tier.len() > 1 {
                for i in tier.into_iter().filter(|i| !written[*i].fixed) {
                    let detail = format!("another enabled entry also writes {}", key(i).key);
                    verdicts.push((i, EntryState::Conflict, detail));
                }
            } else if !written[tier[0]].passes
                && matches!(
                    outcomes[written[tier[0]].outcome].state,
                    EntryState::Applies | EntryState::NotNeeded
                )
            {
                taker = Some(set.patches[written[tier[0]].patch].qid.as_str());
            }
        }
    }
    for (i, state, detail) in verdicts {
        let o = &mut outcomes[written[i].outcome];
        o.state = state;
        o.detail = detail;
        written[i].edit = None;
    }

    let edits = written
        .into_iter()
        .filter_map(|w| {
            let (target, value, op, added) = w.edit?;
            Some(LocEdit {
                target,
                patch: set.patches[w.patch].qid.clone(),
                value,
                op,
                added,
            })
        })
        .collect();
    (edits, outcomes, notes)
}

type Planned = Option<(LocTarget, String, Op, Vec<String>)>;

/// The state of the data entry a loc entry `requires`; `None` when it applies.
fn required(
    l: &LocEntry,
    data_states: &BTreeMap<&str, EntryState>,
) -> Option<(EntryState, String, Planned)> {
    let r = l.requires.as_ref()?;
    match data_states.get(r.as_str()) {
        Some(EntryState::NotNeeded) => {
            Some((EntryState::NotNeeded, format!("{r} is not needed"), None))
        }
        Some(EntryState::Applies) => None,
        Some(other) => Some((*other, format!("required entry {r} is {other:?}"), None)),
        None => Some((
            EntryState::Missing,
            format!("required entry {r} not found"),
            None,
        )),
    }
}

/// A `fill_name` entry: a curated item name where the stock name is missing or bad.
/// - stock lacks the key: replaces the value a generator added (`no-data` when none did);
/// - stock holds a placeholder (`model::is_placeholder_name`): `set` on that line;
/// - stock holds a real name: `not-needed` (the game names it; stock wins).
fn eval_fill(
    l: &LocEntry,
    stock: &StockIni,
    snap: &dyn Snapshot,
    data_states: &BTreeMap<&str, EntryState>,
) -> (EntryState, String, Planned) {
    let value = l.value.clone().unwrap_or_default();
    let (target, current) = match stock.find(&l.key) {
        Ok(line) => {
            let sv = stock.value_at(line).unwrap_or_default();
            if !crate::model::is_placeholder_name(Some(sv.trim())) {
                return (
                    EntryState::NotNeeded,
                    format!("{} has a real name in stock: the game names it now", l.key),
                    None,
                );
            }
            (LocTarget::Line(line), snap.final_value(line))
        }
        Err(crate::ini::IniError::UnknownKey(_)) => {
            let Some(current) = snap.added_value(&l.key) else {
                if let Some(out) = required(l, data_states) {
                    return out;
                }
                return (
                    EntryState::NoData,
                    format!(
                        "no generator added {} (Fix missing item names off, or no item uses it)",
                        l.key
                    ),
                    None,
                );
            };
            (LocTarget::Added(fold_key(&l.key)), current)
        }
        Err(e) => return (EntryState::Missing, e.to_string(), None),
    };
    if let Some(out) = required(l, data_states) {
        return out;
    }
    if current == value {
        return (EntryState::NotNeeded, String::new(), None);
    }
    (
        EntryState::Applies,
        String::new(),
        Some((target, value, Op::Set, Vec::new())),
    )
}

/// The names the generators read as curated (tier 1 of the name chain, spec missing-names):
/// the `fill_name` values of every enabled, in-range patch, by folded key. An entry that is
/// not the single writer of its key in the highest rank that writes it, whose `requires`
/// does not apply, or whose value the added-key rules refuse is left out, so the generators
/// never lean on a name merge would drop. Whether stock still lacks a real name is the
/// resolver's check, not this one.
pub fn curated_names(
    set: &PatchSet,
    gd: &GameData,
    build: Option<&BuildInfo>,
) -> HashMap<String, String> {
    // Per folded key: the highest rank that writes it, and how many writers it has there.
    let mut top: HashMap<String, (u32, usize)> = HashMap::new();
    let active = || {
        set.patches
            .iter()
            .filter(|p| p.enabled && in_range(&p.file.builds, build).0)
    };
    for p in active() {
        for l in &p.file.loc {
            let t = top.entry(fold_key(&l.key)).or_insert((p.rank, 0));
            if p.rank > t.0 {
                *t = (p.rank, 0);
            }
            if p.rank == t.0 {
                t.1 += 1;
            }
        }
    }
    let mut out = HashMap::new();
    for p in active() {
        for l in p.file.loc.iter().filter(|l| l.fill_name) {
            let folded = fold_key(&l.key);
            if top.get(&folded) != Some(&(p.rank, 1)) {
                continue;
            }
            if let Some(r) = &l.requires {
                let Some(d) = p.file.data.iter().find(|d| &d.id == r) else {
                    continue;
                };
                if data_state(gd, d).0 != EntryState::Applies {
                    continue;
                }
            }
            let Some(v) = &l.value else { continue };
            if crate::enhance::check::check_added(v).is_ok() {
                out.insert(folded, v.clone());
            }
        }
    }
    out
}

/// Item names the built-in patches give, as the blueprint catalog should read them: a
/// `fill_name` entry where stock has no real name, and a `set` entry on an `item_Name` key
/// whose stock value still matches its `expect_sha256` (a swapped name CIG has not fixed).
/// Keys folded. Only built-in patches, never a repo's copy: the catalog names blueprints the
/// same for everyone, so a fix to an item name that owned blueprints are matched by also
/// ships in the next app release.
pub fn builtin_item_names(stock: &StockIni) -> HashMap<String, String> {
    static PARSED: std::sync::OnceLock<Vec<PatchFile>> = std::sync::OnceLock::new();
    let files = PARSED.get_or_init(|| {
        BUILTIN
            .iter()
            .filter_map(|(n, t)| parse_patch(n, t).ok())
            .collect()
    });
    let mut out = HashMap::new();
    for l in files.iter().flat_map(|f| &f.loc) {
        if l.op != LocOp::Set || l.requires.is_some() {
            continue;
        }
        let Some(v) = &l.value else { continue };
        let key = l.key.split(',').next().unwrap_or(&l.key);
        let stock_value = stock.value(key).map(str::trim);
        let applies = if l.fill_name {
            crate::enhance::stock_name(stock, Some(key)).is_none()
        } else {
            key.to_ascii_lowercase().starts_with("item_name")
                && l.expect_sha256.as_deref().is_some_and(|want| {
                    stock.value(key).is_some_and(|sv| {
                        want.eq_ignore_ascii_case(&fsutil::sha256_hex(sv.as_bytes()))
                    })
                })
        };
        if applies && stock_value != Some(v.as_str()) {
            out.insert(fold_key(key), v.clone());
        }
    }
    out
}

/// The data entry a loc entry `requires` has no data to judge: the loc entry is `no-data`
/// whatever else writes its key.
fn requires_no_data(l: &LocEntry, data_states: &BTreeMap<&str, EntryState>) -> bool {
    l.requires
        .as_ref()
        .is_some_and(|r| data_states.get(r.as_str()) == Some(&EntryState::NoData))
}

/// Stock has a line for `key` (folded: case, `@` and a flag suffix such as `,P` do not
/// matter; a key on two lines counts too).
fn in_stock(stock: &StockIni, key: &str) -> bool {
    !matches!(stock.find(key), Err(crate::ini::IniError::UnknownKey(_)))
}

/// An `add` entry: a key the stock file lacks.
/// - stock has the key (any value, even empty): `not-needed`, stock wins;
/// - a generator added the key: the entry replaces that value (loc patches sit above
///   generators), `not-needed` when it is the same;
/// - nobody has it: the key is added after the stock lines.
fn eval_add(l: &LocEntry, stock: &StockIni, snap: &dyn Snapshot) -> (EntryState, String, Planned) {
    if in_stock(stock, &l.key) {
        return (
            EntryState::NotNeeded,
            format!("{} is in stock: the game has this text now", l.key),
            None,
        );
    }
    let value = l.value.clone().unwrap_or_default();
    let key = l.key.strip_prefix('@').unwrap_or(&l.key);
    let target = match snap.added_value(key) {
        Some(current) if current == value => {
            return (EntryState::NotNeeded, String::new(), None);
        }
        Some(_) => LocTarget::Added(fold_key(key)),
        None => LocTarget::New(key.to_string()),
    };
    (
        EntryState::Applies,
        String::new(),
        Some((target, value, Op::Set, Vec::new())),
    )
}

/// One loc entry evaluated alone; [`run`] then applies the order between writers of a key.
fn eval_loc(
    l: &LocEntry,
    stock: &StockIni,
    snap: &dyn Snapshot,
    data_states: &BTreeMap<&str, EntryState>,
) -> (EntryState, String, Planned) {
    if requires_no_data(l, data_states) {
        let r = l.requires.as_deref().unwrap_or_default();
        return (EntryState::NoData, format!("{r} has no data"), None);
    }
    if l.op == LocOp::Add {
        return eval_add(l, stock, snap);
    }
    if l.fill_name {
        return eval_fill(l, stock, snap, data_states);
    }
    let line = match stock.find(&l.key) {
        Ok(line) => line,
        Err(crate::ini::IniError::UnknownKey(_)) if l.optional => {
            return (
                EntryState::NotNeeded,
                format!("{} is not in this build", l.key),
                None,
            );
        }
        Err(e) => return (EntryState::Missing, e.to_string(), None),
    };
    let stock_value = stock.value_at(line).unwrap_or_default();
    if let Some(out) = required(l, data_states) {
        return out;
    }
    let value = l.value.clone().unwrap_or_default();
    let not_needed = match l.op {
        LocOp::Set => stock_value == value,
        LocOp::Replace => {
            let find = l.find.as_deref().unwrap_or_default();
            !stock_value.contains(find) && stock_value.contains(value.as_str())
        }
        LocOp::Append => stock_value.ends_with(value.as_str()),
        LocOp::Prepend => stock_value.starts_with(value.as_str()),
        // Handled by `eval_add` above.
        LocOp::AppendFrom | LocOp::Add => false,
    };
    if not_needed {
        return (EntryState::NotNeeded, String::new(), None);
    }
    if let Some(want) = &l.expect_sha256
        && !want.is_empty()
        && !want.eq_ignore_ascii_case(&fsutil::sha256_hex(stock_value.as_bytes()))
    {
        return (
            EntryState::TargetChanged,
            "stock value no longer matches expect_sha256".into(),
            None,
        );
    }
    let base = snap.final_value(line);
    let planned = match l.op {
        LocOp::Set | LocOp::Add => (value.clone(), Op::Set, Vec::new()),
        LocOp::Append => (format!("{base}{value}"), Op::Append, vec![value]),
        LocOp::Prepend => (format!("{value}{base}"), Op::Prepend, vec![value]),
        LocOp::Replace => {
            let find = l.find.as_deref().unwrap_or_default();
            if base.matches(find).count() != 1 {
                return (
                    EntryState::TargetChanged,
                    "find text does not occur exactly once".into(),
                    None,
                );
            }
            (base.replacen(find, &value, 1), Op::Replace, Vec::new())
        }
        LocOp::AppendFrom => {
            let from = l.from.as_deref().unwrap_or_default();
            let from_line = match stock.find(from) {
                Ok(f) => f,
                Err(e) => return (EntryState::Missing, e.to_string(), None),
            };
            let part = match l.from_part {
                FromPart::Generated => snap.generated_part(from_line),
                FromPart::Stock => stock.value_at(from_line).unwrap_or_default().to_string(),
                FromPart::Final => snap.final_value(from_line),
            };
            if part.is_empty() {
                return (EntryState::NothingToAdd, String::new(), None);
            }
            let added = format!("{}{part}", l.separator);
            (
                format!("{base}{added}"),
                Op::AppendFrom {
                    borrows_stock: l.from_part != FromPart::Generated,
                },
                vec![added],
            )
        }
    };
    (
        EntryState::Applies,
        String::new(),
        Some((LocTarget::Line(line), planned.0, planned.1, planned.2)),
    )
}

/// Summarise entry outcomes per patch.
pub fn summarise(set: &PatchSet, outcomes: &[EntryOutcome]) -> Vec<PatchOutcome> {
    set.patches
        .iter()
        .map(|p| {
            let states: Vec<EntryState> = outcomes
                .iter()
                .filter(|o| o.patch == p.qid)
                .map(|o| o.state)
                .collect();
            let state = if states.contains(&EntryState::Applies) {
                "applies".to_string()
            } else if !states.is_empty() && states.iter().all(|s| *s == EntryState::NotNeeded) {
                "retired".to_string()
            } else if let Some(w) = states.iter().find(|s| s.warns()) {
                state_name(*w)
            } else {
                states
                    .first()
                    .map(|s| state_name(*s))
                    .unwrap_or_else(|| "empty".into())
            };
            PatchOutcome {
                id: p.qid.clone(),
                state,
            }
        })
        .collect()
}

fn state_name(s: EntryState) -> String {
    serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Location of a user patch by id, for display.
pub fn user_patch_path(dirs: &AppDirs, id: &str) -> PathBuf {
    dirs.user_patches().join(format!("{id}.patch.toml"))
}

/// Does `path` look like a patch file name (either suffix, [`PATCH_SUFFIXES`])?
pub fn is_patch_file(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| patch_stem(&n.to_string_lossy()).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Snap {
        stock: StockIni,
        generated: BTreeMap<usize, String>,
        /// Keys a generator added, by folded key.
        added: BTreeMap<String, String>,
    }
    impl Snapshot for Snap {
        fn stock(&self) -> &StockIni {
            &self.stock
        }
        fn generated_part(&self, line: usize) -> String {
            self.generated.get(&line).cloned().unwrap_or_default()
        }
        fn final_value(&self, line: usize) -> String {
            format!(
                "{}{}",
                self.stock.value_at(line).unwrap_or_default(),
                self.generated_part(line)
            )
        }
        fn added_value(&self, key: &str) -> Option<String> {
            self.added.get(&fold_key(key)).cloned()
        }
    }

    fn snap() -> Snap {
        let stock = StockIni::parse(
            b"\xEF\xBB\xBFp2m1_desc=Filler one\r\np2m4_desc=Filler four\r\nname_a=Old Name\r\nfmt=%i dmg\r\n"
                .to_vec(),
        );
        let mut generated = BTreeMap::new();
        generated.insert(1, "\\n\\nGEN BODY".to_string());
        Snap {
            stock,
            generated,
            added: BTreeMap::new(),
        }
    }

    fn set_of(texts: &[&str]) -> PatchSet {
        let mut set = PatchSet::default();
        for t in texts {
            let file = parse_patch("x", t).unwrap();
            set.patches.push(LoadedPatch::local(
                file,
                PatchOrigin::Builtin,
                fsutil::sha256_hex(t.as_bytes()),
                true,
            ));
        }
        set
    }

    const HDR: &str = "schema = 1\ntitle = \"t\"\n";

    /// Two options in one patch: the short names on by default, the mark off. Entries of
    /// an off option are `disabled` and write nothing; switching it on writes it.
    const OPTIONS: &str = "schema = 2\ntitle = \"t\"\nid = \"cave\"\n\
        [[options]]\nid = \"short\"\ntitle = \"Short names\"\n\
        [[options]]\nid = \"mark\"\ntitle = \"Mark\"\ndefault = false\n\
        [[loc]]\nid = \"always\"\nkey = \"p2m1_desc\"\nop = \"set\"\nvalue = \"A\"\n\
        [[loc]]\nid = \"s\"\noption = \"short\"\nkey = \"p2m4_desc\"\nop = \"set\"\nvalue = \"S\"\n\
        [[loc]]\nid = \"m\"\noption = \"mark\"\nkey = \"name_a\"\nop = \"set\"\nvalue = \"!! Old Name !!\"\n";

    #[test]
    fn options_switch_their_entries() {
        let s = snap();
        let mut set = set_of(&[OPTIONS]);
        let states = |set: &PatchSet| {
            let (edits, outcomes, _) = run(set, &GameData::default(), &s, None);
            let o: Vec<(String, EntryState)> =
                outcomes.into_iter().map(|o| (o.entry, o.state)).collect();
            let e: Vec<String> = edits.into_iter().map(|e| e.value).collect();
            (o, e)
        };
        let (o, e) = states(&set);
        assert_eq!(
            o,
            [
                ("loc:always".to_string(), EntryState::Applies),
                ("loc:s".to_string(), EntryState::Applies),
                ("loc:m".to_string(), EntryState::Disabled),
            ]
        );
        assert_eq!(e, ["A", "S"]);
        let before = set.hash();
        // The profile turns the mark on and the short names off.
        set.patches[0].options_on = Some(["mark".to_string()].into());
        let (o, e) = states(&set);
        assert_eq!(o[1].1, EntryState::Disabled);
        assert_eq!(o[2].1, EntryState::Applies);
        assert_eq!(e, ["A", "!! Old Name !!"]);
        assert_ne!(set.hash(), before, "an option switch needs a re-apply");
        // The patch off: every entry off, whatever the options say.
        set.patches[0].enabled = false;
        let (o, e) = states(&set);
        assert!(o.iter().all(|x| x.1 == EntryState::Disabled) && e.is_empty());
    }

    #[test]
    fn options_and_min_app_need_schema_2_and_known_options() {
        let bad = |t: &str| parse_patch("x", t).unwrap_err();
        assert!(bad(&OPTIONS.replace("schema = 2", "schema = 1")).contains("schema = 2"));
        assert!(
            bad(&OPTIONS.replace("option = \"mark\"", "option = \"nope\"")).contains("\"nope\"")
        );
        assert!(
            bad(&OPTIONS.replace("id = \"mark\"\ntitle", "id = \"short\"\ntitle"))
                .contains("used twice")
        );
        assert!(
            bad(&OPTIONS.replace("id = \"short\"\ntitle", "id = \"a b\"\ntitle"))
                .contains("option id")
        );
        // A file for a newer app says so, before its unknown fields fail it.
        let newer = "schema = 9\ntitle = \"t\"\nid = \"n\"\nmin_app = \"99.0.0\"\nfuture = 1\n";
        let e = bad(newer);
        assert!(e.starts_with(NEEDS_APP) && e.contains("99.0.0"), "{e}");
        assert!(PatchFileError::new("n.patch2.toml", e).newer_app);
        assert!(!PatchFileError::new("x", "bad").newer_app);
        assert!(
            bad("schema = 2\ntitle = \"t\"\nid = \"n\"\nmin_app = \"soon\"\n").contains("min_app")
        );
        // This app reads a file for itself or older.
        let mine = format!(
            "schema = 2\ntitle = \"t\"\nid = \"n\"\nmin_app = \"{}\"\n",
            env!("CARGO_PKG_VERSION")
        );
        assert!(parse_patch("n.patch2.toml", &mine).is_ok());
        assert!(app_at_least("1.0") && !app_at_least("99.1"));
        // The second suffix names the file the same way.
        assert_eq!(patch_stem("cave.patch2.toml"), Some("cave"));
        assert_eq!(patch_stem("cave.patch.toml"), Some("cave"));
        assert_eq!(patch_stem("cave.toml"), None);
        assert!(
            parse_patch("other.patch2.toml", OPTIONS)
                .unwrap_err()
                .contains("does not match")
        );
        assert!(is_patch_file(Path::new("/x/cave.patch2.toml")));
    }

    #[test]
    fn rejects_bad_files() {
        assert!(
            parse_patch("a.patch.toml", &format!("{HDR}id = \"b\"\n")).is_err(),
            "name mismatch"
        );
        assert!(parse_patch("x", &format!("{HDR}id = \"a\"\nunknown = 1\n")).is_err());
        assert!(
            parse_patch(
                "x",
                &format!(
                    "{HDR}id = \"a\"\n[[loc]]\nkey = \"k\"\nop = \"append_from\"\nfrom = \"j\"\n"
                )
            )
            .is_err(),
            "append_from needs a guard"
        );
        assert!(
            parse_patch(
                "x",
                &format!("{HDR}id = \"a\"\n[[data]]\nid = \"d\"\nrecord = \"r\"\nfield = \"speed\"\nexpect = \"\"\nset = \"\"\n")
            )
            .is_err(),
            "fields are limited to the documented set"
        );
    }

    #[test]
    fn loc_ops_and_states() {
        let s = snap();
        let sha = fsutil::sha256_hex(b"Filler one");
        let set = set_of(&[
            &format!(
                "{HDR}id = \"a\"\n[[loc]]\nkey = \"P2M1_DESC\"\nop = \"append_from\"\nfrom = \"p2m4_desc\"\nseparator = \"\\\\n\\\\nALSO P2M4\"\nexpect_sha256 = \"{sha}\"\n"
            ),
            &format!(
                "{HDR}id = \"b\"\n[[loc]]\nkey = \"name_a\"\nop = \"replace\"\nfind = \"Old\"\nvalue = \"New\"\n"
            ),
            &format!("{HDR}id = \"c\"\n[[loc]]\nkey = \"name_x\"\nop = \"set\"\nvalue = \"v\"\n"),
            &format!(
                "{HDR}id = \"d\"\nbuilds = {{ game_min = \"5.0\" }}\n[[loc]]\nkey = \"fmt\"\nop = \"set\"\nvalue = \"v\"\n"
            ),
        ]);
        let build = BuildInfo::from_json(
            br#"{"Data":{"Branch":"sc-alpha-4.10.0","RequestedP4ChangeNum":"1"}}"#,
        )
        .unwrap();
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, Some(&build));
        let st: Vec<_> = outcomes
            .iter()
            .map(|o| (o.patch.as_str(), o.state))
            .collect();
        assert_eq!(
            st,
            vec![
                ("a", EntryState::Applies),
                ("b", EntryState::Applies),
                ("c", EntryState::Missing),
                ("d", EntryState::OutOfRange)
            ]
        );
        assert_eq!(edits[0].value, "Filler one\\n\\nALSO P2M4\\n\\nGEN BODY");
        assert_eq!(
            edits[0].op,
            Op::AppendFrom {
                borrows_stock: false
            }
        );
        assert_eq!(edits[1].value, "New Name");
    }

    #[test]
    fn not_needed_target_changed_conflict_nothing_to_add() {
        let s = snap();
        let set = set_of(&[
            &format!(
                "{HDR}id = \"a\"\n[[loc]]\nkey = \"name_a\"\nop = \"replace\"\nfind = \"Bad\"\nvalue = \"Old\"\n"
            ),
            &format!(
                "{HDR}id = \"b\"\n[[loc]]\nkey = \"name_a\"\nop = \"append\"\nvalue = \" Name\"\n"
            ),
            &format!(
                "{HDR}id = \"c\"\n[[loc]]\nkey = \"p2m4_desc\"\nop = \"set\"\nvalue = \"x\"\nexpect_sha256 = \"00\"\n"
            ),
            &format!("{HDR}id = \"d\"\n[[loc]]\nkey = \"fmt\"\nop = \"set\"\nvalue = \"%i dmg\"\n"),
            &format!(
                "{HDR}id = \"e\"\n[[loc]]\nkey = \"p2m1_desc\"\nop = \"append_from\"\nfrom = \"p2m1_desc\"\nexpect_sha256 = \"\"\n"
            ),
        ]);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        let st: Vec<_> = outcomes.iter().map(|o| o.state).collect();
        assert_eq!(
            st,
            vec![
                EntryState::Conflict,
                EntryState::Conflict,
                EntryState::TargetChanged,
                EntryState::NotNeeded,
                EntryState::NothingToAdd
            ]
        );
        assert!(edits.is_empty());
        let sum = summarise(&set, &outcomes);
        assert_eq!(sum[3].state, "retired");
    }

    #[test]
    fn requires_follows_the_data_entry() {
        let s = snap();
        let set = set_of(&[&format!(
            "{HDR}id = \"a\"\n[[data]]\nid = \"own\"\nrecord = \"r\"\nfield = \"description_key\"\nexpect = \"p2m1_desc\"\nset = \"p2m4_desc\"\n[[loc]]\nkey = \"p2m1_desc\"\nop = \"append_from\"\nfrom = \"p2m4_desc\"\nrequires = \"own\"\n"
        )]);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        // A source without records (a dump, a test stock file): nothing to judge, no warning.
        assert_eq!(outcomes[0].state, EntryState::NoData);
        assert_eq!(outcomes[1].state, EntryState::NoData);
        assert!(!outcomes[0].state.warns());
        assert!(edits.is_empty());
        // Records exist but not this one: missing, and so is the loc entry.
        let mut gd = GameData::default();
        gd.ships.push(crate::model::Ship::default());
        let (_, outcomes, _) = run(&set, &gd, &s, None);
        assert_eq!(outcomes[0].state, EntryState::Missing);
        assert_eq!(outcomes[1].state, EntryState::Missing);
    }

    #[test]
    fn fill_name_entries_replace_an_added_value_and_retire_in_stock() {
        let mut s = snap();
        s.added
            .insert(fold_key("item_Name_gun_01"), "Gun 01".to_string());
        s.added
            .insert(fold_key("item_Name_same"), "Same Name".to_string());
        let entry = |id: &str, key: &str, value: &str| {
            format!(
                "{HDR}id = \"{id}\"\n[[loc]]\nkey = \"{key}\"\nop = \"set\"\nvalue = \"{value}\"\nfill_name = true\n"
            )
        };
        let set = set_of(&[
            // Added by a generator: replaced (key case does not matter).
            &entry("a", "ITEM_NAME_GUN_01", "Real Gun"),
            // In stock now (the game names it): retired, stock wins.
            &entry("b", "name_a", "Mine"),
            // Neither in stock nor added (the category is off): nothing to judge.
            &entry("c", "item_Name_other", "Other"),
            // Already what we would write.
            &entry("d", "item_Name_same", "Same Name"),
        ]);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        let st: Vec<_> = outcomes.iter().map(|o| o.state).collect();
        assert_eq!(
            st,
            vec![
                EntryState::Applies,
                EntryState::NotNeeded,
                EntryState::NoData,
                EntryState::NotNeeded
            ]
        );
        assert!(st.iter().all(|s| !s.warns()));
        assert_eq!(edits.len(), 1);
        assert_eq!(
            edits[0].target,
            LocTarget::Added(fold_key("item_Name_gun_01"))
        );
        assert_eq!(
            (edits[0].value.as_str(), edits[0].op),
            ("Real Gun", Op::Set)
        );
        // Without the flag a set on a key stock lacks is still `missing`.
        let plain = set_of(&[&format!(
            "{HDR}id = \"e\"\n[[loc]]\nkey = \"item_Name_gun_01\"\nop = \"set\"\nvalue = \"x\"\n"
        )]);
        let (edits, outcomes, _) = run(&plain, &GameData::default(), &s, None);
        assert_eq!(outcomes[0].state, EntryState::Missing);
        assert!(edits.is_empty());
        // Two entries on one added key: a conflict, like on a stock key.
        let two = set_of(&[
            &entry("f", "item_Name_gun_01", "A"),
            &entry("g", "item_name_gun_01", "B"),
        ]);
        let (edits, outcomes, _) = run(&two, &GameData::default(), &s, None);
        assert!(outcomes.iter().all(|o| o.state == EntryState::Conflict));
        assert!(edits.is_empty());
    }

    /// A curated name on a stock key whose value is a placeholder sets that line; on a real
    /// stock name it is not needed.
    #[test]
    fn fill_name_sets_a_placeholder_stock_line() {
        let stock = StockIni::parse(
            b"\xEF\xBB\xBFitem_Name_boots=Placeholder - CBD Boots\r\nitem_Name_real=Real\r\n"
                .to_vec(),
        );
        let mut generated = BTreeMap::new();
        // What missing-names renamed the placeholder line to.
        generated.insert(0, "CBD Boots".to_string());
        let s = Snap {
            stock,
            generated,
            added: BTreeMap::new(),
        };
        let entry = |id: &str, key: &str, value: &str| {
            format!(
                "{HDR}id = \"{id}\"\n[[loc]]\nkey = \"{key}\"\nop = \"set\"\nvalue = \"{value}\"\nfill_name = true\n"
            )
        };
        let set = set_of(&[
            &entry("a", "item_Name_boots", "Curated Boots"),
            &entry("b", "item_Name_real", "Mine"),
        ]);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        assert_eq!(outcomes[0].state, EntryState::Applies);
        assert_eq!(outcomes[1].state, EntryState::NotNeeded);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].target, LocTarget::Line(0));
        assert_eq!(edits[0].value, "Curated Boots");
    }

    #[test]
    fn curated_names_are_the_active_fill_name_values() {
        let entry = |id: &str, key: &str, value: &str, extra: &str| {
            format!(
                "{HDR}id = \"{id}\"\n{extra}[[loc]]\nkey = \"{key}\"\nop = \"set\"\nvalue = \"{value}\"\nfill_name = true\n"
            )
        };
        let mut set = set_of(&[
            &entry("a", "item_Name_A", "Name A", ""),
            &entry("b", "item_Name_b", "Name B", ""),
            // Out of range on 4.10.
            &entry(
                "c",
                "item_Name_c",
                "Name C",
                "builds = { game_min = \"5.0\" }\n",
            ),
            // Two writers: a conflict, neither counts.
            &entry("d", "item_Name_d", "D1", ""),
            &entry("e", "item_Name_d", "D2", ""),
            // A value merge would drop.
            &entry("f", "item_Name_f", "[PLACEHOLDER]", ""),
            // Not a fill_name entry.
            &format!("{HDR}id = \"g\"\n[[loc]]\nkey = \"name_a\"\nop = \"set\"\nvalue = \"x\"\n"),
        ]);
        set.patches[1].enabled = false; // switched off per channel
        let build = BuildInfo::from_json(
            br#"{"Data":{"Branch":"sc-alpha-4.10.0","RequestedP4ChangeNum":"1"}}"#,
        )
        .unwrap();
        let got = curated_names(&set, &GameData::default(), Some(&build));
        let want: HashMap<String, String> = [(fold_key("item_Name_a"), "Name A".to_string())]
            .into_iter()
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn fill_name_is_set_only_and_unguarded() {
        for (extra, why) in [
            ("op = \"append\"\nvalue = \"x\"\n", "set only"),
            (
                "op = \"set\"\nvalue = \"x\"\nexpect_sha256 = \"00\"\n",
                "no stock value to hash",
            ),
            (
                "op = \"set\"\nvalue = \"x\"\noptional = true\n",
                "not optional",
            ),
        ] {
            let text = format!("{HDR}id = \"a\"\n[[loc]]\nkey = \"k\"\nfill_name = true\n{extra}");
            assert!(parse_patch("x", &text).is_err(), "{why}");
        }
    }

    #[test]
    fn builtin_patches_parse() {
        for (name, text) in BUILTIN {
            let p = parse_patch(name, text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!p.data.is_empty() || !p.loc.is_empty(), "{name}");
            // A loc-only patch guards every entry by the stock text it was written for, or
            // (an added key) by stock lacking the key.
            if p.data.is_empty() {
                for l in &p.loc {
                    assert!(
                        l.expect_sha256.is_some() || l.fill_name || l.op == LocOp::Add,
                        "{name}: {:?}",
                        l.id
                    );
                }
            }
        }
    }

    /// The curated names: every entry names an added key, carries its source and applies only
    /// while stock lacks the key.
    #[test]
    fn missing_names_pack_names_fill_names_only() {
        let (name, text) = BUILTIN
            .iter()
            .find(|(n, _)| *n == "missing-names.patch.toml")
            .unwrap();
        let file = parse_patch(name, text).unwrap();
        assert!(!file.loc.is_empty() && file.data.is_empty());
        for l in &file.loc {
            assert!(l.fill_name && l.op == LocOp::Set, "{:?}", l.id);
        }
        // Each entry is preceded by a `# Source: https://...` comment.
        let blocks: Vec<&str> = text.split("[[loc]]").skip(1).collect();
        let heads: Vec<&str> = text.split("[[loc]]").collect();
        assert_eq!(blocks.len(), file.loc.len());
        for (i, head) in heads.iter().take(blocks.len()).enumerate() {
            let last = head
                .trim_end()
                .lines()
                .rev()
                .take_while(|l| l.starts_with('#'));
            assert!(
                last.into_iter()
                    .any(|l| l.starts_with("# Source: https://")),
                "entry {i} ({:?}) has no source comment",
                file.loc[i].id
            );
        }
        let set = PatchSet {
            patches: vec![LoadedPatch::local(
                file.clone(),
                PatchOrigin::Builtin,
                fsutil::sha256_hex(text.as_bytes()),
                true,
            )],
            errors: Vec::new(),
        };
        let first = &file.loc[0];
        let mut s = Snap {
            stock: StockIni::parse(b"\xEF\xBB\xBFother=x\r\n".to_vec()),
            generated: BTreeMap::new(),
            added: BTreeMap::new(),
        };
        s.added
            .insert(fold_key(&first.key), "Readable Fallback".to_string());
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        assert_eq!(outcomes[0].state, EntryState::Applies);
        assert!(outcomes[1..].iter().all(|o| o.state == EntryState::NoData));
        assert_eq!(edits.len(), 1);
        assert_eq!(Some(&edits[0].value), first.value.as_ref());
        // CIG ships the key: stock wins.
        s.stock = StockIni::parse(format!("\u{feff}{}=CIG Name\r\n", first.key).into_bytes());
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        assert_eq!(outcomes[0].state, EntryState::NotNeeded);
        assert!(edits.is_empty());
    }

    /// The quest-items pack against a stock file holding the LIVE texts it was written for,
    /// then against one where CIG changed a text.
    #[test]
    fn quest_items_pack_applies_and_skips_changed_text() {
        let (name, text) = BUILTIN
            .iter()
            .find(|(n, _)| *n == "quest-items.patch.toml")
            .unwrap();
        let file = parse_patch(name, text).unwrap();
        assert!(
            file.loc
                .iter()
                .all(|l| !l.key.to_ascii_uppercase().starts_with("LOC_"))
        );
        let set = PatchSet {
            patches: vec![LoadedPatch::local(
                file,
                PatchOrigin::Builtin,
                fsutil::sha256_hex(text.as_bytes()),
                true,
            )],
            errors: Vec::new(),
        };
        let live = "Kaboos_AccessItem_desc=This access card allows for bypassing airlock emergency protocols to gain entry to QV stations.\r\nKaboos_DecryptioKeycard1=Decryption Key\r\nKaboos_DecryptioKeycard1_desc=This single-use decryption key is required to access encrypted data files.\r\nKaboos_DecryptionKeycard2_desc=This passcode disk stores a unique multi-phase security identifier used to access locked areas.\r\n";
        let snap_of = |text: &str| Snap {
            stock: StockIni::parse(format!("\u{feff}{text}").into_bytes()),
            generated: BTreeMap::new(),
            added: BTreeMap::new(),
        };
        let s = snap_of(live);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        assert!(
            outcomes.iter().all(|o| o.state == EntryState::Applies),
            "{outcomes:?}"
        );
        assert_eq!(edits.len(), 4);
        let by_key = |k: &str| {
            let line = s.stock.find(k).unwrap();
            edits
                .iter()
                .find(|e| e.target == LocTarget::Line(line))
                .unwrap()
                .value
                .clone()
        };
        assert_eq!(by_key("Kaboos_DecryptioKeycard1"), "Decryption Key (QV)");
        let key = by_key("Kaboos_DecryptioKeycard1_desc");
        assert!(key.starts_with("This single-use decryption key"), "{key}");
        assert!(key.contains("you only need to use one"), "{key}");
        let disk = by_key("Kaboos_DecryptionKeycard2_desc");
        assert!(disk.contains("In Vanduul-Tech Smugglers (Nyx):"), "{disk}");
        assert!(
            disk.contains("in any order") && !disk.contains("in order"),
            "{disk}"
        );
        assert!(!disk.contains("(QV)"));

        // CIG rewrites one description: that entry is skipped, the others still apply.
        let changed = live.replace("required to access", "needed for");
        let (edits, outcomes, _) = run(&set, &GameData::default(), &snap_of(&changed), None);
        let state = |id: &str| {
            outcomes
                .iter()
                .find(|o| o.entry == format!("loc:{id}"))
                .unwrap()
                .state
        };
        assert_eq!(state("decryption-key-desc"), EntryState::TargetChanged);
        assert_eq!(state("decryption-key-name"), EntryState::Applies);
        assert_eq!(edits.len(), 3);

        // A build without the mission: nothing to hint, and no warning.
        let (edits, outcomes, _) = run(&set, &GameData::default(), &snap_of("other=x\r\n"), None);
        assert!(edits.is_empty());
        assert!(
            outcomes
                .iter()
                .all(|o| o.state == EntryState::NotNeeded && !o.state.warns()),
            "{outcomes:?}"
        );
    }

    fn contract(generator: &str, debug: &str, desc: &str) -> crate::model::Contract {
        crate::model::Contract {
            generator: generator.into(),
            debug_name: debug.into(),
            description_key: Some(format!("@{desc}")),
            ..Default::default()
        }
    }

    #[test]
    fn data_entry_on_a_contract_applies_then_is_not_needed() {
        let s = snap();
        let set = set_of(&[&format!(
            "{HDR}id = \"a\"\n[[data]]\nid = \"own\"\nrecord = \"Gen\"\ncontract = \"P2M4\"\nfield = \"description_key\"\nexpect = \"p2m1_desc\"\nset = \"p2m4_desc\"\n[[loc]]\nkey = \"p2m1_desc\"\nop = \"append_from\"\nfrom = \"p2m4_desc\"\nseparator = \"\\\\n--\"\nrequires = \"own\"\n"
        )]);
        let mut gd = GameData::default();
        gd.contracts.push(contract("Gen", "P2M1", "p2m1_desc"));
        gd.contracts.push(contract("Gen", "P2M4", "p2m1_desc"));
        // Same debug name under another generator: not selected.
        gd.contracts.push(contract("Other", "P2M4", "x"));
        let (edits, outcomes, _) = run(&set, &gd, &s, None);
        assert_eq!(outcomes[0].state, EntryState::Applies, "{outcomes:?}");
        assert_eq!(outcomes[1].state, EntryState::Applies, "{outcomes:?}");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "Filler one\\n--\\n\\nGEN BODY");
        let over = data_overlay(&set, &gd, None).unwrap();
        assert_eq!(
            over.contracts[1].description_key.as_deref(),
            Some("@p2m4_desc")
        );
        assert_eq!(
            over.contracts[0].description_key.as_deref(),
            Some("@p2m1_desc")
        );
        assert_eq!(
            gd.contracts[1].description_key.as_deref(),
            Some("@p2m1_desc")
        );
        // CIG fixed it: both entries retire, no overlay.
        let (edits, outcomes, _) = run(&set, &over, &s, None);
        assert_eq!(outcomes[0].state, EntryState::NotNeeded);
        assert_eq!(outcomes[1].state, EntryState::NotNeeded);
        assert!(edits.is_empty());
        assert!(data_overlay(&set, &over, None).is_none());
        // Two matching records: not unique, missing.
        gd.contracts.push(contract("Gen", "P2M4", "p2m1_desc"));
        let (_, outcomes, _) = run(&set, &gd, &s, None);
        assert_eq!(outcomes[0].state, EntryState::Missing);
    }

    #[test]
    fn disabled_and_hash() {
        let mut set = set_of(&[&format!("{HDR}id = \"a\"\n")]);
        let h1 = set.hash();
        set.patches[0].enabled = false;
        assert_ne!(h1, set.hash());
    }

    /// A set without repo patches hashes exactly as before repos existed.
    #[test]
    fn a_set_without_repos_keeps_its_hash() {
        let a = format!("{HDR}id = \"a\"\n");
        let b = format!("{HDR}id = \"b\"\n");
        let mut set = set_of(&[&a, &b]);
        set.patches[1].enabled = false;
        set.errors.push(PatchFileError::new("x.patch.toml", "bad"));
        let old = [
            format!("a:{}:true", fsutil::sha256_hex(a.as_bytes())),
            format!("b:{}:false", fsutil::sha256_hex(b.as_bytes())),
            "error:x.patch.toml:bad".to_string(),
        ];
        let mut parts = old.to_vec();
        parts.sort();
        assert_eq!(set.hash(), fsutil::sha256_hex(parts.join("\n").as_bytes()));
    }

    /// A patch of `rank` with the qid `qid` (a repo patch when it holds a `/`).
    fn ranked(text: &str, rank: u32, qid: &str) -> LoadedPatch {
        let file = parse_patch("x", text).unwrap();
        let origin = match qid.rsplit_once('/') {
            Some((key, _)) => PatchOrigin::Repo {
                key: key.into(),
                commit: "c".repeat(40),
            },
            None if rank == RANK_OWN => PatchOrigin::User {
                path: PathBuf::from("x"),
            },
            None => PatchOrigin::Builtin,
        };
        LoadedPatch {
            qid: qid.into(),
            rank,
            origin,
            ..LoadedPatch::local(
                file,
                PatchOrigin::Builtin,
                fsutil::sha256_hex(text.as_bytes()),
                true,
            )
        }
    }

    fn set_name(id: &str, value: &str, extra: &str) -> String {
        format!(
            "{HDR}id = \"{id}\"\n[[loc]]\nkey = \"name_a\"\nop = \"set\"\nvalue = \"{value}\"\n{extra}"
        )
    }

    fn states(set: &PatchSet, s: &Snap) -> (Vec<LocEdit>, Vec<(String, EntryState, String)>) {
        let (edits, outcomes, _) = run(set, &GameData::default(), s, None);
        let st = outcomes
            .into_iter()
            .map(|o| (o.patch, o.state, o.detail))
            .collect();
        (edits, st)
    }

    #[test]
    fn later_tiers_take_a_key_and_earlier_ones_are_overridden() {
        let s = snap();
        let set = PatchSet {
            patches: vec![
                ranked(&set_name("x", "B", ""), RANK_BUILTIN, "x"),
                ranked(&set_name("x", "O", ""), RANK_OFFICIAL, "official/x"),
                ranked(&set_name("x", "A", ""), RANK_ADDED, "a/b/x"),
                ranked(&set_name("mine", "U", ""), RANK_OWN, "mine"),
            ],
            errors: vec![],
        };
        let (edits, st) = states(&set, &s);
        assert_eq!(edits.len(), 1);
        assert_eq!(
            (edits[0].patch.as_str(), edits[0].value.as_str()),
            ("mine", "U")
        );
        let got: Vec<(&str, EntryState)> = st.iter().map(|(p, s, _)| (p.as_str(), *s)).collect();
        assert_eq!(
            got,
            [
                ("x", EntryState::Overridden),
                ("official/x", EntryState::Overridden),
                ("a/b/x", EntryState::Overridden),
                ("mine", EntryState::Applies),
            ]
        );
        assert!(st[0].2.contains("mine also writes name_a"), "{}", st[0].2);
        assert!(!EntryState::Overridden.warns());
        // Outcomes are per qid: the three patches with id `x` are not merged.
        let outcomes = run(&set, &GameData::default(), &s, None).1;
        let takers: Vec<Option<&str>> = outcomes.iter().map(EntryOutcome::overridden_by).collect();
        assert_eq!(takers, [Some("mine"), Some("mine"), Some("mine"), None]);
        let sum = summarise(&set, &outcomes);
        let ids: Vec<&str> = sum.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["x", "official/x", "a/b/x", "mine"]);
        assert_eq!(sum[1].state, "overridden");
    }

    #[test]
    fn two_writers_in_one_tier_conflict_and_pass_the_key_down() {
        let s = snap();
        let set = PatchSet {
            patches: vec![
                ranked(&set_name("x", "B", ""), RANK_BUILTIN, "x"),
                ranked(&set_name("y", "A1", ""), RANK_ADDED, "a/b/y"),
                ranked(&set_name("z", "A2", ""), RANK_ADDED, "a/b/z"),
            ],
            errors: vec![],
        };
        let (edits, st) = states(&set, &s);
        let got: Vec<EntryState> = st.iter().map(|x| x.1).collect();
        assert_eq!(
            got,
            [
                EntryState::Applies,
                EntryState::Conflict,
                EntryState::Conflict
            ]
        );
        assert_eq!(st[1].2, "another enabled entry also writes name_a");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "B");
    }

    #[test]
    fn a_taker_whose_guard_fails_passes_the_key_and_not_needed_holds_it() {
        let s = snap();
        // Own entry's guard no longer matches: the official fix still applies.
        let set = PatchSet {
            patches: vec![
                ranked(&set_name("x", "B", ""), RANK_BUILTIN, "x"),
                ranked(&set_name("x", "O", ""), RANK_OFFICIAL, "official/x"),
                ranked(
                    &set_name("mine", "U", "expect_sha256 = \"00\"\n"),
                    RANK_OWN,
                    "mine",
                ),
            ],
            errors: vec![],
        };
        let (edits, st) = states(&set, &s);
        let got: Vec<EntryState> = st.iter().map(|x| x.1).collect();
        assert_eq!(
            got,
            [
                EntryState::Overridden,
                EntryState::Applies,
                EntryState::TargetChanged
            ]
        );
        assert!(st[0].2.starts_with("official/x also writes"), "{}", st[0].2);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].patch, "official/x");
        // Own entry already what stock holds: it takes the key, nothing is written.
        let set = PatchSet {
            patches: vec![
                ranked(&set_name("x", "O", ""), RANK_OFFICIAL, "official/x"),
                ranked(&set_name("mine", "Old Name", ""), RANK_OWN, "mine"),
            ],
            errors: vec![],
        };
        let (edits, st) = states(&set, &s);
        assert_eq!(st[0].1, EntryState::Overridden);
        assert_eq!(st[1].1, EntryState::NotNeeded);
        assert!(edits.is_empty());
    }

    #[test]
    fn disabled_and_out_of_range_patches_do_not_compete() {
        let s = snap();
        let mut own = ranked(&set_name("mine", "U", ""), RANK_OWN, "mine");
        own.enabled = false;
        let set = PatchSet {
            patches: vec![
                ranked(&set_name("x", "B", ""), RANK_BUILTIN, "x"),
                ranked(&set_name("x", "O", ""), RANK_OFFICIAL, "official/x"),
                ranked(
                    &set_name("y", "A", "[builds]\ngame_min = \"5.0\"\n"),
                    RANK_ADDED,
                    "a/b/y",
                ),
                own,
            ],
            errors: vec![],
        };
        let build = BuildInfo::from_json(
            br#"{"Data":{"Branch":"sc-alpha-4.10.0","RequestedP4ChangeNum":"1"}}"#,
        )
        .unwrap();
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, Some(&build));
        let got: Vec<EntryState> = outcomes.iter().map(|o| o.state).collect();
        assert_eq!(
            got,
            [
                EntryState::Overridden,
                EntryState::Applies,
                EntryState::OutOfRange,
                EntryState::Disabled
            ]
        );
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "O");
    }

    #[test]
    fn curated_names_follow_the_order() {
        let fill = |id: &str, value: &str| {
            format!(
                "{HDR}id = \"{id}\"\n[[loc]]\nkey = \"item_Name_x\"\nop = \"set\"\nvalue = \"{value}\"\nfill_name = true\n"
            )
        };
        let plain = |id: &str| {
            format!(
                "{HDR}id = \"{id}\"\n[[loc]]\nkey = \"item_name_X\"\nop = \"set\"\nvalue = \"v\"\n"
            )
        };
        let gd = GameData::default();
        let names = |set: &PatchSet| curated_names(set, &gd, None);
        // A later tier writes the key: the built-in name is not offered.
        let mut set = PatchSet {
            patches: vec![
                ranked(&fill("x", "Curated"), RANK_BUILTIN, "x"),
                ranked(&plain("mine"), RANK_OWN, "mine"),
            ],
            errors: vec![],
        };
        assert!(names(&set).is_empty());
        // Switched off, it no longer competes.
        set.patches[1].enabled = false;
        assert_eq!(
            names(&set)
                .get(&fold_key("item_Name_x"))
                .map(String::as_str),
            Some("Curated")
        );
        // Highest tier with one writer and lower writers below: offered.
        let set = PatchSet {
            patches: vec![
                ranked(&plain("y"), RANK_BUILTIN, "y"),
                ranked(&fill("x", "Top"), RANK_OFFICIAL, "x"),
            ],
            errors: vec![],
        };
        assert_eq!(
            names(&set)
                .get(&fold_key("item_Name_x"))
                .map(String::as_str),
            Some("Top")
        );
        // Two writers in the top tier: neither.
        let set = PatchSet {
            patches: vec![
                ranked(&fill("x", "A"), RANK_BUILTIN, "x"),
                ranked(&fill("z", "B"), RANK_BUILTIN, "z"),
            ],
            errors: vec![],
        };
        assert!(names(&set).is_empty());
    }

    #[test]
    fn repo_patch_hash_names_its_commit_and_place() {
        let t = set_name("x", "A", "");
        let set = |r1: u32, r2: u32| PatchSet {
            patches: vec![ranked(&t, r1, "a/b/x"), ranked(&t, r2, "c/d/x")],
            errors: vec![],
        };
        // Reordering the added repos changes the hash.
        assert_ne!(
            set(RANK_ADDED, RANK_ADDED + 1).hash(),
            set(RANK_ADDED + 1, RANK_ADDED).hash()
        );
        // So does a new pin.
        let a = set(RANK_ADDED, RANK_ADDED + 1);
        let mut b = a.clone();
        b.patches[0].origin = PatchOrigin::Repo {
            key: "a/b".into(),
            commit: "d".repeat(40),
        };
        assert_ne!(a.hash(), b.hash());
    }

    /// What status compares: only the patches an apply runs. A repo pin moving with no file
    /// changed, a patch for another build, a switched-off patch or an unreadable file leave the
    /// output as it was, so they leave this hash too; content, order, a switch and an option do
    /// not.
    #[test]
    fn output_hash_follows_only_what_an_apply_runs() {
        let build = BuildInfo::from_json(
            br#"{"Data":{"Branch":"sc-alpha-4.10.0","RequestedP4ChangeNum":"1"}}"#,
        )
        .unwrap();
        let b = Some(&build);
        let base = PatchSet {
            patches: vec![
                ranked(&set_name("x", "A", ""), RANK_BUILTIN, "x"),
                ranked(&set_name("y", "B", ""), RANK_OFFICIAL, "official/y"),
                ranked(
                    &set_name("z", "C", "[builds]\ngame_min = \"5.0\"\n"),
                    RANK_OFFICIAL,
                    "official/z",
                ),
            ],
            errors: vec![],
        };
        let h = base.output_hash(b);
        assert_eq!(
            base.applied_versions(b).keys().collect::<Vec<_>>(),
            ["official/y", "x"]
        );
        // The official pin moved (a commit that changed no file of ours): same text.
        let mut moved = base.clone();
        for p in &mut moved.patches {
            if let PatchOrigin::Repo { commit, .. } = &mut p.origin {
                *commit = "d".repeat(40);
            }
        }
        assert_ne!(moved.hash(), base.hash(), "the full hash names the commit");
        assert_eq!(moved.output_hash(b), h);
        // A patch for 5.0 changed: not run on 4.10.
        let mut other_build = base.clone();
        other_build.patches[2] = ranked(
            &set_name("z", "D", "[builds]\ngame_min = \"5.0\"\n"),
            RANK_OFFICIAL,
            "official/z",
        );
        assert_eq!(other_build.output_hash(b), h);
        // A switched-off patch that changed; a file that does not read.
        let mut off = base.clone();
        off.patches[1].enabled = false;
        let h_off = off.output_hash(b);
        assert_ne!(h_off, h, "switching a patch off changes the text");
        off.patches[1] = ranked(&set_name("y", "E", ""), RANK_OFFICIAL, "official/y");
        off.patches[1].enabled = false;
        off.errors.push(PatchFileError::new("bad.patch.toml", "x"));
        assert_eq!(off.output_hash(b), h_off);
        // Content and order count.
        let mut changed = base.clone();
        changed.patches[0] = ranked(&set_name("x", "Z", ""), RANK_BUILTIN, "x");
        assert_ne!(changed.output_hash(b), h);
        let mut reordered = base.clone();
        reordered.patches[1].rank = RANK_ADDED;
        assert_ne!(reordered.output_hash(b), h);
        // The changes between two records.
        let c = PatchChanges::between(&base.applied_versions(b), &changed.applied_versions(b));
        assert_eq!((c.added, c.changed, c.removed), (0, 1, 0));
        let c = PatchChanges::between(&base.applied_versions(b), &off.applied_versions(b));
        assert_eq!((c.added, c.changed, c.removed), (0, 0, 1));
        assert_eq!(output_hash_of(&base.applied_versions(b)), h);
    }

    #[test]
    fn revision_reads_and_repo_rules() {
        let p = parse_patch("x", &format!("{HDR}id = \"a\"\nrevision = 3\n")).unwrap();
        assert_eq!(p.revision, 3);
        assert!(check_repo_patch(&p).is_ok());
        let data = parse_patch(
            "x",
            &format!("{HDR}id = \"a\"\n[[data]]\nid = \"d\"\nrecord = \"r\"\nfield = \"desc_key\"\nexpect = \"\"\nset = \"\"\n"),
        )
        .unwrap();
        assert_eq!(
            check_repo_patch(&data).unwrap_err(),
            "patches from a repository may change text only"
        );
        let fill = parse_patch(
            "x",
            &format!("{HDR}id = \"a\"\n[[loc]]\nkey = \"k\"\nop = \"set\"\nvalue = \"v\"\nfill_name = true\n"),
        )
        .unwrap();
        assert_eq!(
            check_repo_patch(&fill).unwrap_err(),
            "fill_name is for built-in patches only"
        );
    }

    fn add_entry(id: &str, key: &str, value: &str) -> String {
        format!("{HDR}id = \"{id}\"\n[[loc]]\nkey = \"{key}\"\nop = \"add\"\nvalue = \"{value}\"\n")
    }

    /// A stock file with a `_Title` and `_Prompt` but no `_Desc`, a flagged key and an empty
    /// value.
    fn add_snap() -> Snap {
        Snap {
            stock: StockIni::parse(
                b"\xEF\xBB\xBFnote_Title=Declined\r\nnote_Prompt=Ok\r\nflag_Desc,P=Flagged\r\nempty_Desc=\r\n"
                    .to_vec(),
            ),
            generated: BTreeMap::new(),
            added: BTreeMap::new(),
        }
    }

    #[test]
    fn add_writes_a_key_stock_lacks_and_retires_once_stock_has_it() {
        let s = add_snap();
        let set = set_of(&[
            // Stock lacks it: added (the `@` a reference carries does not matter).
            &add_entry("a", "@note_Desc", "Party launch was declined."),
            // Stock has it as `flag_Desc,P`: not needed, stock wins.
            &add_entry("b", "FLAG_DESC", "Mine"),
            // Stock has it with an empty value: still stock's.
            &add_entry("c", "empty_Desc", "Mine"),
            // Any other op on a key stock lacks is still `missing`.
            &format!(
                "{HDR}id = \"d\"\n[[loc]]\nkey = \"other_Desc\"\nop = \"set\"\nvalue = \"v\"\n"
            ),
        ]);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        let st: Vec<_> = outcomes.iter().map(|o| o.state).collect();
        assert_eq!(
            st,
            vec![
                EntryState::Applies,
                EntryState::NotNeeded,
                EntryState::NotNeeded,
                EntryState::Missing
            ]
        );
        assert!(!st[1].warns() && !st[2].warns());
        assert!(outcomes[1].detail.contains("in stock"), "{outcomes:?}");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].target, LocTarget::New("note_Desc".into()));
        assert_eq!(edits[0].value, "Party launch was declined.");
        let sum = summarise(&set, &outcomes);
        assert_eq!(sum[1].state, "retired");
    }

    #[test]
    fn add_over_a_generated_key_replaces_it() {
        let mut s = add_snap();
        s.added
            .insert(fold_key("gen_Desc"), "Generated".to_string());
        s.added.insert(fold_key("same_Desc"), "Same".to_string());
        let set = set_of(&[
            &add_entry("a", "gen_Desc", "Ours"),
            &add_entry("b", "same_Desc", "Same"),
        ]);
        let (edits, outcomes, _) = run(&set, &GameData::default(), &s, None);
        assert_eq!(outcomes[0].state, EntryState::Applies);
        assert_eq!(outcomes[1].state, EntryState::NotNeeded);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].target, LocTarget::Added(fold_key("gen_Desc")));
    }

    #[test]
    fn add_takes_no_guard_and_a_plain_key_only() {
        for (extra, why) in [
            ("expect_sha256 = \"00\"\n", "no stock value to hash"),
            ("optional = true\n", "absence is the guard"),
            ("fill_name = true\n", "not a curated name"),
            ("find = \"x\"\n", "nothing to find"),
            ("from = \"k\"\n", "no source"),
        ] {
            let text = format!(
                "{HDR}id = \"a\"\n[[loc]]\nkey = \"k\"\nop = \"add\"\nvalue = \"v\"\n{extra}"
            );
            let e = parse_patch("x", &text).unwrap_err();
            assert!(e.contains("add takes no"), "{why}: {e}");
        }
        let requires = format!(
            "{HDR}id = \"a\"\n[[data]]\nid = \"d\"\nrecord = \"r\"\nfield = \"desc_key\"\nexpect = \"\"\nset = \"\"\n[[loc]]\nkey = \"k\"\nop = \"add\"\nvalue = \"v\"\nrequires = \"d\"\n"
        );
        assert!(
            parse_patch("x", &requires)
                .unwrap_err()
                .contains("requires")
        );
        for key in ["k,P", "a b", "", "k=v"] {
            assert!(
                parse_patch("x", &add_entry("a", key, "v")).is_err(),
                "{key:?}"
            );
        }
        assert!(
            parse_patch("x", &add_entry("a", "k", "")).is_err(),
            "empty value"
        );
        let no_value = format!("{HDR}id = \"a\"\n[[loc]]\nkey = \"k\"\nop = \"add\"\n");
        assert!(parse_patch("x", &no_value).is_err(), "needs a value");
    }

    #[test]
    fn repo_rules_allow_add() {
        let p = parse_patch("x", &add_entry("a", "note_Desc", "v")).unwrap();
        assert_eq!(check_repo_patch(&p), Ok(()));
    }

    /// Two tiers on one key: a later `add` takes a key stock lacks; once stock has it, the
    /// `add` is `not-needed` and lets a lower patch edit stock's text.
    #[test]
    fn add_follows_the_order_and_passes_a_stock_key_down() {
        let s = add_snap();
        let set = PatchSet {
            patches: vec![
                ranked(&add_entry("x", "note_Desc", "Builtin"), RANK_BUILTIN, "x"),
                ranked(
                    &add_entry("x", "note_Desc", "Official"),
                    RANK_OFFICIAL,
                    "official/x",
                ),
            ],
            errors: vec![],
        };
        let (edits, st) = states(&set, &s);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "Official");
        assert_eq!(st[0].1, EntryState::Overridden);
        // Same tier: a conflict, nothing written.
        let two = set_of(&[
            &add_entry("a", "note_Desc", "A"),
            &add_entry("b", "NOTE_DESC", "B"),
        ]);
        let (edits, st) = states(&two, &s);
        assert!(edits.is_empty());
        assert!(st.iter().all(|(_, s, _)| *s == EntryState::Conflict));
        // Stock has the key: a lower `set` keeps it.
        let sha = fsutil::sha256_hex(b"Declined");
        let set = PatchSet {
            patches: vec![
                ranked(
                    &format!(
                        "{HDR}id = \"x\"\n[[loc]]\nkey = \"note_Title\"\nop = \"set\"\nvalue = \"Launch declined\"\nexpect_sha256 = \"{sha}\"\n"
                    ),
                    RANK_BUILTIN,
                    "x",
                ),
                ranked(
                    &add_entry("y", "note_Title", "Mine"),
                    RANK_OFFICIAL,
                    "official/y",
                ),
            ],
            errors: vec![],
        };
        let (edits, st) = states(&set, &s);
        assert_eq!(st[0].1, EntryState::Applies, "{st:?}");
        assert_eq!(st[1].1, EntryState::NotNeeded, "{st:?}");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "Launch declined");
    }

    /// `fill_name` and `add` on one key are two writers: the order decides, and a name the
    /// order drops never reaches the generators.
    #[test]
    fn fill_name_and_add_on_one_key_follow_the_order() {
        let fill = format!(
            "{HDR}id = \"n\"\n[[loc]]\nkey = \"item_Name_x\"\nop = \"set\"\nvalue = \"Curated\"\nfill_name = true\n"
        );
        let set = PatchSet {
            patches: vec![
                ranked(&fill, RANK_BUILTIN, "n"),
                ranked(
                    &add_entry("a", "item_Name_x", "Added"),
                    RANK_OFFICIAL,
                    "official/a",
                ),
            ],
            errors: vec![],
        };
        assert!(curated_names(&set, &GameData::default(), None).is_empty());
        let mut s = add_snap();
        s.added
            .insert(fold_key("item_Name_x"), "Readable".to_string());
        let (edits, st) = states(&set, &s);
        assert_eq!(st[0].1, EntryState::Overridden);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "Added");
    }
}
