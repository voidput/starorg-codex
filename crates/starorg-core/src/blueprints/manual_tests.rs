//! Blueprints marked as owned by hand ([`OwnedSet::mark`]). Every name and id here is made up.

use std::path::Path;
use std::sync::Arc;

use super::finder::{self, CatalogItem, ChannelInput, Finder, Kind, Row};
use super::logscan::Store;
use super::repair::{consolidate, rebuild_from_logs, reset_character};
use super::*;
use crate::enhance::owned::{BlueprintRef, OwnedBlueprints};

const NOW: &str = "2026-05-01T10:00:00Z";

fn src(kind: &str, time: Option<&str>) -> Source {
    Source {
        kind: kind.into(),
        time: time.map(Into::into),
        marked: None,
        file: None,
    }
}

/// One character, `1001`, with `set` stored.
fn store_with(data: &Path, set: &OwnedSet) {
    let mut c = Characters::default();
    c.seen(
        "1001",
        Some("77"),
        "Test_Pilot",
        Some("2026-01-01T00:00:00.000Z"),
    );
    save_characters(data, &c).unwrap();
    save_set(data, set).unwrap();
}

fn item(id: &str, name: &str) -> CatalogItem {
    CatalogItem {
        id: id.into(),
        record: format!("BP_CRAFT_{id}"),
        name: name.into(),
        kind: Kind::FpsWeapon,
        type_label: None,
        class: None,
        manufacturer: None,
        manufacturer_name: None,
        size: None,
        grade: None,
        earn: None,
    }
}

/// Two rifles share a name; one helmet.
fn find(set: &OwnedSet) -> Finder {
    let mut characters = Characters::default();
    characters.seen("1001", None, "Test_Pilot", Some(NOW));
    finder::build(&[ChannelInput {
        channel: "LIVE".into(),
        catalog: Some(Arc::new(vec![
            item("bp-a", "Twin Rifle"),
            item("bp-b", "Twin Rifle"),
            item("bp-h", "Test Helmet"),
        ])),
        characters,
        sets: vec![set.clone()],
        unattributed: None,
        unreadable: 0,
    }])
}

fn row<'a>(f: &'a Finder, key: &str) -> &'a Row {
    f.rows.iter().find(|r| r.key == key).unwrap()
}

fn owns(sel: &Selection, id: &str, name: &str, name_unique: bool) -> bool {
    sel.owns(&BlueprintRef {
        id,
        record: "",
        name,
        name_unique,
    })
}

#[test]
fn a_mark_is_one_blueprint_and_repeating_it_changes_nothing() {
    let mut s = OwnedSet::new(Some("1001"));
    assert!(s.mark("bp-a", "Twin Rifle", NOW));
    let once = s.clone();
    assert!(!s.mark("BP-A", "Twin Rifle", "2026-06-01T00:00:00Z"));
    assert_eq!(s, once);
    assert_eq!(s.count(), 1);
    let f = find(&s);
    let a = &row(&f, "bp-a").owners[0];
    assert_eq!(a.sources, [SOURCE_MANUAL]);
    // When it was marked is not when it was received.
    assert_eq!(
        (a.acquired.as_deref(), a.marked.as_deref()),
        (None, Some(NOW))
    );
    assert!(row(&f, "bp-b").owners.is_empty() && row(&f, "bp-b").maybe.is_empty());
    assert_eq!(f.rows.len(), 3, "no row for the name");

    let d = tempfile::tempdir().unwrap();
    store_with(d.path(), &s);
    let sel = select(d.path(), None).unwrap();
    assert!(owns(&sel, "bp-a", "Twin Rifle", false));
    assert!(!owns(&sel, "bp-b", "Twin Rifle", false));
    // Not by name either, also when this build has the name once (another blueprint now).
    assert!(!owns(&sel, "bp-new", "Twin Rifle", true));
    assert_eq!(sel.count, 1);

    assert!(s.unmark("bp-a"));
    assert!(!s.unmark("bp-a"));
    assert!(s.entries.is_empty());
}

#[test]
fn an_ambiguous_entry_stays_ambiguous_beside_a_mark() {
    let mut s = OwnedSet::new(Some("1001"));
    s.add("Twin Rifle", src(SOURCE_SMART_CITIZEN, Some("2026-01-05")));
    let e = s.entries.get_mut("twin rifle").unwrap();
    e.ids = vec!["bp-a".into(), "bp-b".into()];
    e.ambiguous = true;
    let import = s.entries["twin rifle"].clone();
    let f = find(&s);
    assert_eq!(
        (row(&f, "bp-a").maybe.len(), row(&f, "bp-b").maybe.len()),
        (1, 1)
    );

    s.mark("bp-a", "Twin Rifle", NOW);
    assert_eq!(s.entries["twin rifle"], import, "left as it was");
    assert_eq!(s.count(), 1, "one name, one blueprint");
    let f = find(&s);
    // The marked one is owned, no longer "maybe"; the other one still only maybe.
    assert_eq!(row(&f, "bp-a").owners.len(), 1);
    assert!(row(&f, "bp-a").maybe.is_empty());
    assert!(row(&f, "bp-b").owners.is_empty());
    assert_eq!(row(&f, "bp-b").maybe.len(), 1);
    assert_eq!(f.channels[0].owned, 1);
    let d = tempfile::tempdir().unwrap();
    store_with(d.path(), &s);
    let sel = select(d.path(), None).unwrap();
    assert!(owns(&sel, "bp-a", "Twin Rifle", false));
    assert!(!owns(&sel, "bp-b", "Twin Rifle", false));

    s.mark("bp-b", "Twin Rifle", NOW);
    assert_eq!(s.count(), 2);
    s.unmark("bp-a");
    s.unmark("bp-b");
    assert_eq!(s.entries["twin rifle"], import);
}

#[test]
fn other_sources_and_the_mark_do_not_touch_each_other() {
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    // The log line comes later: its source is added, its time is the received one.
    s.add("Test Helmet", src(SOURCE_LOG, Some("2026-06-02T08:00:00Z")));
    assert_eq!(s.count(), 1);
    let f = find(&s);
    let o = row(&f, "bp-h").owners.clone();
    assert_eq!(o.len(), 1);
    let mut kinds = o[0].sources.clone();
    kinds.sort();
    assert_eq!(kinds, [SOURCE_LOG, SOURCE_MANUAL]);
    assert_eq!(o[0].acquired.as_deref(), Some("2026-06-02T08:00:00Z"));
    assert_eq!(o[0].marked.as_deref(), Some(NOW));
    // Undo takes only the mark.
    assert!(s.unmark("bp-h"));
    assert_eq!(row(&find(&s), "bp-h").owners[0].sources, [SOURCE_LOG]);
    assert!(
        !s.unmark("bp-h"),
        "a log-proven one has no mark to take back"
    );
    assert_eq!(s.count(), 1);
}

/// A mark whose blueprint left the build has a row of its own, and taking it back never
/// touches another mark of that name, in the build or not.
#[test]
fn a_marked_blueprint_that_left_the_build_is_taken_back_alone() {
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("BP-Old", "Test Helmet", NOW);
    s.mark("bp-older", "Test Helmet", NOW);
    s.mark("bp-h", "Test Helmet", NOW);
    let f = find(&s);
    for key in ["bp-old", "bp-older"] {
        let r = row(&f, key);
        assert!(r.record.is_none() && r.candidates.is_empty());
        assert_eq!(r.owners[0].sources, [SOURCE_MANUAL]);
        assert!(!r.owners[0].ambiguous);
    }
    assert_eq!(row(&f, "bp-h").owners.len(), 1);
    assert!(!f.rows.iter().any(|r| r.key.starts_with("name:")));

    assert!(s.unmark("bp-old"));
    let f = find(&s);
    assert!(f.rows.iter().all(|r| r.key != "bp-old"));
    assert_eq!(row(&f, "bp-h").owners.len(), 1);
    assert_eq!(row(&f, "bp-older").owners.len(), 1);
    assert!(!s.unmark("name:test helmet"), "never by a name");
    assert!(s.unmark("bp-older"));
    assert!(s.is_marked("bp-h"));
}

/// The item was renamed: the mark follows, so the log line with the new name is not a second one.
#[test]
fn a_mark_follows_a_renamed_item() {
    let d = tempfile::tempdir().unwrap();
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Old Helmet", NOW);
    s.mark("bp-gone", "Gone Thing", NOW);
    s.add("Test Helmet", src(SOURCE_LOG, Some(NOW)));
    assert_eq!(s.count(), 3);
    store_with(d.path(), &s);
    let now = |id: &str| (id == "bp-h").then(|| "Test Helmet".to_string());
    let mut store = Store::load(d.path()).unwrap();
    assert_eq!(store.rename_marks(d.path(), &now).unwrap(), 1);
    store.save(d.path()).unwrap();
    let s = load_set(d.path(), "1001").unwrap();
    assert_eq!(s.count(), 2);
    assert!(s.is_marked("bp-h") && s.is_marked("bp-gone"));
    let mut store = Store::load(d.path()).unwrap();
    assert_eq!(store.rename_marks(d.path(), &now).unwrap(), 0);
    assert!(store.sets.is_empty(), "nothing to write");
}

#[test]
fn a_logged_and_marked_blueprint_is_held_and_listed_once() {
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    s.mark("bp-a", "Twin Rifle", NOW);
    s.mark("bp-b", "Twin Rifle", NOW);
    let marked = s.held();
    assert_eq!(marked.len(), 3);
    s.add("Test Helmet", src(SOURCE_LOG, Some(NOW)));
    s.add("Twin Rifle", src(SOURCE_LOG, Some(NOW)));
    assert_eq!(s.held(), marked, "a log line says nothing new");
    let l = s.clone().listed();
    assert_eq!(l.len(), 3);
    let helmet = l.iter().find(|e| e.name == "Test Helmet").unwrap();
    assert_eq!(helmet.sources.len(), 2);
    // An ambiguous entry stays a line of its own beside the mark.
    let mut s = OwnedSet::new(Some("1001"));
    s.add("Twin Rifle", src(SOURCE_SMART_CITIZEN, None));
    s.entries.get_mut("twin rifle").unwrap().ambiguous = true;
    s.mark("bp-a", "Twin Rifle", NOW);
    assert_eq!(s.listed().len(), 2);
}

/// What a re-scan and a re-import report: a marked blueprint is never "removed", "added" or new.
#[test]
fn reports_count_a_marked_blueprint_as_held() {
    let d = tempfile::tempdir().unwrap();
    let (game, data) = (d.path().join("LIVE"), d.path().join("data"));
    std::fs::create_dir_all(&game).unwrap();
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    s.add("Test Helmet", src(SOURCE_LOG, Some(NOW)));
    store_with(&data, &s);
    let mut store = Store::load(&data).unwrap();
    let r = rebuild_from_logs(&game, &data, &mut store, false, None).unwrap();
    let c = r.characters.iter().find(|c| c.id.is_some()).unwrap();
    assert_eq!((c.before, c.after), (1, 1));
    assert!(c.added.is_empty() && c.removed.is_empty(), "{c:?}");

    let cat =
        catalog::ListCatalog::parse("bp-a\tTwin Rifle\nbp-b\tTwin Rifle\nbp-h\tTest Helmet\n");
    let export = |names: &str| {
        let t = format!(r#"{{"version": 1, "blueprints": [{names}]}}"#);
        import::parse_export(t.as_bytes()).unwrap()
    };
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    s.mark("bp-a", "Twin Rifle", NOW);
    let both =
        r#"{"name": "Test Helmet", "completed": true}, {"name": "Twin Rifle", "completed": true}"#;
    let r = import::merge_with(&export(both), &cat, &mut s, true);
    assert_eq!(r.known, ["Test Helmet"]);
    assert!(r.imported.is_empty());
    assert_eq!(r.ambiguous.len(), 1, "the export does not say which rifle");
    let r = import::merge_with(&export(""), &cat, &mut s, true);
    assert!(r.removed.is_empty(), "both are still marked: {r:?}");
    assert_eq!(s.count(), 2);
}

#[test]
fn a_mark_survives_a_rescan_also_with_replace() {
    let d = tempfile::tempdir().unwrap();
    let (game, data) = (d.path().join("LIVE"), d.path().join("data"));
    std::fs::create_dir_all(&game).unwrap();
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    s.add(
        "Imported Thing",
        src(SOURCE_SMART_CITIZEN, Some("2026-01-05")),
    );
    s.add(
        "Logged Thing",
        src(SOURCE_LOG, Some("2026-01-05T00:00:00Z")),
    );
    store_with(&data, &s);
    for (replace, left) in [(false, 2), (true, 1)] {
        let mut store = Store::load(&data).unwrap();
        rebuild_from_logs(&game, &data, &mut store, replace, None).unwrap();
        store.save(&data).unwrap();
        let after = load_set(&data, "1001").unwrap();
        assert_eq!(after.entries.len(), left, "replace {replace}");
        assert!(after.is_marked("bp-h"));
        assert_eq!(after.entries.values().find_map(|e| e.marked()), Some(NOW));
    }
}

#[test]
fn a_mark_survives_a_merge_and_a_repair() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path();
    let mut old = OwnedSet::new(Some("1001"));
    old.mark("bp-h", "Test Helmet", NOW);
    old.mark("bp-a", "Twin Rifle", NOW);
    store_with(data, &old);
    let mut c = load_characters(data).unwrap();
    c.seen(
        "2002",
        Some("77"),
        "Test_Pilot",
        Some("2026-06-01T00:00:00.000Z"),
    );
    save_characters(data, &c).unwrap();
    let mut new = OwnedSet::new(Some("2002"));
    new.mark("bp-h", "Test Helmet", "2026-06-02T00:00:00Z");
    save_set(data, &new).unwrap();
    let mut store = Store::load(data).unwrap();
    assert_eq!(consolidate(data, &mut store).unwrap().merged.len(), 1);
    store.save(data).unwrap();
    let s = load_set(data, "2002").unwrap();
    assert!(s.is_marked("bp-h") && s.is_marked("bp-a"));
    assert_eq!(s.count(), 2);
    let mut again = s.clone();
    assert_eq!(again.rekey(), 0, "its key is right as it is");
    assert_eq!(again, s);
}

#[test]
fn a_reset_clears_marks_and_a_later_one_counts() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path();
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    s.add("Test Helmet", src(SOURCE_LOG, Some("2026-04-01T00:00:00Z")));
    store_with(data, &s);
    let mut store = Store::load(data).unwrap();
    let at = "2026-06-01T00:00:00Z";
    let r = reset_character(data, &mut store, "1001", at).unwrap();
    assert_eq!((r.before, r.after), (1, 0));
    assert_eq!(r.removed, ["Test Helmet"], "named once");
    let mut s = store.set_mut(data, "1001").unwrap().clone();
    // Later, in the same second, and before a reset dated ahead: all count, and stay when a
    // merge applies the reset's date again.
    for now in ["2026-06-02T00:00:00Z", at, "2026-05-15T00:00:00Z"] {
        assert!(s.mark("bp-h", "Test Helmet", now), "{now}");
        let mut merged = OwnedSet::new(Some("1001"));
        merged.absorb(s.clone());
        assert!(merged.is_marked("bp-h"), "{now}");
        assert!(s.unmark("bp-h"));
    }
    // A reset to a day before the mark keeps it.
    s.mark("bp-h", "Test Helmet", "2026-07-10T00:00:00Z");
    assert!(s.reset("2026-07-01T00:00:00Z").is_empty());
    assert!(s.is_marked("bp-h"));
    // One from an app that dropped the time goes like any undated source.
    for e in s.entries.values_mut() {
        e.sources[0].marked = None;
    }
    assert_eq!(s.reset("2026-07-02T00:00:00Z"), ["Test Helmet"]);
}

/// What version 1.13 knows of the store: free text kinds, unknown fields ignored.
#[test]
fn an_older_version_reads_a_mark() {
    #[derive(serde::Deserialize)]
    struct OldSource {
        kind: String,
        #[serde(default)]
        time: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct OldEntry {
        name: String,
        #[serde(default)]
        ids: Vec<String>,
        #[serde(default)]
        ambiguous: bool,
        sources: Vec<OldSource>,
    }
    #[derive(serde::Deserialize)]
    struct OldSet {
        schema: u32,
        entries: std::collections::BTreeMap<String, OldEntry>,
    }
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    let old: OldSet = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(old.schema, 1);
    let e = old.entries.values().next().unwrap();
    assert_eq!(
        (e.name.as_str(), e.ids.as_slice()),
        ("Test Helmet", &["bp-h".to_string()][..])
    );
    assert!(!e.ambiguous && e.sources[0].kind == "manual" && e.sources[0].time.is_none());
    // Written back by it (no `marked`): still a mark here, also when it re-keyed the entry.
    for key in [
        s.entries.keys().next().unwrap().clone(),
        "test helmet".into(),
    ] {
        let back = serde_json::json!({ "schema": 1, "geid": "1001", "entries": { key: {
            "name": "Test Helmet", "ids": ["bp-h"], "sources": [{ "kind": "manual" }] } } });
        let mut back: OwnedSet = serde_json::from_value(back).unwrap();
        assert!(back.is_marked("bp-h"));
        assert_eq!(row(&find(&back), "bp-h").owners.len(), 1);
        assert!(back.unmark("bp-h") && back.entries.is_empty());
    }
}

#[test]
fn a_smart_citizen_replace_keeps_a_mark() {
    let mut s = OwnedSet::new(Some("1001"));
    s.mark("bp-h", "Test Helmet", NOW);
    s.add("Old Import", src(SOURCE_SMART_CITIZEN, Some("2026-01-05")));
    struct Cat;
    impl super::catalog::BlueprintCatalog for Cat {
        fn blueprints(&self) -> Vec<super::catalog::CatalogEntry> {
            vec![super::catalog::CatalogEntry {
                id: "bp-h".into(),
                record: "BP_CRAFT_Test_Helmet".into(),
                name: "Test Helmet".into(),
            }]
        }
    }
    let export = super::import::parse_export(
        br#"{"version":1,"exportedAt":"2026-05-02T00:00:00Z","blueprints":[]}"#,
    )
    .unwrap();
    let r = super::import::merge_with(&export, &Cat, &mut s, true);
    assert_eq!(r.removed, ["Old Import"]);
    assert!(s.is_marked("bp-h"));
    assert_eq!(s.count(), 1);
}
