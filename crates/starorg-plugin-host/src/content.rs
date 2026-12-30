//! Cockpit content in a package (`docs/plans/specs/plugin-sandbox.md` section 22.10): the
//! members below `content/`, one folder for each kind the manifest names.
//!
//! Only the outer rules are here: names, counts, sizes, "one JSON object". What a document says
//! is read by the designer's own import, never by this crate.

use starorg_plugin_api::ContentGrant;

use crate::package::{PackageError, sha256};

/// The folder in the zip and below the package's folder on disk.
pub const CONTENT_DIR: &str = "content/";
/// Most documents in a package.
pub const MAX_DOCUMENTS: usize = 24;
/// Largest document, unpacked.
pub const MAX_DOCUMENT: u64 = 256 * 1024;
/// All documents together, unpacked.
pub const MAX_DOCUMENTS_SIZE: u64 = 2 * 1024 * 1024;
/// Longest name of a document, without `.json`.
pub const MAX_DOCUMENT_NAME: usize = 40;

/// One document, unpacked.
#[derive(Clone, PartialEq, Eq)]
pub struct ContentItem {
    pub kind: ContentGrant,
    /// The file name without `.json`.
    pub name: String,
    pub sha256: [u8; 32],
    pub json: Vec<u8>,
}

impl std::fmt::Debug for ContentItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ContentItem({}, {} bytes)", self.path(), self.json.len())
    }
}

impl ContentItem {
    /// `content/looks/<name>.json`.
    pub fn path(&self) -> String {
        format!("{CONTENT_DIR}{}/{}.json", self.kind.as_str(), self.name)
    }

    pub(crate) fn new(
        kind: ContentGrant,
        name: &str,
        json: Vec<u8>,
    ) -> Result<ContentItem, PackageError> {
        // Every value is checked and dropped again. An object has a map's shape and nothing may
        // follow it.
        type Object = std::collections::BTreeMap<String, serde::de::IgnoredAny>;
        let text = std::str::from_utf8(&json).map_err(|_| PackageError::BadContent)?;
        serde_json::from_str::<Object>(text).map_err(|_| PackageError::BadContent)?;
        Ok(ContentItem {
            kind,
            name: name.to_string(),
            sha256: sha256(&json),
            json,
        })
    }
}

/// Is `name` a folder entry of the content tree?
pub(crate) fn is_folder(name: &str) -> bool {
    name == CONTENT_DIR
        || name
            .strip_prefix(CONTENT_DIR)
            .and_then(|rest| rest.strip_suffix('/'))
            .is_some_and(|kind| ContentGrant::parse(kind).is_some())
}

/// The kind and name of `content/<kind>/<name>.json`; `None` for anything else.
pub(crate) fn from_path(path: &str) -> Option<(ContentGrant, &str)> {
    let (kind, file) = path.strip_prefix(CONTENT_DIR)?.split_once('/')?;
    let name = file.strip_suffix(".json")?;
    let ok = name.len() <= MAX_DOCUMENT_NAME
        && !name.starts_with('-')
        && !name.is_empty()
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        && !is_device(name);
    ok.then_some((ContentGrant::parse(kind)?, name))
}

/// A name Windows keeps for a device, whatever its extension is.
fn is_device(name: &str) -> bool {
    let port = |p: &str| {
        name.strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
    };
    matches!(name, "con" | "prn" | "aux" | "nul") || port("com") || port("lpt")
}

/// The manifest names exactly the kinds that have a document.
pub(crate) fn check_kinds(asked: &[ContentGrant], items: &[ContentItem]) -> bool {
    ContentGrant::ALL
        .into_iter()
        .all(|k| asked.contains(&k) == items.iter().any(|i| i.kind == k))
}
