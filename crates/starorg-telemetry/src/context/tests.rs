//! sc-telemetry `tests/test_context.py`, ported: synthetic frames, injected time.

use super::*;
use serde_json::json;

fn actor(loco: &str, role: &str) -> Value {
    json!({"state": {
        "locomotion": format!("ACTOR_LOCOMOTION_STATE_{loco}"),
        "crew_role": format!("ACTOR_CREW_ROLE_{role}"),
    }})
}

fn on_foot() -> Value {
    json!({"actor": actor("ON_FOOT", "UNSPECIFIED")})
}

/// A seated frame; `cls` none: no `class_name`.
fn seated_full(role: &str, name: &str, cls: Option<&str>, typ: &str, master: &str) -> Value {
    let mut vs = json!({
        "name": name,
        "type": format!("VEHICLE_TYPE_{typ}"),
        "master_mode": {"mode": format!("VEHICLE_MASTER_MODE_{master}")},
    });
    if let Some(c) = cls {
        vs["class_name"] = json!(c);
    }
    json!({"actor": actor("SEATED", role), "vehicle": {"state": vs}})
}

fn seated(role: &str) -> Value {
    seated_full(
        role,
        "TEST_Ship_000000000001",
        Some("TEST_Ship"),
        "SPACESHIP",
        "SCM",
    )
}

fn ctx(frame: &Value) -> Context {
    context_of(Some(frame), true, &Memo::default()).ctx
}

fn mode(frame: &Value) -> Mode {
    ctx(frame).mode
}

fn ev(id: u64, t: &str) -> FrameEvent {
    FrameEvent {
        id,
        t: 0.0,
        kind: t.to_owned(),
    }
}

fn game(state: &str) -> Value {
    json!({"game": {"state": format!("GAME_STATE_{state}")}})
}

#[test]
fn context_of_modes() {
    assert_eq!(
        context_of(Some(&on_foot()), false, &Memo::default())
            .ctx
            .mode,
        Mode::Offline
    );
    let mut loading = game("LOADING");
    loading["actor"] = actor("ON_FOOT", "UNSPECIFIED");
    assert_eq!(mode(&loading), Mode::Loading);
    assert_eq!(mode(&game("FRONT_END")), Mode::Menu);
    assert_eq!(mode(&game("IN_GAME")), Mode::Loading); // no actor yet
    assert_eq!(mode(&on_foot()), Mode::Onfoot);
    assert_eq!(
        mode(&json!({"actor": actor("EVA", "UNSPECIFIED")})),
        Mode::Eva
    );
    // SEATED without a vehicle.
    assert_eq!(
        mode(&json!({"actor": actor("SEATED", "UNSPECIFIED")})),
        Mode::Onfoot
    );
    assert_eq!(
        ctx(&seated("PILOT")),
        Context {
            mode: Mode::Pilot,
            vehicle_type: Some("ship".into()),
            ship: Some("TEST_Ship".into()),
            master: Some("scm".into()),
        }
    );
    let gunner = seated_full(
        "GUNNER",
        "TEST_Ship_000000000001",
        Some("TEST_Ship"),
        "SPACESHIP",
        "NAVIGATION",
    );
    assert_eq!(ctx(&gunner).master.as_deref(), Some("nav"));
    assert_eq!(mode(&seated("UNSPECIFIED")), Mode::Crew);
    let mut turret = on_foot();
    turret["turret"] = json!({});
    assert_eq!(mode(&turret), Mode::Gunner);
    let ground = seated_full("PILOT", "TEST_Rover_000000000009", None, "GROUND", "SCM");
    assert_eq!(
        ctx(&ground),
        Context {
            mode: Mode::Pilot,
            vehicle_type: Some("ground".into()),
            ship: Some("TEST_Rover".into()),
            master: Some("scm".into()),
        }
    );
    // An 8-digit entity id.
    let short = seated_full("PILOT", "TEST_Rover_00000009", None, "GROUND", "SCM");
    assert_eq!(ctx(&short).ship.as_deref(), Some("TEST_Rover"));
}

#[test]
fn ship_names_keep_no_id_and_no_odd_characters() {
    assert_eq!(strip_entity_id("TEST_Ship_100000000001"), "TEST_Ship");
    assert_eq!(strip_entity_id("TEST_Ship_12345"), "TEST_Ship_12345"); // too short for an id
    assert_eq!(strip_entity_id("noid"), "noid");
    assert_eq!(
        ship_class_of(&json!({"name": "A ship <b>_000000000001"})).as_deref(),
        Some("Ashipb")
    );
    assert_eq!(ship_class_of(&json!({"name": "_000000000001"})), None);
    let long = "x".repeat(80);
    assert_eq!(
        ship_class_of(&json!({"class_name": long})).map(|s| s.len()),
        Some(48)
    );
}

#[test]
fn role_sticks_for_the_same_vehicle_only() {
    let memo = Memo {
        role: Some(Mode::Pilot),
        vehicle_name: "TEST_Ship_000000000001".into(),
    };
    let r = context_of(Some(&seated("UNSPECIFIED")), true, &memo);
    assert_eq!(r.ctx.mode, Mode::Pilot);
    assert!(!r.strong);
    assert_eq!(r.role, Some(Mode::Pilot));
    let other = seated_full(
        "UNSPECIFIED",
        "TEST_Other_000000000002",
        Some("TEST_Ship"),
        "SPACESHIP",
        "SCM",
    );
    let r = context_of(Some(&other), true, &memo);
    assert_eq!(r.ctx.mode, Mode::Crew);
    assert_eq!(r.role, None);
}

#[test]
fn tracker_holds_new_context_and_keeps_role_after_seat_entry() {
    let mut t = ContextTracker::default();
    assert_eq!(
        t.view(),
        ContextView {
            mode: Mode::Offline,
            vehicle_type: None,
            ship: None,
            master: None,
            since: None
        }
    );
    let r = t.update(Some(&on_foot()), true, &[], 100.0);
    assert!(r.changed);
    assert_eq!(r.context.mode, Mode::Onfoot);
    assert_eq!(r.context.since, Some(100.0));
    let s = seated("PILOT");
    assert_eq!(
        t.update(Some(&s), true, &[], 101.0).context.mode,
        Mode::Onfoot
    ); // candidate
    assert_eq!(
        t.update(Some(&s), true, &[], 102.4).context.mode,
        Mode::Onfoot
    ); // 1.4 s: held
    let r = t.update(Some(&s), true, &[], 102.6);
    assert!(r.changed);
    assert_eq!(r.context.mode, Mode::Pilot);
    assert_eq!(r.context.since, Some(102.6));
    assert_eq!(r.previous.map(|p| p.mode), Some(Mode::Onfoot));
    // crew_role drops to UNSPECIFIED for a few frames: same vehicle, pilot stays.
    for i in 0..5 {
        let r = t.update(Some(&seated("UNSPECIFIED")), true, &[], 103.0 + i as f64);
        assert!(!r.changed);
        assert_eq!(r.context.mode, Mode::Pilot);
    }
}

#[test]
fn tracker_offline_waits_longer_and_idle_states_apply_at_once() {
    let mut t = ContextTracker::default();
    t.update(Some(&on_foot()), true, &[], 0.0);
    assert_eq!(t.update(None, false, &[], 1.0).context.mode, Mode::Onfoot);
    assert_eq!(t.update(None, false, &[], 5.9).context.mode, Mode::Onfoot);
    assert_eq!(t.update(None, false, &[], 6.1).context.mode, Mode::Offline);
    // Offline -> anything: at once.
    assert_eq!(
        t.update(Some(&on_foot()), true, &[], 6.2).context.mode,
        Mode::Onfoot
    );
    t.update(Some(&game("LOADING")), true, &[], 7.0);
    assert_eq!(
        t.update(Some(&game("LOADING")), true, &[], 8.6)
            .context
            .mode,
        Mode::Loading
    );
    assert_eq!(
        t.update(Some(&game("FRONT_END")), true, &[], 8.7)
            .context
            .mode,
        Mode::Menu
    );
    assert_eq!(
        t.update(Some(&on_foot()), true, &[], 8.8).context.mode,
        Mode::Onfoot
    );
}

#[test]
fn tracker_fast_path_after_enter_seat_event() {
    let mut t = ContextTracker::default();
    // The first call is the baseline: old events are ignored.
    t.update(
        Some(&on_foot()),
        true,
        &[ev(1, "GAME_EVENT_TYPE_ACTOR_SPAWN")],
        0.0,
    );
    let mut evs = vec![
        ev(2, "GAME_EVENT_TYPE_ACTOR_ENTER_SEAT"),
        ev(1, "GAME_EVENT_TYPE_ACTOR_SPAWN"),
    ];
    let r = t.update(Some(&seated("PILOT")), true, &evs, 10.0);
    assert!(r.changed);
    assert_eq!(r.context.mode, Mode::Pilot);
    // Leaving: the seat event opens an "unseated" window, SEATED locomotion without a vehicle
    // counts as strong.
    evs.insert(0, ev(3, "GAME_EVENT_TYPE_ACTOR_LEAVE_SEAT"));
    let r = t.update(
        Some(&json!({"actor": actor("SEATED", "UNSPECIFIED")})),
        true,
        &evs,
        20.0,
    );
    assert!(r.changed);
    assert_eq!(r.context.mode, Mode::Onfoot);
}

#[test]
fn fast_path_never_commits_menu_or_loading() {
    let mut t = ContextTracker::default();
    t.update(
        Some(&seated("PILOT")),
        true,
        &[ev(1, "GAME_EVENT_TYPE_ACTOR_SPAWN")],
        0.0,
    );
    let evs = [
        ev(2, "GAME_EVENT_TYPE_ACTOR_DEAD"),
        ev(1, "GAME_EVENT_TYPE_ACTOR_SPAWN"),
    ];
    let menu = game("FRONT_END");
    // Inside the fast window: still held.
    assert_eq!(
        t.update(Some(&menu), true, &evs, 10.0).context.mode,
        Mode::Pilot
    );
    assert_eq!(
        t.update(Some(&menu), true, &evs, 11.4).context.mode,
        Mode::Pilot
    );
    // The normal 1.5 s hold.
    assert_eq!(
        t.update(Some(&menu), true, &evs, 11.6).context.mode,
        Mode::Menu
    );
}

#[test]
fn new_events_baseline_and_restart() {
    assert_eq!(new_events(&[ev(5, "X")], None), (vec![], Some(5)));
    assert_eq!(
        new_events(&[ev(6, "GAME_EVENT_TYPE_Y"), ev(5, "X")], Some(5)),
        (vec!["Y".to_owned()], Some(6))
    );
    // The stream restarted: ids start again.
    assert_eq!(new_events(&[ev(1, "Z")], Some(6)), (vec![], Some(1)));
    assert_eq!(new_events(&[], Some(3)), (vec![], Some(0)));
}

#[test]
fn frame_events_count_a_repeat_once() {
    let f = |types: &[&str]| {
        let list: Vec<Value> = types.iter().map(|t| json!({"type": t})).collect();
        json!({"events": {"events": list}})
    };
    let mut e = FrameEvents::default();
    let dead = "GAME_EVENT_TYPE_ACTOR_DEAD";
    // The game repeats one event on about three frames: one event.
    let n: Vec<u64> = [
        f(&[dead]),
        f(&[dead]),
        f(&[dead]),
        f(&[]),
        f(&[dead, dead]),
        f(&[dead]),
    ]
    .iter()
    .enumerate()
    .flat_map(|(i, fr)| e.push(fr, i as f64))
    .map(|x| x.id)
    .collect();
    assert_eq!(n, vec![1, 2, 3]);
    assert_eq!(e.events()[0].id, 3); // newest first
    assert_eq!(e.events()[0].kind, dead);
    // No events block, junk entries: nothing, or `?`; never free text.
    assert!(e.push(&json!({}), 9.0).is_empty());
    let junk = e.push(
        &json!({"events": {"events": [{"type": 5}, {"type": "A b<c>"}]}}),
        10.0,
    );
    let kinds: Vec<&str> = junk.iter().map(|x| x.kind.as_str()).collect();
    assert_eq!(kinds, vec!["?", "Abc"]);
    for i in 0..60 {
        e.push(
            &json!({"events": {"events": [{"type": format!("T{i}")}]}}),
            11.0,
        );
    }
    assert_eq!(e.events().len(), EVENTS_MAX);
}
