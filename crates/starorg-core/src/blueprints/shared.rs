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
//! - Each channel keeps its own "whose blueprints" setting (`active_character` in its
//!   `channel.toml`): it picks among the shared characters.
//!
//! Older versions kept a separate store in `channels/<install-id>/HOTFIX/blueprints/`.
//! [`merge_into`] unions it into LIVE's once: per character, the earliest time per source kind,
//! nothing dropped (the newer of two blueprint resets counts for both sets, as in any merge of
//! one character's sets). The old files are left as they are, so an older version still reads
//! them after a downgrade; a [`MARKER`] beside them records what was merged (each file's size
//! and time). When those files change after that (an older version wrote them again), the next
//! read merges them again, which only adds what is new. LIVE's store is backed up first
//! (`backups/<time>-hotfix-merge/`) and every file is written whole (temporary file, then
//! renamed), the marker last: a merge that stops half-way is simply done again. An old file
//! that does not read leaves both stores untouched and is reported on every scan until it is
//! fixed or removed.

use super::logscan::{CutName, SCAN_PARSER, SCAN_RULE, ScanState, Store};
use super::{CHARACTERS_JSON, Characters, OwnedSet, SCAN_JSON, SOURCE_LOG, UNATTRIBUTED_JSON};
use crate::fsutil;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Beside the old HOTFIX files once they are merged into LIVE's store.
pub const MARKER: &str = "merged-into-live.json";

/// How a scan warning about an old HOTFIX file that does not read starts.
pub const NOT_MERGED: &str =
    "the HOTFIX blueprints were not merged into LIVE's, both are as they were";

/// One old file as it was when merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStamp {
    pub name: String,
    pub size: u64,
    pub mtime_ns: u128,
}

/// [`MARKER`]'s content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub schema: u32,
    /// The store it went to, e.g. `LIVE`.
    pub into: String,
    /// RFC 3339, UTC.
    pub merged_at: String,
    /// The old files as merged; a change to any of them merges again.
    pub files: Vec<FileStamp>,
    /// Characters LIVE's store did not have.
    pub characters: usize,
    /// Blueprints (names) LIVE's store did not have, over every set.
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

/// The JSON files of an old store folder (the marker aside), sorted by name.
fn stamp(dir: &Path) -> Vec<FileStamp> {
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
            Some(FileStamp {
                name,
                size: m.len(),
                mtime_ns,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// An old store not merged yet (or changed since): its channel, folder and files.
fn pending(channel_data: &Path) -> Option<(String, PathBuf, Vec<FileStamp>)> {
    old_dirs(channel_data).into_iter().find_map(|(ch, dir)| {
        let files = stamp(&dir);
        if files.is_empty() {
            return None;
        }
        let done = fsutil::read_json::<Marker>(&dir.join(MARKER))
            .ok()
            .flatten()
            .is_some_and(|m| m.files == files);
        (!done).then_some((ch, dir, files))
    })
}

/// An old HOTFIX store waits to be merged into this channel's store.
pub fn is_pending(channel_data: &Path) -> bool {
    pending(channel_data).is_some()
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

/// Merge the old HOTFIX store into `store` (this channel's store, LIVE's for LIVE or HOTFIX)
/// when it has not been, or changed since (see the module docs). The caller holds the store's
/// lock and saves `store`; the save backs LIVE's store up first and writes the [`MARKER`] last.
/// `Ok(None)`: nothing to merge. `Err`: an old file does not read; `store` is unchanged.
pub fn merge_into(channel_data: &Path, store: &mut Store) -> Result<Option<HotfixMerge>, String> {
    let Some((ch, dir, files)) = pending(channel_data) else {
        return Ok(None);
    };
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

    let into = super::store_channel(&ch).to_string();
    let mut rep = HotfixMerge {
        from: ch.clone(),
        into: into.clone(),
        ..HotfixMerge::default()
    };
    if store.backup.is_none() {
        store.backup = Some(super::repair::backup_dir(channel_data, "hotfix-merge"));
    }
    for (g, c) in chars.characters {
        let id = super::clean_id(&g).unwrap_or(g);
        let k = store.characters.canonical(&id);
        match store.characters.characters.get_mut(&k) {
            Some(mine) => {
                if c.last_seen > mine.last_seen {
                    mine.name = c.name;
                    mine.last_seen = c.last_seen;
                }
                if mine.account_id.is_none() {
                    mine.account_id = c.account_id;
                }
            }
            None => {
                store.characters.characters.insert(k, c);
                rep.characters += 1;
            }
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
        }
    }
    store.mark_characters();
    for (g, mut set) in sets {
        let id = super::clean_id(&g).unwrap_or(g);
        let k = store.characters.canonical(&id);
        set.rekey();
        own_log_files(&mut set, &ch);
        set.geid = Some(k.clone());
        rep.added += store.set_mut(channel_data, &k)?.absorb(set);
    }
    if let Some(mut un) = unattributed.filter(|u| !u.entries.is_empty() || u.reset_at.is_some()) {
        un.rekey();
        own_log_files(&mut un, &ch);
        un.geid = None;
        rep.added += store.unattributed_mut(channel_data)?.absorb(un);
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
            f.older_parser |= st.parser < SCAN_PARSER;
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
    store.merged_marker = Some((
        dir.join(MARKER),
        Marker {
            schema: 1,
            into,
            merged_at: fsutil::rfc3339(fsutil::unix_now()),
            files,
            characters: rep.characters,
            added: rep.added,
            unannounced: false,
        },
    ));
    Ok(Some(rep))
}

/// A merge a read did and nobody reported yet ([`Marker::unannounced`]), as [`merge_into`]
/// would have reported it; `store`'s next save marks it reported. For a scan, after a
/// [`merge_into`] that found nothing to merge.
pub fn take_unannounced(channel_data: &Path, store: &mut Store) -> Option<HotfixMerge> {
    old_dirs(channel_data).into_iter().find_map(|(ch, dir)| {
        let p = dir.join(MARKER);
        let mut m = fsutil::read_json::<Marker>(&p).ok().flatten()?;
        if !m.unannounced || m.files != stamp(&dir) {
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

/// The blueprint lock of a channel data folder laid out as `<data>/channels/<id>/<CHANNEL>`.
fn lock_path(channel_data: &Path) -> Option<PathBuf> {
    let ch = channel_data.file_name()?.to_str()?;
    let install = channel_data.parent()?;
    let id = install.file_name()?.to_str()?;
    let channels = install.parent()?;
    if channels.file_name()? != crate::appdirs::CHANNELS {
        return None;
    }
    let locks = crate::appdirs::locks_in(channels.parent()?);
    Some(crate::appdirs::blueprint_lock_in(&locks, id, ch))
}

/// [`merge_into`] for a reader: under the store's lock, loaded and saved here. Skipped
/// (`Ok(None)`) when nothing waits, when the folder is not laid out as the app's, or while
/// anyone holds the lock (that writer's scan merges, or the next read does).
pub fn ensure_merged(channel_data: &Path) -> Result<Option<HotfixMerge>, String> {
    if !is_pending(channel_data) {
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
    if let Some((_, m)) = &mut store.merged_marker {
        m.unannounced = true;
    }
    if r.is_some() {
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
        // A save that stopped before the marker: merged again, nothing new.
        std::fs::remove_file(l.hot.join("blueprints").join(MARKER)).unwrap();
        assert_eq!(merge(&l.live).unwrap().added, 0);
        assert_eq!(
            std::fs::read(l.live.join(format!("blueprints/{A}.json"))).unwrap(),
            after
        );
    }

    #[test]
    fn an_old_file_written_again_after_a_downgrade_is_merged_again() {
        let l = layout();
        let c = chars(&[(A, "Pilot_A", "2026-11-01T00:00:00Z")]);
        old_hotfix(
            &l.hot,
            &c,
            &[set(
                A,
                &[("First", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None))],
            )],
        );
        merge(&l.live).unwrap();
        // The older version reads its own HOTFIX folder and adds a blueprint there.
        old_hotfix(
            &l.hot,
            &c,
            &[set(
                A,
                &[
                    ("First", src(SOURCE_LOG, "2026-11-01T01:00:00Z", None)),
                    (
                        "Second Blueprint Name",
                        src(SOURCE_LOG, "2026-11-02T01:00:00Z", None),
                    ),
                ],
            )],
        );
        assert!(is_pending(&l.live));
        assert_eq!(merge(&l.live).unwrap().added, 1);
        assert_eq!(names(&l.live, A), ["first", "second blueprint name"]);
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
            f.older_parser && !f.older_rule,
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
}
