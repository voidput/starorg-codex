//! `_schema` of the datasets this crate writes: `"<dataset>@<n>"`, the stamp sc-gamedata's
//! published files carry (`_source`, `_extracted`, `_build`, `_schema`, then the body).
//!
//! **Deliberately not on the extraction path.** No domain, `pipeline` or `output` names this
//! module: the MCP store's code key of a dataset is a hash of the code that writes it
//! (`crates/starorg-mcp/build.rs`), so a stamp written by the extractor would change every
//! dataset's key and every user's cache would be extracted again on update. The store stamps
//! the finished file instead ([`stamp`], called by `starorg_mcp::store` when it puts a local
//! extraction in place), which leaves the keys as they were. Files extracted before the stamp
//! existed carry none and read as version 1 ([`version_in`]).
//!
//! Bump a dataset's number in [`SCHEMAS`] in the same commit as the domain change that makes
//! it (a field removed, renamed or retyped, or its meaning changed; an added optional field
//! does not bump). That change alters the domain's code, so the dataset is extracted again and
//! the new file gets the new number; an older file keeps the number it was written with.

use crate::{domains, strings};

/// Schema version of every dataset this crate extracts, by dataset name. The versions the
/// code has today: each is the one this app also accepts from a published dump
/// (`starorg_mcp::prebuilt::DUMP_USE`). The derived search index carries no `_schema`.
pub const SCHEMAS: &[(&str, u32)] = &[
    ("game-ammo", 1),
    ("game-armor", 1),
    ("game-blueprints", 1),
    ("game-bodies", 1),
    ("game-cargo", 1),
    ("game-commodities", 1),
    ("game-consumables", 1),
    ("game-containers", 1),
    ("game-contracts", 1),
    ("game-fps-weapons", 1),
    ("game-item-sources", 1),
    ("game-item-tags", 1),
    ("game-law", 1),
    ("game-loot", 1),
    ("game-manufacturers", 1),
    ("game-mining", 1),
    ("game-mining-spawns", 1),
    ("game-missions", 1),
    ("game-npc-loadouts", 1),
    ("game-paints", 1),
    ("game-quantum", 1),
    ("game-refining", 1),
    ("game-reputation", 1),
    ("game-salvage", 1),
    ("game-ship-components", 1),
    ("game-ships", 1),
    ("game-shops", 1),
    ("game-starmap", 1),
    (strings::NAME, 1),
    ("game-weapons", 1),
    ("game-wikelo-trades", 1),
];

/// The schema version this code writes for `dataset`, when it stamps one.
pub fn version(dataset: &str) -> Option<u32> {
    SCHEMAS.iter().find(|(d, _)| *d == dataset).map(|(_, n)| *n)
}

/// `"<dataset>@<n>"`, `game-ships@1`.
pub fn tag(dataset: &str) -> Option<String> {
    version(dataset).map(|n| format!("{dataset}@{n}"))
}

/// The version a dataset's `_schema` value names: `Some(n)` for `"<dataset>@<n>"`, 1 when
/// there is none (files written before the stamp, and every dataset before sc-gamedata
/// stamped them), `None` when it names another dataset or is not a version.
pub fn version_in(dataset: &str, schema: Option<&str>) -> Option<u32> {
    let Some(s) = schema else { return Some(1) };
    s.strip_prefix(dataset)?.strip_prefix('@')?.parse().ok()
}

/// Keys of the dataset header, in the order `output::envelope` writes them.
const HEADER: [&str; 3] = ["_source", "_extracted", "_build"];

/// `text` (a dataset as `output::to_js_json` writes it: `{`, then one `  "key": value` line
/// per top-level key) with `"_schema": "<tag>"` put after the header, where sc-gamedata
/// writes it. Every other byte stays as it was. `None` (leave the file as it is) when the
/// dataset has no version here, the file already carries a `_schema`, or the text is not laid
/// out that way.
pub fn stamp(dataset: &str, text: &str) -> Option<String> {
    let tag = tag(dataset)?;
    let body = text.strip_prefix("{\n")?;
    let mut at = 2usize; // after "{\n"
    let mut rest = body;
    loop {
        let line_end = rest.find('\n')?;
        let line = &rest[..line_end];
        if line.starts_with("  \"_schema\": ") {
            return None;
        }
        let is_header = HEADER
            .iter()
            .any(|k| line.starts_with(&format!("  \"{k}\": ")));
        if !is_header {
            break;
        }
        // A header key followed by nothing (`{_source, _build}` alone) has no comma: no body
        // to put the stamp in front of.
        if !line.ends_with(',') {
            return None;
        }
        at += line_end + 1;
        rest = &rest[line_end + 1..];
    }
    // The first body key must be a top-level key (two spaces and a quote).
    if !rest.starts_with("  \"") {
        return None;
    }
    let mut out = String::with_capacity(text.len() + tag.len() + 16);
    out.push_str(&text[..at]);
    out.push_str("  \"_schema\": ");
    out.push_str(&serde_json::to_string(&tag).ok()?);
    out.push_str(",\n");
    out.push_str(&text[at..]);
    Some(out)
}

/// Every name [`SCHEMAS`] must cover: the record domains and the string table.
pub fn stamped_datasets() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = domains::all().iter().map(|d| d.name()).collect();
    v.push(strings::NAME);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_extracted_dataset_has_exactly_one_version() {
        let mut want = stamped_datasets();
        want.sort_unstable();
        let mut have: Vec<&str> = SCHEMAS.iter().map(|(d, _)| *d).collect();
        have.sort_unstable();
        let before = have.len();
        have.dedup();
        assert_eq!(have.len(), before, "a dataset listed twice");
        assert_eq!(have, want);
        assert_eq!(tag("game-ships").as_deref(), Some("game-ships@1"));
        assert_eq!(tag("game-search-index"), None);
    }

    #[test]
    fn versions_read_from_a_stamp() {
        assert_eq!(version_in("game-ships", Some("game-ships@2")), Some(2));
        assert_eq!(version_in("game-ships", None), Some(1));
        assert_eq!(
            version_in("game-ships", Some("game-ship-components@1")),
            None
        );
        assert_eq!(version_in("game-ships", Some("game-ships@x")), None);
        assert_eq!(version_in("game-ships", Some("game-ships")), None);
    }

    #[test]
    fn the_stamp_goes_after_the_header_and_nothing_else_moves() {
        let text = "{\n  \"_source\": \"s\",\n  \"_extracted\": \"t\",\n  \"_build\": \"4.10\",\n  \"vehicles\": [],\n  \"summary\": {}\n}";
        let out = stamp("game-ships", text).unwrap();
        assert_eq!(
            out,
            "{\n  \"_source\": \"s\",\n  \"_extracted\": \"t\",\n  \"_build\": \"4.10\",\n  \"_schema\": \"game-ships@1\",\n  \"vehicles\": [],\n  \"summary\": {}\n}"
        );
        assert_eq!(out.replace("  \"_schema\": \"game-ships@1\",\n", ""), text);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["_schema"], "game-ships@1");
        // No build: after `_extracted`.
        let nb =
            "{\n  \"_source\": \"s\",\n  \"_extracted\": \"t\",\n  \"language\": \"english\"\n}";
        assert!(
            stamp(strings::NAME, nb)
                .unwrap()
                .contains("\"t\",\n  \"_schema\": \"game-strings-english@1\",\n  \"language\"")
        );
        // Stamped already, unknown dataset, other layouts, a header with no body: left alone.
        assert_eq!(stamp("game-ships", &out), None);
        assert_eq!(stamp("game-search-index", text), None);
        assert_eq!(
            stamp("game-ships", "{\"_build\":\"x\",\"vehicles\":[]}"),
            None
        );
        assert_eq!(stamp("game-ships", "[]"), None);
        assert_eq!(stamp("game-ships", "{\n  \"_build\": \"x\"\n}"), None);
        assert_eq!(stamp("game-ships", "{}"), None);
        // No header at all: the stamp leads.
        assert_eq!(
            stamp("game-ships", "{\n  \"vehicles\": []\n}").unwrap(),
            "{\n  \"_schema\": \"game-ships@1\",\n  \"vehicles\": []\n}"
        );
    }
}
