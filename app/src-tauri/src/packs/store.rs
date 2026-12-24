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
//! - Every folder the store writes holds a marker ([`MARKER`]) naming its own place. Only a
//!   folder with the right marker is ever deleted, by remove or by [`Store::sweep`], which
//!   clears what a crash left when the store is opened. A folder the user put there stays, and
//!   a link is never followed.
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
use starorg_core::fsutil;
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
const RESERVED_PREFIXES: [&str; 2] = [STAGING, TRASH];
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

#[derive(Debug, Default, Deserialize)]
struct RawIndex {
    #[serde(default)]
    packs: Vec<serde_json::Value>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    packs: Vec<Installed>,
}

/// Why an install did not happen.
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
        self.read_index().0
    }

    /// The index, and whether it is all there: false when the file could not be read or an
    /// entry was left out, so nothing may be concluded from what it does not name.
    fn read_index(&self) -> (Index, bool) {
        let raw = match fsutil::read_limited(&self.root.join(INSTALLED), INSTALLED_MAX) {
            Ok(None) => return (Index::default(), true),
            Ok(Some(b)) => serde_json::from_slice::<RawIndex>(&b).ok(),
            Err(_) => None,
        };
        let Some(raw) = raw else {
            return (Index::default(), false);
        };
        let n = raw.packs.len();
        // One broken entry leaves the others readable.
        let packs: Vec<Installed> = raw
            .packs
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .filter_map(checked)
            .collect();
        let whole = packs.len() == n;
        (Index { packs }, whole)
    }

    fn save(&self, i: &Index) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let text = serde_json::to_vec_pretty(i).map_err(std::io::Error::other)?;
        fsutil::write_atomic(&self.root.join(INSTALLED), &text)
    }

    /// The installed packs, in install order.
    pub fn list(&self) -> Vec<Installed> {
        self.index().packs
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
        let mut idx = self.index();
        let old = idx.packs.iter().position(|p| p.id == c.info.id);
        if let Some(i) = old {
            let o = &idx.packs[i];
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
        let keep: Vec<PackDoc> = old.map(|i| idx.packs[i].docs.clone()).unwrap_or_default();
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
                .map(|i| {
                    let was = &idx.packs[i];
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
        let staging = self.root.join(format!("{STAGING}{}", fsutil::random_id(6)));
        let target = self.dir_of(&entry);
        let placed = (|| {
            write_files(&staging, c, &marker(&entry.id, &entry.folder))?;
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
        let old = old.map(|i| std::mem::replace(&mut idx.packs[i], entry.clone()));
        if old.is_none() {
            idx.packs.push(entry.clone());
        }
        if let Err(e) = fault::hit("placed").and_then(|()| self.save(&idx)) {
            // Unless the new index is in place after all (only its flush failed), the old one
            // still holds: the new folder goes again.
            let switched = self
                .index()
                .packs
                .iter()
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

    /// Delete the folder the store wrote for `p`, and `<id>/` when nothing else is in it. What
    /// the store did not write stays: a folder without the right marker, anything beside it,
    /// whatever a link leads to. A folder that cannot go now (a file in use) is swept later.
    fn drop_folder(&self, p: &Installed) {
        let pack_dir = self.root.join(&p.id);
        let dir = pack_dir.join(&p.folder);
        if real_dir(&pack_dir).is_ok() && marked(&dir).as_deref() == Some(&marker(&p.id, &p.folder))
        {
            let _ = remove_tree(&dir);
        }
        // Only ever an empty folder (a link or a folder with something in it stays).
        if real_dir(&pack_dir).is_ok() {
            let _ = std::fs::remove_dir(&pack_dir);
        }
    }

    /// Clear what an install that was cut short left: staging folders, and version folders the
    /// index does not name. Only folders with the store's own marker for that very place are
    /// deleted (and a staging folder that is still empty). With an index that cannot be read
    /// whole, version folders stay: one may belong to the entry that does not read.
    pub fn sweep(&self) {
        let _w = write_lock();
        let (idx, whole) = self.read_index();
        for name in dir_names(&self.root) {
            let dir = self.root.join(&name);
            if real_dir(&dir).is_err() {
                continue;
            }
            if name.strip_prefix(STAGING).is_some_and(|h| hex(h, 12)) {
                if marked(&dir).is_some() {
                    let _ = remove_tree(&dir);
                } else {
                    let _ = std::fs::remove_dir(&dir);
                }
                continue;
            }
            if !whole || !(manifest::valid_id(&name) || manifest::valid_legacy_id(&name)) {
                continue;
            }
            let mut swept = false;
            for folder in dir_names(&dir) {
                let used = idx.packs.iter().any(|p| p.id == name && p.folder == folder);
                let v = dir.join(&folder);
                if !used && marked(&v).as_deref() == Some(&marker(&name, &folder)) {
                    let _ = remove_tree(&v);
                    swept = true;
                }
            }
            if swept {
                let _ = std::fs::remove_dir(&dir);
            }
        }
    }

    /// Remove pack `id`: its entry, then the folder the store wrote for it (nothing beside it).
    /// `false` when it was not installed.
    pub fn remove(&self, id: &str) -> std::io::Result<bool> {
        let _w = write_lock();
        let mut idx = self.index();
        let Some(pos) = idx.packs.iter().position(|p| p.id == id) else {
            return Ok(false);
        };
        let p = idx.packs.remove(pos);
        self.save(&idx)?;
        self.drop_folder(&p);
        Ok(true)
    }

    /// Switch kind `kind` of pack `id` on or off; `None` when the pack is not installed or has
    /// no such kind.
    pub fn set_kind(
        &self,
        id: &str,
        kind: PackKind,
        on: bool,
    ) -> std::io::Result<Option<Installed>> {
        let _w = write_lock();
        let mut idx = self.index();
        let Some(p) = idx.packs.iter_mut().find(|p| p.id == id) else {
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
        let out = p.clone();
        self.save(&idx)?;
        Ok(Some(out))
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
                super::read_path(&dir.join(&n))
                    .map(|(c, _)| c)
                    .map_err(|reason| DevError {
                        folder: super::text::clean(&folder, 64),
                        reason,
                    })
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

/// What [`MARKER`] says in the folder `<id>/<folder>`.
fn marker(id: &str, folder: &str) -> String {
    format!("StarOrg Codex pack folder, written by the app\n{id}/{folder}\n")
}

/// The marker of the real folder `dir`, when it is one the store writes.
fn marked(dir: &Path) -> Option<String> {
    real_dir(dir).ok()?;
    let path = dir.join(MARKER);
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let text = String::from_utf8(fsutil::read_limited(&path, 512).ok()??).ok()?;
    let place = text.lines().nth(1)?;
    let (id, folder) = place.split_once('/')?;
    (text == marker(id, folder)).then_some(text)
}

/// Writes `c`'s files under `dir` (created), `marker` first, each flushed and read-only once
/// written. Only names this code makes: [`MARKER`], `pack.json`, `icon.png`, `LICENSE`,
/// `sounds/<alert>.<format>`, `looks|panels/<file>.json`, from checked ids.
fn write_files(dir: &Path, c: &PackContents, marker: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let put = |rel: PathBuf, bytes: &[u8]| -> std::io::Result<()> {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut f = std::fs::File::create(&p)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        read_only(&p)
    };
    put(PathBuf::from(MARKER), marker.as_bytes())?;
    put(PathBuf::from("pack.json"), &c.manifest)?;
    if let Some(i) = &c.icon {
        put(PathBuf::from("icon.png"), i)?;
    }
    if let Some(l) = &c.license_text {
        put(PathBuf::from("LICENSE"), l.as_bytes())?;
    }
    for (s, bytes) in &c.sounds {
        put(
            Path::new("sounds").join(format!("{}.{}", s.alert, s.format)),
            bytes,
        )?;
    }
    for (d, text) in &c.docs {
        put(
            Path::new(d.kind.folder()).join(format!("{}.json", d.file)),
            text.as_bytes(),
        )?;
    }
    Ok(())
}

fn read_only(p: &Path) -> std::io::Result<()> {
    let mut perm = std::fs::metadata(p)?.permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(p, perm)
}

/// Remove a folder of the store, read-only files included (Windows refuses to delete those),
/// its marker last. Refused for anything but a real folder; a link inside goes itself, never
/// what it leads to.
fn remove_tree(dir: &Path) -> std::io::Result<()> {
    /// Only for a path that is itself a plain file.
    fn writable(p: &Path, m: &std::fs::Metadata) {
        let mut perm = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        let _ = std::fs::set_permissions(p, perm);
    }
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
