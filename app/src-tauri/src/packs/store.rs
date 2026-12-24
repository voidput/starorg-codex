//! The pack store, `<data>/packs/` (v2-content-packs.md section 4):
//!
//! ```text
//! packs/
//!   installed.json      id, version, sha256, origin, kinds switched on, and what each holds
//!   <id>/<version>/     unpacked from the checked copy in memory, files read-only
//!   dev/<folder>/       a pack folder dropped in by hand: read again on every look, "local"
//! ```
//!
//! - Installing writes only below `packs/`: the files into a staging folder, renamed into
//!   place, then `installed.json` atomically. It turns nothing on and changes no setting.
//! - A pack id that is installed is never replaced silently: the caller has to say `replace`.
//!   On a replace, a look or panel of the same file keeps its id (layouts keep pointing at
//!   it); every other look or panel gets a fresh id. The pack's own ids are never used.
//! - Every read of a stored file checks it against the SHA-256 kept at install.
//! - Removing a pack removes its entry, then its folder. Copies the user made from it are
//!   elsewhere and stay.

use super::read::LegacyVoice;
use super::{PackContents, PackDoc, PackInfo, PackKind, PackOrigin, PackSkip, PackSound};
use serde::{Deserialize, Serialize};
use starorg_core::fsutil;
use std::path::{Path, PathBuf};

/// The index file.
pub const INSTALLED: &str = "installed.json";
/// The folder for packs being made.
pub const DEV: &str = "dev";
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
    /// An older voice pack's words per line (`LINES.md`), for the words of a recorded callout.
    #[serde(default)]
    pub lines: std::collections::BTreeMap<String, String>,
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
    pub fn in_data(data: &Path) -> Self {
        Self::new(data.join("packs"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn index(&self) -> Index {
        fsutil::read_limited(&self.root.join(INSTALLED), INSTALLED_MAX)
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<RawIndex>(&b).ok())
            .map(|r| Index {
                // One broken entry leaves the others readable.
                packs: r
                    .packs
                    .into_iter()
                    .filter_map(|v| serde_json::from_value(v).ok())
                    .collect(),
            })
            .map(|mut i| {
                // Our own file, but in a folder the user can edit: ids and versions are folder
                // names, so an entry that breaks their rules is left out.
                i.packs.retain(|p| {
                    let id = if p.info.legacy {
                        super::manifest::valid_legacy_id(&p.id)
                    } else {
                        super::manifest::valid_id(&p.id)
                    };
                    id && p.info.id == p.id && super::manifest::valid_version(&p.version)
                });
                // Names of stored files come from these: only ids this code would have written.
                for p in &mut i.packs {
                    p.sounds.retain(|s| {
                        super::archive::alert_name(&s.alert)
                            && matches!(s.format.as_str(), "wav" | "ogg" | "mp3")
                    });
                    p.docs.retain(|d| super::archive::doc_name(&d.file));
                }
                i
            })
            .unwrap_or_default()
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
        self.root.join(&p.id).join(&p.version)
    }

    /// Install `c`. Refused when the same bytes are installed, or another copy of the id is
    /// and `replace` is false.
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
        let entry = Installed {
            id: c.info.id.clone(),
            version: c.info.pack_version.clone(),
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
            lines: c
                .legacy
                .as_ref()
                .map(|l| l.lines.clone())
                .unwrap_or_default(),
        };

        // Files: a staging folder, then renamed into place.
        std::fs::create_dir_all(&self.root)?;
        let staging = self.root.join(format!(".staging-{}", fsutil::random_id(6)));
        let written = write_files(&staging, c).and_then(|()| {
            let pack_dir = self.root.join(&entry.id);
            std::fs::create_dir_all(&pack_dir)?;
            let target = pack_dir.join(&entry.version);
            if target.exists() {
                // The same version with other bytes, replaced on purpose.
                let trash = self.root.join(format!(".trash-{}", fsutil::random_id(6)));
                fsutil::rename_retry(&target, &trash)?;
                let _ = remove_tree(&trash);
            }
            fsutil::rename_retry(&staging, &target)
        });
        if let Err(e) = written {
            let _ = remove_tree(&staging);
            return Err(e.into());
        }
        let old_dir = old.map(|i| self.dir_of(&idx.packs[i]));
        match old {
            Some(i) => idx.packs[i] = entry.clone(),
            None => idx.packs.push(entry.clone()),
        }
        self.save(&idx)?;
        if let Some(d) = old_dir
            && d != self.dir_of(&entry)
        {
            let _ = remove_tree(&d);
        }
        Ok(entry)
    }

    /// Remove pack `id`; `false` when it was not installed.
    pub fn remove(&self, id: &str) -> std::io::Result<bool> {
        let _w = write_lock();
        let mut idx = self.index();
        let Some(pos) = idx.packs.iter().position(|p| p.id == id) else {
            return Ok(false);
        };
        let p = idx.packs.remove(pos);
        self.save(&idx)?;
        let dir = self.root.join(&p.id);
        if dir.exists() {
            remove_tree(&dir)?;
        }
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
    /// or that is not installed, is not in it: a choice naming it plays the default.
    pub fn sound_index(&self) -> starorg_core::telemetry::sounds::InstalledPacks {
        use starorg_core::telemetry::sounds::{InstalledPack, InstalledPacks};
        let mut out = InstalledPacks::default();
        for p in self.list() {
            if !p.kinds_on.contains(&PackKind::Sounds) || p.sounds.is_empty() {
                continue;
            }
            let name = super::text::clean(&p.info.name, super::manifest::NAME_MAX);
            out.packs.insert(
                p.id.clone(),
                InstalledPack {
                    name,
                    voice: p.info.sounds_kind == "voice",
                    sounds: p
                        .sounds
                        .iter()
                        .map(|s| {
                            let words = p.lines.get(&s.alert).cloned().unwrap_or_default();
                            (s.alert.clone(), super::text::clean(&words, 200))
                        })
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

/// Writes `c`'s files under `dir` (created), each read-only once written. Only names this code
/// makes: `pack.json`, `icon.png`, `LICENSE`, `sounds/<alert>.<format>`,
/// `looks|panels/<file>.json`, from checked ids.
fn write_files(dir: &Path, c: &PackContents) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let put = |rel: PathBuf, bytes: &[u8]| -> std::io::Result<()> {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&p, bytes)?;
        read_only(&p)
    };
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

/// Remove a folder of the store, read-only files included (Windows refuses to delete those).
fn remove_tree(dir: &Path) -> std::io::Result<()> {
    fn writable(dir: &Path) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if m.is_dir() {
                writable(&p);
            } else if m.is_file() {
                let mut perm = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = std::fs::set_permissions(&p, perm);
            }
        }
    }
    writable(dir);
    std::fs::remove_dir_all(dir)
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
