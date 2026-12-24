//! The pack store, `<data>/packs/` (v2-content-packs.md section 4):
//!
//! ```text
//! packs/
//!   installed.json      id, version, sha256, origin, kinds switched on, and what each holds
//!   <id>/<version>/     unpacked from the checked copy in memory, files read-only (or
//!                       `<version>~<8 hex>` when that name is taken)
//!   dev/<folder>/       a pack folder dropped in by hand: read again on every look, "local"
//! ```
//!
//! - Installing writes only below `packs/` and turns nothing on. The order is safe against a
//!   crash at any step: the files into a staging folder, renamed to a folder name nothing has
//!   (never over an older copy, whatever its version or its case), then `installed.json`
//!   atomically, which is the switch from the old copy to the new, and only then is the old
//!   copy deleted. A failure before the switch takes the new folder away again.
//! - Every folder the store writes holds a marker ([`MARKER`]) naming its own place and each file
//!   written, with its SHA-256. Only a folder with the right marker is ever cleared, by remove or
//!   by [`Store::sweep`], which clears what a crash left when the store is opened, and only of
//!   the files the marker names, as they were written. Anything else in it stays, and the folder
//!   with it. A folder the user put there stays, and a link is never followed.
//! - `installed.json` is changed, not rewritten from what this version understands: an entry it
//!   cannot read, a kind it does not know and any other field go back as they came. When the
//!   file does not read at all nothing writes over it ([`InstallError::Unreadable`]) until the
//!   user asks for a clean list ([`Store::start_clean`]), which keeps the file under another name
//!   and deletes no pack folder.
//! - The names the store uses for itself ([`reserved`]) are never a pack id.
//! - A pack id that is installed is never replaced silently: the caller has to say `replace`.
//!   On a replace, a look or panel of the same file keeps its id (layouts keep pointing at
//!   it); every other look or panel gets a fresh id. The pack's own ids are never used.
//! - Every read of a stored file checks it against the SHA-256 kept at install.
//! - Removing a pack removes its entry, then its folder. Copies the user made from it are
//!   elsewhere and stay.

use super::manifest;
use super::read::LegacyVoice;
use super::{PackContents, PackDoc, PackInfo, PackKind, PackOrigin, PackSkip, PackSound};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_core::fsutil;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The index file.
pub const INSTALLED: &str = "installed.json";
/// The folder for packs being made.
pub const DEV: &str = "dev";
/// A folder being written, before it is renamed into place: this and 12 hex digits.
const STAGING: &str = ".staging-";
/// Kept for folders on their way out; no pack may take the name.
const TRASH: &str = ".trash-";
/// The file in each folder the store writes: what it is and where it belongs. Written first,
/// deleted last, so a folder that is half there still says whose it is.
pub const MARKER: &str = ".codex-pack";
/// Names in `packs/` that are the store's own, and beginnings of such names.
const RESERVED: [&str; 2] = [INSTALLED, DEV];
const RESERVED_PREFIXES: [&str; 3] = [STAGING, TRASH, DAMAGED];
/// A list that was put aside by [`Store::start_clean`]: this, the time in Unix ms, a counter when
/// that name is taken, then `.json`. Never replaced or deleted.
pub const DAMAGED: &str = "installed.damaged-";
/// In the index: version folders (`<id>/<folder>`) a list put aside may have named, which the
/// sweep leaves alone for good.
const KEPT_FOLDERS: &str = "kept_folders";
/// Largest marker read (a pack's 256 files, a line each).
const MARKER_MAX: u64 = 128 * 1024;
/// Most skipped files kept of a pack.
const SKIPPED_MAX: usize = super::archive::FILES_MAX + manifest::KINDS_MAX;
/// Longest reason shown for a skipped file.
const REASON_MAX: usize = 300;

/// Whether `name` is one the store uses in `packs/` for itself: never a pack's id (its folder's
/// name), new or older kind (`manifest::valid_id`, `manifest::valid_legacy_id`).
pub fn reserved(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    RESERVED.contains(&name.as_str()) || RESERVED_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Largest `installed.json` read.
const INSTALLED_MAX: u64 = 4 * 1024 * 1024;
/// Most dev folders looked at.
const DEV_MAX: usize = 32;

/// Held while `installed.json` is read and written again.
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One installed pack, as `installed.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub version: String,
    /// Its folder below `<id>/`: the version, or `<version>~<8 hex>` (see [`Store::install`]).
    #[serde(default)]
    pub folder: String,
    pub sha256: String,
    pub origin: PackOrigin,
    /// Unix seconds.
    pub installed_at: u64,
    pub info: PackInfo,
    pub kinds: Vec<PackKind>,
    /// The kinds offered in the app (each has its own switch; all on after install).
    pub kinds_on: Vec<PackKind>,
    pub sounds: Vec<PackSound>,
    pub docs: Vec<PackDoc>,
    #[serde(default)]
    pub skipped: Vec<PackSkip>,
    #[serde(default)]
    pub has_icon: bool,
    #[serde(default)]
    pub has_license: bool,
}

/// What `installed.json` turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexState {
    /// No file: nothing was installed, or it was deleted.
    Missing,
    /// Every entry reads.
    Whole,
    /// Some entries do not read; they are kept as they are.
    Partial,
    /// The file could not be read or is not an index.
    Damaged,
}

/// The index: `file` is what is on disk and what is written back; `packs` is what this version
/// reads of its entries, by place (`None`: one it cannot read).
#[derive(Debug)]
struct Index {
    state: IndexState,
    file: serde_json::Map<String, Value>,
    packs: Vec<Option<Installed>>,
}

impl Index {
    fn new(state: IndexState) -> Self {
        let mut file = serde_json::Map::new();
        file.insert("packs".into(), Value::Array(Vec::new()));
        Self {
            state,
            file,
            packs: Vec::new(),
        }
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let Ok(Value::Object(file)) = serde_json::from_slice(bytes) else {
            return None;
        };
        let packs: Vec<Option<Installed>> = file
            .get("packs")?
            .as_array()?
            .iter()
            .map(|v| read_entry(v).and_then(checked))
            .collect();
        let state = if packs.iter().all(Option::is_some) {
            IndexState::Whole
        } else {
            IndexState::Partial
        };
        Some(Self { state, file, packs })
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.packs
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.id == id))
    }

    fn entries(&mut self) -> &mut Vec<Value> {
        let v = self
            .file
            .entry("packs")
            .or_insert_with(|| Value::Array(Vec::new()));
        if !v.is_array() {
            *v = Value::Array(Vec::new());
        }
        match v {
            Value::Array(a) => a,
            _ => unreachable!("made an array above"),
        }
    }

    /// Puts `p` at place `at`, or at the end.
    fn put(&mut self, at: Option<usize>, p: &Installed) -> std::io::Result<()> {
        let v = serde_json::to_value(p).map_err(std::io::Error::other)?;
        match at {
            Some(i) => {
                self.entries()[i] = v;
                self.packs[i] = Some(p.clone());
            }
            None => {
                self.entries().push(v);
                self.packs.push(Some(p.clone()));
            }
        }
        Ok(())
    }

    fn drop(&mut self, at: usize) {
        self.entries().remove(at);
        self.packs.remove(at);
    }

    /// Whether the sweep must leave `<id>/<folder>` alone: named, or kept from a list put aside.
    fn names(&self, id: &str, folder: &str) -> bool {
        let place = format!("{id}/{folder}");
        self.packs
            .iter()
            .flatten()
            .any(|p| p.id == id && p.folder == folder)
            || self
                .file
                .get(KEPT_FOLDERS)
                .and_then(Value::as_array)
                .is_some_and(|k| k.iter().any(|v| v.as_str() == Some(&place)))
    }

    /// Adds `places` to the folders the sweep leaves alone.
    fn keep(&mut self, places: Vec<String>) {
        let mut all: Vec<Value> = self
            .file
            .get(KEPT_FOLDERS)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for p in places {
            if !all.iter().any(|v| v.as_str() == Some(&p)) {
                all.push(p.into());
            }
        }
        if !all.is_empty() {
            self.file.insert(KEPT_FOLDERS.into(), Value::Array(all));
        }
    }
}

/// An entry as this version reads it: kinds (and items of kinds) it does not know are left out,
/// so a pack a newer version installed keeps working here with the kinds this one has.
fn read_entry(v: &Value) -> Option<Installed> {
    let known = |k: Option<&Value>| {
        k.is_some_and(|k| serde_json::from_value::<PackKind>(k.clone()).is_ok())
    };
    let mut v = v.clone();
    let o = v.as_object_mut()?;
    for k in ["kinds", "kinds_on"] {
        o.get_mut(k)?.as_array_mut()?.retain(|k| known(Some(k)));
    }
    o.get_mut("docs")?
        .as_array_mut()?
        .retain(|d| known(d.get("kind")));
    let mut p: Installed = serde_json::from_value(v).ok()?;
    p.kinds_on.sort();
    Some(p)
}

/// Why an install, a remove or a switch did not happen.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// The same pack, byte for byte, is installed.
    #[error("{0} is installed already.")]
    Same(String),
    /// Another copy of this id is installed; nothing changes without `replace`.
    #[error("{name} {installed} is installed; adding {new} replaces it.")]
    NeedsReplace {
        name: String,
        installed: String,
        new: String,
    },
    /// `installed.json` does not read: nothing is written over it.
    #[error(
        "The list of installed packs (packs/{INSTALLED}) could not be read, so nothing was changed. Start a clean list to go on: the damaged file is kept beside it and no pack folder is deleted."
    )]
    Unreadable,
    /// The list has an entry for this id that this version cannot read.
    #[error(
        "The list of installed packs has an entry for {0} that this version cannot read (a newer version may have written it), so it was not replaced. Update the app, or start a clean list."
    )]
    UnreadableEntry(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// A pack folder in `dev/` that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevError {
    pub folder: String,
    pub reason: String,
}

/// The store at `root` (`<data>/packs`), created on the first install.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// `<data>/packs` of the app's data folder.
    ///
    /// The first time in this process it also sweeps what a crash left ([`Self::sweep`]).
    pub fn in_data(data: &Path) -> Self {
        static SWEPT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
        let s = Self::new(data.join("packs"));
        let first = {
            let mut seen = SWEPT
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let first = !seen.contains(&s.root);
            if first {
                seen.push(s.root.clone());
            }
            first
        };
        if first {
            s.sweep();
        }
        s
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn index(&self) -> Index {
        match fsutil::read_limited(&self.root.join(INSTALLED), INSTALLED_MAX) {
            Ok(None) => Index::new(IndexState::Missing),
            Ok(Some(b)) => Index::parse(&b).unwrap_or_else(|| Index::new(IndexState::Damaged)),
            Err(_) => Index::new(IndexState::Damaged),
        }
    }

    /// The index to change and write back: refused when the file does not read.
    fn index_to_write(&self) -> Result<Index, InstallError> {
        let i = self.index();
        if i.state == IndexState::Damaged {
            return Err(InstallError::Unreadable);
        }
        Ok(i)
    }

    /// What the index is, and how many of its entries this version cannot read.
    pub fn index_state(&self) -> (IndexState, usize) {
        let i = self.index();
        (i.state, i.packs.iter().filter(|p| p.is_none()).count())
    }

    /// The lists put aside by [`Self::start_clean`], oldest first.
    pub fn damaged_copies(&self) -> Vec<String> {
        let mut v: Vec<String> = dir_names(&self.root)
            .into_iter()
            .filter(|n| {
                n.strip_prefix(DAMAGED)
                    .and_then(|r| r.strip_suffix(".json"))
                    .is_some_and(|r| r.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
            })
            .collect();
        v.sort();
        v
    }

    /// The way on from an index that does not read, or has entries that do not: the file is moved
    /// to a name of its own ([`DAMAGED`]) and a new list starts with the entries that read. No
    /// pack folder is deleted, now or by a later sweep: the ones the new list does not name are
    /// noted in it. `None`: every entry reads, and nothing was done.
    pub fn start_clean(&self) -> std::io::Result<Option<String>> {
        let _w = write_lock();
        let old = self.index();
        if matches!(old.state, IndexState::Whole | IndexState::Missing) {
            return Ok(None);
        }
        let mut new = Index::new(IndexState::Whole);
        if let Some(k) = old.file.get(KEPT_FOLDERS) {
            new.file.insert(KEPT_FOLDERS.into(), k.clone());
        }
        for (v, p) in old
            .file
            .get("packs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .zip(&old.packs)
        {
            if p.is_some() {
                new.entries().push(v.clone());
                new.packs.push(p.clone());
            }
        }
        new.keep(self.unnamed_folders(&new));
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let name = (0..1000u32)
            .map(|n| match n {
                0 => format!("{DAMAGED}{ms}.json"),
                n => format!("{DAMAGED}{ms}-{n}.json"),
            })
            .find(|n| std::fs::symlink_metadata(self.root.join(n)).is_err())
            .ok_or_else(|| std::io::Error::other("too many damaged lists with the same time"))?;
        let (from, to) = (self.root.join(INSTALLED), self.root.join(&name));
        fsutil::rename_retry(&from, &to)?;
        if let Err(e) = self.save(&new) {
            // As it was: without a list the next install would start one of its own.
            let _ = fsutil::rename_retry(&to, &from);
            return Err(e);
        }
        Ok(Some(name))
    }

    /// The version folders with the store's marker that `idx` does not name, as `<id>/<folder>`.
    fn unnamed_folders(&self, idx: &Index) -> Vec<String> {
        let mut out = Vec::new();
        for id in dir_names(&self.root) {
            let dir = self.root.join(&id);
            if !pack_folder_name(&id) || real_dir(&dir).is_err() {
                continue;
            }
            for folder in dir_names(&dir) {
                if !idx.names(&id, &folder)
                    && marked(&dir.join(&folder)).is_some_and(|m| m.is_at(&id, &folder))
                {
                    out.push(format!("{id}/{folder}"));
                }
            }
        }
        out
    }

    fn save(&self, i: &Index) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let text = serde_json::to_vec_pretty(&i.file).map_err(std::io::Error::other)?;
        if text.len() as u64 > INSTALLED_MAX {
            return Err(std::io::Error::other("the list of installed packs is full"));
        }
        fsutil::write_atomic(&self.root.join(INSTALLED), &text)
    }

    /// The installed packs, in install order.
    pub fn list(&self) -> Vec<Installed> {
        self.index().packs.into_iter().flatten().collect()
    }

    pub fn get(&self, id: &str) -> Option<Installed> {
        self.list().into_iter().find(|p| p.id == id)
    }

    fn dir_of(&self, p: &Installed) -> PathBuf {
        self.root.join(&p.id).join(&p.folder)
    }

    /// Install `c`. Refused when the same bytes are installed, or another copy of the id is
    /// and `replace` is false. The order is in the module doc: the new copy never takes the
    /// old one's folder, and `installed.json` is the one step that changes which is installed.
    pub fn install(
        &self,
        c: &PackContents,
        origin: PackOrigin,
        replace: bool,
    ) -> Result<Installed, InstallError> {
        let _w = write_lock();
        let mut idx = self.index_to_write()?;
        let at = idx.place(&c.info.id);
        let old = at.and_then(|i| idx.packs[i].clone());
        if at.is_none()
            && idx
                .entries()
                .iter()
                .any(|v| v.get("id").and_then(Value::as_str) == Some(&c.info.id))
        {
            return Err(InstallError::UnreadableEntry(c.info.id.clone()));
        }
        if let Some(o) = &old {
            if o.sha256 == c.sha256 && o.version == c.info.pack_version {
                return Err(InstallError::Same(format!("{} {}", o.info.name, o.version)));
            }
            if !replace {
                return Err(InstallError::NeedsReplace {
                    name: o.info.name.clone(),
                    installed: o.version.clone(),
                    new: c.info.pack_version.clone(),
                });
            }
        }
        let keep: Vec<PackDoc> = old.as_ref().map(|o| o.docs.clone()).unwrap_or_default();
        let docs: Vec<PackDoc> = c
            .docs
            .iter()
            .map(|(d, _)| {
                let mut d = d.clone();
                d.id = Some(
                    keep.iter()
                        .find(|k| k.kind == d.kind && k.file == d.file)
                        .and_then(|k| k.id.clone())
                        .unwrap_or_else(|| fsutil::random_id(8)),
                );
                d
            })
            .collect();
        let pack_dir = self.root.join(&c.info.id);
        let entry = Installed {
            id: c.info.id.clone(),
            version: c.info.pack_version.clone(),
            folder: free_folder(&pack_dir, &c.info.pack_version),
            sha256: c.sha256.clone(),
            origin,
            installed_at: fsutil::unix_now(),
            info: c.info.clone(),
            kinds: c.kinds.clone(),
            kinds_on: old
                .as_ref()
                .map(|was| {
                    c.kinds
                        .iter()
                        .copied()
                        .filter(|k| was.kinds_on.contains(k) || !was.kinds.contains(k))
                        .collect()
                })
                .unwrap_or_else(|| c.kinds.clone()),
            sounds: c.sounds.iter().map(|(s, _)| s.clone()).collect(),
            docs,
            skipped: c.skipped.clone(),
            has_icon: c.icon.is_some(),
            has_license: c.license_text.is_some(),
        };

        std::fs::create_dir_all(&self.root)?;
        if idx.state == IndexState::Missing {
            // A list first, so a folder that is not in it is a leftover and nothing else. Folders
            // that are here without a list are whatever a lost one named: they stay.
            idx.keep(self.unnamed_folders(&idx));
            self.save(&idx)?;
        }
        let staging = self.root.join(format!("{STAGING}{}", fsutil::random_id(6)));
        let target = self.dir_of(&entry);
        let placed = (|| {
            write_files(&staging, c, &entry.id, &entry.folder)?;
            fault::hit("staged")?;
            std::fs::create_dir_all(&pack_dir)?;
            real_dir(&pack_dir)?;
            fsutil::rename_retry(&staging, &target)?;
            fsutil::fsync_dir(&pack_dir)?;
            fsutil::fsync_dir(&self.root)
        })();
        if let Err(e) = placed {
            let _ = remove_tree(&staging);
            self.drop_folder(&entry);
            return Err(e.into());
        }
        if let Err(e) = fault::hit("placed")
            .and_then(|()| idx.put(at, &entry))
            .and_then(|()| self.save(&idx))
        {
            // Unless the new index is in place after all (only its flush failed), the old one
            // still holds: the new folder goes again.
            let switched = self
                .index()
                .packs
                .iter()
                .flatten()
                .any(|p| p.id == entry.id && p.folder == entry.folder);
            if !switched {
                self.drop_folder(&entry);
                return Err(e.into());
            }
        }
        fault::hit("saved")?;
        if let Some(o) = old {
            self.drop_folder(&o);
        }
        Ok(entry)
    }

    /// Delete what the store wrote for `p`, then its folder and `<id>/` when nothing else is in
    /// them. What the store did not write stays: a folder without the right marker, a file put in
    /// or changed there, anything beside it, whatever a link leads to. What cannot go now (a file
    /// in use) is swept later.
    fn drop_folder(&self, p: &Installed) {
        let pack_dir = self.root.join(&p.id);
        if real_dir(&pack_dir).is_ok() {
            self.clear(&pack_dir, &p.id, &p.folder);
            // Only ever an empty folder (a link or a folder with something in it stays).
            let _ = std::fs::remove_dir(&pack_dir);
        }
    }

    /// [`remove_written`] for `<id>/<folder>` when its marker names that very place.
    fn clear(&self, pack_dir: &Path, id: &str, folder: &str) -> bool {
        let dir = pack_dir.join(folder);
        match marked(&dir).filter(|m| m.is_at(id, folder)) {
            Some(m) => {
                remove_written(&dir, &m, true);
                true
            }
            None => false,
        }
    }

    /// Clear what an install that was cut short left: staging folders, and version folders the
    /// index does not name. Only the files the store's own marker for that very place names are
    /// deleted (and a staging folder that is still empty). Without an index, or with one that
    /// cannot be read whole, version folders stay: nothing says they are leftovers.
    pub fn sweep(&self) {
        let _w = write_lock();
        let idx = self.index();
        for name in dir_names(&self.root) {
            let dir = self.root.join(&name);
            if real_dir(&dir).is_err() {
                continue;
            }
            if name.strip_prefix(STAGING).is_some_and(|h| hex(h, 12)) {
                match marked(&dir) {
                    // A file cut short while it was written is still the store's.
                    Some(m) => remove_written(&dir, &m, false),
                    None => {
                        let _ = std::fs::remove_dir(&dir);
                    }
                }
                continue;
            }
            if idx.state != IndexState::Whole || !pack_folder_name(&name) {
                continue;
            }
            let mut swept = false;
            for folder in dir_names(&dir) {
                if !idx.names(&name, &folder) {
                    swept |= self.clear(&dir, &name, &folder);
                }
            }
            if swept {
                let _ = std::fs::remove_dir(&dir);
            }
        }
    }

    /// Remove pack `id`: its entry, then the files the store wrote for it (nothing beside them).
    /// `false` when it was not installed.
    pub fn remove(&self, id: &str) -> Result<bool, InstallError> {
        let _w = write_lock();
        let mut idx = self.index_to_write()?;
        let Some((at, p)) = idx
            .place(id)
            .and_then(|i| idx.packs[i].clone().map(|p| (i, p)))
        else {
            return Ok(false);
        };
        idx.drop(at);
        self.save(&idx)?;
        self.drop_folder(&p);
        Ok(true)
    }

    /// Switch kind `kind` of pack `id` on or off; `None` when the pack is not installed or has
    /// no such kind. Only the switches of that entry change.
    pub fn set_kind(
        &self,
        id: &str,
        kind: PackKind,
        on: bool,
    ) -> Result<Option<Installed>, InstallError> {
        let _w = write_lock();
        let mut idx = self.index_to_write()?;
        let Some((at, mut p)) = idx
            .place(id)
            .and_then(|i| idx.packs[i].clone().map(|p| (i, p)))
        else {
            return Ok(None);
        };
        if !p.kinds.contains(&kind) {
            return Ok(None);
        }
        p.kinds_on.retain(|k| *k != kind);
        if on {
            p.kinds_on.push(kind);
            p.kinds_on.sort();
        }
        if let Some(Value::Array(k)) = idx.entries()[at].get_mut("kinds_on") {
            k.retain(|k| k.as_str() != Some(kind.word()));
            if on {
                k.push(kind.word().into());
            }
        }
        self.save(&idx)?;
        Ok(Some(p))
    }

    /// The diagnostics report's lines: id, version and the kinds switched on of each installed
    /// pack, and how many dev folders there are. Never a name, author, text, file or path.
    pub fn diagnostics(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .list()
            .iter()
            .map(|p| {
                let on: Vec<&str> = p.kinds_on.iter().map(|k| k.word()).collect();
                format!(
                    "{} {} ({})",
                    p.id,
                    p.version,
                    if on.is_empty() {
                        "all off".to_string()
                    } else {
                        on.join(", ")
                    }
                )
            })
            .collect();
        let dev = std::fs::read_dir(self.root.join(DEV))
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .filter(|e| e.path().is_dir())
                    .count()
            })
            .unwrap_or(0);
        if dev > 0 {
            out.push(format!("{dev} local pack folder(s) in packs/dev"));
        }
        out
    }

    /// The installed packs with their sounds switched on, as the alert sound resolution needs
    /// them (`starorg_core::telemetry::sounds::InstalledPacks`). A pack whose sounds are off,
    /// or that is not installed, is not in it: a choice naming it plays the default. A pack's
    /// own words (`LINES.md`) stay out: an alert's words also reach the bridge and paired
    /// devices, and a stranger's text has no way there.
    pub fn sound_index(&self) -> starorg_core::telemetry::sounds::InstalledPacks {
        use starorg_core::telemetry::sounds::{InstalledPack, InstalledPacks};
        let mut out = InstalledPacks::default();
        for p in self.list() {
            if !p.kinds_on.contains(&PackKind::Sounds) || p.sounds.is_empty() {
                continue;
            }
            let name = super::text::clean(&p.info.name, manifest::NAME_MAX);
            out.packs.insert(
                p.id.clone(),
                InstalledPack {
                    name,
                    voice: p.info.sounds_kind == "voice",
                    sounds: p
                        .sounds
                        .iter()
                        .map(|s| (s.alert.clone(), String::new()))
                        .collect(),
                },
            );
        }
        out
    }

    /// The bytes of sound `alert` of installed pack `id`, checked against its checksum.
    pub fn sound(&self, id: &str, alert: &str) -> Result<(PackSound, Vec<u8>), String> {
        let p = self.get(id).ok_or_else(|| format!("No pack {id}."))?;
        let s = p
            .sounds
            .iter()
            .find(|s| s.alert == alert)
            .cloned()
            .ok_or_else(|| format!("{} has no sound for {alert}.", p.info.name))?;
        let path = self
            .dir_of(&p)
            .join("sounds")
            .join(format!("{}.{}", s.alert, s.format));
        let bytes = read_checked(&path, super::archive::SOUND_MAX, &s.sha256)
            .map_err(|e| format!("{}: {e}", p.info.name))?;
        Ok((s, bytes))
    }

    /// The text of look or panel `doc` of installed pack `p`, checked against its checksum.
    pub fn doc_text(&self, p: &Installed, doc: &PackDoc) -> Result<String, String> {
        let path = self
            .dir_of(p)
            .join(doc.kind.folder())
            .join(format!("{}.json", doc.file));
        let bytes = read_checked(&path, super::archive::JSON_MAX, &doc.sha256)?;
        String::from_utf8(bytes).map_err(|_| "not UTF-8".into())
    }

    /// The pack folders in `dev/`, each read and checked as it is now (by folder name order).
    pub fn dev(&self) -> Vec<Result<PackContents, DevError>> {
        self.dev_folders().into_iter().map(|(_, r)| r).collect()
    }

    /// [`Self::dev`] with each folder's name: two folders may hold the same pack id.
    pub fn dev_folders(&self) -> Vec<(OsString, Result<PackContents, DevError>)> {
        let dir = self.root.join(DEV);
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut names: Vec<_> = rd
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name())
            .collect();
        names.sort();
        names
            .into_iter()
            .take(DEV_MAX)
            .map(|n| {
                let folder = n.to_string_lossy().into_owned();
                let r = super::read_path(&dir.join(&n))
                    .map(|(c, _)| c)
                    .map_err(|reason| DevError {
                        folder: super::text::clean(&folder, 64),
                        reason,
                    });
                (n, r)
            })
            .collect()
    }

    /// Remove the whole store folder, read-only files included (the mock's clean-up).
    pub fn remove_all(&self) -> std::io::Result<()> {
        if self.root.exists() {
            remove_tree(&self.root)
        } else {
            Ok(())
        }
    }

    /// A dev pack by its id, read again now.
    pub fn dev_pack(&self, id: &str) -> Option<PackContents> {
        self.dev()
            .into_iter()
            .filter_map(Result::ok)
            .find(|c| c.info.id == id)
    }
}

/// An entry of the index as it may be used: `None` when its id, version or folder is not one
/// the store gives (they are folder names). It is our own file, but in a folder the user can
/// edit: names of files are checked and text is cleaned and capped again.
fn checked(mut p: Installed) -> Option<Installed> {
    use super::archive::{alert_name, doc_name, shown};
    use super::text::{clean, clean_opt};
    let id = if p.info.legacy {
        manifest::valid_legacy_id(&p.id)
    } else {
        manifest::valid_id(&p.id)
    };
    if p.folder.is_empty() {
        p.folder.clone_from(&p.version);
    }
    let folder = p.folder == p.version
        || p.folder
            .strip_prefix(&p.version)
            .and_then(|r| r.strip_prefix('~'))
            .is_some_and(|h| hex(h, 8));
    if !id || p.info.id != p.id || !manifest::valid_version(&p.version) || !folder {
        return None;
    }
    p.info = PackInfo {
        name: clean(&p.info.name, manifest::NAME_MAX),
        pack_version: p.version.clone(),
        author: clean_opt(p.info.author.as_deref(), manifest::LEGACY_AUTHOR_MAX),
        license: clean_opt(p.info.license.as_deref(), manifest::LICENSE_MAX),
        about: clean_opt(p.info.about.as_deref(), manifest::ABOUT_MAX),
        sounds_kind: if p.info.sounds_kind == "voice" {
            "voice".into()
        } else {
            "tones".into()
        },
        id: p.info.id,
        legacy: p.info.legacy,
    };
    p.sounds.retain(|s| {
        alert_name(&s.alert)
            && matches!(s.format.as_str(), "wav" | "ogg" | "mp3")
            && hex(&s.sha256, 64)
    });
    p.docs.retain(|d| doc_name(&d.file) && hex(&d.sha256, 64));
    for d in &mut p.docs {
        d.name = clean(&d.name, super::read::DOC_NAME_MAX);
        d.id = d.id.take().filter(|i| hex(i, 16));
    }
    p.skipped.truncate(SKIPPED_MAX);
    for k in &mut p.skipped {
        k.file = shown(&k.file);
        k.reason = clean(&k.reason, REASON_MAX);
    }
    Some(p)
}

/// Whether a folder in `packs/` may be a pack's by its name.
fn pack_folder_name(name: &str) -> bool {
    manifest::valid_id(name) || manifest::valid_legacy_id(name)
}

/// Whether `s` is `n` lower-case hex digits.
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A folder name for `version` that nothing in `pack_dir` has, not even in another case (on
/// many disks that is the same name): the version, else `<version>~<8 hex>`.
fn free_folder(pack_dir: &Path, version: &str) -> String {
    let taken = dir_names(pack_dir);
    let mut name = version.to_string();
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = format!("{version}~{}", fsutil::random_id(4));
    }
    name
}

/// The names in `dir` (none when it cannot be read; a name that is not text is not ours).
fn dir_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Refuses anything at `dir` but a real folder: a link (on Windows a junction too) would lead
/// out of the store.
fn real_dir(dir: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(dir)?.file_type().is_dir() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "{} is not a plain folder",
            dir.display()
        )))
    }
}

/// The first line of [`MARKER`].
const MARKER_HEAD: &str = "StarOrg Codex pack folder, written by the app";

/// What [`MARKER`] says: a first line, the folder's own place `<id>/<folder>`, then each file the
/// store wrote there, `<sha256> <name>`.
struct Marker {
    place: String,
    files: Vec<(String, String)>,
}

impl Marker {
    fn is_at(&self, id: &str, folder: &str) -> bool {
        self.place == format!("{id}/{folder}")
    }

    fn text(&self) -> String {
        let mut t = format!("{MARKER_HEAD}\n{}\n", self.place);
        for (sha, name) in &self.files {
            t.push_str(&format!("{sha} {name}\n"));
        }
        t
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.strip_suffix('\n')?.split('\n');
        if lines.next()? != MARKER_HEAD {
            return None;
        }
        let place = lines.next()?;
        let (id, folder) = place.split_once('/')?;
        if id.is_empty() || folder.is_empty() {
            return None;
        }
        let files = lines
            .map(|l| {
                let (sha, name) = l.split_once(' ')?;
                // Only names a pack may hold: never a way out of the folder.
                (hex(sha, 64) && super::archive::classify(name).is_ok())
                    .then(|| (sha.to_string(), name.to_string()))
            })
            .collect::<Option<_>>()?;
        Some(Self {
            place: place.to_string(),
            files,
        })
    }
}

/// The marker of the real folder `dir`, when it is one the store writes.
fn marked(dir: &Path) -> Option<Marker> {
    real_dir(dir).ok()?;
    let path = dir.join(MARKER);
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let text = String::from_utf8(fsutil::read_limited(&path, MARKER_MAX).ok()??).ok()?;
    Marker::parse(&text)
}

/// Delete the files `m` names in the real folder `dir`, then the folders and the marker that are
/// left with nothing else in them. `same`: only files that still are what was written. Whatever
/// else is there stays, with the marker, so the rest goes once it is gone.
fn remove_written(dir: &Path, m: &Marker, same: bool) {
    let mut folders: Vec<PathBuf> = Vec::new();
    for (sha, name) in &m.files {
        let path = name.split('/').fold(dir.to_path_buf(), |p, n| p.join(n));
        let Some(parent) = path.parent().filter(|p| real_dir(p).is_ok()) else {
            continue;
        };
        if parent != dir && !folders.iter().any(|f| f == parent) {
            folders.push(parent.to_path_buf());
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() && (!same || read_checked(&path, super::archive::SOUND_MAX, sha).is_ok())
        {
            writable(&path, &meta);
            if std::fs::remove_file(&path).is_err() {
                let _ = read_only(&path);
            }
        }
    }
    for f in folders {
        let _ = std::fs::remove_dir(f);
    }
    if dir_entries(dir) == Some(1) {
        let path = dir.join(MARKER);
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            writable(&path, &meta);
            let _ = std::fs::remove_file(&path);
        }
        let _ = std::fs::remove_dir(dir);
    }
}

/// How many things are in `dir`, whatever their names; `None` when it cannot be read whole.
fn dir_entries(dir: &Path) -> Option<usize> {
    let mut n = 0;
    for e in std::fs::read_dir(dir).ok()? {
        e.ok()?;
        n += 1;
    }
    Some(n)
}

/// Takes read-only off a path that is itself a plain file (Windows refuses to delete those).
fn writable(p: &Path, m: &std::fs::Metadata) {
    let mut perm = m.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    let _ = std::fs::set_permissions(p, perm);
}

/// Writes `c`'s files under `dir` (created), the marker for `<id>/<folder>` first, each flushed and
/// read-only once written. Only names this code makes: [`MARKER`], `pack.json`, `icon.png`,
/// `LICENSE`, `sounds/<alert>.<format>`, `looks|panels/<file>.json`, from checked ids.
fn write_files(dir: &Path, c: &PackContents, id: &str, folder: &str) -> std::io::Result<()> {
    let mut files: Vec<(String, &[u8])> = vec![("pack.json".into(), &c.manifest)];
    if let Some(i) = &c.icon {
        files.push(("icon.png".into(), i));
    }
    if let Some(l) = &c.license_text {
        files.push(("LICENSE".into(), l.as_bytes()));
    }
    for (s, bytes) in &c.sounds {
        files.push((format!("sounds/{}.{}", s.alert, s.format), bytes));
    }
    for (d, text) in &c.docs {
        files.push((
            format!("{}/{}.json", d.kind.folder(), d.file),
            text.as_bytes(),
        ));
    }
    let marker = Marker {
        place: format!("{id}/{folder}"),
        files: files
            .iter()
            .map(|(n, b)| (fsutil::sha256_hex(b), n.clone()))
            .collect(),
    }
    .text();
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in std::iter::once((MARKER.to_string(), marker.as_bytes())).chain(files) {
        let p = name.split('/').fold(dir.to_path_buf(), |p, n| p.join(n));
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut f = std::fs::File::create(&p)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        read_only(&p)?;
    }
    Ok(())
}

fn read_only(p: &Path) -> std::io::Result<()> {
    let mut perm = std::fs::metadata(p)?.permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(p, perm)
}

/// Remove a whole folder: only the staging folder this very install made, and the mock's store.
/// Read-only files included, its marker last. Refused for anything but a real folder; a link
/// inside goes itself, never what it leads to.
fn remove_tree(dir: &Path) -> std::io::Result<()> {
    real_dir(dir)?;
    let marker = dir.join(MARKER);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| *p != marker)
        .collect();
    paths.push(marker);
    for p in paths {
        let m = match std::fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if m.is_dir() {
            remove_tree(&p)?;
        } else {
            if m.is_file() {
                writable(&p, &m);
            }
            // A link to a folder is removed as a folder on Windows.
            std::fs::remove_file(&p).or_else(|e| {
                if m.is_symlink() {
                    std::fs::remove_dir(&p)
                } else {
                    Err(e)
                }
            })?;
        }
    }
    std::fs::remove_dir(dir)
}

fn read_checked(path: &Path, max: u64, sha256: &str) -> Result<Vec<u8>, String> {
    let bytes = fsutil::read_limited(path, max)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "a file of the pack is gone".to_string())?;
    if fsutil::sha256_hex(&bytes) != sha256 {
        return Err("a file of the pack changed on disk".into());
    }
    Ok(bytes)
}

/// The voice index entry an older voice pack folder reads as (for the test that it reads the
/// same as today).
pub fn as_voice_pack(c: &PackContents) -> Option<starorg_core::telemetry::voice::VoicePack> {
    let l: &LegacyVoice = c.legacy.as_ref()?;
    Some(starorg_core::telemetry::voice::VoicePack {
        id: c.info.id.clone(),
        name: c.info.name.clone(),
        author: c.info.author.clone().unwrap_or_default(),
        voice: l.voice.clone(),
        category: l.category.clone().unwrap_or_default(),
        explicit: l.explicit,
        lines: l.lines.clone(),
    })
}

/// Test-only stops in [`Store::install`]: `Fail` returns an error at a step (the clean-up
/// runs), `Crash` unwinds from it (nothing after it runs). Nothing in a build.
#[cfg(not(test))]
mod fault {
    pub fn hit(_: &'static str) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
pub mod fault {
    use std::cell::Cell;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Mode {
        Fail,
        Crash,
    }

    thread_local! {
        static AT: Cell<Option<(&'static str, Mode)>> = const { Cell::new(None) };
    }

    pub fn arm(at: &'static str, mode: Mode) {
        AT.set(Some((at, mode)));
    }

    pub fn disarm() {
        AT.set(None);
    }

    pub fn hit(at: &'static str) -> std::io::Result<()> {
        match AT.get() {
            Some((a, Mode::Fail)) if a == at => Err(std::io::Error::other("test fault")),
            Some((a, Mode::Crash)) if a == at => std::panic::panic_any("test crash"),
            _ => Ok(()),
        }
    }
}
