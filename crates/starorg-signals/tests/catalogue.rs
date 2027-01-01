//! The catalogue's contract: ids are never renamed or reused, kinds never change, a class
//! only loosens, and the list only grows at the end.
//!
//! Regenerate the golden file with `UPDATE_GOLDEN=1 cargo test -p starorg-signals --test
//! catalogue` after an append, a retire or a change of `verified` / `needs_ship` (information
//! only: the grow-only checks compare id, kind, since, class and retired, never those two). A
//! change this test refuses is a breaking change to stored bindings and grants: do not
//! regenerate over it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Value as Json, json};
use starorg_signals::catalogue::signals;
use starorg_signals::{CATALOGUE_VERSION, Class, Family, Kind, Selector, SignalDef};

fn kind_text(kind: &Kind) -> String {
    match kind {
        Kind::Bool => "bool".into(),
        Kind::State { keys } => format!("state:{}", keys.join("|")),
        Kind::Number {
            unit,
            min,
            max,
            step,
        } => {
            let bound = |b: &Option<f64>| b.map_or("-".to_string(), |v| v.to_string());
            format!(
                "number:{}:{}:{}:{step}",
                unit.as_str(),
                bound(min),
                bound(max)
            )
        }
        Kind::Count => "count".into(),
        Kind::Ratios { max_len } => format!("ratios:{max_len}"),
        Kind::AlertLevel { severity } => format!("alert_level:{}", severity.as_str()),
        Kind::AlertPulse { severity } => format!("alert_pulse:{}", severity.as_str()),
        Kind::Pulse => "pulse".into(),
        Kind::TimeMs => "time_ms".into(),
        Kind::Text { max_chars } => format!("text:{max_chars}"),
    }
}

fn class_text(class: Class) -> &'static str {
    match class {
        Class::Plain => "plain",
        Class::Identity => "identity",
    }
}

fn row(def: &SignalDef) -> Json {
    json!({
        "id": def.id,
        "kind": kind_text(&def.kind),
        "class": class_text(def.class),
        "since": def.since,
        "retired": def.retired,
        // Information, not contract (they may change): written so the TypeScript mirror reads
        // them from here instead of from table.rs's text.
        "verified": def.verified,
        "needs_ship": def.needs_ship,
    })
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/catalogue.golden.json")
}

#[test]
fn the_catalogue_only_grows() {
    let now: Vec<Json> = signals().iter().map(row).collect();
    let path = golden_path();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let doc = json!({ "version": CATALOGUE_VERSION, "signals": now });
        let mut text = serde_json::to_string_pretty(&doc).unwrap();
        text.push('\n');
        std::fs::write(&path, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path).expect("golden file; run with UPDATE_GOLDEN=1");
    let golden: Json = serde_json::from_str(&text).unwrap();
    let was = golden["signals"].as_array().unwrap();
    let was_version = golden["version"].as_u64().unwrap();

    assert!(
        now.len() >= was.len(),
        "a signal was removed: retire it instead"
    );
    for (old, new) in was.iter().zip(&now) {
        let id = old["id"].as_str().unwrap();
        assert_eq!(new["id"], old["id"], "{id} was renamed, moved or removed");
        assert_eq!(new["kind"], old["kind"], "{id}: a kind never changes");
        assert_eq!(new["since"], old["since"], "{id}: since never changes");
        let loosened = old["class"] == "identity" && new["class"] == "plain";
        assert!(
            new["class"] == old["class"] || loosened,
            "{id}: a class may only go from identity to plain"
        );
        assert!(
            new["retired"] == old["retired"] || old["retired"].is_null(),
            "{id}: a retired signal stays retired"
        );
    }
    let grew = now.len() > was.len();
    for new in &now[was.len()..] {
        assert_eq!(
            new["since"].as_u64(),
            Some(u64::from(CATALOGUE_VERSION)),
            "{}: a new signal carries the current catalogue version",
            new["id"]
        );
    }
    if grew {
        assert!(
            u64::from(CATALOGUE_VERSION) > was_version,
            "signals were added: bump CATALOGUE_VERSION"
        );
    }
    // An allowed change still has to be written down.
    assert!(
        was == &now && was_version == u64::from(CATALOGUE_VERSION),
        "the change is allowed, but the golden file is out of date: regenerate it (see the \
         top of this file)"
    );
}

#[test]
fn ids_are_well_formed_and_unique() {
    let mut seen = BTreeSet::new();
    for def in signals() {
        assert!(seen.insert(def.id), "{} appears twice", def.id);
        assert!(Selector::parse(&[def.id]).is_ok(), "{}: bad id", def.id);
        let (head, rest) = def.id.split_once('.').expect("family and name");
        assert_eq!(head, def.family.prefix(), "{}", def.id);
        assert!(!rest.is_empty());
        assert!(
            def.since >= 1 && def.since <= CATALOGUE_VERSION,
            "{}",
            def.id
        );
        if let Some(retired) = def.retired {
            assert!(retired > def.since && retired <= CATALOGUE_VERSION);
        }
        if let Kind::State { keys } = def.kind {
            assert!(keys.len() >= 2, "{}", def.id);
            let unique: BTreeSet<_> = keys.iter().collect();
            assert_eq!(unique.len(), keys.len(), "{}", def.id);
        }
        if let Kind::Number { min, max, step, .. } = def.kind {
            assert!(step > 0.0, "{}", def.id);
            if let (Some(min), Some(max)) = (min, max) {
                assert!(min < max, "{}", def.id);
            }
        }
    }
}

#[test]
fn version_1_has_151_signals() {
    let count = |f: Family| {
        signals()
            .iter()
            .filter(|d| d.family == f && d.since == 1)
            .count()
    };
    assert_eq!(count(Family::Control), 35);
    assert_eq!(count(Family::Ship), 30);
    assert_eq!(count(Family::Alert), 54);
    assert_eq!(count(Family::Mission), 10);
    assert_eq!(count(Family::Game), 15);
    assert_eq!(count(Family::Identity), 7);
    assert_eq!(signals().iter().filter(|d| d.since == 1).count(), 151);
    let verified_controls = signals()
        .iter()
        .filter(|d| d.since == 1 && d.family == Family::Control && d.verified)
        .count();
    assert_eq!(verified_controls, 15);
    let levels = signals()
        .iter()
        .filter(|d| d.since == 1 && matches!(d.kind, Kind::AlertLevel { .. }))
        .count();
    let pulses = signals()
        .iter()
        .filter(|d| d.since == 1 && matches!(d.kind, Kind::AlertPulse { .. }))
        .count();
    assert_eq!((levels, pulses), (39, 12));
}

#[test]
fn version_2_adds_36_plain_signals() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 2).collect();
    let count = |f: Family| added.iter().filter(|d| d.family == f).count();
    assert_eq!(count(Family::Actor), 11);
    assert_eq!(count(Family::Ship), 16);
    assert_eq!(count(Family::Mission), 9);
    assert_eq!(added.len(), 36);
    // Numbers, counts and switches: no text, so nothing that can hold a name or a place.
    for d in added {
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        assert!(!matches!(d.kind, Kind::Text { .. }), "{}", d.id);
    }
}

#[test]
fn version_4_adds_16_plain_gun_signals() {
    let added: Vec<_> = signals()
        .iter()
        .filter(|d| d.since == 4 && d.id.starts_with("ship.gun"))
        .collect();
    assert_eq!(added.len(), 16);
    for d in added {
        assert!(d.family == Family::Ship && d.needs_ship, "{}", d.id);
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        match d.kind {
            Kind::Text { .. } => assert!(d.id.ends_with(".name"), "{}", d.id),
            // No heat, no ammunition: the frame does not send them.
            Kind::State { keys } => assert_eq!(keys, ["ready", "not_ready", "off", "unknown"]),
            other => panic!("{}: {other:?}", d.id),
        }
    }
}

#[test]
fn version_3_adds_81_plain_log_signals() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 3).collect();
    assert_eq!(added.len(), 81);
    for d in &added {
        assert!(d.from_log() && d.family == Family::Game, "{}", d.id);
        assert_eq!(d.class, Class::Plain, "{}", d.id);
    }
    // And version 5's three injury signals.
    assert_eq!(signals().iter().filter(|d| d.from_log()).count(), 84);
    // The only text is one of a fixed list of words.
    let texts: Vec<_> = added
        .iter()
        .filter(|d| matches!(d.kind, Kind::Text { .. }))
        .map(|d| d.id)
        .collect();
    assert_eq!(texts, ["game.log.last_event"]);
}

#[test]
fn version_6_adds_30_navigation_signals_and_none_is_plain() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 6).collect();
    assert_eq!(added.len(), 30);
    for d in signals().iter().filter(|d| d.family == Family::Nav) {
        assert_eq!(d.class, Class::Identity, "{}", d.id);
        assert!(d.since == 6 || d.id.starts_with("nav.sun"), "{}", d.id);
    }
    // So no wildcard takes them.
    assert!(Selector::parse(&["nav.*"]).map_or(true, |s| s.ids().is_empty()));
}

#[test]
fn version_7_adds_the_light_at_the_destination_and_the_timers() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 7).collect();
    assert_eq!(added.len(), 27);
    let sun: Vec<_> = added
        .iter()
        .filter(|d| d.family == Family::Nav)
        .map(|d| d.id)
        .collect();
    assert_eq!(
        sun,
        ["nav.sun", "nav.sun.rise", "nav.sun.set", "nav.sun.day"]
    );
    // The light at a place the player picked is that choice: identity like the way there.
    for d in added.iter().filter(|d| d.family == Family::Nav) {
        assert_eq!(d.class, Class::Identity, "{}", d.id);
    }
    // The timers need no game, no ship and no stream: plain, and a wildcard takes them.
    let timers: Vec<_> = added
        .iter()
        .filter(|d| d.family == Family::Timers)
        .collect();
    assert_eq!(timers.len(), 23);
    for d in &timers {
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        assert!(!d.needs_ship && d.id.starts_with("timers."), "{}", d.id);
    }
    assert_eq!(Selector::parse(&["timers.*"]).unwrap().ids().len(), 23);
}

#[test]
fn version_8_adds_the_kind_of_destination_as_a_plain_word() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 8).collect();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].id, "ship.quantum.destination_kind");
    assert_eq!(added[0].class, Class::Plain);
    assert!(matches!(added[0].kind, Kind::State { .. }));
}

#[test]
fn version_9_adds_the_recharge_of_six_shield_faces() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 9).collect();
    assert_eq!(added.len(), 12);
    for d in added {
        assert!(d.id.starts_with("ship.face") && d.needs_ship, "{}", d.id);
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        assert!(!matches!(d.kind, Kind::Text { .. }), "{}", d.id);
    }
}

#[test]
fn version_10_adds_what_the_app_last_sent() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 10).collect();
    let ids: Vec<_> = added.iter().map(|d| d.id).collect();
    assert_eq!(
        ids,
        [
            "control.sent.doors",
            "control.sent.door_locks",
            "control.sent.vtol"
        ]
    );
    for d in added {
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        assert!(d.needs_ship, "{}", d.id);
        assert!(
            matches!(d.kind, Kind::State { keys } if keys[0] == "NONE"),
            "{}",
            d.id
        );
    }
}

#[test]
fn version_4_adds_two_plain_alerts() {
    let added: Vec<_> = signals()
        .iter()
        .filter(|d| d.since == 4 && d.family == Family::Alert)
        .collect();
    let ids: Vec<_> = added.iter().map(|d| d.id).collect();
    assert_eq!(ids, ["alert.pull_up", "alert.heart_rate_high"]);
    for d in added {
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        assert!(matches!(d.kind, Kind::AlertLevel { .. }), "{}", d.id);
    }
}

#[test]
fn version_5_adds_the_injury_alerts_and_signals_all_plain() {
    let added: Vec<_> = signals().iter().filter(|d| d.since == 5).collect();
    let ids: Vec<_> = added.iter().map(|d| d.id).collect();
    assert_eq!(
        ids,
        [
            "alert.injury_severe",
            "alert.injury_moderate",
            "alert.injury_minor",
            "game.log.injuries",
            "game.log.injuries.count",
            "game.log.injuries.worst",
        ]
    );
    for d in added {
        assert_eq!(d.class, Class::Plain, "{}", d.id);
        assert!(!d.needs_ship, "{}", d.id);
    }
}

/// Free text can hold a name. Every text signal is identity class, except these,
/// whose values come from a closed or build-defined list (spec Open 9; threat model R19).
#[test]
fn text_signals_are_identity_unless_listed() {
    const PLAIN_TEXT: &[&str] = &[
        "ship.class",
        "game.channel",
        "game.locomotion",
        "game.log.last_event",
        // Body parts and tiers from a fixed list ("TORSO T1 · L ARM T3"; a part the app does
        // not know reads OTHER).
        "game.log.injuries",
        // Ship gun models: game data's names, or the class without the item's number.
        "ship.gun1.name",
        "ship.gun2.name",
        "ship.gun3.name",
        "ship.gun4.name",
        "ship.gun5.name",
        "ship.gun6.name",
        "ship.gun7.name",
        "ship.gun8.name",
        // The next timers: the built-in names (the hangars, the vault door, the presets) or "Own
        // countdown" with its length. The names the player typed are never in them.
        "timers.next1.name",
        "timers.next2.name",
        "timers.next3.name",
        "timers.next4.name",
        "timers.next5.name",
        "timers.next6.name",
    ];
    for def in signals() {
        if matches!(def.kind, Kind::Text { .. }) {
            assert_eq!(
                def.class == Class::Plain,
                PLAIN_TEXT.contains(&def.id),
                "{}",
                def.id
            );
        }
        if def.family == Family::Identity {
            assert_eq!(def.class, Class::Identity, "{}", def.id);
        }
    }
}

/// `plugin.<slug>.<name>` are a sandboxed plugin's own live values, which are not signals
/// (docs/plans/specs/plugin-sandbox.md 22.11): no family may ever take that name.
#[test]
fn no_family_is_called_plugin() {
    assert!(Family::ALL.iter().all(|f| f.prefix() != "plugin"));
    assert!(signals().iter().all(|s| !s.id.starts_with("plugin.")));
}
