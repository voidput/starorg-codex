//! Keeping one character per person, and rebuilding the log-derived sets.
//!
//! Star Citizen has one character per account, but the character's `geid` changes when it is
//! reset or wiped: the logs then show the same account (and usually the same name) under a new
//! geid. Keyed by geid alone, that became a second character with an empty set, and the
//! default "newest session" choice picked the empty one, so nothing was marked `[Owned]`.
//!
//! - [`consolidate`] merges characters that share an `accountId` *and* a name into the newest
//!   one (sets unioned, earliest time per source kept), records the old geid as an alias, and
//!   lists characters that only share a name (no common account to prove it): those are kept
//!   apart and shown as a notice.
//! - [`ensure`] is the one-time repair of a store written by an older version: cleans ids and
//!   names (a `\r`, BOM or stray space made a second key), re-keys every set with the current
//!   [`normalize`](super::normalize), then consolidates. It backs the store up first and runs
//!   once per [`REPAIR_VERSION`] (recorded in `characters.json`).
//! - [`rebuild_from_logs`] re-reads every log of the channel from the start.
//!
//! Backups go to `blueprints/backups/<UTC time>-<reason>/`, a copy of every JSON file of the
//! store as it was before the change. They are never removed automatically.

use super::logscan::{self, ScanReport, Store};
use super::{Character, OwnedSet, SOURCE_LOG, SOURCE_MANUAL, clean_id, clean_name, normalize};
use crate::fsutil;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Bump when [`ensure`] gains a step that stored data needs once.
pub const REPAIR_VERSION: u32 = 1;
pub const BACKUPS: &str = "backups";

/// One character merged into another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Merge {
    pub from: String,
    pub into: String,
    /// Names the merged set added to the kept one.
    pub added: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Consolidated {
    pub merged: Vec<Merge>,
    /// Groups of geids that share a name but no account: kept apart.
    pub same_name: Vec<Vec<String>>,
}

/// Where a backup of the store goes; the time keeps backups apart.
pub fn backup_dir(channel_data: &Path, reason: &str) -> PathBuf {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let stamp = fsutil::rfc3339(secs).replace(':', "-");
    let mut p = super::dir(channel_data)
        .join(BACKUPS)
        .join(format!("{stamp}-{reason}"));
    let mut n = 1;
    while p.exists() {
        n += 1;
        p = super::dir(channel_data)
            .join(BACKUPS)
            .join(format!("{stamp}-{reason}-{n}"));
    }
    p
}

/// Copy every JSON file of the store into `to`. Nothing to copy: no folder is made.
pub fn backup(channel_data: &Path, to: &Path) -> Result<usize, String> {
    if to.exists() {
        // Already taken by an earlier save of the same change: keep the older copy.
        return Ok(0);
    }
    let dir = super::dir(channel_data);
    let rd = match std::fs::read_dir(&dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        if !e.file_type().is_ok_and(|t| t.is_file())
            || p.extension()
                .is_none_or(|x| !x.eq_ignore_ascii_case("json"))
        {
            continue;
        }
        if n == 0 {
            std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
        std::fs::copy(&p, to.join(e.file_name())).map_err(|e| format!("{}: {e}", p.display()))?;
        n += 1;
    }
    Ok(n)
}

/// Merge characters that share an account and a name into the newest of them; list the ones that only
/// share a name. Changes `store` in memory; the next save writes it, backing up first when
/// anything was merged.
pub fn consolidate(channel_data: &Path, store: &mut Store) -> Result<Consolidated, String> {
    let mut out = Consolidated::default();
    // Same account and same name: two independent signals that it is one character with a
    // new geid. Either alone is not enough (a renamed handle, a test account with an old name).
    let mut by_account: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (g, c) in &store.characters.characters {
        let name = normalize(&c.name);
        if let Some(a) = &c.account_id
            && !name.is_empty()
        {
            by_account
                .entry((a.clone(), name))
                .or_default()
                .push(g.clone());
        }
    }
    for geids in by_account.into_values().filter(|v| v.len() > 1) {
        let chars = &store.characters.characters;
        let into = geids
            .iter()
            .max_by(|a, b| {
                chars[*a]
                    .last_seen
                    .cmp(&chars[*b].last_seen)
                    .then_with(|| a.cmp(b))
            })
            .expect("two or more")
            .clone();
        for from in geids.into_iter().filter(|g| *g != into) {
            if store.backup.is_none() {
                store.backup = Some(backup_dir(channel_data, "merge"));
            }
            let set = store.take_set(channel_data, &from)?;
            let added = store.set_mut(channel_data, &into)?.absorb(set);
            merge_character(store, &from, &into);
            out.merged.push(Merge {
                from,
                into: into.clone(),
                added,
            });
        }
    }
    let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (g, c) in &store.characters.characters {
        let k = normalize(&c.name);
        if !k.is_empty() {
            by_name.entry(k).or_default().push(g.clone());
        }
    }
    out.same_name = by_name.into_values().filter(|v| v.len() > 1).collect();
    Ok(out)
}

/// The character record of `from` folds into `into`; every reference follows.
fn merge_character(store: &mut Store, from: &str, into: &str) {
    if let Some(old) = store.characters.characters.remove(from) {
        let keep = store
            .characters
            .characters
            .get_mut(into)
            .expect("kept character");
        if old.last_seen > keep.last_seen {
            keep.name = old.name;
            keep.last_seen = old.last_seen;
        }
        if keep.account_id.is_none() {
            keep.account_id = old.account_id;
        }
    }
    for v in store.characters.aliases.values_mut() {
        if v == from {
            *v = into.to_string();
        }
    }
    store
        .characters
        .aliases
        .insert(from.to_string(), into.to_string());
    store.mark_characters();
    let mut moved = false;
    for f in store.scan.files.values_mut() {
        if f.geid.as_deref() == Some(from) {
            f.geid = Some(into.to_string());
            moved = true;
        }
    }
    if moved {
        store.mark_scan();
    }
}

/// The channel's "whose blueprints" setting names a merged geid: point it at the kept one.
/// Returns true when the setting changed.
pub fn follow_aliases_in_setting(
    channel_data: &Path,
    chars: &super::Characters,
) -> Result<bool, String> {
    if chars.aliases.is_empty() {
        return Ok(false);
    }
    // Every channel reading this store (LIVE's setting, and HOTFIX's kept for a downgrade).
    let mut changed = false;
    for d in super::store_data_dirs(channel_data) {
        let mut st = crate::state::ChannelState::load(&d).map_err(|e| e.to_string())?;
        let Some(g) = st.active_character.clone() else {
            continue;
        };
        let c = chars.canonical(&g);
        if c == g {
            continue;
        }
        st.active_character = Some(c);
        st.save(&d).map_err(|e| e.to_string())?;
        changed = true;
    }
    Ok(changed)
}

/// What [`ensure`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Repaired {
    /// Character records whose id or name had stray characters, or that were the same id twice.
    pub cleaned: usize,
    /// Owned entries re-keyed (or folded together) by the current name matching.
    pub rekeyed: usize,
    /// Owned entries checked.
    pub entries: usize,
    /// Records whose id is not a number (a hand-edited file): kept, not touched.
    pub kept_odd: usize,
    pub merged: Vec<Merge>,
    pub same_name: Vec<Vec<String>>,
    pub backup: Option<PathBuf>,
}

impl Repaired {
    pub fn changed(&self) -> bool {
        self.cleaned > 0 || self.rekeyed > 0 || !self.merged.is_empty()
    }

    /// One line for the activity log (no names, no ids).
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.merged.is_empty() {
            let into: BTreeSet<&str> = self.merged.iter().map(|m| m.into.as_str()).collect();
            parts.push(format!(
                "merged {} characters into {}",
                self.merged.len() + into.len(),
                into.len()
            ));
        }
        if self.cleaned > 0 {
            parts.push(format!("cleaned {} character records", self.cleaned));
        }
        if self.kept_odd > 0 {
            parts.push(format!(
                "{} character records with an unusual id kept as they are",
                self.kept_odd
            ));
        }
        parts.push(format!(
            "{} of {} blueprints re-matched",
            self.rekeyed, self.entries
        ));
        if !self.same_name.is_empty() {
            parts.push(format!(
                "{} names shared by characters of different accounts left apart",
                self.same_name.len()
            ));
        }
        let mut s = parts.join("; ");
        if let Some(first) = s.get(..1) {
            s = first.to_uppercase() + &s[1..];
        }
        s
    }
}

/// The one-time repair of a store written by an older version (see the module docs). Runs
/// when `characters.json` records an older [`REPAIR_VERSION`]; `Ok(None)` when it already ran
/// or there is no store. Changes `store`; the caller saves it (which writes the backup first).
pub fn ensure(channel_data: &Path, store: &mut Store) -> Result<Option<Repaired>, String> {
    if store.characters.repair >= REPAIR_VERSION {
        return Ok(None);
    }
    let dir = super::dir(channel_data);
    let has_store = std::fs::read_dir(&dir).is_ok_and(|mut r| r.next().is_some());
    let mut rep = Repaired::default();
    if !has_store {
        // Nothing to repair or write; the first save of a new store records the version.
        store.characters.repair = REPAIR_VERSION;
        return Ok(Some(rep));
    }
    let b = backup_dir(channel_data, &format!("repair-{REPAIR_VERSION}"));
    rep.backup = Some(b.clone());
    store.backup = Some(b);

    // Ids and names: a record whose id is a number with stray characters is folded into the
    // clean one (with its set, if it had a file). A record whose id is no number at all is
    // kept as it is and counted: dropping it would orphan its set.
    let old = std::mem::take(&mut store.characters.characters);
    for (g, c) in old {
        let Some(id) = clean_id(&g) else {
            rep.kept_odd += 1;
            store.characters.characters.insert(g, c);
            continue;
        };
        if id != g && super::set_path(channel_data, &g).is_ok_and(|p| p.is_file()) {
            let set = store.take_set(channel_data, &g)?;
            store.set_mut(channel_data, &id)?.absorb(set);
        }
        let name = clean_name(&c.name);
        let account_id = c.account_id.as_deref().and_then(clean_id);
        if id != g || name != c.name || account_id != c.account_id {
            rep.cleaned += 1;
        }
        let cleaned = Character {
            account_id,
            name,
            last_seen: c.last_seen,
        };
        match store.characters.characters.get_mut(&id) {
            Some(k) => {
                rep.cleaned += 1;
                if cleaned.last_seen > k.last_seen {
                    k.name = cleaned.name;
                    k.last_seen = cleaned.last_seen;
                }
                if k.account_id.is_none() {
                    k.account_id = cleaned.account_id;
                }
            }
            None => {
                store.characters.characters.insert(id, cleaned);
            }
        }
    }

    // Every set re-keyed by the current matching.
    let geids: Vec<String> = store.characters.characters.keys().cloned().collect();
    for g in &geids {
        // An id that cannot name a file has no set to re-key.
        if super::set_path(channel_data, g).is_err() {
            continue;
        }
        let set = store.set_mut(channel_data, g)?;
        rep.entries += set.entries.len();
        rep.rekeyed += set.rekey();
    }
    let un = store.unattributed_mut(channel_data)?;
    rep.entries += un.entries.len();
    rep.rekeyed += un.rekey();

    let c = consolidate(channel_data, store)?;
    rep.merged = c.merged;
    rep.same_name = c.same_name;
    store.characters.repair = REPAIR_VERSION;
    store.mark_characters();
    Ok(Some(rep))
}

/// Per-character difference of a rebuild or re-import.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CharacterDiff {
    /// geid, or `None` for the blueprints seen before any login.
    pub id: Option<String>,
    pub name: String,
    pub before: usize,
    pub after: usize,
    /// Display names.
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// Snapshot of every set: (character, normalised name -> display name).
pub type Snapshot = BTreeMap<Option<String>, BTreeMap<String, String>>;

/// Load and record every set of the store.
pub fn snapshot(channel_data: &Path, store: &mut Store) -> Result<Snapshot, String> {
    let mut out = Snapshot::new();
    let geids: Vec<String> = store.characters.characters.keys().cloned().collect();
    for g in geids {
        if super::set_path(channel_data, &g).is_err() {
            continue;
        }
        let s = store.set_mut(channel_data, &g)?;
        out.insert(Some(g), names(s));
    }
    let u = store.unattributed_mut(channel_data)?;
    out.insert(None, names(u));
    Ok(out)
}

fn names(s: &OwnedSet) -> BTreeMap<String, String> {
    s.entries
        .iter()
        .map(|(k, e)| (k.clone(), e.name.clone()))
        .collect()
}

/// The difference between two snapshots, by character (merged-away characters count into
/// the character they were merged into).
pub fn diff(store: &Store, before: &Snapshot, after: &Snapshot) -> Vec<CharacterDiff> {
    let mut folded: BTreeMap<Option<String>, BTreeMap<String, String>> = BTreeMap::new();
    for (g, n) in before {
        let k = g.as_deref().map(|g| store.characters.canonical(g));
        folded
            .entry(k)
            .or_default()
            .extend(n.iter().map(|(a, b)| (a.clone(), b.clone())));
    }
    let keys: BTreeSet<Option<String>> = folded.keys().chain(after.keys()).cloned().collect();
    let empty = BTreeMap::new();
    let mut out = Vec::new();
    for k in keys {
        let b = folded.get(&k).unwrap_or(&empty);
        let a = after.get(&k).unwrap_or(&empty);
        let added: Vec<String> = a
            .iter()
            .filter(|(x, _)| !b.contains_key(*x))
            .map(|(_, n)| n.clone())
            .collect();
        let removed: Vec<String> = b
            .iter()
            .filter(|(x, _)| !a.contains_key(*x))
            .map(|(_, n)| n.clone())
            .collect();
        let name = match &k {
            Some(g) => store
                .characters
                .characters
                .get(g)
                .map_or_else(|| g.clone(), |c| c.name.clone()),
            None => String::new(),
        };
        if k.is_none() && a.is_empty() && b.is_empty() {
            continue;
        }
        out.push(CharacterDiff {
            id: k,
            name,
            before: b.len(),
            after: a.len(),
            added,
            removed,
        });
    }
    out
}

/// What [`rebuild_from_logs`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RebuildReport {
    pub characters: Vec<CharacterDiff>,
    pub scan: ScanReport,
    /// `replace`: entries from every source but a mark by hand were dropped first, not only the
    /// log ones.
    pub replace: bool,
}

impl RebuildReport {
    /// Why `replace` must not be written: a log could not be read (or the scan ran out of
    /// time), so starting every set empty would drop what that log holds.
    pub fn replace_refusal(&self) -> Option<String> {
        if !self.replace {
            return None;
        }
        if !self.scan.unread.is_empty() {
            return Some(format!(
                "Replace is refused: {} could not be read, and its blueprints would be lost. Fix that, or re-scan without Replace.",
                self.scan.unread.join(", ")
            ));
        }
        self.scan
            .out_of_time
            .then(|| "Replace is refused: the scan stopped before every log was read.".into())
    }

    pub fn changes(&self) -> bool {
        self.characters
            .iter()
            .any(|c| !c.added.is_empty() || !c.removed.is_empty())
            || !self.scan.merged.is_empty()
    }
}

/// Re-read every log of the channel from the start, rebuilding the log-derived part of the
/// sets: the `log` source is dropped from every entry (entries left with no source go), then
/// the logs are scanned as if never seen. Entries from an import or StarOrg Tools stay, unless
/// `replace`, which starts every set with only what was marked by hand. Changes `store`; the
/// caller saves it, or does not for a dry run. A save backs the store up first.
pub fn rebuild_from_logs(
    channel_dir: &Path,
    channel_data: &Path,
    store: &mut Store,
    replace: bool,
    deadline: Option<Instant>,
) -> Result<RebuildReport, String> {
    let before = snapshot(channel_data, store)?;
    store.backup = Some(backup_dir(channel_data, "rescan"));
    let geids: Vec<String> = store.characters.characters.keys().cloned().collect();
    // The sets as they were, to put back what a log that cannot be read now had given.
    let mut old: Vec<(Option<String>, OwnedSet)> = Vec::new();
    for g in &geids {
        if super::set_path(channel_data, g).is_err() {
            continue;
        }
        let set = store.set_mut(channel_data, g)?;
        old.push((Some(g.clone()), set.clone()));
        strip(set, SOURCE_LOG, replace);
    }
    let un = store.unattributed_mut(channel_data)?;
    old.push((None, un.clone()));
    strip(un, SOURCE_LOG, replace);
    store.scan.files.clear();
    store.mark_scan();
    let scan = logscan::scan(channel_dir, channel_data, store, deadline);
    if !replace && (!scan.unread.is_empty() || scan.out_of_time) {
        let read: BTreeSet<String> = store.scan.files.keys().cloned().collect();
        for (g, set) in old {
            for (k, e) in set.entries {
                let kept: Vec<_> = e
                    .sources
                    .iter()
                    .filter(|x| {
                        x.kind == SOURCE_LOG && x.file.as_ref().is_none_or(|f| !read.contains(f))
                    })
                    .cloned()
                    .collect();
                if kept.is_empty() {
                    continue;
                }
                let target = match &g {
                    Some(g) => {
                        let c = store.characters.canonical(g);
                        store.set_mut(channel_data, &c)?
                    }
                    None => store.unattributed_mut(channel_data)?,
                };
                let mine = target
                    .entries
                    .entry(k)
                    .or_insert_with(|| super::OwnedEntry {
                        sources: Vec::new(),
                        ..e.clone()
                    });
                for x in kept {
                    mine.add_source(x);
                }
            }
        }
    }
    let after = snapshot(channel_data, store)?;
    Ok(RebuildReport {
        characters: diff(store, &before, &after),
        scan,
        replace,
    })
}

/// What [`reset_character`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResetReport {
    pub id: String,
    pub name: String,
    /// The reset time (RFC 3339, UTC): what was received at or before it is gone.
    pub at: String,
    pub before: usize,
    pub after: usize,
    /// Display names removed.
    pub removed: Vec<String>,
}

/// Reset one character's owned blueprints at `at` (RFC 3339, UTC): everything received at or
/// before it goes, from every source, and stays gone when the logs are read again or an older
/// export is imported. Blueprints received later are kept and new ones are added as before.
/// Changes `store`; the caller saves it (a save backs the store up first), or does not for a
/// dry run.
pub fn reset_character(
    channel_data: &Path,
    store: &mut Store,
    who: &str,
    at: &str,
) -> Result<ResetReport, String> {
    let id = store.characters.canonical(who);
    let name = store
        .characters
        .characters
        .get(&id)
        .map(|c| c.name.clone())
        .ok_or_else(|| "no such character".to_string())?;
    store.backup = Some(backup_dir(channel_data, "reset"));
    let set = store.set_mut(channel_data, &id)?;
    let before = set.count();
    let removed = set.reset(at);
    Ok(ResetReport {
        id,
        name,
        at: at.to_string(),
        before,
        after: set.count(),
        removed,
    })
}

/// A reset time from what the user gave: a date (`2026-05-01`, the start of that day, UTC) or
/// a full RFC 3339 UTC time. `None` is not a time this reads.
pub fn parse_reset_time(text: &str) -> Option<String> {
    let t = text.trim();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let date_ok = |d: &str| {
        let p: Vec<&str> = d.split('-').collect();
        p.len() == 3
            && digits(p[0], 4)
            && digits(p[1], 2)
            && digits(p[2], 2)
            && (1..=12).contains(&p[1].parse::<u32>().unwrap_or(0))
            && (1..=31).contains(&p[2].parse::<u32>().unwrap_or(0))
    };
    if date_ok(t) {
        return Some(format!("{t}T00:00:00Z"));
    }
    let (d, rest) = t.split_once('T')?;
    let clock = rest.strip_suffix('Z')?;
    let hms = clock.split('.').next()?;
    let p: Vec<&str> = hms.split(':').collect();
    let ok = date_ok(d)
        && p.len() == 3
        && p.iter().all(|x| digits(x, 2))
        && p[0] < "24"
        && p[1] < "60"
        && p[2] < "61";
    ok.then(|| format!("{d}T{hms}Z"))
}

/// Drop source `kind` from every entry (with `all` every source but [`SOURCE_MANUAL`]: nothing
/// that is read again could bring a mark by hand back); entries left with no source go. Returns the display names removed.
pub fn strip(set: &mut OwnedSet, kind: &str, all: bool) -> Vec<String> {
    let mut removed = Vec::new();
    set.entries.retain(|_, e| {
        if all {
            e.sources.retain(|s| s.kind == SOURCE_MANUAL);
        } else {
            e.sources.retain(|s| s.kind != kind);
        }
        let keep = !e.sources.is_empty();
        if !keep {
            removed.push(e.name.clone());
        }
        keep
    });
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blueprints::{Characters, SOURCE_SMART_CITIZEN, Source, load_characters, load_set};

    /// A reset drops what was received up to its time, keeps what came later, and a re-scan
    /// of the old logs, an old export or a merge does not bring anything back.
    #[test]
    fn reset_drops_the_past_and_it_stays_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let mut store = Store::default();
        store.characters.seen(
            "1001",
            Some("77"),
            "Test_Pilot",
            Some("2026-03-01T00:00:00.000Z"),
        );
        let s = store.set_mut(data, "1001").unwrap();
        s.add("Old Rifle", src(SOURCE_LOG, "2026-01-02T03:04:05.000Z"));
        s.add(
            "Old Import",
            src(SOURCE_SMART_CITIZEN, "2026-01-05T00:00:00Z"),
        );
        s.add("New Helmet", src(SOURCE_LOG, "2026-03-02T00:00:00.000Z"));
        s.add("Both", src(SOURCE_LOG, "2026-01-02T00:00:00.000Z"));
        s.add("Both", src(SOURCE_SMART_CITIZEN, "2026-03-05T00:00:00Z"));
        let rep = reset_character(data, &mut store, "1001", "2026-02-01T00:00:00Z").unwrap();
        assert_eq!((rep.before, rep.after), (4, 2));
        assert_eq!(rep.removed, vec!["Old Import", "Old Rifle"]);
        assert_eq!(rep.name, "Test_Pilot");
        let s = store.set_mut(data, "1001").unwrap();
        // The entry that also has a later source stays, with that source only.
        assert_eq!(s.entries["both"].sources.len(), 1);
        assert_eq!(s.entries["both"].sources[0].kind, SOURCE_SMART_CITIZEN);
        // Old lines are held back, to the second; later ones are taken.
        assert!(!s.add("Old Rifle", src(SOURCE_LOG, "2026-01-02T03:04:05.000Z")));
        assert!(!s.add("Edge", src(SOURCE_LOG, "2026-02-01T00:00:00.999Z")));
        assert!(s.add("After", src(SOURCE_LOG, "2026-02-01T00:00:01.000Z")));
        // Saved with a backup, and an emptied set is still written (it carries the time).
        store.mark_characters();
        store.save(data).unwrap();
        reset_character(data, &mut store, "1001", "2026-12-01T00:00:00Z").unwrap();
        store.mark_characters();
        store.save(data).unwrap();
        let on_disk = load_set(data, "1001").unwrap();
        assert!(on_disk.entries.is_empty());
        assert_eq!(on_disk.reset_at.as_deref(), Some("2026-12-01T00:00:00Z"));
        assert!(crate::blueprints::dir(data).join(BACKUPS).exists());
        // An unknown character is refused.
        assert!(reset_character(data, &mut store, "9", "2026-12-01T00:00:00Z").is_err());
    }

    /// A character that gets a new geid after its reset keeps the reset: the old set merged
    /// into the new one brings back nothing from before it.
    #[test]
    fn a_merge_keeps_the_reset() {
        let mut old = OwnedSet::new(Some("1001"));
        old.add("Old Rifle", src(SOURCE_LOG, "2026-01-02T00:00:00.000Z"));
        old.add("Kept", src(SOURCE_LOG, "2026-04-01T00:00:00.000Z"));
        let mut new = OwnedSet::new(Some("2002"));
        new.reset("2026-02-01T00:00:00Z");
        assert_eq!(new.absorb(old), 1);
        assert_eq!(new.entries.keys().collect::<Vec<_>>(), vec!["kept"]);
        // The later of two resets wins.
        let mut other = OwnedSet::new(Some("3003"));
        other.reset("2026-05-01T00:00:00Z");
        new.absorb(other);
        assert_eq!(new.reset_at.as_deref(), Some("2026-05-01T00:00:00Z"));
        assert!(new.entries.is_empty());
    }

    #[test]
    fn reset_time_is_a_date_or_a_utc_time() {
        assert_eq!(
            parse_reset_time(" 2026-05-01 ").as_deref(),
            Some("2026-05-01T00:00:00Z")
        );
        assert_eq!(
            parse_reset_time("2026-05-01T10:20:30.123Z").as_deref(),
            Some("2026-05-01T10:20:30Z")
        );
        for bad in [
            "",
            "yesterday",
            "2026-13-01",
            "2026-05-01T10:20:30",
            "2026-05-01T25:00:00Z",
            "26-05-01",
        ] {
            assert_eq!(parse_reset_time(bad), None, "{bad}");
        }
    }

    fn src(kind: &str, t: &str) -> Source {
        Source {
            kind: kind.into(),
            time: Some(t.into()),
            marked: None,
            file: None,
        }
    }

    /// The store an older version left after a character reset: two geids of one account
    /// (same name), the import on the old one, and an id and a name with a stray `\r`.
    fn old_store(data: &Path, same_account: bool) {
        let mut c = Characters::default();
        c.characters.insert(
            "1001".into(),
            Character {
                account_id: Some("77".into()),
                name: "Test_Pilot".into(),
                last_seen: Some("2026-01-01T00:00:00.000Z".into()),
            },
        );
        c.characters.insert(
            "2002".into(),
            Character {
                account_id: Some(if same_account { "77" } else { "88" }.into()),
                name: "Test_Pilot\r".into(),
                last_seen: Some("2026-03-01T00:00:00.000Z".into()),
            },
        );
        crate::blueprints::save_characters(data, &c).unwrap();
        let mut a = OwnedSet::new(Some("1001"));
        a.add("Fake Rifle", src(SOURCE_SMART_CITIZEN, "2026-01-05"));
        a.add("Shared Helmet", src(SOURCE_LOG, "2026-01-02"));
        // A key an older normalize left with the `\r` glued on.
        a.entries.insert(
            "old arms\r".into(),
            crate::blueprints::OwnedEntry {
                name: "Old Arms\r".into(),
                ids: vec![],
                ambiguous: false,
                favorite: false,
                sources: vec![src(SOURCE_LOG, "2026-01-03")],
            },
        );
        crate::blueprints::save_set(data, &a).unwrap();
        let mut b = OwnedSet::new(Some("2002"));
        b.add("Shared Helmet", src(SOURCE_LOG, "2026-03-02"));
        b.add("New Legs", src(SOURCE_LOG, "2026-03-03"));
        crate::blueprints::save_set(data, &b).unwrap();
    }

    #[test]
    fn repair_merges_a_reset_character_once_with_a_backup() {
        let d = tempfile::tempdir().unwrap();
        old_store(d.path(), true);
        let before = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!(before.count, 2, "auto picks the new, nearly empty geid");

        let mut s = Store::load(d.path()).unwrap();
        let r = ensure(d.path(), &mut s)
            .unwrap()
            .expect("runs on an old store");
        s.save(d.path()).unwrap();
        assert_eq!(
            r.merged,
            vec![Merge {
                from: "1001".into(),
                into: "2002".into(),
                added: 2
            }]
        );
        assert_eq!(r.cleaned, 1, "the name with a \\r");
        assert_eq!(r.rekeyed, 1, "the key with a \\r");
        assert!(r.same_name.is_empty());
        assert!(
            r.summary().starts_with("Merged 2 characters into 1"),
            "{}",
            r.summary()
        );

        let chars = load_characters(d.path()).unwrap();
        assert_eq!(chars.characters.len(), 1);
        assert_eq!(chars.characters["2002"].name, "Test_Pilot");
        assert_eq!(chars.aliases["1001"], "2002");
        assert_eq!(chars.repair, REPAIR_VERSION);
        let set = load_set(d.path(), "2002").unwrap();
        assert_eq!(
            set.entries.keys().collect::<Vec<_>>(),
            vec!["fake rifle", "new legs", "old arms", "shared helmet"]
        );
        let helmet = &set.entries["shared helmet"];
        assert_eq!(helmet.sources.len(), 1);
        assert_eq!(
            helmet.sources[0].time.as_deref(),
            Some("2026-01-02"),
            "earliest"
        );
        assert!(!crate::blueprints::dir(d.path()).join("1001.json").exists());

        // The backup holds the store as it was.
        let b = r.backup.unwrap();
        assert!(b.starts_with(crate::blueprints::dir(d.path()).join(BACKUPS)));
        let old: Characters = fsutil::read_json(&b.join("characters.json"))
            .unwrap()
            .unwrap();
        assert_eq!(old.characters.len(), 2);
        assert!(b.join("1001.json").is_file() && b.join("2002.json").is_file());

        // Owned now marks what the old geid held; the old id still resolves.
        let after = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!(after.count, 4);
        assert_ne!(after.hash, before.hash, "the channel shows stale");
        assert_eq!(
            crate::blueprints::select(d.path(), Some("1001"))
                .unwrap()
                .characters,
            vec!["2002".to_string()]
        );

        // Idempotent: runs once.
        let mut s = Store::load(d.path()).unwrap();
        assert!(ensure(d.path(), &mut s).unwrap().is_none());
        let backups = std::fs::read_dir(b.parent().unwrap()).unwrap().count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn same_name_on_two_accounts_is_kept_apart() {
        let d = tempfile::tempdir().unwrap();
        old_store(d.path(), false);
        let mut s = Store::load(d.path()).unwrap();
        let r = ensure(d.path(), &mut s).unwrap().unwrap();
        s.save(d.path()).unwrap();
        assert!(r.merged.is_empty());
        assert_eq!(r.same_name, vec![vec!["1001".to_string(), "2002".into()]]);
        assert_eq!(load_characters(d.path()).unwrap().characters.len(), 2);
        assert!(r.summary().contains("left apart"), "{}", r.summary());
    }

    #[test]
    fn empty_store_needs_no_backup() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::load(d.path()).unwrap();
        let r = ensure(d.path(), &mut s).unwrap().unwrap();
        assert!(!r.changed() && r.backup.is_none());
        s.save(d.path()).unwrap();
        assert!(
            !crate::blueprints::dir(d.path()).exists(),
            "nothing written"
        );
    }

    #[test]
    fn strip_keeps_other_sources() {
        let mut s = OwnedSet::new(Some("1"));
        s.add("A", src(SOURCE_LOG, "1"));
        s.add("B", src(SOURCE_SMART_CITIZEN, "1"));
        s.add("B", src(SOURCE_LOG, "1"));
        assert_eq!(strip(&mut s, SOURCE_LOG, false), vec!["A"]);
        assert_eq!(s.entries["b"].sources.len(), 1);
        assert_eq!(strip(&mut s, SOURCE_LOG, true), vec!["B"]);
        assert!(s.entries.is_empty());
    }

    /// A reset that also changed the account: nothing proves it is the same character, so
    /// nothing merges, but `auto` must not pick the empty newest one.
    #[test]
    fn auto_falls_back_from_an_empty_newest_character() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Characters::default();
        c.seen(
            "1001",
            Some("77"),
            "Test_Pilot",
            Some("2026-01-01T00:00:00Z"),
        );
        c.seen(
            "2002",
            Some("88"),
            "Test_Pilot",
            Some("2026-02-01T00:00:00Z"),
        );
        c.seen(
            "3003",
            Some("99"),
            "Other_Pilot",
            Some("2026-03-01T00:00:00Z"),
        );
        crate::blueprints::save_characters(d.path(), &c).unwrap();
        let mut a = OwnedSet::new(Some("1001"));
        a.add("Fake Rifle", src(SOURCE_SMART_CITIZEN, "2026-01-05"));
        crate::blueprints::save_set(d.path(), &a).unwrap();
        let s = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!(s.characters, vec!["1001".to_string()]);
        assert_eq!(s.fallback_from.as_deref(), Some("3003"));
        assert_eq!(s.count, 1);
        // The most recent owner wins over an older one.
        let mut b = OwnedSet::new(Some("2002"));
        b.add("Other Thing", src(SOURCE_LOG, "2026-02-02"));
        crate::blueprints::save_set(d.path(), &b).unwrap();
        let s = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!(s.characters, vec!["2002".to_string()]);
        // The newest owns something: no fallback; a manual pick never falls back.
        let mut n = OwnedSet::new(Some("3003"));
        n.add("New Thing", src(SOURCE_LOG, "2026-03-02"));
        crate::blueprints::save_set(d.path(), &n).unwrap();
        let s = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!(
            (s.characters, s.fallback_from),
            (vec!["3003".to_string()], None)
        );
        std::fs::remove_file(crate::blueprints::dir(d.path()).join("3003.json")).unwrap();
        let s = crate::blueprints::select(d.path(), Some("3003")).unwrap();
        assert_eq!((s.count, s.fallback_from), (0, None));
    }

    /// The channel setting naming the old geid follows the merge.
    #[test]
    fn setting_follows_a_merge() {
        let d = tempfile::tempdir().unwrap();
        old_store(d.path(), true);
        let mut st = crate::state::ChannelState::load(d.path()).unwrap();
        st.active_character = Some("1001".into());
        st.save(d.path()).unwrap();
        let mut s = Store::load(d.path()).unwrap();
        ensure(d.path(), &mut s).unwrap();
        s.save(d.path()).unwrap();
        let st = crate::state::ChannelState::load(d.path()).unwrap();
        assert_eq!(st.active_character.as_deref(), Some("2002"));
        let sel = crate::blueprints::select(d.path(), st.active_character.as_deref()).unwrap();
        assert_eq!(sel.count, 4);
    }

    /// A record whose id is not a number is kept (with its set), not dropped; a character
    /// with no blueprints gets no empty set file.
    #[test]
    fn odd_ids_are_kept_and_empty_sets_not_written() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Characters::default();
        for (g, n) in [("abc1", "Odd"), ("1001", "Empty_Pilot")] {
            c.characters.insert(
                g.into(),
                Character {
                    account_id: None,
                    name: n.into(),
                    last_seen: None,
                },
            );
        }
        crate::blueprints::save_characters(d.path(), &c).unwrap();
        let mut odd = OwnedSet::new(Some("abc1"));
        odd.add("Kept Thing", src(SOURCE_LOG, "1"));
        crate::blueprints::save_set(d.path(), &odd).unwrap();
        let mut s = Store::load(d.path()).unwrap();
        let r = ensure(d.path(), &mut s).unwrap().unwrap();
        s.save(d.path()).unwrap();
        assert_eq!(r.kept_odd, 1);
        assert!(r.summary().contains("unusual id"), "{}", r.summary());
        let chars = load_characters(d.path()).unwrap();
        assert!(chars.characters.contains_key("abc1"));
        assert_eq!(load_set(d.path(), "abc1").unwrap().entries.len(), 1);
        let dir = crate::blueprints::dir(d.path());
        assert!(!dir.join("1001.json").exists(), "no empty set file");
        assert!(!dir.join(crate::blueprints::UNATTRIBUTED_JSON).exists());
    }

    /// A log that cannot be read: Replace is refused; a plain re-scan keeps what it gave.
    #[cfg(unix)]
    #[test]
    fn rescan_keeps_what_an_unreadable_log_gave() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let ch = d.path().join("LIVE");
        std::fs::create_dir_all(ch.join("logbackups")).unwrap();
        let data = d.path().join("data");
        let login = "<2026-01-02T03:04:05.000Z> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name Test_Pilot - state STATE_CURRENT [Login]\n";
        let bp = |n: &str| {
            format!(
                "<2026-01-02T03:05:00.000Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {n}: \" [1] to queue.\n"
            )
        };
        let old = ch.join("logbackups/old.log");
        std::fs::write(&old, format!("{login}{}", bp("Old Arms"))).unwrap();
        std::fs::write(ch.join("Game.log"), format!("{login}{}", bp("New Legs"))).unwrap();
        let mut s = Store::load(&data).unwrap();
        logscan::scan(&ch, &data, &mut s, None);
        s.save(&data).unwrap();
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&old).is_ok() {
            return; // root reads anything
        }
        let mut s = Store::load(&data).unwrap();
        let r = rebuild_from_logs(&ch, &data, &mut s, true, None).unwrap();
        assert_eq!(r.scan.unread, vec!["logbackups/old.log".to_string()]);
        assert!(r.replace_refusal().unwrap().contains("could not be read"));
        let mut s = Store::load(&data).unwrap();
        let r = rebuild_from_logs(&ch, &data, &mut s, false, None).unwrap();
        assert!(r.replace_refusal().is_none());
        assert!(!r.scan.warnings.is_empty());
        assert!(r.characters.iter().all(|c| c.removed.is_empty()), "{r:?}");
        s.save(&data).unwrap();
        assert_eq!(
            load_set(&data, "1001")
                .unwrap()
                .entries
                .keys()
                .collect::<Vec<_>>(),
            vec!["new legs", "old arms"]
        );
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    /// Another character's set that does not read (truncated file, or an id kept by the repair
    /// that cannot name a file) counts as none with a warning; picking and select still work.
    #[test]
    fn unreadable_other_sets_do_not_fail_auto() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Characters::default();
        c.seen(
            "1001",
            Some("77"),
            "Old_Pilot",
            Some("2026-01-01T00:00:00Z"),
        );
        c.seen(
            "2002",
            Some("88"),
            "Broken_Pilot",
            Some("2026-02-01T00:00:00Z"),
        );
        c.seen(
            "3003",
            Some("99"),
            "New_Pilot",
            Some("2026-03-01T00:00:00Z"),
        );
        c.characters.insert(
            "ab-c".into(),
            Character {
                account_id: None,
                name: "Odd_Pilot".into(),
                last_seen: Some("2026-02-15T00:00:00Z".into()),
            },
        );
        crate::blueprints::save_characters(d.path(), &c).unwrap();
        let mut a = OwnedSet::new(Some("1001"));
        a.add("Fake Rifle", src(SOURCE_LOG, "1"));
        crate::blueprints::save_set(d.path(), &a).unwrap();
        let dir = crate::blueprints::dir(d.path());
        std::fs::write(dir.join("2002.json"), b"{\"schema\": 1, \"entries\": {").unwrap();

        let p = crate::blueprints::auto_character(d.path(), &load_characters(d.path()).unwrap())
            .unwrap();
        assert_eq!(p.used.as_deref(), Some("1001"));
        assert_eq!(p.fallback_from.as_deref(), Some("3003"));
        assert_eq!(p.warnings.len(), 2, "{:?}", p.warnings);
        assert!(
            p.warnings
                .iter()
                .any(|w| w.contains("Broken_Pilot") && w.contains("EOF"))
        );
        assert!(
            p.warnings
                .iter()
                .any(|w| w.contains("Odd_Pilot") && w.contains("bad character id"))
        );

        let s = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!((s.count, s.warnings.len()), (1, 2));
        // `any` reads every set: the broken ones count as none, the rest is used.
        let any = crate::blueprints::select(d.path(), Some("any")).unwrap();
        assert_eq!(any.count, 1);
        assert_eq!(any.warnings.len(), 2);
        // The newest's own set broken: still no error.
        std::fs::write(dir.join("3003.json"), b"nope").unwrap();
        let s = crate::blueprints::select(d.path(), None).unwrap();
        assert_eq!(s.characters, vec!["1001".to_string()]);
    }

    /// A character that owns far more than the one auto uses is pointed out.
    #[test]
    fn a_much_larger_other_set_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Characters::default();
        c.seen(
            "1001",
            Some("77"),
            "Big_Pilot",
            Some("2026-01-01T00:00:00Z"),
        );
        c.seen(
            "2002",
            Some("88"),
            "New_Pilot",
            Some("2026-02-01T00:00:00Z"),
        );
        crate::blueprints::save_characters(d.path(), &c).unwrap();
        let mut big = OwnedSet::new(Some("1001"));
        for i in 0..20 {
            big.add(&format!("Thing {i}"), src(SOURCE_LOG, "1"));
        }
        crate::blueprints::save_set(d.path(), &big).unwrap();
        let mut small = OwnedSet::new(Some("2002"));
        small.add("One Thing", src(SOURCE_LOG, "1"));
        crate::blueprints::save_set(d.path(), &small).unwrap();
        let chars = load_characters(d.path()).unwrap();
        let p = crate::blueprints::auto_character(d.path(), &chars).unwrap();
        assert_eq!(p.used.as_deref(), Some("2002"));
        assert_eq!((p.fallback_from, p.larger.as_deref()), (None, Some("1001")));
        // Comparable sizes: nothing to point out.
        for i in 0..18 {
            small.add(&format!("Other {i}"), src(SOURCE_LOG, "1"));
        }
        crate::blueprints::save_set(d.path(), &small).unwrap();
        let p = crate::blueprints::auto_character(d.path(), &chars).unwrap();
        assert_eq!(p.larger, None);
    }
}
