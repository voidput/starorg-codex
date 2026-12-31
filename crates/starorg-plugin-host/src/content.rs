//! Cockpit content in a package (`docs/plans/specs/plugin-sandbox.md` section 22.10): the
//! members below `content/`, one folder for each kind the manifest names.
//!
//! Only the outer rules are here: names, counts, sizes, "one JSON object". What a document says
//! is read by the designer's own import, never by this crate.

use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use starorg_plugin_api::ContentGrant;
use starorg_plugin_api::manifest::ValueDecl;

use crate::package::{PackageError, sha256};
use crate::sandbox::values::{NAMESPACE, SELF, own_ids};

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

    /// The document as everybody reads it: the review before the install and the designer after
    /// it, with the plugin's values under their real ids. **The only way from a package to a
    /// reader**: a document that read otherwise in the review could hide a button there.
    pub fn text(&self, slug: Option<&str>) -> Option<String> {
        let text = std::str::from_utf8(&self.json).ok()?;
        Some(slug.map_or_else(|| text.to_string(), |s| own_ids(text, s)))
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

/// Every live value a document names is one the package declares: `plugin.self.<name>`, written
/// without an escape, so that [`own_ids`] finds each. Another plugin's id, or a name nobody
/// declares, refuses the package.
pub fn check_values(json: &[u8], declared: &[ValueDecl]) -> bool {
    let Ok(text) = std::str::from_utf8(json) else {
        return false;
    };
    let mut own = 0;
    let mut check = |s: &str| {
        let Some(rest) = s.strip_prefix(NAMESPACE).and_then(|r| r.strip_prefix('.')) else {
            return true;
        };
        own += 1;
        rest.strip_prefix(SELF)
            .and_then(|r| r.strip_prefix('.'))
            .is_some_and(|name| declared.iter().any(|d| d.name == name))
    };
    let mut json = serde_json::Deserializer::from_str(text);
    let good = Strings(&mut check).deserialize(&mut json).is_ok();
    good && text.matches(&format!("\"{NAMESPACE}.{SELF}.")).count() == own
}

/// Every string of a JSON text, keys and those of a doubled key too. An error at the first that
/// `check` refuses.
struct Strings<'a, F>(&'a mut F);

impl<'de, F: FnMut(&str) -> bool> DeserializeSeed<'de> for Strings<'_, F> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de, F: FnMut(&str) -> bool> Visitor<'de> for Strings<'_, F> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<(), E> {
        if (self.0)(s) {
            Ok(())
        } else {
            Err(E::custom("a value that is not declared"))
        }
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(Strings(&mut *self.0))?.is_some() {}
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_key_seed(Strings(&mut *self.0))?.is_some() {
            map.next_value_seed(Strings(&mut *self.0))?;
        }
        Ok(())
    }
}

/// The manifest names exactly the kinds that have a document.
pub(crate) fn check_kinds(asked: &[ContentGrant], items: &[ContentItem]) -> bool {
    ContentGrant::ALL
        .into_iter()
        .all(|k| asked.contains(&k) == items.iter().any(|i| i.kind == k))
}
