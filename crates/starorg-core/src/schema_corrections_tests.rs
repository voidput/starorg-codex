use super::*;
use crate::dev::dataset::infer;
use crate::dev::diff::diff_sources;
use serde_json::json;

/// A `game-ships` file of schema `schema` (`None`: no stamp) with two vehicles.
fn ships(schema: Option<&str>, gladius_scm: u32, boost_new: bool) -> Value {
    let flight = |scm: u32, roll_mult: f64, cap: u32| {
        let mut f = json!({
            "scmSpeed": scm,
            "boostSpeedForward": 520,
            "roll": 200,
            "boostCapacitor": {"max": cap, "regenPerSec": 0.75}
        });
        if boost_new {
            f["boost"] =
                json!({"angVelocityMultiplier": {"x": roll_mult, "y": roll_mult, "z": roll_mult}});
            f["boostModel"] = json!("legacy");
            f["boostNew"] = json!({"angVelocityMultiplier": {"x": 1.15, "y": 1.0, "z": 1.15}, "capacitor": {"max": 20}});
            f["newModel"] =
                json!({"positiveLinearTimeToFullSpeed": {"x": 1.85, "y": 1.64, "z": 1.85}});
            f["pitchYawLimiterType"] = json!("Legacy");
            f["linearLimiterType"] = json!("Legacy");
        } else {
            f["positiveLinearTimeToFullSpeed"] = json!({"x": 1.85, "y": 1.64, "z": 1.85});
        }
        f
    };
    let (gm, gc, cm, cc) = if boost_new {
        (1.2, 2800, 1.5, 2800)
    } else {
        (1.0, 20, 1.0, 20)
    };
    let mut v = json!({
        "_source": "test",
        "_build": "4.10",
        "vehicles": [
            {"recordName": "EntityClassDefinition.AEGS_Gladius", "name": "Gladius", "flight": flight(gladius_scm, gm, gc)},
            {"recordName": "EntityClassDefinition.DRAK_Cutlass_Black", "name": "Cutlass Black", "flight": flight(220, cm, cc)}
        ],
        "summary": {"vehicles": 2}
    });
    if boost_new {
        v["rules"] = json!({"flightModel": {"enableNewModel": false, "live": "legacy"}});
    }
    if let Some(s) = schema {
        v["_schema"] = json!(s);
    }
    v
}

fn ds(v: Value) -> Dataset {
    infer("game-ships.json", 1, v)
}

#[test]
fn versions_and_rows() {
    assert_eq!(version_of("game-ships", None), Some(1));
    assert_eq!(version_of("game-ships.json", Some("game-ships@2")), Some(2));
    assert_eq!(
        version_of("game-ships", Some("game-ship-components@2")),
        None
    );
    // Unstamped counts as 1: a row for 1 to 2 matches, either way round.
    assert!(between("game-ships", None, Some("game-ships@2")).is_some());
    assert!(between("game-ships", Some("game-ships@2"), Some("game-ships@1")).is_some());
    // Same version, or no row: nothing is a correction.
    assert!(between("game-ships", Some("game-ships@1"), None).is_none());
    assert!(between("game-ships", Some("game-ships@2"), Some("game-ships@2")).is_none());
    assert!(between("game-loot", None, Some("game-loot@2")).is_none());
    assert!(between("game-ships", None, Some("game-ships@3")).is_none());
    // The live case today: inert.
    for c in SCHEMA_CORRECTIONS {
        assert!(c.from < c.to && !c.prefixes.is_empty() && !c.reason.is_empty());
    }
}

#[test]
fn prefixes_match_whole_segments() {
    let c = &SCHEMA_CORRECTIONS[0];
    assert!(c.covers_dotted("flight.boost.angVelocityMultiplier.y"));
    assert!(c.covers_dotted("flight.boostCapacitor.max"));
    assert!(c.covers_dotted("flight.newModel.positiveLinearTimeToFullSpeed.x"));
    assert!(c.covers_dotted("rules.flightModel.enableNewModel"));
    // Real values that only share a beginning are not corrections.
    assert!(!c.covers_dotted("flight.boostSpeedForward"));
    assert!(!c.covers_dotted("flight.scmSpeed"));
    assert!(!c.covers_dotted("flight"));
    let r = json!({"flight": {"boost": 1, "boostSpeedForward": 520, "scmSpeed": 220}, "name": "x"});
    assert_eq!(
        c.strip(&r),
        json!({"flight": {"boostSpeedForward": 520, "scmSpeed": 220}, "name": "x"})
    );
    assert_eq!(
        c.note(3),
        "3 records differ only by a data correction (game-ships@1 to @2): boost is now read from the parameter block in effect; the game did not change these values"
    );
    assert!(c.note(1).starts_with("1 record differs only"));
}

/// Test 8 (Developer mode): `@1` against `@2` where only the listed paths differ is no change;
/// a vehicle that also changed `scmSpeed` is listed with that alone.
#[test]
fn a_correction_is_not_a_change_in_the_developer_diff() {
    let a = ds(ships(None, 200, false));
    let b = ds(ships(Some("game-ships@2"), 200, true));
    let (ra, rb) = (
        vec![("game-ships.json".to_string(), &a)],
        vec![("game-ships.json".to_string(), &b)],
    );
    let mut tables = diff_sources(&ra, &rb, &|_, _| {});
    let before = tables
        .iter()
        .find(|t| t.summary.table == "vehicles")
        .unwrap()
        .clone();
    assert_eq!(
        before.summary.changed, 2,
        "without the table both ships change"
    );
    let notes = correct_sources(&mut tables, &ra, &rb);
    let v = tables
        .iter()
        .find(|t| t.summary.table == "vehicles")
        .unwrap();
    assert_eq!((v.summary.changed, v.summary.same), (0, 2));
    assert!(v.records.is_empty());
    // `rules` is new on B: its `flightModel` row is part of the correction too.
    let rules = tables.iter().find(|t| t.summary.table == "rules").unwrap();
    assert_eq!(rules.summary.weight(), 0);
    assert!(rules.records.is_empty());
    assert!(tables.iter().all(|t| t.summary.weight() == 0), "{tables:?}");
    assert_eq!(notes, vec![SCHEMA_CORRECTIONS[0].note(2)]);

    // One real change besides the correction.
    let b = ds(ships(Some("game-ships@2"), 230, true));
    let rb = vec![("game-ships.json".to_string(), &b)];
    let mut tables = diff_sources(&ra, &rb, &|_, _| {});
    let notes = correct_sources(&mut tables, &ra, &rb);
    let v = tables
        .iter()
        .find(|t| t.summary.table == "vehicles")
        .unwrap();
    assert_eq!((v.summary.changed, v.summary.same), (1, 1));
    assert_eq!(v.records.len(), 1);
    assert_eq!(v.records[0].fields, vec!["/flight/scmSpeed".to_string()]);
    assert_eq!(notes, vec![SCHEMA_CORRECTIONS[0].note(1)]);
    // The record view shows the real change only.
    let row = |d: &Dataset, i: u32| d.table("vehicles").unwrap().rows[i as usize].clone();
    let r = &v.records[0];
    let mut changes =
        crate::dev::diff::field_changes(&row(&a, r.a.unwrap()), &row(&b, r.b.unwrap()));
    assert!(changes.len() > 1);
    retain_real_changes(
        &mut changes,
        "game-ships.json",
        "vehicles",
        &r.id,
        Some(&a),
        Some(&b),
    );
    let paths: Vec<&str> = changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, vec!["/flight/scmSpeed"]);

    // Same schema on both sides: every change counts, nothing is said.
    let a2 = ds(ships(Some("game-ships@2"), 200, true));
    let ra2 = vec![("game-ships.json".to_string(), &a2)];
    let mut tables = diff_sources(&ra2, &rb, &|_, _| {});
    let untouched = tables.clone();
    assert!(correct_sources(&mut tables, &ra2, &rb).is_empty());
    assert_eq!(tables, untouched);
    // Both at 1 (today's files): inert.
    let mut tables = diff_sources(&ra, &ra, &|_, _| {});
    let untouched = tables.clone();
    assert!(correct_sources(&mut tables, &ra, &ra).is_empty());
    assert_eq!(tables, untouched);
}

#[test]
fn a_dataset_level_object_row_is_corrected_by_its_key() {
    let c = &SCHEMA_CORRECTIONS[0];
    assert!(covers_pointer(
        c,
        "rules",
        "flightModel",
        "/value/enableNewModel"
    ));
    assert!(!covers_pointer(
        c,
        "rules",
        "other",
        "/value/enableNewModel"
    ));
    assert!(covers_pointer(
        c,
        "vehicles",
        "x",
        "/flight/boostNew/capacitor/max"
    ));
    assert!(!covers_pointer(
        c,
        "vehicles",
        "x",
        "/flight/boostSpeedForward"
    ));
}
