//! HOTFIX blueprints are LIVE blueprints.
//!
//! The launcher's HOTFIX channel is a hotfix build of LIVE: the same persistent universe and
//! the same account, so a blueprint learned there is owned on LIVE too. PTU, EPTU and
//! TECH-PREVIEW are separate universes and keep their own stores.
//!
//! - [`super::store_channel`] maps a channel to the channel whose store it uses (HOTFIX ->
//!   LIVE). [`super::dir`] follows it, so every reader and writer handed HOTFIX's data folder
//!   reads and writes `channels/<install-id>/LIVE/blueprints/` (made there when LIVE is not
//!   set up or not installed: HOTFIX alone works the same).
//! - The blueprint lock is LIVE's for both ([`crate::appdirs::AppDirs::blueprint_lock`]): one
//!   writer at a time, never two locks to take, so no deadlock and no lost update.
//! - A scan of either channel reads the logs of both ([`super::logscan::store_log_files`]);
//!   HOTFIX's files are keyed `HOTFIX/<file>` in the one `scan.json` and in the log sources.
//! - One "whose blueprints" setting for both ([`super::active_setting`]), kept in LIVE's
//!   `channel.toml`; StarOrg sync runs for this store only ([`crate::starorg::syncs`]).
//!
//! Older versions kept a separate store in `channels/<install-id>/HOTFIX/blueprints/`.
//! [`merge_into`] unions it into LIVE's: per character, the earliest time per source kind. The
//! old set's own reset is left behind (it already removed what it covered from the old set; it
//! must not remove LIVE's entries); LIVE's reset still drops older names coming in. The old
//! files are left as they are, so an older version still reads them after a downgrade; a
//! [`MARKER`] beside them (and a copy, [`MARKER_COPY`], in LIVE's store) records their content
//! hashes and every character and name merged; one that exists and does not read merges
//! nothing and is reported, and only with both gone is the old store "never merged".
//! A copy, restore or `touch` (times only) merges nothing. When the content changes (an older
//! version wrote them again), only names never merged come in, and a character merged before
//! that LIVE's store no longer has (forgotten there) stays out with whatever its old set
//! gained: what was reset, replaced or forgotten on LIVE stays so. LIVE's store is backed up
//! first (`backups/<time>-hotfix-merge/`, none when nothing is added; once written, the
//! oldest and the newest are kept, [`MERGE_BACKUPS_KEPT`] in all) and every file is written whole (temporary file, then renamed), the
//! marker last: a merge that stops half-way is simply done again. An old file, or a LIVE set
//! it goes into, that does not read leaves both stores untouched and is reported on every
//! scan until it is fixed or removed. While an older version holds its HOTFIX lock the merge
//! waits for the next read or scan.

use super::logscan::{CutName, SCAN_PARSER, SCAN_RULE, ScanState, Store};
use super::{CHARACTERS_JSON, Characters, OwnedSet, SCAN_JSON, SOURCE_LOG, UNATTRIBUTED_JSON};
use crate::fsutil;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Beside the old HOTFIX files once they are merged into LIVE's store.
pub const MARKER: &str = "merged-into-live.json";

/// The second copy of the [`MARKER`], in LIVE's `blueprints/`: used when the one beside the old
/// files is gone (the HOTFIX folder copied or restored without it). Only with both gone is the
/// old store "never merged".
pub const MARKER_COPY: &str = "hotfix-merged.json";

/// How a scan warning about an old HOTFIX file that does not read starts.
pub const NOT_MERGED: &str =
    "the HOTFIX blueprints were not merged into LIVE's, both are as they were";

/// Most `backups/<time>-hotfix-merge/` copies kept; older ones go when a new one is taken.
pub const MERGE_BACKUPS_KEPT: usize = 3;

/// One old file as it was when merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStamp {
    pub name: String,
    pub size: u64,
    pub mtime_ns: u128,
    /// SHA-256 of the content: what decides whether the file changed (size and time only spare
    /// hashing an unchanged file).
    #[serde(default)]
    pub sha256: String,
}

/// [`MARKER`]'s content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub schema: u32,
    /// The store it went to, e.g. `LIVE`.
    pub into: String,
    /// RFC 3339, UTC, of the last merge.
    pub merged_at: String,
    /// The old files as last merged; a change of content merges again.
    pub files: Vec<FileStamp>,
    /// Old-store character ids already merged. One that LIVE's store no longer has was
    /// forgotten there and is not brought back.
    #[serde(default)]
    pub merged_characters: BTreeSet<String>,
    /// Entry keys already merged, per old-store character id (`""`: unattributed). A merge
    /// adds only keys not in here, so what was reset, re-scanned away or forgotten in LIVE's
    /// store since stays gone.
    #[serde(default)]
    pub merged: BTreeMap<String, BTreeSet<String>>,
    /// Characters LIVE's store did not have, last merge.
    pub characters: usize,
    /// Blueprints (names) LIVE's store did not have, over every set, last merge.
    pub added: usize,
    /// Merged by a read ([`ensure_merged`]), which tells no one: the next scan reports it
    /// ([`ScanReport::hotfix_merge`](super::logscan::ScanReport::hotfix_merge)) and clears this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unannounced: bool,
}

/// What [`merge_into`] did (no names, no ids).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct HotfixMerge {
    /// The channel merged, e.g. `HOTFIX`.
    pub from: String,
    /// The store it went to, e.g. `LIVE`.
    pub into: String,
    /// Characters the store did not have.
    pub characters: usize,
    /// Blueprints (names) the store did not have, over every set.
    pub added: usize,
    /// Log file records taken over, so those logs are not read again.
    pub scan_records: usize,
}

impl HotfixMerge {
    /// One line for the activity log.
    pub fn summary(&self) -> String {
        format!(
            "{from} blueprints now count for {into}: merged the {from} store into {into}'s ({} blueprints and {} characters {into} did not have)",
            self.added,
            self.characters,
            from = self.from,
            into = self.into,
        )
    }
}

/// The old store folders that go into this channel data folder's store: for LIVE or HOTFIX,
/// `(HOTFIX, channels/<id>/HOTFIX/blueprints)`; nothing for any other channel.
fn old_dirs(channel_data: &Path) -> Vec<(String, PathBuf)> {
    let Some(name) = channel_data.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    super::store_channels(name)
        .into_iter()
        .skip(1)
        .map(|ch| {
            let dir = super::own_dir(&channel_data.with_file_name(&ch));
            (ch, dir)
        })
        .collect()
}

/// The JSON files of an old store folder (the marker aside), sorted by name; `hash` fills in
/// their content hashes.
fn stamp(dir: &Path, hash: bool) -> Vec<FileStamp> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<FileStamp> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let json = Path::new(&name)
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"));
            if !json || name == MARKER {
                return None;
            }
            let m = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            let mtime_ns = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            let sha256 = if hash {
                fsutil::sha256_file(&e.path()).unwrap_or_default()
            } else {
                String::new()
            };
            Some(FileStamp {
                name,
                size: m.len(),
                mtime_ns,
                sha256,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Same files with the same size and time.
fn same_stat(a: &[FileStamp], b: &[FileStamp]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.name == y.name && x.size == y.size && x.mtime_ns == y.mtime_ns)
}

/// Same files with the same content.
fn same_content(a: &[FileStamp], b: &[FileStamp]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.name == y.name && !x.sha256.is_empty() && x.sha256 == y.sha256)
}

/// An old store whose files are not as the marker last saw them.
struct Pending {
    ch: String,
    dir: PathBuf,
    /// Hashed.
    files: Vec<FileStamp>,
    marker: Option<Marker>,
    /// A marker that exists but does not read: nothing is merged (a full merge could bring back
    /// what was forgotten or reset since); reported with the [`NOT_MERGED`] prefix.
    bad_marker: Option<String>,
    /// The content changed (or was never merged); `false`: only times changed (a copy, a
    /// restore, `touch`), nothing to merge, the marker is brought up to date.
    changed: bool,
}

/// The marker beside the old files, else its copy in LIVE's store; `Ok(None)` only when
/// neither exists. One that exists and does not read is an error.
fn read_marker(dir: &Path, copy: &Path) -> Result<Option<Marker>, String> {
    for p in [dir.join(MARKER), copy.to_path_buf()] {
        match fsutil::read_json::<Marker>(&p) {
            Ok(Some(m)) => return Ok(Some(m)),
            Ok(None) => {}
            Err(e) => return Err(format!("{NOT_MERGED}: {}: {e}", p.display())),
        }
    }
    Ok(None)
}

fn pending_in(ch: &str, dir: &Path, copy: &Path) -> Option<Pending> {
    let quick = stamp(dir, false);
    if quick.is_empty() {
        return None;
    }
    let (marker, bad_marker) = match read_marker(dir, copy) {
        Ok(m) => (m, None),
        Err(e) => (None, Some(e)),
    };
    if marker.as_ref().is_some_and(|m| same_stat(&m.files, &quick)) {
        return None;
    }
    let files = stamp(dir, true);
    let changed = !marker
        .as_ref()
        .is_some_and(|m| same_content(&m.files, &files));
    Some(Pending {
        ch: ch.to_string(),
        dir: dir.to_path_buf(),
        files,
        marker,
        bad_marker,
        changed,
    })
}

fn pending(channel_data: &Path) -> Option<Pending> {
    let copy = super::dir(channel_data).join(MARKER_COPY);
    old_dirs(channel_data)
        .into_iter()
        .find_map(|(ch, dir)| pending_in(&ch, &dir, &copy))
}

/// An old HOTFIX store waits to be merged into this channel's store (or its marker to be
/// brought up to date). Not with a marker that does not read: only a scan says so.
pub fn is_pending(channel_data: &Path) -> bool {
    pending(channel_data).is_some_and(|p| p.bad_marker.is_none())
}

/// Read an old store file; a missing one is `None`.
fn read_old<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    fsutil::read_json(path).map_err(|e| format!("{NOT_MERGED}: {}: {e}", path.display()))
}

/// Name an old store's log sources as its channel's (`HOTFIX/<file>`), as a scan now does.
fn own_log_files(set: &mut OwnedSet, ch: &str) {
    let prefix = format!("{ch}/");
    for e in set.entries.values_mut() {
        for s in &mut e.sources {
            if s.kind == SOURCE_LOG
                && let Some(f) = &s.file
                && !f.starts_with(&prefix)
            {
                s.file = Some(format!("{prefix}{f}"));
            }
        }
    }
}

/// An old set as it goes into LIVE's: re-keyed, its log files named as its channel's, only the
/// keys not merged before, and without its own reset. That reset already removed what it
/// covered from the old set; it must not remove what LIVE's set holds (LIVE's own reset still
/// counts for what comes in, through [`OwnedSet::absorb`]).
fn incoming(mut set: OwnedSet, ch: &str, done: Option<&BTreeSet<String>>) -> OwnedSet {
    set.rekey();
    own_log_files(&mut set, ch);
    set.reset_at = None;
    if let Some(done) = done {
        set.entries.retain(|k, _| !done.contains(k));
    }
    set
}

/// After a `hotfix-merge` backup is written ([`Store::save`]): keep the oldest (LIVE's store
/// before the first merge) and the newest ones, [`MERGE_BACKUPS_KEPT`] in all.
pub(crate) fn prune_merge_backups(channel_data: &Path) {
    let dir = super::dir(channel_data).join(super::repair::BACKUPS);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut mine: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| e.file_name().to_string_lossy().contains("-hotfix-merge"))
        .map(|e| e.path())
        .collect();
    mine.sort();
    let extra = mine.len().saturating_sub(MERGE_BACKUPS_KEPT);
    for p in mine.into_iter().skip(1).take(extra) {
        let _ = std::fs::remove_dir_all(p);
    }
}

/// The lock an older version takes on its own HOTFIX store (`<id>-HOTFIX-blueprints.lock`),
/// for a channel data folder laid out as the app's.
fn old_lock_path(channel_data: &Path, ch: &str) -> Option<PathBuf> {
    let (locks, id, _) = layout(channel_data)?;
    Some(locks.join(format!("{id}-{}-blueprints.lock", ch.to_ascii_uppercase())))
}

/// Merge the old HOTFIX store into `store` (this channel's store, LIVE's for LIVE or HOTFIX)
/// when its content changed since the last merge (see the module docs). The caller holds the
/// store's lock and saves `store`; the save backs LIVE's store up first (when anything is
/// merged) and writes the [`MARKER`] last.
///
/// Only what was never merged comes in: characters not merged before (one merged before that
/// LIVE's store no longer has was forgotten there and stays forgotten, with whatever its old
/// set gained since), and per character the entry keys not merged before.
///
/// `Ok(None)`: nothing new (the marker may still be brought up to date), or an older version
/// holds the old store's lock (the next read or scan tries again). `Err`: an old file, or one
/// of LIVE's sets it would go into, does not read; `store` is unchanged.
pub fn merge_into(channel_data: &Path, store: &mut Store) -> Result<Option<HotfixMerge>, String> {
    let Some((ch, _)) = old_dirs(channel_data)
        .into_iter()
        .find(|(_, d)| !stamp(d, false).is_empty())
    else {
        return Ok(None);
    };
    // An older version may be writing its HOTFIX store right now.
    let _old = match old_lock_path(channel_data, &ch) {
        Some(p) => match crate::lock::try_lock(&p) {
            Ok(l) => Some(l),
            Err(_) => return Ok(None),
        },
        None => None,
    };
    let Some(Pending {
        ch,
        dir,
        files,
        marker,
        bad_marker,
        changed,
    }) = pending(channel_data)
    else {
        return Ok(None);
    };
    if let Some(e) = bad_marker {
        return Err(e);
    }
    let into = super::store_channel(&ch).to_string();
    let prev = marker.clone().unwrap_or(Marker {
        schema: 2,
        into: into.clone(),
        merged_at: String::new(),
        files: Vec::new(),
        merged_characters: BTreeSet::new(),
        merged: BTreeMap::new(),
        characters: 0,
        added: 0,
        unannounced: false,
    });
    if !changed {
        store.merged_marker = Some((dir.join(MARKER), Marker { files, ..prev }));
        return Ok(None);
    }

    // Everything is read before anything changes: a file that does not read changes nothing.
    let chars: Characters = read_old(&dir.join(CHARACTERS_JSON))?.unwrap_or_default();
    let mut sets = Vec::new();
    for g in chars.characters.keys() {
        if g.is_empty() || !g.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        if let Some(s) = read_old::<OwnedSet>(&dir.join(format!("{g}.json")))? {
            sets.push((g.clone(), s));
        }
    }
    let unattributed: Option<OwnedSet> = read_old(&dir.join(UNATTRIBUTED_JSON))?;
    // Only spares reading its logs again: a scan state that does not read is left out.
    let scan: Option<ScanState> = fsutil::read_json(&dir.join(SCAN_JSON)).ok().flatten();

    // Which old characters come in, and where: a character merged before that LIVE's store
    // no longer has stays out.
    let mut plan: Vec<(String, String, bool)> = Vec::new(); // (old id, LIVE id, new to LIVE)
    for g in chars.characters.keys() {
        let id = super::clean_id(g).unwrap_or_else(|| g.clone());
        let k = store.characters.canonical(&id);
        let known = store.characters.characters.contains_key(&k);
        if !known && prev.merged_characters.contains(g) {
            continue;
        }
        plan.push((g.clone(), k, !known));
    }
    // LIVE's sets the merge goes into, all read first.
    let unread = |e: String| format!("{NOT_MERGED}: LIVE's store: {e}");
    for (_, k, _) in &plan {
        if !store.sets.contains_key(k) && super::set_path(channel_data, k).is_ok() {
            let s = super::load_set(channel_data, k).map_err(unread)?;
            store.sets.insert(k.clone(), s);
        }
    }
    if store.unattributed.is_none() {
        store.unattributed = Some(super::load_unattributed(channel_data).map_err(unread)?);
    }

    let mut rep = HotfixMerge {
        from: ch.clone(),
        into: into.clone(),
        ..HotfixMerge::default()
    };
    let mut next = prev.clone();
    let mut chars_changed = false;
    let mut old_chars = chars.characters;
    for (g, k, new) in &plan {
        let c = old_chars
            .remove(g)
            .expect("planned from the old characters");
        next.merged_characters.insert(g.clone());
        if *new {
            store.characters.characters.insert(k.clone(), c);
            rep.characters += 1;
            chars_changed = true;
            continue;
        }
        let mine = store.characters.characters.get_mut(k).expect("known above");
        if c.last_seen > mine.last_seen {
            mine.name = c.name;
            mine.last_seen = c.last_seen;
            chars_changed = true;
        }
        if mine.account_id.is_none() && c.account_id.is_some() {
            mine.account_id = c.account_id;
            chars_changed = true;
        }
    }
    for (from, to) in chars.aliases {
        if store.characters.characters.contains_key(&from)
            || store.characters.aliases.contains_key(&from)
        {
            continue;
        }
        let to = store.characters.canonical(&to);
        if to != from {
            store.characters.aliases.insert(from, to);
            chars_changed = true;
        }
    }
    if chars_changed {
        store.mark_characters();
    }
    let targets: BTreeMap<&String, &String> = plan.iter().map(|(g, k, _)| (g, k)).collect();
    for (g, set) in sets {
        let Some(k) = targets.get(&g).map(|k| (*k).clone()) else {
            continue;
        };
        let all: BTreeSet<String> = {
            let mut s = set.clone();
            s.rekey();
            s.entries.into_keys().collect()
        };
        let mut set = incoming(set, &ch, prev.merged.get(&g));
        next.merged.entry(g).or_default().extend(all);
        if set.entries.is_empty() {
            continue;
        }
        set.geid = Some(k.clone());
        rep.added += store.set_mut(channel_data, &k)?.absorb(set);
    }
    if let Some(un) = unattributed {
        let all: BTreeSet<String> = {
            let mut s = un.clone();
            s.rekey();
            s.entries.into_keys().collect()
        };
        let mut un = incoming(un, &ch, prev.merged.get(""));
        next.merged.entry(String::new()).or_default().extend(all);
        if !un.entries.is_empty() {
            un.geid = None;
            rep.added += store.unattributed_mut(channel_data)?.absorb(un);
        }
    }
    if let Some(st) = scan {
        let before = (store.scan.files.len(), store.scan.cut.len());
        for (rel, mut f) in st.files {
            let key = format!("{ch}/{rel}");
            if store.scan.files.contains_key(&key) {
                continue;
            }
            // Read under an older rule or parser: the next scan reads it once more, as its own
            // store would have.
            f.older_rule |= st.rule < SCAN_RULE;
            f.older_parser |= st.parser < 1;
            f.older_open |= st.parser < SCAN_PARSER;
            store.scan.files.insert(key, f);
            rep.scan_records += 1;
        }
        for c in st.cut {
            let c = CutName {
                owner: c.owner.map(|g| store.characters.canonical(&g)),
                ..c
            };
            if !store.scan.cut.contains(&c) {
                store.scan.cut.push(c);
            }
        }
        if before != (store.scan.files.len(), store.scan.cut.len()) {
            store.mark_scan();
        }
    }
    let merged = rep.added > 0 || rep.characters > 0 || rep.scan_records > 0;
    if merged && store.backup.is_none() {
        store.backup = Some(super::repair::backup_dir(channel_data, "hotfix-merge"));
    }
    next.schema = 2;
    next.into = into;
    next.files = files;
    if merged {
        next.merged_at = fsutil::rfc3339(fsutil::unix_now());
        next.characters = rep.characters;
        next.added = rep.added;
        next.unannounced = false;
    }
    store.merged_marker = Some((dir.join(MARKER), next));
    Ok(merged.then_some(rep))
}

/// A merge a read did and nobody reported yet ([`Marker::unannounced`]), as [`merge_into`]
/// would have reported it; `store`'s next save marks it reported. For a scan, after a
/// [`merge_into`] that found nothing to merge.
pub fn take_unannounced(channel_data: &Path, store: &mut Store) -> Option<HotfixMerge> {
    if let Some((_, m)) = &mut store.merged_marker {
        if !m.unannounced {
            return None;
        }
        m.unannounced = false;
        let from = old_dirs(channel_data).into_iter().next()?.0;
        return Some(HotfixMerge {
            from,
            into: m.into.clone(),
            characters: m.characters,
            added: m.added,
            scan_records: 0,
        });
    }
    let copy = super::dir(channel_data).join(MARKER_COPY);
    old_dirs(channel_data).into_iter().find_map(|(ch, dir)| {
        let p = dir.join(MARKER);
        let mut m = read_marker(&dir, &copy).ok().flatten()?;
        if !m.unannounced || !same_stat(&m.files, &stamp(&dir, false)) {
            return None;
        }
        m.unannounced = false;
        let r = HotfixMerge {
            from: ch,
            into: m.into.clone(),
            characters: m.characters,
            added: m.added,
            scan_records: 0,
        };
        store.merged_marker = Some((p, m));
        Some(r)
    })
}

/// `(<data>/locks, install id, channel)` of a channel data folder laid out as
/// `<data>/channels/<id>/<CHANNEL>`.
fn layout(channel_data: &Path) -> Option<(PathBuf, &str, &str)> {
    let ch = channel_data.file_name()?.to_str()?;
    let install = channel_data.parent()?;
    let id = install.file_name()?.to_str()?;
    let channels = install.parent()?;
    if channels.file_name()? != crate::appdirs::CHANNELS {
        return None;
    }
    Some((crate::appdirs::locks_in(channels.parent()?), id, ch))
}

/// The blueprint lock of a channel data folder laid out as the app's.
fn lock_path(channel_data: &Path) -> Option<PathBuf> {
    let (locks, id, ch) = layout(channel_data)?;
    Some(crate::appdirs::blueprint_lock_in(&locks, id, ch))
}

thread_local! {
    static READ_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` with reads on this thread that never merge (nor write anything): for the MCP
/// server, which only reads. [`is_pending`] says what such a read leaves out.
pub fn read_only<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            READ_ONLY.with(|c| c.set(self.0));
        }
    }
    let _reset = Reset(READ_ONLY.with(|c| c.replace(true)));
    f()
}

/// What a read that does not merge says while an old HOTFIX store waits.
pub const NOT_MERGED_YET: &str = "HOTFIX blueprints an older version kept apart are not in LIVE's yet: they are merged the next time StarOrg Codex or its launch hook reads the blueprints";

/// [`merge_into`] for a reader: under the store's lock, loaded and saved here. Skipped
/// (`Ok(None)`) when nothing waits, inside [`read_only`], when the folder is not laid out as
/// the app's, or while anyone holds the lock (that writer's scan merges, or the next read
/// does).
pub fn ensure_merged(channel_data: &Path) -> Result<Option<HotfixMerge>, String> {
    if READ_ONLY.with(std::cell::Cell::get) || !is_pending(channel_data) {
        return Ok(None);
    }
    let Some(lock) = lock_path(channel_data) else {
        return Ok(None);
    };
    let Ok(_held) = crate::lock::try_lock(&lock) else {
        return Ok(None);
    };
    let mut store = Store::load(channel_data)?;
    let r = merge_into(channel_data, &mut store)?;
    if let Some((_, m)) = &mut store.merged_marker
        && r.is_some()
    {
        m.unannounced = true;
    }
    if store.merged_marker.is_some() {
        store.save(channel_data)?;
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blueprints::{
        Character, SOURCE_SMART_CITIZEN, Source, load_characters, load_set, load_unattributed,
        read_characters, save_characters, save_set,
    };

    const A: &str = "1000000000001";
    const B: &str = "1000000000002";

    fn src(kind: &str, time: &str, file: Option<&str>) -> Source {
        Source {
            kind: kind.into(),
            time: Some(time.into()),
            marked: None,
            file: file.map(Into::into),
        }
    }

    fn chars(list: &[(&str, &str, &str)]) -> Characters {
        let mut c = Characters::default();
        for (g, name, seen) in list {
            c.characters.insert(
                (*g).into(),
                Character {
                    account_id: Some("9000".into()),
                    name: (*name).into(),
                    last_seen: Some((*seen).into()),
                },
            );
        }
        c.repair = crate::blueprints::repair::REPAIR_VERSION;
        c
    }

    fn set(geid: &str, entries: &[(&str, Source)]) -> OwnedSet {
        let mut s = OwnedSet::new(Some(geid));
        for (n, x) in entries {
            s.add(n, x.clone());
        }
        s
    }

    /// `<tmp>/channels/i/{LIVE,HOTFIX}`.
    struct Layout {
        _t: tempfile::TempDir,
        live: PathBuf,
        hot: PathBuf,
    }

    fn layout() -> Layout {
        let t = tempfile::tempdir().unwrap();
        let live = t.path().join("channels/i/LIVE");
        let hot = t.path().join("channels/i/HOTFIX");
        Layout { _t: t, live, hot }
    }

    /// An old HOTFIX store, as an older version wrote it into HOTFIX's own folder.
    fn old_hotfix(hot: &Path, c: &Characters, sets: &[OwnedSet]) {
        let dir = super::super::own_dir(hot);
        std::fs::create_dir_all(&dir).unwrap();
        fsutil::write_json(&dir.join(CHARACTERS_JSON), c).unwrap();
        for s in sets {
            let g = s.geid.as_deref().unwrap();
            fsutil::write_json(&dir.join(format!("{g}.json")), s).unwrap();
        }
    }

    fn merge(data: &Path) -> Option<HotfixMerge> {
        let mut st = Store::load(data).unwrap();
        let r = merge_into(data, &mut st).unwrap();
        st.save(data).unwrap();
        r
    }

    fn backups(data: &Path) -> Vec<String> {
        std::fs::read_dir(data.join("blueprints/backups"))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The old store's set for `A`, with these names (log, dated) and an optional reset.
    fn old_a(l: &Layout, list: &[(&str, &str)], reset: Option<&str>) {
        let mut s = set(A, &[]);
        for (n, t) in list {
            s.add(n, src(SOURCE_LOG, t, None));
        }
        s.reset_at = reset.map(Into::into);
        old_hotfix(
            &l.hot,
            &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
            &[s],
        );
    }

    fn names(data: &Path, g: &str) -> Vec<String> {
        load_set(data, g).unwrap().entries.into_keys().collect()
    }

    #[test]
    fn hotfix_uses_lives_folder_and_ptu_its_own() {
        let l = layout();
        assert_eq!(super::super::dir(&l.hot), l.live.join("blueprints"));
        assert_eq!(super::super::dir(&l.live), l.live.join("blueprints"));
        let ptu = l.live.with_file_name("PTU");
        assert_eq!(super::super::dir(&ptu), ptu.join("blueprints"));
        assert_eq!(super::super::store_channel("hotfix"), "LIVE");
        assert_eq!(super::super::store_channel("EPTU"), "EPTU");
        assert_eq!(super::super::store_channels("LIVE"), ["LIVE", "HOTFIX"]);
        assert_eq!(super::super::store_channels("HOTFIX"), ["LIVE", "HOTFIX"]);
        assert_eq!(super::super::store_channels("PTU"), ["PTU"]);
    }

    #[test]
    fn writes_through_hotfix_land_in_lives_store() {
        let l = layout();
        save_characters(&l.hot, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        save_set(
            &l.hot,
            &set(
                A,
                &[("P4-AR Rifle", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None))],
            ),
        )
        .unwrap();
        assert!(
            l.live
                .join("blueprints")
                .join(format!("{A}.json"))
                .is_file()
        );
        assert!(!l.hot.join("blueprints").exists(), "HOTFIX keeps no folder");
        assert_eq!(names(&l.live, A), ["p4-ar rifle"]);
        assert_eq!(read_characters(&l.live).unwrap().characters.len(), 1);
    }

    #[test]
    fn both_stores_union_per_character_keeping_the_earliest_time() {
        let l = layout();
        // LIVE: A owns two, one of them later than HOTFIX saw it.
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-02T00:00:00Z")])).unwrap();
        let mut fav = set(
            A,
            &[
                (
                    "Shared Gun",
                    src(SOURCE_SMART_CITIZEN, "2026-11-05T00:00:00Z", None),
                ),
                (
                    "Live Only",
                    src(SOURCE_LOG, "2026-11-03T00:00:00Z", Some("Game.log")),
                ),
            ],
        );
        fav.entries.get_mut("live only").unwrap().favorite = true;
        save_set(&l.live, &fav).unwrap();
        // HOTFIX: A (seen later) and B, only there.
        old_hotfix(
            &l.hot,
            &chars(&[
                (A, "Pilot_A2", "2026-11-04T00:00:00Z"),
                (B, "Alt_B", "2026-11-01T00:00:00Z"),
            ]),
            &[
                set(
                    A,
                    &[
                        (
                            "Shared Gun",
                            src(SOURCE_SMART_CITIZEN, "2026-11-01T00:00:00Z", None),
                        ),
                        (
                            "Hotfix Only",
                            src(SOURCE_LOG, "2026-11-04T01:00:00Z", Some("Game.log")),
                        ),
                    ],
                ),
                set(
                    B,
                    &[(
                        "Alt Armor",
                        src(SOURCE_LOG, "2026-11-01T02:00:00Z", Some("logbackups/x.log")),
                    )],
                ),
            ],
        );
        let r = merge(&l.live).unwrap();
        assert_eq!((r.characters, r.added), (1, 2), "{r:?}");
        let c = read_characters(&l.live).unwrap();
        assert_eq!(c.characters.len(), 2);
        assert_eq!(c.characters[A].name, "Pilot_A2", "the newer name");
        assert_eq!(
            names(&l.live, A),
            ["hotfix only", "live only", "shared gun"]
        );
        assert_eq!(names(&l.live, B), ["alt armor"]);
        let a = load_set(&l.live, A).unwrap();
        assert_eq!(
            a.entries["shared gun"].sources[0].time.as_deref(),
            Some("2026-11-01T00:00:00Z"),
            "the earliest time"
        );
        assert!(a.entries["live only"].favorite);
        assert_eq!(
            a.entries["hotfix only"].sources[0].file.as_deref(),
            Some("HOTFIX/Game.log")
        );
        assert_eq!(
            a.entries["live only"].sources[0].file.as_deref(),
            Some("Game.log")
        );
        // The old files stay as they were, with the marker beside them; LIVE was backed up.
        let old = l.hot.join("blueprints");
        assert!(old.join(format!("{A}.json")).is_file());
        assert!(old.join(MARKER).is_file());
        let backups = l.live.join("blueprints/backups");
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
        // Read through HOTFIX: the same.
        assert_eq!(names(&l.hot, A), names(&l.live, A));
    }

    #[test]
    fn only_hotfix_makes_lives_store() {
        let l = layout();
        old_hotfix(
            &l.hot,
            &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
            &[set(
                A,
                &[(
                    "Hotfix Only",
                    src(SOURCE_LOG, "2026-11-01T01:00:00Z", Some("Game.log")),
                )],
            )],
        );
        // Through HOTFIX's own data folder (LIVE never set up).
        let r = merge(&l.hot).unwrap();
        assert_eq!((r.characters, r.added), (1, 1));
        assert_eq!(names(&l.live, A), ["hotfix only"]);
        assert!(
            !l.live.join("channel.toml").exists(),
            "LIVE is not set up by this"
        );
    }

    #[test]
    fn only_live_is_left_alone() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        save_set(
            &l.live,
            &set(
                A,
                &[("Live Only", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None))],
            ),
        )
        .unwrap();
        assert!(!is_pending(&l.live));
        assert_eq!(merge(&l.live), None);
        assert!(!l.hot.exists());
        assert!(!l.live.join("blueprints/backups").exists());
    }

    #[test]
    fn twice_or_after_a_stop_changes_nothing_more() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        old_hotfix(
            &l.hot,
            &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
            &[set(
                A,
                &[(
                    "Hotfix Only",
                    src(SOURCE_LOG, "2026-11-01T01:00:00Z", Some("Game.log")),
                )],
            )],
        );
        assert_eq!(merge(&l.live).unwrap().added, 1);
        let after = std::fs::read(l.live.join(format!("blueprints/{A}.json"))).unwrap();
        assert!(!is_pending(&l.live) && !is_pending(&l.hot));
        assert_eq!(merge(&l.live), None, "merged once");
        // A save that stopped before the marker: merged again, nothing new, no backup.
        std::fs::remove_file(l.hot.join("blueprints").join(MARKER)).unwrap();
        assert_eq!(merge(&l.live), None);
        assert!(!is_pending(&l.live));
        assert_eq!(backups(&l.live).len(), 1);
        assert_eq!(
            std::fs::read(l.live.join(format!("blueprints/{A}.json"))).unwrap(),
            after
        );
    }

    #[test]
    fn an_old_file_written_again_after_a_downgrade_brings_only_its_new_names() {
        let l = layout();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        merge(&l.live).unwrap();
        // The older version reads its own HOTFIX folder and adds a blueprint there.
        old_a(
            &l,
            &[
                ("First", "2026-11-01T01:00:00Z"),
                ("Second Blueprint Name", "2026-11-02T01:00:00Z"),
            ],
            None,
        );
        assert!(is_pending(&l.live));
        assert_eq!(merge(&l.live).unwrap().added, 1);
        assert_eq!(names(&l.live, A), ["first", "second blueprint name"]);
    }

    /// A copy, a restore or `touch` changes times only: nothing is merged, no backup.
    #[test]
    fn a_touched_old_store_merges_nothing() {
        let l = layout();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        merge(&l.live).unwrap();
        let f = l.hot.join(format!("blueprints/{A}.json"));
        let body = std::fs::read(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        std::fs::write(&f, &body).unwrap();
        let t = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(t)
            .unwrap();
        // LIVE's store dropped the name since (a rescan, a Replace): it stays dropped.
        let mut live = load_set(&l.live, A).unwrap();
        live.entries.clear();
        save_set(&l.live, &live).unwrap();
        let before = backups(&l.live);
        assert!(is_pending(&l.live), "times changed: looked at");
        assert_eq!(merge(&l.live), None);
        assert!(!is_pending(&l.live), "marker brought up to date");
        assert!(names(&l.live, A).is_empty());
        assert_eq!(backups(&l.live), before, "no new backup");
    }

    /// A reset in LIVE's store keeps what the old store had from coming back, dated or not.
    #[test]
    fn a_reset_in_lives_store_stays_after_the_old_store_is_touched() {
        let l = layout();
        let mut s = set(
            A,
            &[("Dated", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None))],
        );
        s.add(
            "Undated",
            Source {
                kind: SOURCE_SMART_CITIZEN.into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        old_hotfix(
            &l.hot,
            &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
            &[s.clone()],
        );
        merge(&l.live).unwrap();
        assert_eq!(names(&l.live, A), ["dated", "undated"]);
        let mut live = load_set(&l.live, A).unwrap();
        live.entries.clear();
        live.reset_at = Some("2026-12-01T00:00:00Z".into());
        save_set(&l.live, &live).unwrap();
        // The old store is written again with the same names (a key order, a rewrite).
        s.entries.get_mut("dated").unwrap().favorite = true;
        old_hotfix(
            &l.hot,
            &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
            &[s],
        );
        assert_eq!(merge(&l.live), None);
        assert!(names(&l.live, A).is_empty());
    }

    /// A character forgotten in LIVE's store stays forgotten: what its old set gains later
    /// stays in the old store (still there, for a downgrade).
    #[test]
    fn a_forgotten_character_is_not_brought_back() {
        let l = layout();
        save_characters(&l.live, &chars(&[(B, "Alt_B", "2026-11-01T00:00:00Z")])).unwrap();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        merge(&l.live).unwrap();
        let mut c = read_characters(&l.live).unwrap();
        c.characters.remove(A);
        save_characters(&l.live, &c).unwrap();
        std::fs::remove_file(l.live.join(format!("blueprints/{A}.json"))).unwrap();
        old_a(
            &l,
            &[
                ("First", "2026-11-01T01:00:00Z"),
                ("Later", "2026-11-03T00:00:00Z"),
            ],
            None,
        );
        assert_eq!(merge(&l.live), None);
        assert!(!read_characters(&l.live).unwrap().characters.contains_key(A));
        assert!(!l.live.join(format!("blueprints/{A}.json")).exists());
        assert!(!is_pending(&l.live));
    }

    /// A character still known gets only the names never merged before.
    #[test]
    fn a_known_character_gets_only_never_merged_names() {
        let l = layout();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        merge(&l.live).unwrap();
        let mut live = load_set(&l.live, A).unwrap();
        live.entries.clear();
        save_set(&l.live, &live).unwrap();
        old_a(
            &l,
            &[
                ("First", "2026-11-01T01:00:00Z"),
                ("Later", "2026-11-03T00:00:00Z"),
            ],
            None,
        );
        assert_eq!(merge(&l.live).unwrap().added, 1);
        assert_eq!(names(&l.live, A), ["later"]);
    }

    /// The old store's reset covered only what HOTFIX had: LIVE's own entries stay.
    #[test]
    fn a_reset_in_the_old_store_keeps_lives_entries() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        let mut live = set(
            A,
            &[
                ("Live One", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None)),
                ("Live Two", src(SOURCE_LOG, "2026-11-02T01:00:00Z", None)),
            ],
        );
        live.add(
            "Imported",
            Source {
                kind: SOURCE_SMART_CITIZEN.into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        save_set(&l.live, &live).unwrap();
        old_a(
            &l,
            &[("Hotfix Later", "2026-11-10T00:00:00Z")],
            Some("2026-11-05T00:00:00Z"),
        );
        assert_eq!(merge(&l.live).unwrap().added, 1);
        assert_eq!(
            names(&l.live, A),
            ["hotfix later", "imported", "live one", "live two"]
        );
        assert_eq!(load_set(&l.live, A).unwrap().reset_at, None);
    }

    /// LIVE's own reset still drops older names coming from the old store.
    #[test]
    fn a_reset_in_lives_store_drops_older_old_store_names() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        let mut live = set(
            A,
            &[("Live Later", src(SOURCE_LOG, "2026-11-10T00:00:00Z", None))],
        );
        live.reset_at = Some("2026-11-05T00:00:00Z".into());
        save_set(&l.live, &live).unwrap();
        old_a(
            &l,
            &[
                ("Hotfix Old", "2026-11-01T00:00:00Z"),
                ("Hotfix New", "2026-11-06T00:00:00Z"),
            ],
            None,
        );
        assert_eq!(merge(&l.live).unwrap().added, 1);
        assert_eq!(names(&l.live, A), ["hotfix new", "live later"]);
    }

    #[test]
    fn hotfix_merge_backups_are_bounded() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        let first = fsutil::rfc3339(fsutil::unix_now())[..10].to_string();
        for i in 0..(MERGE_BACKUPS_KEPT + 2) {
            let list: Vec<(String, &str)> = (0..=i)
                .map(|j| (format!("Name {j}"), "2026-11-01T01:00:00Z"))
                .collect();
            let list: Vec<(&str, &str)> = list.iter().map(|(n, t)| (n.as_str(), *t)).collect();
            old_a(&l, &list, None);
            // Backups are named by the second.
            std::thread::sleep(std::time::Duration::from_millis(1100));
            assert_eq!(merge(&l.live).unwrap().added, 1);
        }
        let mut b = backups(&l.live);
        b.sort();
        assert_eq!(b.len(), MERGE_BACKUPS_KEPT);
        assert!(
            b[0].starts_with(&first),
            "the pre-merge original stays: {b:?}"
        );
    }

    /// Pruning happens when the new backup is written, never in a merge nobody saves.
    #[test]
    fn an_unsaved_merge_prunes_no_backup() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        for d in ["01", "02", "03", "04"] {
            std::fs::create_dir_all(l.live.join(format!(
                "blueprints/backups/2026-01-{d}T00-00-00Z-hotfix-merge"
            )))
            .unwrap();
        }
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        let mut st = Store::load(&l.live).unwrap();
        assert_eq!(merge_into(&l.live, &mut st).unwrap().unwrap().added, 1);
        drop(st);
        assert_eq!(backups(&l.live).len(), 4);
    }

    /// A marker that exists but does not read merges nothing (a full merge could bring back a
    /// forgotten character) and says so; reads leave it alone.
    #[test]
    fn a_corrupt_marker_merges_nothing() {
        let l = layout();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        merge(&l.live).unwrap();
        let primary = l.hot.join("blueprints").join(MARKER);
        let copy = l.live.join("blueprints").join(MARKER_COPY);
        old_a(
            &l,
            &[
                ("First", "2026-11-01T01:00:00Z"),
                ("Later", "2026-11-03T00:00:00Z"),
            ],
            None,
        );
        let refused = || {
            assert!(!is_pending(&l.live), "reads leave it");
            let mut st = Store::load(&l.live).unwrap();
            let e = merge_into(&l.live, &mut st).unwrap_err();
            assert!(e.starts_with(NOT_MERGED), "{e}");
            assert_eq!(names(&l.live, A), ["first"]);
        };
        // The marker beside the old files does not read.
        std::fs::write(&primary, "{not json").unwrap();
        refused();
        // It is gone and LIVE's copy does not read.
        std::fs::remove_file(&primary).unwrap();
        std::fs::write(&copy, "{not json").unwrap();
        refused();
    }

    /// The old folder copied or restored without its marker: LIVE's copy says what was merged,
    /// so a character forgotten since stays forgotten.
    #[test]
    fn the_marker_copy_in_lives_store_counts() {
        let l = layout();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        merge(&l.live).unwrap();
        assert!(l.live.join("blueprints").join(MARKER_COPY).is_file());
        let mut c = read_characters(&l.live).unwrap();
        c.characters.remove(A);
        save_characters(&l.live, &c).unwrap();
        std::fs::remove_file(l.live.join(format!("blueprints/{A}.json"))).unwrap();
        std::fs::remove_file(l.hot.join("blueprints").join(MARKER)).unwrap();
        old_a(
            &l,
            &[
                ("First", "2026-11-01T01:00:00Z"),
                ("Later", "2026-11-03T00:00:00Z"),
            ],
            None,
        );
        assert_eq!(merge(&l.live), None);
        assert!(!read_characters(&l.live).unwrap().characters.contains_key(A));
        assert!(l.hot.join("blueprints").join(MARKER).is_file(), "put back");
        // Both gone: never merged, so all of it comes in.
        std::fs::remove_file(l.hot.join("blueprints").join(MARKER)).unwrap();
        std::fs::remove_file(l.live.join("blueprints").join(MARKER_COPY)).unwrap();
        assert_eq!(merge(&l.live).unwrap().characters, 1);
    }

    /// A LIVE set that does not read: nothing changes, and the warning says so.
    #[test]
    fn an_unreadable_live_set_merges_nothing() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        std::fs::create_dir_all(l.live.join("blueprints")).unwrap();
        std::fs::write(l.live.join(format!("blueprints/{A}.json")), "{not json").unwrap();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        let mut st = Store::load(&l.live).unwrap();
        let e = merge_into(&l.live, &mut st).unwrap_err();
        assert!(e.starts_with(NOT_MERGED), "{e}");
        assert!(st.merged_marker.is_none() && st.backup.is_none());
        assert!(is_pending(&l.live));
    }

    /// An older version writing its HOTFIX store holds its own lock: try again later.
    #[test]
    fn an_old_writer_holding_its_lock_defers_the_merge() {
        let l = layout();
        old_a(&l, &[("First", "2026-11-01T01:00:00Z")], None);
        let p = old_lock_path(&l.live, "HOTFIX").unwrap();
        assert!(
            p.ends_with("locks/i-HOTFIX-blueprints.lock"),
            "{}",
            p.display()
        );
        let held = crate::lock::try_lock(&p).unwrap();
        assert_eq!(merge(&l.live), None);
        assert!(is_pending(&l.live));
        drop(held);
        assert_eq!(merge(&l.live).unwrap().added, 1);
    }

    #[test]
    fn a_corrupt_old_file_leaves_both_stores_alone() {
        for bad in [
            CHARACTERS_JSON.to_string(),
            format!("{A}.json"),
            UNATTRIBUTED_JSON.into(),
        ] {
            let l = layout();
            save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
            save_set(
                &l.live,
                &set(
                    A,
                    &[("Live Only", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None))],
                ),
            )
            .unwrap();
            old_hotfix(
                &l.hot,
                &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
                &[set(
                    A,
                    &[("Hotfix Only", src(SOURCE_LOG, "2026-11-01T02:00:00Z", None))],
                )],
            );
            std::fs::write(l.hot.join("blueprints").join(&bad), b"{ not json").unwrap();
            let before = std::fs::read(l.live.join(format!("blueprints/{A}.json"))).unwrap();
            let mut st = Store::load(&l.live).unwrap();
            let e = merge_into(&l.live, &mut st).unwrap_err();
            assert!(e.starts_with(NOT_MERGED), "{e}");
            st.save(&l.live).unwrap();
            assert_eq!(
                std::fs::read(l.live.join(format!("blueprints/{A}.json"))).unwrap(),
                before,
                "{bad}"
            );
            assert!(!l.hot.join("blueprints").join(MARKER).exists());
            assert!(!l.live.join("blueprints/backups").exists());
            // A read still works, and keeps reporting nothing merged.
            assert_eq!(load_characters(&l.live).unwrap().characters.len(), 1);
            assert!(is_pending(&l.live));
        }
    }

    #[test]
    fn unattributed_and_scan_records_come_along() {
        let l = layout();
        old_hotfix(
            &l.hot,
            &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]),
            &[],
        );
        let dir = l.hot.join("blueprints");
        let mut un = OwnedSet::new(None);
        un.add(
            "Before Login",
            src(SOURCE_LOG, "2026-11-01T00:00:01Z", Some("Game.log")),
        );
        fsutil::write_json(&dir.join(UNATTRIBUTED_JSON), &un).unwrap();
        let st = serde_json::json!({"schema": 1, "rule": 1, "files": {"Game.log": {
            "size": 10, "mtime_ns": 5, "offset": 10, "head_len": 0, "head_sha256": ""}}});
        fsutil::write_json(&dir.join(SCAN_JSON), &st).unwrap();
        let r = merge(&l.live).unwrap();
        assert_eq!(r.scan_records, 1);
        let u = load_unattributed(&l.live).unwrap();
        assert_eq!(
            u.entries["before login"].sources[0].file.as_deref(),
            Some("HOTFIX/Game.log")
        );
        let s: ScanState = fsutil::read_json(&l.live.join("blueprints").join(SCAN_JSON))
            .unwrap()
            .unwrap();
        let f = &s.files["HOTFIX/Game.log"];
        assert!(
            f.older_parser && f.older_open && !f.older_rule,
            "read once more by the newer parser"
        );
    }

    #[test]
    fn the_first_read_merges_unless_the_store_is_busy() {
        let l = layout();
        save_characters(&l.live, &chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")])).unwrap();
        old_hotfix(
            &l.hot,
            &chars(&[(B, "Alt_B", "2026-11-01T00:00:00Z")]),
            &[set(
                B,
                &[("Hotfix Only", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None))],
            )],
        );
        let lock = lock_path(&l.hot).unwrap();
        assert_eq!(Some(lock.clone()), lock_path(&l.live), "one lock for both");
        let held = crate::lock::try_lock(&lock).unwrap();
        assert_eq!(
            load_characters(&l.hot).unwrap().characters.len(),
            1,
            "busy: not yet"
        );
        drop(held);
        assert_eq!(load_characters(&l.hot).unwrap().characters.len(), 2);
        assert_eq!(names(&l.live, B), ["hotfix only"]);
        assert!(!is_pending(&l.live));
        // The next scan reports what that read merged, once.
        let mut st = Store::load(&l.live).unwrap();
        assert_eq!(merge_into(&l.live, &mut st).unwrap(), None);
        let r = take_unannounced(&l.live, &mut st).unwrap();
        assert_eq!((r.characters, r.added), (1, 1));
        st.save(&l.live).unwrap();
        let mut st = Store::load(&l.live).unwrap();
        assert_eq!(take_unannounced(&l.live, &mut st), None);
    }

    /// One "character for [Owned] tags" for LIVE and HOTFIX, kept in LIVE's `channel.toml`.
    #[test]
    fn hotfix_and_live_share_one_character_setting() {
        use crate::blueprints::{active_setting, set_active_setting};
        use crate::state::ChannelState;
        let put = |d: &Path, v: Option<&str>| {
            std::fs::create_dir_all(d).unwrap();
            let mut st = ChannelState::load(d).unwrap();
            st.active_character = v.map(Into::into);
            st.save(d).unwrap();
        };
        // HOTFIX installed alone: nothing set, then a choice on HOTFIX lands in LIVE's file,
        // which is not marked set up.
        let l = layout();
        assert_eq!(active_setting(&l.hot).unwrap(), None);
        set_active_setting(&l.hot, Some(A.into())).unwrap();
        let live = ChannelState::load(&l.live).unwrap();
        assert_eq!(live.active_character.as_deref(), Some(A));
        assert!(!live.consent && live.setup_time.is_none());
        assert!(!l.hot.join(crate::state::CHANNEL_TOML).exists());
        assert_eq!(active_setting(&l.live).unwrap().as_deref(), Some(A));
        // Back to auto on LIVE: HOTFIX follows.
        set_active_setting(&l.live, None).unwrap();
        assert_eq!(active_setting(&l.hot).unwrap(), None);

        // From an older version: LIVE's saved value wins.
        let l = layout();
        put(&l.live, Some(A));
        put(&l.hot, Some(B));
        assert_eq!(active_setting(&l.hot).unwrap().as_deref(), Some(A));
        // LIVE on auto, HOTFIX explicit: HOTFIX's is adopted ...
        let l = layout();
        put(&l.live, None);
        put(&l.hot, Some(B));
        assert_eq!(active_setting(&l.live).unwrap().as_deref(), Some(B));
        assert_eq!(active_setting(&l.hot).unwrap().as_deref(), Some(B));
        // ... until the shared setting is set: then HOTFIX's own key is ignored (and kept).
        set_active_setting(&l.live, None).unwrap();
        assert_eq!(active_setting(&l.hot).unwrap(), None);
        assert_eq!(
            ChannelState::load(&l.hot)
                .unwrap()
                .active_character
                .as_deref(),
            Some(B)
        );
        // PTU keeps its own.
        let ptu = l.live.with_file_name("PTU");
        put(&ptu, Some(A));
        assert_eq!(active_setting(&ptu).unwrap().as_deref(), Some(A));
        assert_eq!(active_setting(&l.live).unwrap(), None);
    }
}
