//! Pin tests (the catalogue against the map and the rules file) and table tests on mock
//! frames. Synthetic data only.

use super::*;
use crate::alerts::{self, Trigger};
use crate::controls::{Kind as MapKind, Labels, embedded};
use crate::frames::Snapshot;
use crate::{json, mock};
use starorg_signals::{Bus, Class, Publisher, Severity as SigSeverity, Source, Sources};
use std::collections::BTreeSet;

// ---- pins ---------------------------------------------------------------------------------

fn family(f: Family) -> Vec<SignalId> {
    SignalId::all().filter(|id| id.def().family == f).collect()
}

#[test]
fn control_table_equals_the_map() {
    let groups = &embedded().map.groups;
    // `control.sent.*` is the app's own (crate::sent), not a group of the map.
    let ids: Vec<_> = family(Family::Control)
        .into_iter()
        .filter(|id| !id.as_str().starts_with("control.sent."))
        .collect();
    assert_eq!(groups.len(), 35);
    assert_eq!(ids.len(), 35);
    assert_eq!(groups.iter().filter(|g| g.verified).count(), 15);
    for ((g, id), (group, signal)) in groups.iter().zip(&ids).zip(CONTROL_SIGNALS) {
        assert_eq!(g.id, group, "map order");
        assert_eq!(id.as_str(), signal, "catalogue order");
        let def = id.def();
        assert_eq!(def.verified, g.verified, "{signal}");
        assert_eq!(def.class, Class::Plain, "{signal}");
        assert_eq!(
            def.needs_ship,
            !g.id.starts_with("operator"),
            "{signal}: only the operator groups read the player"
        );
        let list = |fallback: [&str; 2]| -> BTreeSet<String> {
            match &g.labels {
                Some(Labels::List(l)) => l.iter().cloned().collect(),
                _ => fallback.iter().map(|s| (*s).to_owned()).collect(),
            }
        };
        let want: BTreeSet<String> = match g.kind {
            MapKind::Value => {
                assert!(matches!(def.kind, Kind::Number { .. }), "{signal}");
                continue;
            }
            MapKind::Bool | MapKind::AnyBool => list(["OFF", "ON"]),
            MapKind::Availability if g.invert => list(["OFF", "ON"]),
            MapKind::Availability => ["OFF", "ARMED", "ON"].map(str::to_owned).into(),
            MapKind::Annunciator => ["OFF", "NOM", "MINOR", "MAJOR"].map(str::to_owned).into(),
            MapKind::Enum => match &g.labels {
                Some(Labels::Map(m)) => m.values().map(|l| label_key(l).0.to_owned()).collect(),
                _ => panic!("{group}: an enum group needs a label map"),
            },
        };
        let Kind::State { keys } = def.kind else {
            panic!("{signal} is not a state signal");
        };
        let have: BTreeSet<String> = keys.iter().map(|k| (*k).to_owned()).collect();
        assert_eq!(have, want, "{signal}");
    }
}

/// Every label the resolver can produce for an annunciator maps to a key.
#[test]
fn annunciator_labels_map_to_keys() {
    for (raw, key, flashing) in [
        ("OFF", "OFF", false),
        ("NOMINAL", "NOM", false),
        ("MINOR_ON", "MINOR", false),
        ("MINOR_FLASHING", "MINOR", true),
        ("MAJOR_ON", "MAJOR", false),
        ("MAJOR_FLASHING", "MAJOR", true),
    ] {
        let f = serde_json::json!({"vehicle": {"state": {"annunciators": {
            "qdrv": format!("ANNUNCIATOR_STATE_{raw}")
        }}}});
        let g = embedded()
            .map
            .groups
            .iter()
            .find(|g| g.id == "qdrive")
            .unwrap();
        let id = sig("control.quantum_drive");
        match control_value(id, controls::group_state(g, Some(&f))) {
            Value::State(s) => {
                assert_eq!(s.key, key, "{raw}");
                assert_eq!(s.pending, flashing, "{raw}");
                assert_eq!(s.on, Some(raw != "OFF"), "{raw}");
            }
            other => panic!("{raw}: {other:?}"),
        }
    }
}

#[test]
fn alert_table_equals_the_rules_file() {
    let rules = alerts::defaults();
    // The three that are no rule's own; a rule added later comes after them (append only).
    let (rest, ids): (Vec<_>, Vec<_>) = family(Family::Alert)
        .into_iter()
        .partition(|id| id.as_str().starts_with("alert.active.") || id.as_str() == "alert.fired");
    assert_eq!(rules.len(), 56);
    assert_eq!(ids.len(), 56);
    for (rule, id) in rules.iter().zip(&ids) {
        assert_eq!(id.as_str(), format!("alert.{}", rule.id), "file order");
        let want = match rule.severity {
            Severity::Info => SigSeverity::Info,
            Severity::Warn => SigSeverity::Warn,
            Severity::Critical => SigSeverity::Critical,
        };
        match (&rule.trigger, id.def().kind) {
            (Trigger::Event { .. }, Kind::AlertPulse { severity }) => {
                assert_eq!(severity, want, "{}", rule.id);
            }
            (Trigger::Event { .. }, kind) => panic!("{}: an event rule is {kind:?}", rule.id),
            (_, Kind::AlertLevel { severity }) => assert_eq!(severity, want, "{}", rule.id),
            (_, kind) => panic!("{}: a frame rule is {kind:?}", rule.id),
        }
    }
    let rest: Vec<&str> = rest.iter().map(|id| id.as_str()).collect();
    assert_eq!(
        rest,
        ["alert.active.count", "alert.active.severity", "alert.fired"]
    );
}

#[test]
fn the_ship_list_is_the_ship_family() {
    let ids: Vec<&str> = family(Family::Ship).iter().map(|id| id.as_str()).collect();
    assert_eq!(ids, SHIP_SIGNALS);
    for key in LAMP_KEYS {
        assert!(SignalId::of(&format!("ship.lamp.{key}")).is_some(), "{key}");
    }
}

// ---- batches ------------------------------------------------------------------------------

const T0: u64 = 1_700_000_000_000;

fn frame_of(raw: Json) -> Frame {
    Frame {
        seq: 1,
        received_ms: T0,
        snapshot: Snapshot::from_json(&raw),
        guns: crate::guns::of(&raw, None),
        raw,
        qt_floor: None,
        qt_no_data: false,
    }
}

fn mock_raw(state: mock::MockState) -> Json {
    json::to_json(&mock::frame(&mock::schema(), 20.0, &state))
}

fn context(mode: Mode) -> ContextView {
    ContextView {
        mode,
        vehicle_type: None,
        ship: None,
        master: None,
        since: None,
    }
}

struct Rig {
    bus: Bus,
    publisher: Publisher,
    epoch: starorg_signals::Epoch,
}

impl Rig {
    fn new() -> Rig {
        let bus = Bus::new();
        let publisher = bus.publisher("test", &Family::ALL).unwrap();
        let epoch = publisher.begin(Source::Mock, T0);
        Rig {
            bus,
            publisher,
            epoch,
        }
    }

    fn put(&self, batch: Batch) {
        self.publisher.publish(self.epoch, Source::Mock, T0, batch);
        assert_eq!(
            self.bus.rejected(),
            0,
            "a value of the wrong kind or family"
        );
    }

    fn frame(&self, frame: &Frame, mode: Mode, alerts: Option<AlertInput<'_>>) {
        self.put(frame_batch(
            embedded(),
            FrameInput {
                frame,
                context: &context(mode),
                alerts,
                log_armistice: None,
                jump: None,
                recharge: &[],
                sent: Sent::default(),
            },
        ));
    }

    fn get(&self, id: &str) -> Value {
        self.bus.latest(sig(id), Sources::ALL).value
    }

    fn key(&self, id: &str) -> &'static str {
        match self.get(id) {
            Value::State(s) => s.key,
            other => panic!("{id}: {other:?}"),
        }
    }
}

#[test]
fn a_mock_frame_fills_the_frame_families() {
    let rig = Rig::new();
    let raw = mock_raw(mock::MockState {
        gear_deployed: true,
        ..Default::default()
    });
    rig.frame(&frame_of(raw), Mode::Pilot, None);

    assert_eq!(rig.key("control.gear"), "DOWN");
    assert_eq!(rig.key("control.lights"), "ON");
    assert_eq!(rig.key("control.master_mode"), "SCM");
    assert_eq!(rig.key("control.operator_mode"), "FLIGHT");
    assert_eq!(rig.key("game.mode"), "pilot");
    assert_eq!(rig.get("game.in_ship"), Value::Bool(true));
    assert_eq!(rig.get("game.on_foot"), Value::Bool(false));
    assert_eq!(rig.get("ship.fuel.quantum"), Value::Number(0.82));
    assert!(matches!(rig.get("ship.speed"), Value::Number(_)));
    assert!(matches!(rig.get("control.g_meter"), Value::Number(_)));

    // Nothing a frame fills is left at "no data".
    for id in SignalId::all() {
        let def = id.def();
        let from_frame = FRAME_FAMILIES.contains(&def.family)
            && !def.kind.is_pulse()
            && !def.from_log()
            && !["game.link", "game.running", "game.channel"].contains(&def.id);
        if from_frame {
            assert_ne!(rig.get(def.id), Value::NoData, "{}", def.id);
        }
    }
}

#[test]
fn what_was_last_sent_reads_as_its_own_signals_beside_the_games() {
    let rig = Rig::new();
    let frame = frame_of(mock_raw(mock::MockState::default()));
    rig.frame(&frame, Mode::Pilot, None);
    for s in &sent::SWITCHES {
        assert_eq!(rig.key(s.signal), "NONE", "{}", s.signal);
        let keys = match sig(s.signal).def().kind {
            Kind::State { keys } => keys,
            other => panic!("{}: {other:?}", s.signal),
        };
        assert_eq!(keys, ["NONE", s.on, s.off], "{}", s.signal);
    }
    let game = rig.get("control.doors");
    rig.put(sent_batch(Sent([Some(true), Some(false), None])));
    assert_eq!(rig.key("control.sent.doors"), "OPEN");
    assert_eq!(rig.key("control.sent.door_locks"), "UNLOCKED");
    assert_eq!(rig.key("control.sent.vtol"), "NONE");
    assert_eq!(
        rig.get("control.doors"),
        game,
        "the game's own is left alone"
    );
}

#[test]
fn no_vehicle_reads_no_ship() {
    let rig = Rig::new();
    let mut raw = mock_raw(mock::MockState::default());
    let o = raw.as_object_mut().unwrap();
    o.remove("vehicle");
    o.remove("weapons");
    rig.frame(&frame_of(raw), Mode::Onfoot, None);

    for id in SignalId::all() {
        let def = id.def();
        match def.family {
            Family::Ship => assert_eq!(rig.get(def.id), Value::NoShip, "{}", def.id),
            Family::Control if def.needs_ship => {
                assert_eq!(rig.get(def.id), Value::NoShip, "{}", def.id);
            }
            _ => {}
        }
    }
    // The player's own mode still reads.
    assert_eq!(rig.key("control.operator_mode"), "FLIGHT");
    assert_eq!(rig.get("game.on_foot"), Value::Bool(true));
}

#[test]
fn an_absent_field_reads_not_available() {
    let rig = Rig::new();
    let raw = serde_json::json!({"vehicle": {"state": {"class_name": "TEST_Ship"}}});
    rig.frame(&frame_of(raw), Mode::Pilot, None);
    assert_eq!(rig.get("control.gear"), Value::NotAvailable);
    assert_eq!(rig.get("ship.hull"), Value::NotAvailable);
    assert_eq!(rig.get("ship.lamp.misl"), Value::NotAvailable);
    assert_eq!(rig.get("ship.quantum.state"), Value::NotAvailable);
    assert_eq!(rig.get("ship.class"), Value::Text("TEST_Ship".into()));
    assert_eq!(rig.get("game.perf.fps"), Value::NotAvailable);
}

#[test]
fn a_state_the_catalogue_does_not_list_reads_not_available() {
    let rig = Rig::new();
    let raw = serde_json::json!({"vehicle": {"state": {"flight": {"state": {
        "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_SOMETHING_NEW"
    }}}}});
    rig.frame(&frame_of(raw), Mode::Pilot, None);
    assert_eq!(rig.get("control.gear"), Value::NotAvailable);
}

#[test]
fn moving_spooling_and_flashing() {
    let rig = Rig::new();
    let raw = serde_json::json!({"vehicle": {"state": {
        "flight": {"state": {"vtol": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYING"}},
        "master_mode": {"mode": "VEHICLE_MASTER_MODE_NAVIGATION", "spooled": false},
        "annunciators": {"misl": "ANNUNCIATOR_STATE_MAJOR_FLASHING"},
        "doors": {"open_state": "DOOR_OPEN_STATE_OPENED"}
    }}});
    rig.frame(&frame_of(raw), Mode::Pilot, None);
    assert_eq!(rig.key("control.vtol"), "MOVING");
    let Value::State(master) = rig.get("control.master_mode") else {
        panic!()
    };
    assert_eq!((master.key, master.pending), ("NAV", true));
    let Value::State(lamp) = rig.get("ship.lamp.misl") else {
        panic!()
    };
    assert_eq!((lamp.key, lamp.pending), ("major", true));
    let Value::State(doors) = rig.get("control.doors") else {
        panic!()
    };
    assert_eq!(
        (doors.key, doors.on, doors.caution),
        ("OPEN", Some(true), true)
    );
}

#[test]
fn alerts_follow_the_engine() {
    let rig = Rig::new();
    let frame = frame_of(mock_raw(mock::MockState::default()));

    // The engine did not run.
    rig.frame(&frame, Mode::Pilot, None);
    assert_eq!(rig.get("alert.hull_critical"), Value::NotAvailable);
    assert_eq!(rig.get("alert.active.count"), Value::NotAvailable);

    let mut rules = alerts::defaults();
    rules
        .iter_mut()
        .find(|r| r.id == "boost_low")
        .unwrap()
        .enabled = false;
    let holding = [
        "hull_half".to_owned(),
        "missile_incoming".to_owned(),
        "boost_low".to_owned(),
    ];
    let fired = [
        alert("missile_incoming", false, false),
        alert("qt_arrived", false, false),
        alert("hull_half", true, false),
        alert("session_join", false, true),
    ];
    rig.frame(
        &frame,
        Mode::Pilot,
        Some(AlertInput {
            rules: &rules,
            holding: &holding,
            fired: &fired,
        }),
    );
    let level = |active| Value::Alert {
        active,
        value: None,
    };
    assert_eq!(rig.get("alert.hull_half"), level(true));
    assert_eq!(rig.get("alert.missile_incoming"), level(true));
    assert_eq!(rig.get("alert.hull_critical"), level(false));
    // Switched off by the user.
    assert_eq!(rig.get("alert.boost_low"), Value::NotAvailable);
    assert_eq!(rig.get("alert.active.count"), Value::Count(2));
    assert_eq!(rig.key("alert.active.severity"), "critical");
    // A test alert and a Game.log sound are not alerts.
    assert_eq!(rig.get("alert.fired"), Value::Pulse { count: 2 });
    assert_eq!(rig.get("alert.qt_arrived"), Value::Pulse { count: 1 });
    assert_eq!(rig.get("alert.session_join"), Value::NoData);

    rig.frame(
        &frame,
        Mode::Pilot,
        Some(AlertInput {
            rules: &rules,
            holding: &[],
            fired: &[],
        }),
    );
    assert_eq!(rig.get("alert.hull_half"), level(false));
    assert_eq!(rig.get("alert.active.count"), Value::Count(0));
    assert_eq!(rig.key("alert.active.severity"), "none");
    assert_eq!(rig.get("alert.fired"), Value::Pulse { count: 2 });
}

fn alert(rule: &str, test: bool, sound_only: bool) -> Alert {
    Alert {
        rule: rule.into(),
        severity: Severity::Warn,
        text: String::new(),
        speech: None,
        sound: None,
        value: Some(0.25),
        at_ms: T0,
        test,
        plan: None,
        pc_sound: false,
        stream_plan: None,
        sound_only,
        local_only: false,
    }
}

#[test]
fn armistice_prefers_the_frame() {
    let rig = Rig::new();
    let put = |raw: Json, log: Option<bool>| {
        rig.put(frame_batch(
            embedded(),
            FrameInput {
                frame: &frame_of(raw),
                context: &context(Mode::Onfoot),
                alerts: None,
                log_armistice: log,
                jump: None,
                recharge: &[],
                sent: Sent::default(),
            },
        ));
        rig.get("game.armistice")
    };
    let none = serde_json::json!({"actor": {"state": {}}});
    assert_eq!(put(none.clone(), None), Value::NotAvailable);
    assert_eq!(put(none, Some(true)), Value::Bool(true));
    let has = serde_json::json!({"actor": {"state": {"location": {"armistice": false}}}});
    if frame_of(has.clone())
        .snapshot
        .place
        .is_some_and(|p| p.armistice.is_some())
    {
        assert_eq!(put(has, Some(true)), Value::Bool(false));
    }
}

#[test]
fn the_link_batch() {
    let rig = Rig::new();
    assert_eq!(rig.key("game.link"), "off");
    rig.put(link_batch(Link::Waiting, Some("PTU")));
    assert_eq!(rig.key("game.link"), "waiting");
    assert_eq!(rig.get("game.running"), Value::Bool(false));
    assert_eq!(rig.get("game.channel"), Value::Text("PTU".into()));
    rig.put(link_batch(Link::Streaming, Some("PTU")));
    assert_eq!(rig.get("game.running"), Value::Bool(true));
    rig.put(link_batch(Link::Stale, None));
    assert_eq!(rig.key("game.link"), "stale");
    assert_eq!(rig.get("game.running"), Value::Bool(false));
    assert_eq!(rig.get("game.channel"), Value::NotAvailable);
    for link in [
        Link::Off,
        Link::Starting,
        Link::Connecting,
        Link::Waiting,
        Link::Streaming,
        Link::Stale,
        Link::Ended,
    ] {
        rig.put(link_batch(link, None));
        assert_eq!(rig.key("game.link"), link.key());
    }
}

#[test]
fn missions_off_reads_not_available() {
    let rig = Rig::new();
    rig.put(mission_batch(None, None, 0));
    for id in family(Family::Mission) {
        let want = match id.def().class {
            Class::Plain => Value::NotAvailable,
            // Never filled.
            Class::Identity => Value::NoData,
        };
        assert_eq!(rig.get(id.as_str()), want, "{}", id.as_str());
    }
}

/// Nothing a player chose, and nothing that names one, is in a typed sample.
#[test]
fn no_identity_reaches_the_bus() {
    let rig = Rig::new();
    let mut raw = mock_raw(mock::MockState::default());
    raw["vehicle"]["state"]["name"] = "CANARY-SHIP-NAME".into();
    raw["actor"]["state"]["handle"] = "CANARY-HANDLE".into();
    raw["game"] = serde_json::json!({"debug": {"shard_id": "canary_shard_010", "fps": 60.0}});
    rig.frame(&frame_of(raw), Mode::Pilot, None);
    rig.put(mission_batch(None, None, 0));
    rig.put(link_batch(Link::Streaming, Some("LIVE")));

    for id in SignalId::all() {
        let def = id.def();
        let value = rig.get(def.id);
        if def.class == Class::Identity {
            assert_eq!(value, Value::NoData, "{}", def.id);
        }
        if let Value::Text(t) = &value {
            // A gun's model, without the number of the item itself.
            let gun = def.id.starts_with("ship.gun") && def.id.ends_with(".name");
            assert!(!gun || !t.contains('_'), "{}: {t}", def.id);
            assert!(
                gun || ["ship.class", "game.channel", "game.locomotion"].contains(&def.id),
                "{} carries text",
                def.id
            );
            assert!(!t.to_lowercase().contains("canary"), "{}: {t}", def.id);
        }
    }
}

// ---- version 2 ----------------------------------------------------------------------------

#[test]
fn the_body_and_the_air_around_it() {
    let rig = Rig::new();
    let raw = serde_json::json!({"actor": {
        "vitals": {
            "health": {"current": 80.0, "max": 100.0}, "oxygen": {"current": 0.75, "max": 1.0},
            "heart_rate": 72.0, "body_temperature": {"current": 37.1, "max": 100.0},
            "gravity": 0.9, "hunger": {"current": 50.0, "max": 100.0},
            "thirst": {"current": 25.0, "max": 100.0}, "intoxication_level": 1
        },
        "environment": {"external_temperature": -40.0, "ambient_radiation_rate": 0.0, "breathable_atmosphere": false}
    }});
    rig.frame(&frame_of(raw), Mode::Onfoot, None);
    let n = Value::Number;
    assert_eq!(rig.get("actor.health"), n(0.8));
    assert_eq!(rig.get("actor.oxygen"), n(0.75));
    assert_eq!(rig.get("actor.heart_rate"), n(72.0));
    assert_eq!(rig.get("actor.body_temperature"), n(37.1));
    assert_eq!(rig.get("actor.gravity"), n(0.9));
    assert_eq!(rig.get("actor.food"), n(0.5));
    assert_eq!(rig.get("actor.drink"), n(0.25));
    assert_eq!(rig.get("actor.intoxication"), Value::Count(1));
    assert_eq!(rig.get("actor.environment.temperature"), n(-40.0));
    assert_eq!(rig.get("actor.environment.radiation"), n(0.0));
    assert_eq!(rig.get("actor.environment.breathable"), Value::Bool(false));

    // Not sent: N/A, never 0.
    rig.frame(&frame_of(serde_json::json!({})), Mode::Onfoot, None);
    for id in family(Family::Actor) {
        assert_eq!(rig.get(id.as_str()), Value::NotAvailable, "{}", id.as_str());
    }
}

#[test]
fn the_ship_values_read_from_the_frame() {
    let rig = Rig::new();
    let raw = serde_json::json!({
        "vehicle": {"state": {
            "power": {"coolers": false, "sensors": true, "gravity_generators": false},
            "flight": {
                "state": {"is_landed": true},
                "instruments": {"altitude": 1500.0, "radar_altitude": 12.0, "atmospheric_density": 1.2,
                    "boost": {"engaged": true, "critical": false}},
                "settings": {"ifcs_cruise_mode": {"enabled": false, "active": false}}
            }
        }},
        "weapons": {"weapons": [
            {"name": "MOCK_LaserRepeater_S2_900000000001", "is_powered": true, "ready_to_fire": true},
            {"is_powered": false, "ready_to_fire": true},
            {"is_powered": true, "ready_to_fire": false}
        ]}
    });
    rig.frame(&frame_of(raw), Mode::Pilot, None);
    assert_eq!(rig.get("ship.altitude"), Value::Number(1500.0));
    assert_eq!(rig.get("ship.altitude_radar"), Value::Number(12.0));
    assert_eq!(rig.get("ship.atmosphere"), Value::Number(1.2));
    assert_eq!(rig.get("ship.landed"), Value::Bool(true));
    assert_eq!(rig.get("ship.boost.engaged"), Value::Bool(true));
    assert_eq!(rig.get("ship.boost.critical"), Value::Bool(false));
    assert_eq!(rig.get("ship.cruise"), Value::Bool(false));
    assert_eq!(rig.get("ship.guns.total"), Value::Count(3));
    assert_eq!(rig.get("ship.guns.ready"), Value::Count(1));
    let gun = |i: u8| match rig.get(&format!("ship.gun{i}.state")) {
        Value::State(s) => Some((s.key, s.caution)),
        _ => None,
    };
    assert_eq!(
        rig.get("ship.gun1.name"),
        Value::Text("MOCK Laser Repeater S2".into()),
        "the model, without the item's number"
    );
    assert_eq!(
        rig.get("ship.gun2.name"),
        Value::NotAvailable,
        "no name sent"
    );
    assert_eq!(gun(1), Some(("ready", false)));
    assert_eq!(gun(2), Some(("off", true)));
    assert_eq!(gun(3), Some(("not_ready", false)));
    assert_eq!(rig.get("ship.gun4.state"), Value::NotAvailable);
    let caution = |id: &str| match rig.get(id) {
        Value::State(s) => (s.key, s.caution),
        other => panic!("{id}: {other:?}"),
    };
    assert_eq!(caution("ship.power.coolers"), ("OFF", true));
    assert_eq!(caution("ship.power.sensors"), ("ON", false));
    assert_eq!(caution("ship.power.gravity_generators"), ("OFF", false));
    assert_eq!(rig.get("ship.power.life_support"), Value::NotAvailable);

    // The "no reference body" value, and a seat that lists no gun.
    let raw = serde_json::json!({
        "vehicle": {"state": {"flight": {"instruments": {"radar_altitude": 3.402_823_5e38}}}},
        "weapons": {"weapons": []}
    });
    rig.frame(&frame_of(raw), Mode::Gunner, None);
    assert_eq!(rig.get("ship.altitude_radar"), Value::NotAvailable);
    assert_eq!(rig.get("ship.guns.total"), Value::NotAvailable);
    assert_eq!(rig.get("ship.guns.ready"), Value::NotAvailable);
}

#[test]
fn a_shield_face_says_when_it_recharges() {
    let rig = Rig::new();
    let frame = frame_of(serde_json::json!({
        "vehicle": {"state": {"name": "Test", "class_name": "TEST_Ship",
            "shields": {"level": 0.5, "faces": [0.5, 0.0, 0.0, 0.2, 1.0]}}}
    }));
    let put = |recharge: &[Recharge]| {
        rig.put(frame_batch(
            embedded(),
            FrameInput {
                frame: &frame,
                context: &context(Mode::Pilot),
                alerts: None,
                log_armistice: None,
                jump: None,
                recharge,
                sent: Sent::default(),
            },
        ));
    };
    put(&[
        Recharge::Counting(8),
        Recharge::AtLeast(19),
        Recharge::Estimate(12),
        Recharge::Waiting,
        Recharge::None,
    ]);
    let seconds = |n: u8| rig.get(&format!("ship.face{n}.recharge_in"));
    for (n, key, left) in [
        (1, "counting", Value::Number(8.0)),
        (2, "at_least", Value::Number(19.0)),
        (3, "estimate", Value::Number(12.0)),
        (4, "waiting", Value::NotAvailable),
        (5, "none", Value::NotAvailable),
    ] {
        assert_eq!(rig.key(&format!("ship.face{n}.recharge")), key);
        assert_eq!(seconds(n), left, "{key}");
    }
    assert_eq!(rig.get("ship.face6.recharge"), Value::NotAvailable);
    put(&[]);
    assert_eq!(rig.get("ship.face1.recharge"), Value::NotAvailable);
    // Out of a ship.
    rig.frame(&frame_of(serde_json::json!({})), Mode::Onfoot, None);
    assert_eq!(rig.get("ship.face1.recharge"), Value::NoShip);
    assert_eq!(seconds(6), Value::NoShip);
}

fn jumping(state: &str, left: Option<f64>) -> Frame {
    let mut q = serde_json::json!({"state": format!("QUANTUM_TRAVEL_STATE_{state}")});
    if let Some(d) = left {
        q["remaining_distance_m"] = d.into();
    }
    frame_of(serde_json::json!({"vehicle": {"state": {"quantum_travel": q}}}))
}

#[test]
fn a_jump_counts_from_the_longest_distance_seen() {
    let mut p = JumpProgress::default();
    let mut step = |f: Frame| p.step(f.snapshot.ship.as_ref());
    assert_eq!(step(jumping("IDLE", None)), None);
    assert_eq!(step(jumping("TRAVELING", Some(1000.0))), Some(0.0));
    assert_eq!(step(jumping("TRAVELING", Some(250.0))), Some(0.75));
    // A frame without the distance keeps the start.
    assert_eq!(step(jumping("TRAVELING", None)), None);
    assert_eq!(step(jumping("TRAVELING", Some(100.0))), Some(0.9));
    assert_eq!(step(jumping("COOLDOWN", Some(0.0))), None);
    // The next jump starts anew.
    assert_eq!(step(jumping("TRAVELING", Some(400.0))), Some(0.0));
    assert_eq!(p.step(None), None);
}

#[test]
fn the_destination_is_a_kind_never_a_name() {
    let rig = Rig::new();
    rig.frame(&jumping("TRAVELING", None), Mode::Pilot, None);
    assert_eq!(
        rig.get("ship.quantum.destination_kind"),
        Value::NotAvailable
    );
    let q = serde_json::json!({"state": "QUANTUM_TRAVEL_STATE_TRAVELING",
        "destination": {"id": "SomeRecord", "display_name": "Port Tressler"}});
    let f = frame_of(serde_json::json!({"vehicle": {"state": {"quantum_travel": q}}}));
    rig.frame(&f, Mode::Pilot, None);
    assert_eq!(rig.key("ship.quantum.destination_kind"), "station");
    let keys = match sig("ship.quantum.destination_kind").def().kind {
        starorg_signals::Kind::State { keys } => keys,
        _ => unreachable!(),
    };
    assert_eq!(keys, crate::destination::KINDS);
}

#[test]
fn the_quantum_floor_is_a_word_never_a_height() {
    let rig = Rig::new();
    let mut f = frame_of(serde_json::json!({"vehicle": {"state": {
        "type": "VEHICLE_TYPE_SPACESHIP",
        "flight": {"instruments": {"altitude": 900.0}}
    }}}));
    rig.frame(&f, Mode::Pilot, None);
    assert_eq!(rig.get("ship.quantum.floor"), Value::NotAvailable);
    f.qt_floor = Some(crate::qtfloor::QtFloor {
        id: "mock1".into(),
        body: "CANARY-PLACE".into(),
        floor_m: 3210.0,
        air_m: None,
        min_m: None,
    });
    rig.frame(&f, Mode::Pilot, None);
    assert_eq!(rig.key("ship.quantum.floor"), "low");
    for id in SignalId::all() {
        assert_ne!(
            rig.get(id.as_str()),
            Value::Number(3210.0 - 900.0),
            "{}",
            id.as_str()
        );
        assert_ne!(
            rig.get(id.as_str()),
            Value::Number(3210.0),
            "{}",
            id.as_str()
        );
    }
    f.raw["vehicle"]["state"]["flight"]["instruments"]["altitude"] = 5000.0.into();
    rig.frame(&f, Mode::Pilot, None);
    assert_eq!(rig.key("ship.quantum.floor"), "clear");
}
