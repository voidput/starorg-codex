//! The copies on disk: `<root>/<set>/<UTC time>-<reason>/`, each with a `copy.json` and its files
//! under `files/`. The app's own folder and the folder a player picked have the same layout.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use starorg_core::fsutil;

use super::Reason;
use super::files::{Read, USER_CFG, valid_path};
use crate::contract::types::Build;

/// Kept whatever their age.
pub const KEEP_NEWEST: usize = 20;
/// The newest copy of each of the last so many days is kept too.
pub const KEEP_DAYS: u64 = 14;
/// How long a copy taken before a restore is kept.
pub const KEEP_BEFORE_RESTORE_DAYS: u64 = 30;
const DAY: u64 = 86_400;

const COPY_JSON: &str = "copy.json";
const FILES: &str = "files";
const SCHEMA: u32 = 1;
/// A `copy.json` lists at most some thousand files.
const COPY_JSON_LIMIT: u64 = 8 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRecord {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// `copy.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub set: String,
    /// The channels these files belonged to.
    pub channels: Vec<String>,
    pub reason: Reason,
    /// When the files were read, Unix seconds.
    pub taken_at: u64,
    /// When the files were last found to be the same; the time a list shows.
    pub time: u64,
    pub app_version: String,
    pub build: Option<Build>,
    /// Files left out: too large, or not readable then.
    #[serde(default)]
    pub left_out: u32,
    /// The game wrote while the files were read.
    #[serde(default)]
    pub while_writing: bool,
    pub files: Vec<FileRecord>,
}

/// One copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Manifest,
}

impl Copy {
    pub fn bytes(&self) -> u64 {
        self.manifest.files.iter().map(|f| f.size).sum()
    }

    /// A file of the copy, checked against its record. `None`: not in the copy, or damaged.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let rec = self.manifest.files.iter().find(|f| f.path == path)?;
        let at = join(&self.dir.join(FILES), path)?;
        let bytes = fsutil::read_limited(&at, super::files::MAX_FILE).ok()??;
        (bytes.len() as u64 == rec.size && fsutil::sha256_hex(&bytes) == rec.sha256)
            .then_some(bytes)
    }

    /// The copy's file whose path is `path` in any case.
    pub fn find(&self, path: &str) -> Option<&FileRecord> {
        self.manifest
            .files
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(path))
    }
}

fn join(base: &Path, path: &str) -> Option<PathBuf> {
    valid_path(path).then(|| path.split('/').fold(base.to_path_buf(), |p, c| p.join(c)))
}

/// Whether a request's copy id is one plain folder name of ours.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id.as_bytes()[0].is_ascii_digit()
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The copies of a set, oldest first. A folder that is not a copy of this set is not listed.
pub fn list(root: &Path, set: &str) -> Vec<Copy> {
    let Ok(rd) = std::fs::read_dir(root.join(set)) else {
        return Vec::new();
    };
    let mut out: Vec<Copy> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_string();
            if !valid_id(&id) || !e.file_type().ok()?.is_dir() {
                return None;
            }
            load(&e.path(), set).map(|manifest| Copy {
                id,
                dir: e.path(),
                manifest,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.manifest.time, &a.id).cmp(&(b.manifest.time, &b.id)));
    out
}

fn load(dir: &Path, set: &str) -> Option<Manifest> {
    let bytes = fsutil::read_limited(&dir.join(COPY_JSON), COPY_JSON_LIMIT).ok()??;
    let m: Manifest = serde_json::from_slice(&bytes).ok()?;
    (m.schema == SCHEMA && m.set == set && m.files.iter().all(|f| valid_path(&f.path))).then_some(m)
}

pub fn find(root: &Path, set: &str, id: &str) -> Option<Copy> {
    list(root, set).into_iter().find(|c| c.id == id)
}

/// The set folders of an install's copies.
pub fn set_keys(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|k| super::valid_key(k))
        .collect();
    out.sort();
    out
}

/// What a copy is of, besides its files.
#[derive(Debug, Clone)]
pub struct About {
    pub set: String,
    pub channels: Vec<String>,
    pub reason: Reason,
    pub now: u64,
    pub app_version: String,
    pub build: Option<Build>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// A new copy.
    New(Copy),
    /// The files are the ones of the newest copy: its time moved.
    Same(Copy),
    /// There is no file to copy. Never stored: it would push a good copy out.
    Nothing,
}

/// Keeps what was read. A copy equal to the set's newest one only moves that one's time, but for a
/// copy taken before a restore, which is always its own.
pub fn save(root: &Path, about: &About, read: &Read) -> std::io::Result<Saved> {
    if read.files.is_empty() {
        return Ok(Saved::Nothing);
    }
    let records: Vec<FileRecord> = read
        .files
        .iter()
        .map(|f| FileRecord {
            path: f.path.clone(),
            size: f.bytes.len() as u64,
            sha256: f.sha256.clone(),
        })
        .collect();
    let left_out = read.too_large + read.unread;
    let all = list(root, &about.set);
    if about.reason != Reason::BeforeRestore
        && let Some(newest) = all.last()
        && newest.manifest.files == records
        && newest.manifest.left_out == left_out
    {
        let mut c = newest.clone();
        c.manifest.time = c.manifest.time.max(about.now);
        fsutil::write_json(&c.dir.join(COPY_JSON), &c.manifest)?;
        return Ok(Saved::Same(c));
    }
    let base = format!("{}-{}", fsutil::stamp(about.now), about.reason.slug());
    let dir = root.join(&about.set);
    let mut id = base.clone();
    let mut n = 2;
    while dir.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let manifest = Manifest {
        schema: SCHEMA,
        set: about.set.clone(),
        channels: about.channels.clone(),
        reason: about.reason,
        taken_at: about.now,
        time: about.now,
        app_version: about.app_version.clone(),
        build: about.build.clone(),
        left_out,
        while_writing: read.changing,
        files: records,
    };
    let files: Vec<(&str, &[u8])> = read
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.bytes.as_slice()))
        .collect();
    write(&dir, &id, &manifest, &files)?;
    Ok(Saved::New(Copy {
        dir: dir.join(&id),
        id,
        manifest,
    }))
}

/// Writes a copy beside its place, then renames it: a list never shows half of one.
fn write(dir: &Path, id: &str, m: &Manifest, files: &[(&str, &[u8])]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{id}.tmp-{}", std::process::id()));
    let done = (|| {
        // Made new, never one that is there already.
        std::fs::create_dir(&tmp)?;
        for (path, bytes) in files {
            let at = join(&tmp.join(FILES), path)
                .ok_or_else(|| std::io::Error::other("not a path a copy may hold"))?;
            fsutil::write_atomic(&at, bytes)?;
        }
        fsutil::write_json(&tmp.join(COPY_JSON), m)?;
        fsutil::rename_retry(&tmp, &dir.join(id))?;
        fsutil::fsync_dir(dir)
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    done
}

/// Writes `copy` into the player's folder as well, or moves its time there.
pub fn mirror(root: &Path, copy: &Copy) -> std::io::Result<()> {
    let m = &copy.manifest;
    let there = root.join(&m.set).join(&copy.id);
    if load(&there, &m.set).is_some_and(|t| t.files == m.files) {
        return fsutil::write_json(&there.join(COPY_JSON), m);
    }
    if there.exists() {
        return Err(std::io::Error::other("something else has the copy's name"));
    }
    let mut files = Vec::new();
    for f in &m.files {
        let bytes = copy
            .read(&f.path)
            .ok_or_else(|| std::io::Error::other("the copy could not be read again"))?;
        files.push((f.path.as_str(), bytes));
    }
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    write(&root.join(&m.set), &copy.id, m, &files)
}

/// The ids that stay: the newest [`KEEP_NEWEST`], the newest of each of the last [`KEEP_DAYS`]
/// days, and every copy of the last [`KEEP_BEFORE_RESTORE_DAYS`] days taken before a restore.
/// `all` is oldest first.
pub fn keep(all: &[Copy], now: u64) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = all
        .iter()
        .rev()
        .take(KEEP_NEWEST)
        .map(|c| c.id.clone())
        .collect();
    let today = now / DAY;
    let mut days: BTreeMap<u64, &str> = BTreeMap::new();
    for c in all {
        let day = c.manifest.time / DAY;
        if day + KEEP_DAYS > today {
            // The newest of a day comes last.
            days.insert(day, &c.id);
        }
    }
    out.extend(days.into_values().map(str::to_string));
    out.extend(
        all.iter()
            .filter(|c| {
                c.manifest.reason == Reason::BeforeRestore
                    && c.manifest.time + KEEP_BEFORE_RESTORE_DAYS * DAY >= now
            })
            .map(|c| c.id.clone()),
    );
    out
}

/// Deletes the copies of a set that are past keeping. Run after a new copy is there, never before.
pub fn prune(root: &Path, set: &str, now: u64) -> std::io::Result<usize> {
    let all = list(root, set);
    let stay = keep(&all, now);
    let mut gone = 0;
    for c in all.iter().filter(|c| !stay.contains(&c.id)) {
        remove(c)?;
        gone += 1;
    }
    Ok(gone)
}

/// Removes what a copy that was cut off (a crash, a power cut) left half written. The app's own
/// folder only.
pub fn clean(root: &Path, set: &str) {
    for e in std::fs::read_dir(root.join(set))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') && name.contains(".tmp-") && plain_dir(&e.path()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Deletes a copy: the files it lists, its `copy.json`, and the folders that are empty then. A
/// file someone else put there stays, and nothing is deleted through a link.
pub fn remove(copy: &Copy) -> std::io::Result<()> {
    let base = copy.dir.join(FILES);
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::from([base.clone()]);
    for f in &copy.manifest.files {
        let Some(at) = join(&base, &f.path) else {
            continue;
        };
        let above: Vec<&Path> = at
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(&base))
            .collect();
        if !above.iter().all(|p| plain_dir(p)) {
            continue;
        }
        match fsutil::remove_retry(&at) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        dirs.extend(above.into_iter().map(Path::to_path_buf));
    }
    fsutil::remove_retry(&copy.dir.join(COPY_JSON))?;
    // The deepest first; one that still holds something stays.
    for d in dirs.iter().rev() {
        let _ = std::fs::remove_dir(d);
    }
    let _ = std::fs::remove_dir(&copy.dir);
    Ok(())
}

fn plain_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Written by a version whose copy taken before a restore does not say that its `user/` folder is
/// a shared one.
fn before_2_3(app_version: &str) -> bool {
    ["2.1.", "2.2."].iter().any(|v| app_version.starts_with(v))
}

/// The paths of `copy` that are new or other than in `before`, and those only `before` has.
pub fn changed(before: Option<&Copy>, copy: &Copy) -> Vec<String> {
    let map = |c: &Copy| -> BTreeMap<String, String> {
        c.manifest
            .files
            .iter()
            .map(|f| (f.path.clone(), f.sha256.clone()))
            .collect()
    };
    let Some(before) = before else {
        return Vec::new();
    };
    let (mut old, mut new) = (map(before), map(copy));
    // A copy taken before a restore into a channel that shares its `user/` folder holds that folder
    // too (it names the channels sharing it); the channel's own copies hold its `USER.cfg` alone.
    // Between such two only `USER.cfg` is compared: the folder is not one of the set's files.
    // Before 2.3 such a copy named one channel only ([`before_2_3`]).
    let wide = |c: &Copy| {
        c.manifest.reason == Reason::BeforeRestore
            && (c.manifest.channels.len() > 1 || before_2_3(&c.manifest.app_version))
    };
    let narrow = |c: &Copy| {
        c.manifest.reason != Reason::BeforeRestore
            && c.manifest.files.iter().all(|f| f.path == USER_CFG)
    };
    if (wide(before) && narrow(copy)) || (narrow(before) && wide(copy)) {
        old.retain(|p, _| p == USER_CFG);
        new.retain(|p, _| p == USER_CFG);
    }
    let mut out: BTreeSet<String> = new
        .iter()
        .filter(|(p, s)| old.get(*p) != Some(s))
        .map(|(p, _)| p.clone())
        .collect();
    out.extend(old.keys().filter(|p| !new.contains_key(*p)).cloned());
    out.into_iter().collect()
}
