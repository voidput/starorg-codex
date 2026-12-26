//! Content packs (docs/plans/specs/v2-content-packs.md, phases K1 and K2): data-only add-ons a
//! user adds from a folder or a `.codexpack` file. A pack has **no capabilities**: nothing in
//! it is run, fetched from or used as a path, its text is cleaned for display ([`text`]), its
//! sounds go through the sound library's own check and its looks and panels are carried as
//! JSON text within caps, for the designer's parsers to check when one is opened.
//!
//! - [`archive`]: the container checks (sizes, counts, names, links, encryption, nested
//!   archives, compression ratio), the same for a folder and an archive.
//! - [`manifest`]: `pack.json`, and the older sound pack file it is a superset of.
//! - [`read`]: what a pack holds, and what is skipped and why.
//! - [`store`]: `<data>/packs/` with `installed.json`; install, list, remove, the kind
//!   switches, sound bytes and the documents for the designer. Installing writes nothing else.
//! - [`export`]: a `.codexpack` built by allowlist from the user's own sounds.
//!
//! The contract commands are in `crate::contract::packs`.

pub mod archive;
pub mod export;
pub mod manifest;
pub mod read;
pub mod store;
#[cfg(test)]
mod tests;
pub mod text;

use serde::{Deserialize, Serialize};
use std::path::Path;

/// A kind of content this version installs (`bars` comes later). `mfd` is the word pack files use
/// for a screen (a whole design for one display); people only ever read "screen".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
    Sounds,
    Look,
    Panel,
    Mfd,
    /// A whole stream overlay (one overlay design with its panels and looks).
    Overlay,
}

impl PackKind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Sounds => "sounds",
            Self::Look => "look",
            Self::Panel => "panel",
            Self::Mfd => "mfd",
            Self::Overlay => "overlay",
        }
    }

    /// What people read.
    pub fn label(self) -> &'static str {
        match self {
            Self::Mfd => "screen",
            k => k.word(),
        }
    }

    /// The folder its files are kept in.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Sounds => "sounds",
            Self::Look => "looks",
            Self::Panel => "panels",
            Self::Mfd => "mfds",
            Self::Overlay => "overlays",
        }
    }
}

/// What a pack says about itself, cleaned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub pack_version: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub about: Option<String>,
    /// `tones` or `voice`.
    pub sounds_kind: String,
    /// An older sound pack folder (no `format` in its `pack.json`).
    pub legacy: bool,
}

/// One sound of a pack, for an alert rule or a Game.log event kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSound {
    pub alert: String,
    /// `wav`, `ogg` or `mp3`, from the content.
    pub format: String,
    pub bytes: u64,
    pub duration_ms: u64,
    pub sha256: String,
}

/// One look, panel or screen of a pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDoc {
    pub kind: PackKind,
    /// The file's name without `.json`.
    pub file: String,
    /// Its `name`, cleaned, or the file name.
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
    /// Given on install, fresh (never the pack's own); `None` in a preview.
    pub id: Option<String>,
}

/// A file or kind left out, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSkip {
    pub file: String,
    pub reason: String,
}

/// Everything a pack holds, in memory, after every check.
#[derive(Debug, Clone)]
pub struct PackContents {
    pub info: PackInfo,
    /// Kinds with at least one item, sorted.
    pub kinds: Vec<PackKind>,
    pub sounds: Vec<(PackSound, Vec<u8>)>,
    pub docs: Vec<(PackDoc, String)>,
    pub icon: Option<Vec<u8>>,
    pub license_text: Option<String>,
    /// `pack.json` as it came.
    pub manifest: Vec<u8>,
    pub skipped: Vec<PackSkip>,
    /// Kinds this version does not know at all.
    pub unknown_kinds: Vec<String>,
    pub legacy: Option<read::LegacyVoice>,
    /// Of the archive's bytes, or of a folder's names and bytes.
    pub sha256: String,
    /// Unpacked.
    pub bytes: u64,
}

/// Where a pack came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackOrigin {
    File,
    Folder,
}

/// Read and check the pack at `path`: a folder, or a `.codexpack` file.
pub fn read_path(path: &Path) -> Result<(PackContents, PackOrigin), String> {
    let meta =
        std::fs::symlink_metadata(path).map_err(|e| format!("It could not be read ({e})."))?;
    let stem = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned);
    if meta.is_dir() {
        let mut r = archive::FolderReader::open(path)?;
        let files = archive::unpack(&mut r)?;
        let sha = archive::folder_sha(&files);
        let name = path.file_name().and_then(|s| s.to_str());
        Ok((read::read(files, name, sha)?, PackOrigin::Folder))
    } else {
        let (mut r, sha) = archive::open_file(path)?;
        let files = archive::unpack(&mut r)?;
        Ok((read::read(files, stem.as_deref(), sha)?, PackOrigin::File))
    }
}

/// Read and check a `.codexpack` already in memory.
pub fn read_bytes(bytes: Vec<u8>, name: Option<&str>) -> Result<PackContents, String> {
    let sha = starorg_core::fsutil::sha256_hex(&bytes);
    let mut r = archive::ZipReader::new(bytes)?;
    let files = archive::unpack(&mut r)?;
    read::read(files, name, sha)
}
