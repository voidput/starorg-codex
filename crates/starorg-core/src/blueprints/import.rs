//! Smart Citizen blueprint tracker export (addendum §4).
//!
//! `{"version": 1, "exportedAt": "<ISO>", "missions": [], "blueprints": [{"name", "completed",
//! "favorite"}]}`. Only `version` 1 is accepted. `completed: true` means owned; `false` was
//! only tracked and is not imported. Names carry Tag Builder prefixes (`[CIV-S3-A] ...`),
//! stripped before matching against the catalog.

use super::catalog::{BlueprintCatalog, Resolver, index};
use super::{OwnedSet, SOURCE_SMART_CITIZEN, Source, normalize, strip_tags};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Exports larger than this are refused (the owner's 269 entries are 20 KB).
pub const EXPORT_LIMIT: u64 = 16 << 20;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportEntry {
    pub name: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub favorite: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub version: u32,
    #[serde(default)]
    pub exported_at: Option<String>,
    #[serde(default)]
    pub blueprints: Vec<ExportEntry>,
}

/// The export's text: UTF-8 with or without a byte-order mark, or UTF-16 with one (what
/// Windows Notepad writes as "Unicode" when the file was opened and saved there).
pub fn decode(bytes: &[u8]) -> Result<std::borrow::Cow<'_, str>, String> {
    let utf16 = |rest: &[u8], le: bool| -> Result<String, String> {
        if !rest.len().is_multiple_of(2) {
            return Err("not a blueprint export this app reads (odd UTF-16 length)".into());
        }
        let units = rest.as_chunks::<2>().0.iter().map(|c| {
            if le {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        });
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .map_err(|e| format!("not a blueprint export this app reads (bad UTF-16: {e})"))
    };
    if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        return utf16(rest, true).map(Into::into);
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        return utf16(rest, false).map(Into::into);
    }
    let body = bytes.strip_prefix(crate::ini::BOM).unwrap_or(bytes);
    std::str::from_utf8(body)
        .map(Into::into)
        .map_err(|e| format!("not a blueprint export this app reads (not UTF-8 text: {e})"))
}

/// Parse an export. Refuses anything but version 1 with a clear message.
pub fn parse_export(bytes: &[u8]) -> Result<Export, String> {
    let text = decode(bytes)?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("not a blueprint export this app reads (invalid JSON: {e})"))?;
    match v.get("version").and_then(serde_json::Value::as_u64) {
        Some(1) => {}
        Some(n) => {
            return Err(format!(
                "blueprint export version {n} is not supported (only version 1)"
            ));
        }
        None => return Err("not a blueprint export this app reads (no \"version\" field)".into()),
    }
    if !v.get("blueprints").is_some_and(serde_json::Value::is_array) {
        return Err("not a blueprint export this app reads (no \"blueprints\" list)".into());
    }
    serde_json::from_value(v).map_err(|e| format!("this blueprint export could not be read: {e}"))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Ambiguous {
    pub name: String,
    pub candidates: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    /// Entries in the export.
    pub total: usize,
    /// `completed: false`: tracked only, not imported.
    pub not_completed: usize,
    /// Same name twice in the export (after stripping tags).
    pub duplicates: usize,
    /// New for this character, one catalog match. Original names.
    pub imported: Vec<String>,
    /// Already in this character's set.
    pub known: Vec<String>,
    /// No catalog match. Original names.
    pub unmatched: Vec<String>,
    /// Several catalog matches: stored with every candidate and flagged, never guessed.
    pub ambiguous: Vec<Ambiguous>,
    /// `replace`: entries from an earlier Smart Citizen import that this export no longer
    /// has (display names). Entries from the logs or StarOrg Tools are never removed.
    pub removed: Vec<String>,
    pub exported_at: Option<String>,
    /// The catalog was empty: nothing can match.
    pub empty_catalog: bool,
    /// Nothing was taken: the export is from before the character's blueprints were reset
    /// (the reset time).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_reset: Option<String>,
}

impl ImportReport {
    /// Anything to write.
    pub fn changes(&self) -> bool {
        !self.imported.is_empty()
            || !self.ambiguous.is_empty()
            || !self.known.is_empty()
            || !self.removed.is_empty()
    }
}

/// Merge `export` into `set` (union, never deletes). Returns the report; `set` is changed in
/// place, so pass a clone for a dry run.
pub fn merge(export: &Export, catalog: &dyn BlueprintCatalog, set: &mut OwnedSet) -> ImportReport {
    merge_with(export, catalog, set, false)
}

/// [`merge`], or with `replace` a re-import: the Smart Citizen source is taken off every
/// entry first (entries with no other source go), so the set ends up holding what this export
/// says plus what the logs and StarOrg Tools said. With an empty catalog nothing is removed.
pub fn merge_with(
    export: &Export,
    catalog: &dyn BlueprintCatalog,
    set: &mut OwnedSet,
    replace: bool,
) -> ImportReport {
    let idx = index(catalog);
    // An export from before the set's reset says what was owned then: nothing is taken.
    if set.before_reset(export.exported_at.as_deref()) {
        return ImportReport {
            total: export.blueprints.len(),
            exported_at: export.exported_at.clone(),
            empty_catalog: idx.is_empty(),
            before_reset: set.reset_at.clone(),
            ..ImportReport::default()
        };
    }
    let names = Resolver::new(catalog.blueprints());
    let before: BTreeSet<String> = set.entries.keys().cloned().collect();
    let mut stripped: Vec<(String, String, Vec<String>)> = Vec::new();
    if replace && !idx.is_empty() {
        for (k, e) in set.entries.iter_mut() {
            if e.sources.iter().any(|s| s.kind == SOURCE_SMART_CITIZEN) {
                e.sources.retain(|s| s.kind != SOURCE_SMART_CITIZEN);
                stripped.push((k.clone(), e.name.clone(), e.ids.clone()));
            }
        }
        set.entries.retain(|_, e| !e.sources.is_empty());
    }
    let mut rep = ImportReport {
        total: export.blueprints.len(),
        exported_at: export.exported_at.clone(),
        empty_catalog: idx.is_empty(),
        ..ImportReport::default()
    };
    let mut seen = BTreeSet::new();
    for e in &export.blueprints {
        if !e.completed {
            rep.not_completed += 1;
            continue;
        }
        // A name another text mod wrote (`S1A ...`) is that one blueprint, under its own name.
        let by_mod = names.resolve(&e.name);
        let name = match &by_mod {
            Some(r) if r.unique => r.name.as_str(),
            _ => e.name.as_str(),
        };
        let key = normalize(name);
        if key.is_empty() {
            rep.unmatched.push(e.name.clone());
            continue;
        }
        if !seen.insert(key.clone()) {
            rep.duplicates += 1;
            continue;
        }
        let by_mod = by_mod.as_ref().map(|r| vec![r.id.clone()]);
        let Some(ids) = by_mod.as_ref().or_else(|| idx.get(&key)) else {
            rep.unmatched.push(e.name.clone());
            continue;
        };
        // Marked by hand counts as known when it is the very blueprint.
        let known = before.contains(&key) || (ids.len() == 1 && set.is_marked(&ids[0]));
        set.add(
            name,
            Source {
                kind: SOURCE_SMART_CITIZEN.into(),
                time: export.exported_at.clone(),
                marked: None,
                file: None,
            },
        );
        let entry = set.entries.get_mut(&key).expect("added above");
        for id in ids {
            if !entry.ids.contains(id) {
                entry.ids.push(id.clone());
            }
        }
        entry.ids.sort();
        entry.ambiguous = entry.ids.len() > 1;
        entry.favorite |= e.favorite;
        if known {
            rep.known.push(e.name.clone());
        } else if ids.len() > 1 {
            rep.ambiguous.push(Ambiguous {
                name: e.name.clone(),
                candidates: ids.clone(),
            });
        } else {
            rep.imported.push(e.name.clone());
        }
    }
    // Entries from the logs that name an imported blueprint the way a text mod did join it.
    set.resolve_names(&names);
    // What the last import had and this one does not, unless it is marked by hand as well.
    rep.removed = stripped
        .into_iter()
        .filter(|(k, _, ids)| !set.entries.contains_key(k) && !ids.iter().any(|i| set.is_marked(i)))
        .map(|(_, n, _)| n)
        .collect();
    rep
}

/// `blueprints/import.json`: the last Smart Citizen export used for this channel, so a
/// re-import can read it again without the picker. A local path only; never uploaded.
pub const LAST_JSON: &str = "import.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastImport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart_citizen: Option<std::path::PathBuf>,
}

pub fn last_import(channel_data: &std::path::Path) -> LastImport {
    crate::fsutil::read_json(&super::dir(channel_data).join(LAST_JSON))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn save_last_import(
    channel_data: &std::path::Path,
    file: &std::path::Path,
) -> Result<(), String> {
    let last = LastImport {
        smart_citizen: Some(file.to_path_buf()),
    };
    crate::fsutil::write_json(&super::dir(channel_data).join(LAST_JSON), &last)
        .map_err(|e| e.to_string())
}

/// Display name of an export entry (tags stripped), for messages.
pub fn display(name: &str) -> &str {
    strip_tags(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blueprints::SOURCE_LOG;
    use crate::blueprints::catalog::ListCatalog;

    const EXPORT: &str = r#"{"version": 1, "exportedAt": "2026-11-01T10:00:00.000Z", "missions": [],
      "blueprints": [
        {"name": "[CIV-S3-A] Fake Rifle 'Kestrel'", "completed": true, "favorite": true},
        {"name": "[H] [E-S2] Test Helmet", "completed": true, "favorite": false},
        {"name": "Test Helmet", "completed": true, "favorite": false},
        {"name": "[L] Twin Name", "completed": true, "favorite": false},
        {"name": "[M] Nowhere Item", "completed": true, "favorite": false},
        {"name": "Tracked Only", "completed": false, "favorite": true},
        {"name": "Already Logged", "completed": true, "favorite": false}
      ]}"#;

    fn catalog() -> ListCatalog {
        ListCatalog::parse(
            "bp_rifle\tFake Rifle \u{2019}Kestrel\u{2019}\nbp_helmet\tTest Helmet\nbp_twin_a\tTwin Name\nbp_twin_b\tTwin  name\nbp_logged\tAlready Logged\nbp_tracked\tTracked Only\n",
        )
    }

    #[test]
    fn version_check() {
        assert!(parse_export(EXPORT.as_bytes()).is_ok());
        let e = parse_export(br#"{"version": 2, "blueprints": []}"#).unwrap_err();
        assert!(e.contains("version 2 is not supported"), "{e}");
        assert!(parse_export(br#"{"blueprints": []}"#).is_err());
        assert!(parse_export(br#"{"version": 1}"#).is_err());
        assert!(parse_export(b"nope").is_err());
    }

    #[test]
    fn merge_reports_every_category() {
        let ex = parse_export(EXPORT.as_bytes()).unwrap();
        let mut set = OwnedSet::new(Some("1001"));
        set.add(
            "Already Logged",
            Source {
                kind: SOURCE_LOG.into(),
                time: Some("2026-10-01T00:00:00Z".into()),
                marked: None,
                file: Some("Game.log".into()),
            },
        );
        let r = merge(&ex, &catalog(), &mut set);
        assert_eq!(r.total, 7);
        assert_eq!(r.not_completed, 1);
        assert_eq!(r.duplicates, 1);
        assert_eq!(
            r.imported,
            vec!["[CIV-S3-A] Fake Rifle 'Kestrel'", "[H] [E-S2] Test Helmet"]
        );
        assert_eq!(r.known, vec!["Already Logged"]);
        assert_eq!(r.unmatched, vec!["[M] Nowhere Item"]);
        assert_eq!(r.ambiguous.len(), 1);
        assert_eq!(r.ambiguous[0].candidates, vec!["bp_twin_a", "bp_twin_b"]);
        assert!(!set.entries.contains_key("tracked only"));
        let rifle = &set.entries["fake rifle 'kestrel'"];
        assert!(rifle.favorite);
        assert_eq!(rifle.ids, vec!["bp_rifle"]);
        assert_eq!(rifle.name, "Fake Rifle 'Kestrel'");
        assert_eq!(rifle.sources[0].kind, SOURCE_SMART_CITIZEN);
        assert_eq!(
            rifle.sources[0].time.as_deref(),
            Some("2026-11-01T10:00:00.000Z")
        );
        let twin = &set.entries["twin name"];
        assert!(twin.ambiguous);
        let logged = &set.entries["already logged"];
        assert_eq!(logged.sources.len(), 2, "log source kept, import added");
        assert_eq!(set.entries.len(), 4);

        // Second import: everything known, nothing new.
        let r2 = merge(&ex, &catalog(), &mut set);
        assert!(r2.imported.is_empty() && r2.ambiguous.is_empty());
        assert_eq!(r2.known.len(), 4);
        assert_eq!(set.entries.len(), 4);
    }

    /// Rows with another text mod's names go in under the blueprint's own, and stay known.
    #[test]
    fn mod_names_import_as_the_blueprint() {
        let cat = ListCatalog::parse("bp_craft_a_s01_x\tMock Drive\n");
        let ex = parse_export(
            br#"{"version": 1, "exportedAt": "2026-12-01T00:00:00Z",
                "blueprints": [{"name": "S1A Mock Drive", "completed": true}]}"#,
        )
        .unwrap();
        let mut set = OwnedSet::new(Some("1001"));
        let r = merge(&ex, &cat, &mut set);
        assert_eq!((r.imported.len(), r.unmatched.len()), (1, 0));
        assert_eq!(set.entries["mock drive"].ids, vec!["bp_craft_a_s01_x"]);
        for replace in [false, true] {
            let r = merge_with(&ex, &cat, &mut set, replace);
            assert_eq!(
                (r.known.len(), r.imported.len(), r.removed.len()),
                (1, 0, 0)
            );
        }
        assert_eq!(set.entries.len(), 1);
    }

    #[test]
    fn empty_catalog_matches_nothing() {
        let ex = parse_export(EXPORT.as_bytes()).unwrap();
        let mut set = OwnedSet::new(Some("1"));
        let r = merge(&ex, &ListCatalog::default(), &mut set);
        assert!(r.empty_catalog);
        assert_eq!(r.unmatched.len(), 5);
        assert!(set.entries.is_empty());
    }

    /// The export as Windows tools leave it: a UTF-8 BOM, CRLF line ends, a `\r` or a
    /// trailing space inside a name; or re-saved as UTF-16 ("Unicode") by Notepad.
    #[test]
    fn windows_exports_parse_and_match() {
        let crlf = EXPORT
            .replace('\n', "\r\n")
            .replace("\"Already Logged\"", "\"Already Logged\\r\"")
            .replace(
                "\"[H] [E-S2] Test Helmet\"",
                "\"[H] [E-S2] Test Helmet \\u00a0\"",
            );
        let mut bom = crate::ini::BOM.to_vec();
        bom.extend(crlf.as_bytes());
        let mut le = vec![0xFF, 0xFE];
        le.extend(crlf.encode_utf16().flat_map(u16::to_le_bytes));
        let mut be = vec![0xFE, 0xFF];
        be.extend(crlf.encode_utf16().flat_map(u16::to_be_bytes));
        for bytes in [bom, le, be] {
            let ex = parse_export(&bytes).unwrap();
            let mut set = OwnedSet::new(Some("1001"));
            let r = merge(&ex, &catalog(), &mut set);
            assert!(r.unmatched == vec!["[M] Nowhere Item"], "{r:?}");
            assert!(set.entries.contains_key("already logged"));
            assert_eq!(set.entries["already logged"].name, "Already Logged");
            assert_eq!(set.entries["test helmet"].name, "Test Helmet");
        }
        assert!(parse_export(&[0xFF, 0xFE, 0x7B]).is_err());
    }

    #[test]
    fn replace_reimport_removes_only_what_the_export_dropped() {
        let ex = parse_export(EXPORT.as_bytes()).unwrap();
        let mut set = OwnedSet::new(Some("1001"));
        merge(&ex, &catalog(), &mut set);
        set.add(
            "Test Helmet",
            Source {
                kind: SOURCE_LOG.into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        let fewer = parse_export(
            br#"{"version": 1, "blueprints": [{"name": "Already Logged", "completed": true}]}"#,
        )
        .unwrap();
        // Plain import: union, nothing removed.
        let mut plain = set.clone();
        let r = merge(&fewer, &catalog(), &mut plain);
        assert!(r.removed.is_empty());
        assert_eq!(plain.entries.len(), 4);
        // Replace: the rifle and the twin go; the helmet stays (also in the log).
        let r = merge_with(&fewer, &catalog(), &mut set, true);
        assert_eq!(r.removed, vec!["Fake Rifle 'Kestrel'", "Twin Name"]);
        assert_eq!(r.known, vec!["Already Logged"]);
        assert!(r.imported.is_empty());
        assert_eq!(
            set.entries.keys().collect::<Vec<_>>(),
            vec!["already logged", "test helmet"]
        );
        assert_eq!(set.entries["test helmet"].sources.len(), 1);
        // An empty catalog removes nothing.
        let mut keep = set.clone();
        let r = merge_with(&fewer, &ListCatalog::default(), &mut keep, true);
        assert!(r.removed.is_empty() && keep == set);
    }

    /// An export older than the set's reset gives nothing; a newer one imports as usual.
    #[test]
    fn an_export_from_before_a_reset_is_not_taken() {
        let old = parse_export(
            br#"{"version": 1, "exportedAt": "2026-01-05T00:00:00.000Z",
                "blueprints": [{"name": "Already Logged", "completed": true}]}"#,
        )
        .unwrap();
        let mut set = OwnedSet::new(Some("1001"));
        set.reset("2026-02-01T00:00:00Z");
        for replace in [false, true] {
            let r = merge_with(&old, &catalog(), &mut set, replace);
            assert_eq!(r.before_reset.as_deref(), Some("2026-02-01T00:00:00Z"));
            assert!(!r.changes() && set.entries.is_empty(), "{r:?}");
            assert_eq!(r.total, 1);
        }
        let new = parse_export(
            br#"{"version": 1, "exportedAt": "2026-03-05T00:00:00.000Z",
                "blueprints": [{"name": "Already Logged", "completed": true}]}"#,
        )
        .unwrap();
        let r = merge(&new, &catalog(), &mut set);
        assert_eq!(r.before_reset, None);
        assert_eq!(r.imported, vec!["Already Logged"]);
    }

    #[test]
    fn last_import_round_trip() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(last_import(d.path()), LastImport::default());
        let f = d.path().join("owned-blueprints.json");
        save_last_import(d.path(), &f).unwrap();
        assert_eq!(last_import(d.path()).smart_citizen, Some(f));
    }
}
