//! The container checks of a pack (v2-content-packs.md section 3), the same for a folder and a
//! `.codexpack` archive: both are read through [`ArchiveReader`] and unpacked into memory by
//! [`unpack`], which applies every limit. Nothing here writes a file, and no name from a pack
//! is ever joined to a path: the folder reader lists what is there and reads by its own index.
//!
//! - At most [`ARCHIVE_MAX`] for the archive file, [`UNPACKED_MAX`] unpacked and
//!   [`FILES_MAX`] entries; one file at most [`SOUND_MAX`] (sounds), [`JSON_MAX`] (JSON and
//!   `LINES.md`), [`ICON_MAX`] (the icon) or [`LICENSE_MAX`] (the licence).
//! - Only the names of the format ([`classify`]): `pack.json`, `icon.png`, `LICENSE`,
//!   `sounds/<alert id>.<wav|ogg|mp3|flac>`, `looks|panels|mfds|overlays/<name>.json`; and for an older
//!   sound pack folder `LINES.md` and `<alert id>.<ext>` beside `pack.json`. No other name, no
//!   deeper folder, no `..`, no absolute or drive path, no backslash.
//! - No link, device or pipe; no encrypted entry; no entry twice (case folded); no archive
//!   inside (by its first bytes); no entry compressed more than [`RATIO_MAX`] to one once it is
//!   over [`RATIO_FLOOR`] (a zip bomb). The sizes an archive declares are only a first check:
//!   every read stops one byte past what may still be read.
//!
//! Anything else refuses the whole pack, with the reason.

use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest `.codexpack` file.
pub const ARCHIVE_MAX: u64 = 32 * 1024 * 1024;
/// Largest pack once unpacked.
pub const UNPACKED_MAX: u64 = 64 * 1024 * 1024;
/// Most entries in a pack (folders included).
pub const FILES_MAX: usize = 256;
/// Largest sound file.
pub const SOUND_MAX: u64 = 8 * 1024 * 1024;
/// Largest JSON file (`pack.json`, a look, a panel, an MFD) and `LINES.md`.
pub const JSON_MAX: u64 = 256 * 1024;
/// Largest icon.
pub const ICON_MAX: u64 = 256 * 1024;
/// Largest licence file.
pub const LICENSE_MAX: u64 = 64 * 1024;
/// Most an entry may be compressed (unpacked over packed size) once it is over [`RATIO_FLOOR`].
pub const RATIO_MAX: u64 = 100;
/// Entries up to this size are not held to [`RATIO_MAX`] (small text compresses well).
pub const RATIO_FLOOR: u64 = 1024 * 1024;

/// The folders a pack may have.
pub const FOLDERS: [&str; 5] = ["sounds", "looks", "panels", "mfds", "overlays"];
/// Sound file extensions a name may have (the content decides the format).
pub const SOUND_EXTS: [&str; 4] = ["wav", "ogg", "mp3", "flac"];

/// What one entry is, as the archive or the folder says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Link,
    /// A device, pipe or socket.
    Other,
}

/// One entry before it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    /// `/`-separated; a folder may end with `/`.
    pub name: String,
    pub kind: EntryKind,
    pub encrypted: bool,
    /// Declared unpacked size.
    pub size: u64,
    /// Declared packed size (the size itself for a folder).
    pub compressed: u64,
}

/// A source of entries: a `.codexpack` ([`ZipReader`]), a folder ([`FolderReader`]) or a fake
/// in the tests. `read` returns at most `limit + 1` bytes, so a lie about the size is seen.
pub trait ArchiveReader {
    fn count(&self) -> usize;
    fn entry(&mut self, i: usize) -> Result<RawEntry, String>;
    fn read(&mut self, i: usize, limit: u64) -> Result<Vec<u8>, String>;
}

/// Where a file of a pack belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Manifest,
    Icon,
    License,
    /// An older sound pack's table of lines.
    Lines,
    /// `sounds/<alert>.<ext>`.
    Sound {
        alert: String,
        ext: String,
    },
    /// `<alert>.<ext>` beside `pack.json`: an older sound pack only.
    RootSound {
        alert: String,
        ext: String,
    },
    /// `looks|panels|mfds|overlays/<name>.json`.
    Doc {
        folder: &'static str,
        name: String,
    },
}

impl Slot {
    /// The most this file may hold.
    pub fn max(&self) -> u64 {
        match self {
            Self::Manifest | Self::Lines | Self::Doc { .. } => JSON_MAX,
            Self::Icon => ICON_MAX,
            Self::License => LICENSE_MAX,
            Self::Sound { .. } | Self::RootSound { .. } => SOUND_MAX,
        }
    }
}

/// An alert id as a file name: `a-z 0-9 _`, 1 to 48 (the rule id rule).
pub fn alert_name(s: &str) -> bool {
    starorg_core::telemetry::valid_rule_id(s)
}

/// A look, panel or MFD file name: `A-Z a-z 0-9 _ -`, 1 to 64, no name Windows keeps for a
/// device (`con.json` opens the console there).
pub fn doc_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !starorg_core::telemetry::sounds::device_name(s)
}

fn sound_file(file: &str) -> Option<(String, String)> {
    let (stem, ext) = file.rsplit_once('.')?;
    (alert_name(stem) && SOUND_EXTS.contains(&ext)).then(|| (stem.to_string(), ext.to_string()))
}

/// Where `name` (a file) belongs, or why it may not be in a pack.
pub fn classify(name: &str) -> Result<Slot, String> {
    let bad = || Err(format!("\"{}\" is not a file a pack may hold", shown(name)));
    if name.is_empty()
        || !name.is_ascii()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
    {
        return bad();
    }
    let parts: Vec<&str> = name.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return bad();
    }
    match parts.as_slice() {
        ["pack.json"] => Ok(Slot::Manifest),
        ["icon.png"] => Ok(Slot::Icon),
        ["LICENSE"] => Ok(Slot::License),
        ["LINES.md"] => Ok(Slot::Lines),
        [file] => match sound_file(file) {
            Some((alert, ext)) => Ok(Slot::RootSound { alert, ext }),
            None => bad(),
        },
        ["sounds", file] => match sound_file(file) {
            Some((alert, ext)) => Ok(Slot::Sound { alert, ext }),
            None => bad(),
        },
        [folder, file] => {
            let Some(folder) = FOLDERS[1..].iter().copied().find(|f| f == folder) else {
                return bad();
            };
            match file.strip_suffix(".json") {
                Some(stem) if doc_name(stem) => Ok(Slot::Doc {
                    folder,
                    name: stem.to_string(),
                }),
                _ => bad(),
            }
        }
        _ => bad(),
    }
}

/// A name as it may be shown in a reason: plain, capped.
pub fn shown(name: &str) -> String {
    super::text::clean(name, 80)
}

/// First bytes of an archive or compressed stream: zip, gzip, 7z, rar, xz, zstd, bzip2.
fn nested_archive(b: &[u8]) -> bool {
    const MAGIC: [&[u8]; 9] = [
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"PK\x07\x08",
        b"\x1f\x8b",
        b"7z\xbc\xaf\x27\x1c",
        b"Rar!\x1a\x07",
        b"\xfd7zXZ\x00",
        b"\x28\xb5\x2f\xfd",
        b"BZh",
    ];
    MAGIC.iter().any(|m| b.starts_with(m))
}

/// One file of an unpacked pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unpacked {
    pub name: String,
    pub slot: Slot,
    pub bytes: Vec<u8>,
}

/// Every file of `r`, checked against every container limit; refused whole with the reason.
pub fn unpack(r: &mut dyn ArchiveReader) -> Result<Vec<Unpacked>, String> {
    let n = r.count();
    if n > FILES_MAX {
        return Err(format!(
            "The pack has {n} entries; at most {FILES_MAX} are allowed."
        ));
    }
    let mut out: Vec<Unpacked> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut total: u64 = 0;
    for i in 0..n {
        let e = r.entry(i)?;
        let name = e.name.clone();
        match e.kind {
            EntryKind::Link => {
                return Err(format!(
                    "\"{}\" is a link; a pack holds plain files only.",
                    shown(&name)
                ));
            }
            EntryKind::Other => {
                return Err(format!(
                    "\"{}\" is not a plain file; a pack holds plain files only.",
                    shown(&name)
                ));
            }
            _ => {}
        }
        if e.encrypted {
            return Err(format!(
                "\"{}\" is encrypted; a pack is never encrypted.",
                shown(&name)
            ));
        }
        let folded = name.trim_end_matches('/').to_ascii_lowercase();
        if seen.contains(&folded) {
            return Err(format!("\"{}\" is in the pack twice.", shown(&name)));
        }
        seen.push(folded);
        if e.kind == EntryKind::Dir {
            if !FOLDERS.contains(&name.trim_end_matches('/')) {
                return Err(format!(
                    "\"{}\" is not a folder a pack may have (only sounds, looks, panels, mfds and overlays).",
                    shown(&name)
                ));
            }
            continue;
        }
        let slot = classify(&name)?;
        let max = slot.max();
        if e.size > max {
            return Err(format!(
                "\"{}\" is {} bytes; at most {max} are allowed for it.",
                shown(&name),
                e.size
            ));
        }
        if e.size > RATIO_FLOOR && e.size > e.compressed.saturating_mul(RATIO_MAX) {
            return Err(format!(
                "\"{}\" is compressed more than {RATIO_MAX} to 1 (a zip bomb?).",
                shown(&name)
            ));
        }
        let left = UNPACKED_MAX - total;
        let limit = max.min(left);
        let bytes = r.read(i, limit)?;
        if bytes.len() as u64 > limit {
            return Err(if limit < max {
                format!(
                    "The pack is larger than {} MB unpacked.",
                    UNPACKED_MAX >> 20
                )
            } else {
                format!(
                    "\"{}\" is larger than the {max} bytes allowed for it.",
                    shown(&name)
                )
            });
        }
        if nested_archive(&bytes) {
            return Err(format!(
                "\"{}\" is an archive; a pack never holds another archive.",
                shown(&name)
            ));
        }
        total += bytes.len() as u64;
        out.push(Unpacked { name, slot, bytes });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

// ---- A `.codexpack` --------------------------------------------------------------------------

/// A `.codexpack` (zip) held in memory.
pub struct ZipReader {
    zip: zip::ZipArchive<std::io::Cursor<Vec<u8>>>,
}

impl ZipReader {
    /// `bytes` of at most [`ARCHIVE_MAX`].
    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.len() as u64 > ARCHIVE_MAX {
            return Err(format!("The file is larger than {} MB.", ARCHIVE_MAX >> 20));
        }
        let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|e| format!("Not a pack file (it does not open as a .codexpack: {e})."))?;
        Ok(Self { zip })
    }
}

impl ArchiveReader for ZipReader {
    fn count(&self) -> usize {
        self.zip.len()
    }

    fn entry(&mut self, i: usize) -> Result<RawEntry, String> {
        let f = self
            .zip
            .by_index_raw(i)
            .map_err(|e| format!("The pack file is damaged ({e})."))?;
        let name = f
            .name()
            .map_err(|e| format!("The pack file is damaged ({e})."))?
            .into_owned();
        // Unix file type bits, when the archive says them: only plain files and folders.
        let unix = f.unix_mode().map(|m| m & 0o170_000);
        let kind = if f.is_symlink() || unix == Some(0o120_000) {
            EntryKind::Link
        } else if f.is_dir() {
            EntryKind::Dir
        } else if matches!(unix, None | Some(0) | Some(0o100_000)) {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        let method = f.compression();
        if kind == EntryKind::File
            && method != zip::CompressionMethod::Stored
            && method != zip::CompressionMethod::Deflated
        {
            return Err(format!(
                "\"{}\" uses a compression this app does not read.",
                shown(&name)
            ));
        }
        Ok(RawEntry {
            name,
            kind,
            encrypted: f.encrypted(),
            size: f.size(),
            compressed: f.compressed_size(),
        })
    }

    fn read(&mut self, i: usize, limit: u64) -> Result<Vec<u8>, String> {
        let f = self
            .zip
            .by_index(i)
            .map_err(|e| format!("The pack file is damaged ({e})."))?;
        let mut buf = Vec::new();
        f.take(limit + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("The pack file is damaged ({e})."))?;
        Ok(buf)
    }
}

/// Open a `.codexpack` at `path` (a regular file of at most [`ARCHIVE_MAX`]); also returns
/// its bytes' SHA-256.
pub fn open_file(path: &Path) -> Result<(ZipReader, String), String> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Err("Not a pack file (a folder, link, pipe or device).".into()),
        Err(e) => return Err(format!("The file could not be read ({e}).")),
    }
    let bytes = match starorg_core::fsutil::read_limited(path, ARCHIVE_MAX) {
        Ok(Some(b)) => b,
        Ok(None) => return Err("The file is gone.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::Other => {
            return Err(format!("The file is larger than {} MB.", ARCHIVE_MAX >> 20));
        }
        Err(e) => return Err(format!("The file could not be read ({e}).")),
    };
    let sha = starorg_core::fsutil::sha256_hex(&bytes);
    Ok((ZipReader::new(bytes)?, sha))
}

// ---- A folder --------------------------------------------------------------------------------

/// A pack folder on disk: listed once (two levels, never following a link), then read by index.
pub struct FolderReader {
    /// With what the file was when it was listed: only that file is read later.
    entries: Vec<(RawEntry, PathBuf, std::fs::Metadata)>,
}

impl FolderReader {
    /// List `root` (itself a real folder, not a link). Stops listing past [`FILES_MAX`] + 1
    /// entries, so a huge folder is refused without being walked.
    pub fn open(root: &Path) -> Result<Self, String> {
        match std::fs::symlink_metadata(root) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err("Not a pack folder (a file or a link).".into()),
            Err(e) => return Err(format!("The folder could not be read ({e}).")),
        }
        let mut entries = Vec::new();
        list(root, "", 0, &mut entries)?;
        Ok(Self { entries })
    }
}

fn list(
    dir: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<(RawEntry, PathBuf, std::fs::Metadata)>,
) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("The folder could not be read ({e})."))?;
    let mut items: Vec<_> = rd.filter_map(Result::ok).collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        if out.len() > FILES_MAX {
            return Ok(());
        }
        let Some(file) = e.file_name().to_str().map(str::to_owned) else {
            return Err("A file name in the pack folder is not plain text.".into());
        };
        // The store's own note in a folder it wrote (a copy of one is still a pack).
        if depth == 0 && file == super::store::MARKER {
            continue;
        }
        let path = e.path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|err| format!("\"{}\" could not be read ({err}).", shown(&file)))?;
        let ft = meta.file_type();
        let name = format!("{prefix}{file}");
        let (kind, name) = if ft.is_symlink() {
            (EntryKind::Link, name)
        } else if ft.is_dir() {
            (EntryKind::Dir, format!("{name}/"))
        } else if ft.is_file() {
            (EntryKind::File, name)
        } else {
            (EntryKind::Other, name)
        };
        let size = if kind == EntryKind::File {
            meta.len()
        } else {
            0
        };
        let descend = kind == EntryKind::Dir && depth == 0 && FOLDERS.contains(&file.as_str());
        out.push((
            RawEntry {
                name: name.clone(),
                kind,
                encrypted: false,
                size,
                compressed: size,
            },
            path.clone(),
            meta,
        ));
        if descend {
            list(&path, &name, depth + 1, out)?;
        }
    }
    Ok(())
}

impl ArchiveReader for FolderReader {
    fn count(&self) -> usize {
        self.entries.len()
    }

    fn entry(&mut self, i: usize) -> Result<RawEntry, String> {
        Ok(self.entries[i].0.clone())
    }

    fn read(&mut self, i: usize, limit: u64) -> Result<Vec<u8>, String> {
        let (e, path, listed) = &self.entries[i];
        // Again at read time: the folder may have changed since it was listed.
        match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => {}
            _ => {
                return Err(format!("\"{}\" changed while it was read.", shown(&e.name)));
            }
        }
        let f = std::fs::File::open(path)
            .map_err(|err| format!("\"{}\" could not be read ({err}).", shown(&e.name)))?;
        // The file opened is the one that was listed, not another reached through a link put at
        // its name, or at its folder's, since.
        if !f.metadata().is_ok_and(|now| same_file(listed, &now)) {
            return Err(format!("\"{}\" changed while it was read.", shown(&e.name)));
        }
        let mut buf = Vec::new();
        f.take(limit + 1)
            .read_to_end(&mut buf)
            .map_err(|err| format!("\"{}\" could not be read ({err}).", shown(&e.name)))?;
        Ok(buf)
    }
}

/// Whether two metadata are of the same regular file. On Unix by device and inode. On Windows
/// std has no stable way to the file's identity, so by creation time, last write time and size:
/// a file made to match all three passes. That takes another program already running as the
/// user, which could read the file itself; a pack alone cannot do it. A junction, which anyone
/// may make there, is a link to std like any other and is refused when the folder is listed.
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    if !a.file_type().is_file() || !b.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        a.creation_time() == b.creation_time()
            && a.last_write_time() == b.last_write_time()
            && a.file_size() == b.file_size()
    }
}

/// The SHA-256 of an unpacked folder: every name and its bytes, in name order.
pub fn folder_sha(files: &[Unpacked]) -> String {
    let mut parts: Vec<&[u8]> = Vec::with_capacity(files.len() * 2);
    for f in files {
        parts.push(f.name.as_bytes());
        parts.push(&f.bytes);
    }
    starorg_core::fsutil::sha256_parts(&parts)
}
