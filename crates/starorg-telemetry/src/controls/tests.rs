//! Ports of sc-telemetry `tests/test_controlstate.py` (the non-node cases), the map pins of
//! `tests/test_dashboard_js.py`, and golden vectors from `actionstate.js`. Synthetic frames
//! only (class `TEST_Ship`).

use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const P: &str = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_";

fn idx() -> &'static Index {
    embedded()
}

/// `{"vehicle": {"state": {"class_name": "TEST_Ship", ...vs}}, ...rest}`
fn ship(vs: Value, rest: Value) -> Value {
    let mut state = json!({"class_name": "TEST_Ship"});
    if let Value::Object(o) = vs {
        state.as_object_mut().unwrap().extend(o);
    }
    let mut f = json!({"vehicle": {"state": state}});
    if let Value::Object(o) = rest {
        f.as_object_mut().unwrap().extend(o);
    }
    f
}

fn av(en: bool, ac: bool) -> Value {
    json!({"enabled": en, "active": ac})
}

fn caps(pairs: &[(&str, bool)]) -> BTreeMap<String, bool> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

type Short = (String, Tone, bool, bool);

fn view_c(name: &str, frame: Option<&Value>, c: Option<&dyn CapLookup>) -> Option<Short> {
    action_state(idx(), name, frame, c, Alert::Auto).map(|v| (v.text, v.tone, v.lit, v.caution))
}

fn view(name: &str, frame: &Value) -> Option<Short> {
    view_c(name, Some(frame), None)
}

fn s(text: &str, tone: Tone, lit: bool, caution: bool) -> Option<Short> {
    Some((text.into(), tone, lit, caution))
}

fn group(id: &str) -> &'static Group {
    idx().map.groups.iter().find(|g| g.id == id).unwrap()
}

// ---- map integrity -----------------------------------------------------------------------

#[test]
fn map_is_byte_identical_to_the_source() {
    // sha256 of sc-telemetry sctelemetry/data/action_state_map.json at commit 9d74f91
    let hex: String = Sha256::digest(MAP_JSON.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        hex,
        "af343a090e357a53db6d109e54c0b29201cdc00b91d46964d7985288306881aa"
    );
}

#[test]
fn map_counts_kinds_and_order() {
    let m = &idx().map;
    assert_eq!(m.version, 1);
    assert_eq!(m.groups.len(), 35);
    assert_eq!(m.groups.iter().map(|g| g.actions.len()).sum::<usize>(), 100);
    assert_eq!(idx().len(), 100, "no mapped action is also stateless");
    assert_eq!(m.stateless.len(), 25);
    let globs: Vec<&str> = m
        .stateless
        .iter()
        .filter(|s| s.ends_with('*'))
        .map(String::as_str)
        .collect();
    assert_eq!(
        globs,
        [
            "foip_*",
            "hmd_*",
            "tractor_beam_vehicle_*",
            "v_salvage_*",
            "v_mining_*",
            "emote_*"
        ]
    );
    let ids: Vec<&str> = m.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "lights",
            "gear",
            "vtol",
            "transform",
            "gsafe",
            "esp",
            "prox",
            "decoupled",
            "speed_limiter",
            "gravity_comp",
            "stability",
            "ifcs_core",
            "wind_comp",
            "command",
            "master",
            "power",
            "power_shields",
            "power_thrusters",
            "power_weapons",
            "light_amp",
            "adv_hud",
            "doors",
            "door_locks",
            "gmeter",
            "qdrive",
            "radar",
            "gimbals",
            "magnified_ui",
            "stagger",
            "pip_fade",
            "prec_lines",
            "pip_lag",
            "pip_single",
            "operator",
            "operator_guns"
        ]
    );
    let count = |k: Kind| m.groups.iter().filter(|g| g.kind == k).count();
    assert_eq!(
        [
            Kind::Bool,
            Kind::Availability,
            Kind::Enum,
            Kind::Annunciator,
            Kind::Value,
            Kind::AnyBool
        ]
        .map(count),
        [14, 10, 7, 2, 1, 1]
    );
    // map order is kept inside a group (not sorted)
    let first: Vec<&str> = idx().actions().take(4).collect();
    assert_eq!(
        first,
        [
            "v_lights",
            "v_lights_on",
            "v_lights_off",
            "v_toggle_landing_system"
        ]
    );
}

#[test]
fn verified_flags_follow_recordings_and_notes() {
    let m = &idx().map;
    assert_eq!(m.groups.iter().filter(|g| g.verified).count(), 15);
    assert_eq!(m.groups.iter().filter(|g| !g.verified).count(), 20);
    for id in [
        "gimbals",
        "power_thrusters",
        "power_weapons",
        "pip_lag",
        "light_amp",
    ] {
        assert!(group(id).verified, "{id}");
    }
    for id in [
        "prox",
        "power",
        "vtol",
        "doors",
        "door_locks",
        "stagger",
        "pip_fade",
        "prec_lines",
        "pip_single",
        "adv_hud",
        "speed_limiter",
        "magnified_ui",
    ] {
        assert!(!group(id).verified, "{id}");
    }
    for id in ["doors", "door_locks"] {
        let ki = group(id).known_issue.as_deref().unwrap();
        assert!(ki.contains("13461600") && ki.contains("OPENED / UNLOCKED"));
        assert!(!ki.contains("telemetry absent"));
    }
    assert!(
        group("operator")
            .note
            .as_deref()
            .unwrap()
            .contains("SCANNING")
    );
    let mut seen = BTreeSet::new();
    for g in &m.groups {
        for (a, _) in &g.actions {
            assert!(seen.insert(a.as_str()), "{a} is in two groups");
        }
    }
}

#[test]
fn caution_is_on_or_off_on_two_state_groups_only() {
    let m = &idx().map;
    let mut list: Vec<String> = m
        .groups
        .iter()
        .filter_map(|g| {
            let c = g.caution?;
            assert!(matches!(
                g.kind,
                Kind::Bool | Kind::Enum | Kind::Availability | Kind::AnyBool
            ));
            if g.kind == Kind::Enum {
                assert!(g.on.is_some(), "{} needs an `on` list", g.id);
            }
            Some(format!(
                "{}:{}",
                g.id,
                if c == CautionWhen::On { "on" } else { "off" }
            ))
        })
        .collect();
    list.sort();
    assert_eq!(
        list,
        [
            "door_locks:off",
            "doors:on",
            "gear:on",
            "gsafe:off",
            "power:off",
            "power_shields:off",
            "power_thrusters:off",
            "power_weapons:off"
        ]
    );
    let with_unless: Vec<&str> = m
        .groups
        .iter()
        .filter(|g| g.caution_unless.is_some())
        .map(|g| g.id.as_str())
        .collect();
    assert_eq!(with_unless, ["gear"]);
    let cu = group("gear").caution_unless.as_ref().unwrap();
    assert_eq!(cu.path, "vehicle.state.flight.state.is_landed");
    assert_eq!(cu.equals, Some(json!(true)));
}

#[test]
fn stateless_patterns_and_dangerous_stay_separate() {
    let i = idx();
    for n in [
        "v_salvage_focus_left",
        "v_salvage_toggle_gimbal_mode",
        "tractor_beam_vehicle_increase_distance",
        "v_mining_use_consumable1",
        "v_toggle_mining_laser_type",
        "v_jettison_volatile_cargo",
        "hmd_toggle",
        "foip_cyclechannel",
        "emote_dance",
    ] {
        assert!(i.is_stateless(n), "{n}");
    }
    for n in [
        "v_weapon_gimbals_state_toggle",
        "v_ifcs_core_toggle",
        "v_lights",
    ] {
        assert!(!i.is_stateless(n), "{n}");
    }
    // two different lists: some dangerous actions have a state (power off), some have none
    assert!(crate::trigger::is_dangerous("v_power_set_off") && !i.is_stateless("v_power_set_off"));
    assert!(crate::trigger::is_dangerous("v_eject") && i.is_stateless("v_eject"));
    assert!(!crate::trigger::is_dangerous("emote_wave"));
}

#[test]
fn typed_model_rejects_unknown_group_fields() {
    let bad = MAP_JSON.replacen(
        "\"verified\": true",
        "\"verified\": true, \"veriefied\": 1",
        1,
    );
    assert!(ActionStateMap::parse(&bad).is_err());
    assert!(ActionStateMap::parse("{\"groups\": \"x\"}").is_err());
}

// ---- test_controlstate.py ----------------------------------------------------------------

#[test]
fn bool_enum_and_caution_outranks_lit() {
    let on = ship(json!({"lights_enabled": true}), json!({}));
    let off = ship(json!({"lights_enabled": false}), json!({}));
    assert_eq!(view("v_lights", &on), s("ON", Tone::Lit, true, false));
    assert_eq!(view("v_lights_off", &off), s("OFF", Tone::Lit, true, false));
    let pw = ship(json!({"power": {"shield_generators": false}}), json!({}));
    // lit, but caution wins
    assert_eq!(
        view("v_power_set_shields_off", &pw),
        s("OFF", Tone::Caution, false, true)
    );
    let doors = ship(
        json!({"doors": {"open_state": "DOOR_OPEN_STATE_OPENED"}}),
        json!({}),
    );
    assert_eq!(
        view("v_open_all_doors", &doors),
        s("OPEN", Tone::Caution, false, true)
    );
    assert_eq!(
        view("v_open_all_doors", &ship(json!({}), json!({}))),
        s("N/A", Tone::Na, false, false)
    );
}

#[test]
fn gear_caution_unless_landed() {
    let gear = |extra: Value| {
        let mut st = json!({"gear": format!("{P}DEPLOYED")});
        st.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        ship(json!({"flight": {"state": st}}), json!({}))
    };
    let fly = gear(json!({"is_landed": false}));
    let landed = gear(json!({"is_landed": true}));
    let up = ship(
        json!({"flight": {"state": {"gear": format!("{P}RETRACTED"), "is_landed": false}}}),
        json!({}),
    );
    let no_flag = gear(json!({}));
    assert_eq!(
        view("v_toggle_landing_system", &fly),
        s("DOWN", Tone::Caution, false, true)
    );
    assert_eq!(
        view("v_toggle_landing_system", &landed),
        s("DOWN", Tone::Lit, true, false)
    );
    assert_eq!(
        view("v_deploy_landing_system", &landed),
        s("DOWN", Tone::Lit, true, false)
    );
    assert_eq!(
        view("v_retract_landing_system", &up),
        s("UP", Tone::Lit, true, false)
    );
    // "not true" includes missing, null and 1
    assert!(view("v_toggle_landing_system", &no_flag).unwrap().3);
    assert!(
        view("v_toggle_landing_system", &gear(json!({"is_landed": null})))
            .unwrap()
            .3
    );
    assert!(
        view("v_toggle_landing_system", &gear(json!({"is_landed": 1})))
            .unwrap()
            .3
    );
    let g = group("gear");
    let st = state_for(g, &landed).unwrap();
    assert!(caution_for(g, &st, Alert::On, Some(&landed))); // a key's own choice ignores caution_unless
    assert!(!caution_for(g, &st, Alert::Never, Some(&fly)));
}

#[test]
fn caution_unless_compares_like_strict_equals() {
    let mut g = group("gear").clone();
    g.caution_unless = Some(CautionUnless {
        path: "x".into(),
        equals: Some(json!(1)),
    });
    assert!(caution_suppressed(&g, Some(&json!({"x": 1.0}))));
    assert!(!caution_suppressed(&g, Some(&json!({"x": true}))));
    assert!(!caution_suppressed(&g, Some(&json!({"x": "1"}))));
    assert!(!caution_suppressed(&g, Some(&json!({}))));
    // no `equals`: ignored
    let no_equals: CautionUnless = serde_json::from_value(json!({"path": "x"})).unwrap();
    assert_eq!(no_equals.equals, None);
    g.caution_unless = Some(no_equals);
    assert!(!caution_suppressed(&g, Some(&json!({"x": 1}))));
    // explicit null is a value
    let null: CautionUnless = serde_json::from_value(json!({"path": "x", "equals": null})).unwrap();
    assert_eq!(null.equals, Some(Value::Null));
}

#[test]
fn no_data_no_ship_capability_and_absent() {
    let c = caps(&[("mining", false), ("salvage", true)]);
    let c: Option<&dyn CapLookup> = Some(&c);
    assert_eq!(
        view_c("v_lights", None, None),
        s("NO DATA", Tone::Na, false, false)
    );
    assert_eq!(
        view_c("v_lights", Some(&Value::Null), None),
        s("NO DATA", Tone::Na, false, false)
    );
    assert_eq!(
        view("v_lights", &json!({})),
        s("NO SHIP", Tone::Na, false, false)
    );
    assert_eq!(
        view_c("v_set_mining_mode", Some(&json!({"actor": {}})), c),
        s("NO SHIP", Tone::Na, false, false)
    );
    let v = action_state(
        idx(),
        "v_set_mining_mode",
        Some(&ship(json!({}), json!({}))),
        c,
        Alert::Auto,
    )
    .unwrap();
    assert_eq!(
        (
            v.text.as_str(),
            v.nocap.as_deref(),
            v.unverified,
            v.reason.as_deref()
        ),
        ("NO MINING", Some("mining"), false, Some("no mining"))
    );
    assert_eq!(
        view_c("v_set_salvage_mode", Some(&ship(json!({}), json!({}))), c),
        s("N/A", Tone::Na, false, false)
    );
    assert_eq!(
        action_state(
            idx(),
            "emote_wave",
            Some(&ship(json!({}), json!({}))),
            c,
            Alert::Auto
        ),
        None
    );
    assert_eq!(
        action_state(
            idx(),
            "not_mapped",
            Some(&ship(json!({}), json!({}))),
            c,
            Alert::Auto
        ),
        None
    );
}

#[test]
fn value_format_and_number_text() {
    assert_eq!(fmt_value(Some("peak {v:.1f} G"), 12.25), "peak 12.3 G"); // ties away from zero
    assert_eq!(fmt_value(Some("{v}"), 3.0), "3");
    assert_eq!(fmt_value(Some("{v}"), 1e-7), "1e-7");
    assert_eq!(fmt_value(None, -0.04), "0");
    assert_eq!(fmt_value(None, 2.45), "2.5");
    assert_eq!(number_text(1.5e17), "150000000000000000");
    assert_eq!(number_text(0.00001), "0.00001");
    assert_eq!(number_text(1e21), "1e+21");
    assert_eq!(number_text(-2.5), "-2.5");
    assert_eq!(to_fixed(0.125, 1), "0.1");
    assert_eq!(to_fixed(9.96, 1), "10.0");
    assert_eq!(to_fixed(-0.04, 1), "-0.0");
    assert_eq!(to_fixed(2.0, 0), "2");
    assert_eq!(fmt_value(Some("x {v:.f} {v"), 1.0), "x {v:.f} {v");
    // FLT_MAX is "absent"
    let g = ship(
        json!({"flight": {"instruments": {"g_meter": {"max": 3.402_823_5e38}}}}),
        json!({}),
    );
    assert_eq!(
        view("v_ifcs_reset_gmeter_max", &g),
        s("N/A", Tone::Na, false, false)
    );
}

#[test]
fn control_states_list_shape() {
    let frame = ship(json!({"lights_enabled": true}), json!({}));
    let c = caps(&[("mining", false)]);
    let out = control_states(idx(), Some(&frame), Some(&c));
    let names: Vec<&str> = out.iter().map(|c| c.action_name.as_str()).collect();
    assert_eq!(names, idx().actions().collect::<Vec<_>>());
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    let by = |n: &str| out.iter().find(|c| c.action_name == n).unwrap();
    assert_eq!(
        serde_json::to_value(by("v_lights")).unwrap(),
        json!({"action_name": "v_lights", "group": "lights", "text": "ON", "tone": "lit", "on": true,
               "lit": true, "caution": false, "verified": true, "available": true, "reason": null})
    );
    assert!(!by("v_set_mining_mode").available);
    assert_eq!(by("v_set_mining_mode").reason.as_deref(), Some("no mining"));
    assert!(!by("v_vtol_on").available);
    assert_eq!(by("v_vtol_on").reason.as_deref(), Some("absent"));
    assert!(!by("v_vtol_on").verified);
    assert_eq!(by("v_vtol_on").on, None);
    assert!(
        control_states(idx(), None, None)
            .iter()
            .all(|c| !c.available && c.reason.as_deref() == Some("no data"))
    );
    assert_eq!(group_infos(idx()).len(), 35);
}

// ---- test_dashboard_js.py ----------------------------------------------------------------

#[test]
fn ifcs_availability_groups_and_magnified_ui() {
    let fr = ship(
        json!({"flight": {"settings": {
            "ifcs_speed_limiter": av(true, true), "ifcs_gravity_compensation": av(true, false),
            "ifcs_stability": av(false, false), "ifcs_core": av(true, true),
            "ifcs_wind_compensation": av(false, false), "ifcs_command_behaviour": av(true, true)}}}),
        json!({"weapons": {"settings": {"magnified_ui": true}}}),
    );
    let v = |n: &str, f: &Value| {
        action_state(idx(), n, Some(f), None, Alert::Auto)
            .map(|v| (v.text, v.tone, v.lit, v.unverified))
    };
    let r = |t: &str, tone, lit| Some((t.to_owned(), tone, lit, true));
    assert_eq!(
        v("v_ifcs_speed_limiter_toggle", &fr),
        r("ON", Tone::Lit, true)
    );
    assert_eq!(
        v("v_ifcs_gravity_compensation_on", &fr),
        r("ARMED", Tone::Lit, true)
    );
    assert_eq!(v("v_ifcs_stability_off", &fr), r("OFF", Tone::Lit, true));
    assert_eq!(v("v_ifcs_core_on", &fr), r("ON", Tone::Lit, true));
    assert_eq!(
        v("v_ifcs_wind_compensation_toggle", &fr),
        r("OFF", Tone::Muted, false)
    );
    assert_eq!(v("v_ifcs_command_off", &fr), r("ON", Tone::Muted, false));
    assert_eq!(v("v_weapon_ui_scale_on", &fr), r("ON", Tone::Lit, true));
    assert_eq!(v("v_weapon_ui_scale_off", &fr), r("ON", Tone::Muted, false));
    assert_eq!(
        v("v_ifcs_core_toggle", &ship(json!({}), json!({}))),
        r("N/A", Tone::Na, false)
    );
    assert_eq!(v("v_ifcs_speed_limiter_up", &fr), None);
}

// ---- path walker -------------------------------------------------------------------------

#[test]
fn path_walker_fans_out_indexes_and_length() {
    let f = json!({"a": {"b": [{"c": 1}, {"c": true}, {}], "0": "key"}});
    assert_eq!(
        get_path(&f, "a.b[*].c"),
        Got::Many(vec![
            Got::One(Cow::Owned(json!(1))),
            Got::One(Cow::Owned(json!(true))),
            Got::Missing
        ])
    );
    assert_eq!(get_path(&f, "a.b.1.c"), Got::One(Cow::Owned(json!(true))));
    assert_eq!(get_path(&f, "a.b.01"), Got::Missing);
    assert_eq!(get_path(&f, "a.b.length"), Got::One(Cow::Owned(json!(3))));
    assert_eq!(get_path(&f, "a.b.length.x"), Got::Missing);
    assert_eq!(get_path(&f, "a.0"), Got::One(Cow::Owned(json!("key"))));
    assert_eq!(get_path(&f, "a.x.y"), Got::Missing);
    assert_eq!(get_path(&f, ""), Got::Missing);
    assert_eq!(get_path(&f, "a.c[*]"), Got::Missing);
}

#[test]
fn path_by_master_alt_path_and_sub() {
    let nav = ship(
        json!({"master_mode": {"mode": "VEHICLE_MASTER_MODE_NAVIGATION", "spooled": false},
               "flight": {"settings": {"advanced_hud_enabled_nav": true, "advanced_hud_enabled_scm": false}}}),
        json!({"turret": {"light_amplification": true}}),
    );
    assert_eq!(
        view("v_master_mode_set_nav", &nav),
        s("NAV · SPOOLING", Tone::Lit, true, false)
    );
    assert_eq!(
        view("v_master_mode_cycle", &nav),
        s("NAV · SPOOLING", Tone::Warn, false, false)
    );
    assert_eq!(
        view("v_flight_advanced_hud_on", &nav),
        s("ON", Tone::Lit, true, false)
    );
    assert_eq!(
        view("v_light_amplification_on", &nav),
        s("ON", Tone::Lit, true, false)
    );
    let stealth = ship(
        json!({"master_mode": {"mode": "VEHICLE_MASTER_MODE_STEALTH"}}),
        json!({}),
    );
    assert_eq!(
        view("v_flight_advanced_hud_on", &stealth),
        s("N/A", Tone::Na, false, false)
    );
    assert_eq!(
        view("v_master_mode_cycle", &stealth),
        s("STEALTH", Tone::Muted, false, false)
    );
    // a path_by_master group without a vehicle reads NO SHIP (its first path is a vehicle path)
    assert_eq!(
        view("v_flight_advanced_hud_on", &json!({"actor": {}})),
        s("NO SHIP", Tone::Na, false, false)
    );
    let long = ship(
        json!({"annunciators": {"qdrv": "ANNUNCIATOR_STATE_SOME_VERY_LONG_NEW_STATE_NAME"}}),
        json!({}),
    );
    let t = view("v_toggle_qdrive_engagement", &long).unwrap().0;
    assert_eq!(t.chars().count(), TEXT_MAX);
}

// ---- golden vectors from actionstate.js --------------------------------------------------

#[derive(Deserialize)]
struct Golden {
    frames: Vec<Value>,
    caps: Vec<Option<GoldenCaps>>,
    cases: Vec<GoldenCase>,
}

#[derive(Deserialize)]
struct GoldenCaps {
    caps: BTreeMap<String, bool>,
}

/// `[text, tone, lit, caution, unverified, group, nocap]`
type GoldenRow = (String, Tone, bool, bool, bool, String, Option<String>);

#[derive(Deserialize)]
struct GoldenCase {
    frame: usize,
    caps: usize,
    expect: BTreeMap<String, Option<GoldenRow>>,
}

#[test]
fn resolver_matches_actionstate_js_golden_vectors() {
    let g: Golden = serde_json::from_str(include_str!("golden.json")).unwrap();
    assert_eq!(g.cases.len(), g.frames.len() * g.caps.len());
    let mut texts = BTreeSet::new();
    let mut some_caution = false;
    for case in &g.cases {
        let frame = &g.frames[case.frame];
        let c = g.caps[case.caps]
            .as_ref()
            .map(|c| &c.caps as &dyn CapLookup);
        assert_eq!(case.expect.len(), idx().len());
        for (name, want) in &case.expect {
            let got = action_state(idx(), name, Some(frame), c, Alert::Auto).map(|v| {
                (
                    v.text,
                    v.tone,
                    v.lit,
                    v.caution,
                    v.unverified,
                    v.group,
                    v.nocap,
                )
            });
            assert_eq!(
                &got, want,
                "frame {} caps {} action {name}",
                case.frame, case.caps
            );
            if let Some(w) = want {
                texts.insert(w.0.clone());
                some_caution |= w.3;
            }
        }
    }
    // the frames reach every state kind, so the comparison means something
    for t in [
        "NO DATA",
        "NO SHIP",
        "NO MINING",
        "DOWN",
        "NAV · SPOOLING",
        "peak 12.3 G",
        "MINOR!",
        "MAJOR",
        "GUNS",
        "DECOUPLED",
        "OPEN",
        "SALVAGE",
        "N/A",
        "ARMED",
        "peak 0.1 G",
    ] {
        assert!(texts.contains(t), "{t}");
    }
    assert!(some_caution);
}

#[test]
fn view_goes_stale_after_three_seconds() {
    let f = ship(json!({"lights_enabled": true}), json!({}));
    let v = super::view(idx(), Some((&f, 1.04)), None);
    assert!(!v.stale && !v.caps_known);
    assert_eq!(v.frame_age_s, Some(1.0));
    let lights = v
        .controls
        .iter()
        .find(|c| c.action_name == "v_lights")
        .unwrap();
    assert_eq!(lights.text, "ON");
    let v = super::view(idx(), Some((&f, 3.2)), Some(&caps(&[("mining", false)])));
    assert!(v.stale && v.caps_known);
    assert!(
        v.controls
            .iter()
            .all(|c| c.reason.as_deref() == Some("no data"))
    );
    let v = super::view(idx(), None, None);
    assert!(v.stale);
    assert_eq!(v.frame_age_s, None);
    assert_eq!(v.groups.len(), 35);
    assert_eq!(class_name(&f), Some("TEST_Ship"));
    assert_eq!(class_name(&json!({})), None);
}

// ---- group_state: the same answer as the buttons of the group ------------------------------

/// For every mapped action without a capability gate, the group's own state gives the text
/// its button shows.
#[test]
fn group_state_agrees_with_every_button() {
    let frames = [
        None,
        Some(json!({"actor": {"state": {"operator_mode": "ACTOR_OPERATOR_MODE_FLIGHT"}}})),
        Some(ship(json!({}), json!({}))),
        Some(ship(
            json!({
                "lights_enabled": true,
                "flight": {
                    "state": {"gear": format!("{P}DEPLOYING"), "vtol": format!("{P}DEPLOYING")},
                    "settings": {"ifcs_g_safe": av(true, false), "ifcs_coupled": av(false, false)}
                },
                "master_mode": {"mode": "VEHICLE_MASTER_MODE_NAVIGATION", "spooled": false},
                "annunciators": {"qdrv": "ANNUNCIATOR_STATE_MAJOR_FLASHING"},
                "doors": {"open_state": "DOOR_OPEN_STATE_OPENED"}
            }),
            json!({"weapons": {"weapons": [{"ready_to_fire": true}]}}),
        )),
    ];
    for frame in &frames {
        let f = frame.as_ref();
        for name in idx().actions() {
            if mode_cap(name).is_some() {
                continue;
            }
            let (g, _) = idx().get(name).unwrap();
            let button = action_state(idx(), name, f, None, Alert::Auto).unwrap();
            match group_state(g, f) {
                GroupState::NoData => assert_eq!(button.reason.as_deref(), Some(reason::NO_DATA)),
                GroupState::NoShip => assert_eq!(button.reason.as_deref(), Some(reason::NO_SHIP)),
                GroupState::Absent => assert_eq!(button.reason.as_deref(), Some(reason::ABSENT)),
                GroupState::Known { state, caution } => {
                    assert_eq!(button.reason, None, "{name}");
                    let text: String = state.label.chars().take(TEXT_MAX).collect();
                    assert_eq!(button.text, text, "{name}");
                    assert_eq!(button.caution, caution, "{name}");
                    assert_eq!(button.on, state.on, "{name}");
                }
            }
        }
    }
}

#[test]
fn group_state_names_why_there_is_no_state() {
    let g = |id: &str| idx().map.groups.iter().find(|g| g.id == id).unwrap();
    let on_foot = json!({"actor": {"state": {}}});
    assert_eq!(group_state(g("gear"), None), GroupState::NoData);
    assert_eq!(
        group_state(g("gear"), Some(&Value::Null)),
        GroupState::NoData
    );
    assert_eq!(group_state(g("gear"), Some(&on_foot)), GroupState::NoShip);
    // The operator mode is the player's, not the ship's.
    assert_eq!(
        group_state(g("operator"), Some(&on_foot)),
        GroupState::Absent
    );
    assert_eq!(
        group_state(g("gear"), Some(&ship(json!({}), json!({})))),
        GroupState::Absent
    );
}
