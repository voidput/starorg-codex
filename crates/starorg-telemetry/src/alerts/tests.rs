//! Rule evaluation, baselines, cooldowns, hysteresis and overrides on synthetic frames (no
//! recording, no CIG data).

use super::*;
use serde_json::json;

fn ship(name: &str, engines: bool, boost: f64, hydrogen: f64) -> Value {
    json!({
        "actor": {"vitals": {"health": {"current": 100.0, "max": 100.0}, "oxygen": {"current": 1.0, "max": 1.0}}},
        "vehicle": {"state": {
            "name": name,
            "health": 1.0,
            "power": {"engines": engines, "shield_generators": true, "shield_emitters": true},
            "shields": {"level": 1.0, "faces": [0.25, 0.25, 0.25, 0.25]},
            "flight": {"instruments": {"boost": {"reserves": boost}, "hydrogen_fuel": hydrogen, "quantum_fuel": 0.8, "speed": 50.0}}
        }}
    })
}

fn boost(b: f64) -> Value {
    ship("Test Ship", true, b, 1.0)
}

fn only(ids: &[&str]) -> AlertEngine {
    AlertEngine::new(
        defaults()
            .into_iter()
            .filter(|r| ids.contains(&r.id.as_str()))
            .collect(),
    )
}

/// Feed `(t, frame)` pairs; the ids fired at each step, `t` in seconds.
fn run(e: &mut AlertEngine, frames: &[(f64, Value)]) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for (t, f) in frames {
        for a in e.evaluate(f, *t, (*t * 1000.0) as u64) {
            out.push((*t, a.rule));
        }
    }
    out
}

/// Frames every 0.1 s from `t0` for `n` steps, built by `f(t)`.
fn ticks(t0: f64, n: usize, f: impl Fn(f64) -> Value) -> Vec<(f64, Value)> {
    (0..n)
        .map(|i| {
            let t = t0 + i as f64 * 0.1;
            (t, f(t))
        })
        .collect()
}

#[test]
fn defaults_are_valid() {
    let rules = defaults();
    assert!(rules.len() >= 15);
    let ids: HashSet<&str> = rules.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), rules.len(), "unique ids");
    for r in &rules {
        assert!(starorg_core::telemetry::valid_rule_id(&r.id), "{}", r.id);
        assert!(
            !r.message.is_empty() && !r.description.is_empty(),
            "{}",
            r.id
        );
        for s in &r.supersedes {
            assert!(ids.contains(s.as_str()), "{} supersedes {s}", r.id);
        }
        assert!(
            matches!(
                r.sound.as_deref(),
                None | Some("info" | "warn" | "critical")
            ),
            "{}",
            r.id
        );
        // A default passes its own checks: an empty override and a round trip of its values.
        let o = match r.trigger {
            Trigger::Threshold { value, rearm, .. } => RuleOverride {
                value: Some(value),
                rearm,
                ..RuleOverride::default()
            },
            _ => RuleOverride::default(),
        };
        assert_eq!(apply_override(r, &o).as_ref(), Ok(r), "{}", r.id);
        match &r.trigger {
            Trigger::Composite { all, any, not } => {
                assert!(
                    !all.is_empty() || !any.is_empty() || not.is_some(),
                    "{}",
                    r.id
                );
            }
            Trigger::Event { event, .. } => {
                assert!(!event.is_empty(), "{}", r.id);
                // Event rules fire on events only: no frame scope, no debounce.
                assert!(r.scope == Scope::Any && r.debounce_s == 0.0, "{}", r.id);
            }
            Trigger::Threshold { .. } => assert!(r.unit.is_some(), "{}", r.id),
            _ => {}
        }
        // Short and speakable.
        assert!(r.speech.as_ref().is_none_or(|s| s.len() <= 40), "{}", r.id);
    }
    // sc-telemetry's 47 rules (37 on frames, 10 on events), every kind used, and codex's
    // own `contract_ready` (package B), `refinery_done`, `qt_available`, `pull_up`,
    // `heart_rate_high` and the three injury rules; sc-telemetry's one
    // MAJOR missile rule is two of codex's three missile stages (lock, locked, inbound).
    assert_eq!(rules.len(), 56);
    let kinds: HashSet<&str> = rules.iter().map(|r| r.trigger.kind()).collect();
    assert_eq!(kinds.len(), 5);
    // Off by default: the corpse rule, as in sc-telemetry, the heart rate (a sprint raises it)
    // and minor injuries (the owner's call: severe and moderate speak, minor does not).
    let off: Vec<&str> = rules
        .iter()
        .filter(|r| !r.enabled)
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(off, vec!["corpse", "heart_rate_high", "injury_minor"]);
}

#[test]
fn startup_is_a_baseline_and_a_crossing_fires_once() {
    let mut e = only(&["boost_low"]);
    // Already low on the first frame and while settling: latched, no alert.
    let mut f = ticks(0.0, 30, |_| boost(0.1));
    // Recover past the re-arm point, then drop again: one alert.
    f.extend(ticks(3.0, 5, |_| boost(0.5)));
    f.extend(ticks(3.5, 20, |_| boost(0.2)));
    let fired = run(&mut e, &f);
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((fired[0].0 - 3.5).abs() < 1e-9);
}

#[test]
fn hysteresis_needs_the_rearm_point() {
    let mut e = only(&["boost_low"]);
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    f.extend(ticks(2.0, 3, |_| boost(0.2))); // fires
    f.extend(ticks(2.3, 177, |_| boost(0.3))); // above 25 % but below the 35 % re-arm
    f.extend(ticks(20.0, 10, |_| boost(0.2))); // cooldown over, still not armed
    f.extend(ticks(21.0, 190, |_| boost(0.4))); // past the re-arm point
    f.extend(ticks(40.0, 3, |_| boost(0.2))); // fires again
    let fired: Vec<f64> = run(&mut e, &f).into_iter().map(|(t, _)| t).collect();
    assert_eq!(fired.len(), 2, "{fired:?}");
    assert!((fired[0] - 2.0).abs() < 1e-9 && (fired[1] - 40.0).abs() < 1e-9);
}

#[test]
fn a_cooldown_delays_but_never_drops() {
    let mut e = only(&["boost_low"]); // cooldown 15 s
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    f.extend(ticks(2.0, 2, |_| boost(0.2))); // fires at 2.0
    f.extend(ticks(3.0, 2, |_| boost(0.5))); // re-armed
    // Low again inside the cooldown, and it stays low: fires when the cooldown ends.
    f.extend(ticks(4.0, 140, |_| boost(0.2)));
    let fired: Vec<f64> = run(&mut e, &f).into_iter().map(|(t, _)| t).collect();
    assert_eq!(fired.len(), 2, "{fired:?}");
    assert!((fired[1] - 17.0).abs() < 0.05, "{fired:?}");
}

#[test]
fn debounce_ignores_a_one_frame_glitch() {
    let mut e = only(&["hydrogen_low"]); // debounce 2 s
    let full = |_| ship("Test Ship", true, 1.0, 0.9);
    let low = |_| ship("Test Ship", true, 1.0, 0.1);
    let mut f = ticks(0.0, 20, full);
    f.push((2.0, low(0.0))); // a single-frame glitch to 0
    f.extend(ticks(2.1, 10, full));
    assert!(run(&mut e, &f).is_empty());
    let mut f = ticks(5.0, 15, low); // held for 1.5 s: not yet
    f.extend(ticks(6.5, 10, low)); // 2 s reached at 7.0
    let fired = run(&mut e, &f);
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((fired[0].0 - 7.0).abs() < 0.05, "{fired:?}");
}

#[test]
fn a_guard_makes_the_current_state_the_baseline() {
    let mut e = only(&["hydrogen_low"]);
    // Engines off: hydrogen reads 0, no alert. Engines on with hydrogen still low: baseline.
    let mut f = ticks(0.0, 30, |_| ship("Test Ship", false, 1.0, 0.0));
    f.extend(ticks(3.0, 40, |_| ship("Test Ship", true, 1.0, 0.1)));
    assert!(run(&mut e, &f).is_empty());
}

#[test]
fn a_stronger_rule_supersedes_its_sibling() {
    let mut e = only(&["boost_low", "boost_empty"]);
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    f.extend(ticks(2.0, 20, |_| boost(0.0))); // straight to empty
    let fired = run(&mut e, &f);
    assert_eq!(fired, vec![(2.0, "boost_empty".to_owned())]);
}

#[test]
fn a_vehicle_change_and_a_gap_rebaseline() {
    let mut e = only(&["boost_low"]);
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    // Another ship that starts with low boost: settling, no alert.
    f.extend(ticks(2.0, 30, |_| ship("Other Ship", true, 0.1, 1.0)));
    assert!(run(&mut e, &f).is_empty());
    let mut e = only(&["boost_low"]);
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    // The stream stalls for 10 s and resumes with low boost: a baseline, not a crossing.
    f.extend(ticks(12.0, 30, |_| boost(0.1)));
    assert!(run(&mut e, &f).is_empty());
    // A reset (a new stream) is a baseline too.
    let mut e = only(&["boost_low"]);
    run(&mut e, &ticks(0.0, 20, |_| boost(0.8)));
    e.reset();
    assert!(run(&mut e, &ticks(2.0, 30, |_| boost(0.1))).is_empty());
}

#[test]
fn missing_data_never_fires() {
    let mut e = AlertEngine::default();
    let empty = json!({});
    let nan = json!({"vehicle": {"state": {"name": "X", "health": "NaN",
        "flight": {"instruments": {"boost": {"reserves": 3.4e38}}}}}});
    let mut f = ticks(0.0, 30, |_| empty.clone());
    f.extend(ticks(3.0, 30, |_| nan.clone()));
    assert!(run(&mut e, &f).is_empty());
    assert!(e.evaluate(&json!(null), 10.0, 0).is_empty());
}

#[test]
fn transitions_edges_and_composites() {
    let mut e = only(&["hit_warning"]);
    let hit = |s: &str| json!({"vehicle": {"state": {"name": "X", "annunciators": {"hit": s}}}});
    let mut f = ticks(0.0, 20, |_| hit("ANNUNCIATOR_STATE_OFF"));
    f.extend(ticks(2.0, 5, |_| hit("ANNUNCIATOR_STATE_MAJOR_ON")));
    f.extend(ticks(2.5, 5, |_| hit("ANNUNCIATOR_STATE_MAJOR_FLASHING"))); // still in the set
    f.extend(ticks(3.0, 160, |_| hit("ANNUNCIATOR_STATE_OFF")));
    f.extend(ticks(19.0, 2, |_| hit("ANNUNCIATOR_STATE_MAJOR_ON")));
    let fired: Vec<f64> = run(&mut e, &f).into_iter().map(|(t, _)| t).collect();
    assert_eq!(fired, vec![2.0, 19.0]);

    // Stepping out into vacuum fires on entry (on_entry), after its 1.5 s debounce.
    let seated = json!({"actor": {"environment": {"breathable_atmosphere": false}},
        "vehicle": {"state": {"name": "X"}}});
    let foot = json!({"actor": {"environment": {"breathable_atmosphere": false}}});
    let mut e = only(&["unbreathable"]);
    let mut f = ticks(0.0, 30, |_| seated.clone());
    f.extend(ticks(3.0, 20, |_| foot.clone()));
    let fired = run(&mut e, &f);
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((fired[0].0 - 4.5).abs() < 0.05, "{fired:?}");

    let g = |g: f64, safe: bool| {
        json!({"vehicle": {"state": {"name": "X", "flight": {
            "instruments": {"g_meter": {"current": g}},
            "settings": {"ifcs_g_safe": {"active": safe}}}}}})
    };
    let mut e = only(&["g_load"]);
    let mut f = ticks(0.0, 20, |_| g(1.0, false));
    f.extend(ticks(2.0, 10, |_| g(10.0, true))); // G-safe on: silent
    f.extend(ticks(3.0, 10, |_| g(10.0, false))); // fires after 0.3 s
    let fired = run(&mut e, &f);
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((fired[0].0 - 3.3).abs() < 0.05, "{fired:?}");
}

#[test]
fn a_face_tuned_away_is_not_down() {
    let faces = |lvl: f64, f: [f64; 4]| {
        json!({"vehicle": {"state": {"name": "X", "power": {"shield_generators": true},
            "shields": {"level": lvl, "faces": f}}}})
    };
    let mut e = only(&["shield_face_down"]);
    // At full charge the front face is tuned to 0: learnt as its share.
    let mut f = ticks(0.0, 20, |_| faces(1.0, [0.0, 0.4, 0.3, 0.3]));
    f.extend(ticks(2.0, 10, |_| faces(0.5, [0.0, 0.2, 0.15, 0.15])));
    assert!(run(&mut e, &f).is_empty());
    // A face with a share drops to 0: down.
    let fired = run(
        &mut e,
        &ticks(3.0, 10, |_| faces(0.5, [0.0, 0.0, 0.25, 0.25])),
    );
    assert_eq!(fired.len(), 1, "{fired:?}");
}

#[test]
fn templates_and_test_alerts() {
    assert_eq!(render("Boost {pct}%", Some(0.234)), "Boost 23%");
    assert_eq!(
        render("Boost {pct_words} percent", Some(0.25)),
        "Boost twenty five percent"
    );
    assert_eq!(render("Health {value:.0f}", Some(29.6)), "Health 30");
    assert_eq!(render("Radiation {value:.2f}", Some(0.5)), "Radiation 0.50");
    assert_eq!(render("{value} / {nope} / {pct}", None), "? / ? / ?");
    assert_eq!(render("stray { brace", Some(1.0)), "stray { brace");
    assert_eq!(words(0), "zero");
    assert_eq!(words(40), "forty");
    assert_eq!(words(100), "one hundred");
    let e = AlertEngine::default();
    let a = e.test_alert("hull_half", 5).unwrap();
    assert_eq!(a.text, "TEST: Hull 50%");
    assert!(a.test && a.value == Some(0.5) && a.at_ms == 5);
    assert_eq!(a.severity, Severity::Warn);
    assert!(e.test_alert("nope", 0).is_none());
    // The engine's output is the contract shape: plain fields, severity in snake case.
    let v = serde_json::to_value(&a).unwrap();
    assert_eq!(v["severity"], json!("warn"));
    assert_eq!(v["sound"], json!("warn"));
}

#[test]
fn overrides_disable_retune_and_refuse() {
    let rules = defaults();
    let mut o = BTreeMap::new();
    o.insert(
        "boost_low".to_owned(),
        RuleOverride {
            enabled: Some(false),
            ..RuleOverride::default()
        },
    );
    o.insert(
        "hull_half".to_owned(),
        RuleOverride {
            value: Some(0.7),
            cooldown_s: Some(5.0),
            ..RuleOverride::default()
        },
    );
    let (r, w) = apply_overrides(&rules, &o);
    assert!(w.is_empty(), "{w:?}");
    let find = |id: &str| r.iter().find(|x| x.id == id).unwrap().clone();
    assert!(!find("boost_low").enabled);
    let hull = find("hull_half");
    assert_eq!(hull.cooldown_s, 5.0);
    // The default's 10 % hysteresis gap moves with the threshold.
    assert!(
        matches!(hull.trigger, Trigger::Threshold { value, rearm: Some(x), .. } if value == 0.7 && (x - 0.8).abs() < 1e-9)
    );

    // A disabled rule never fires.
    let mut e = AlertEngine::new(r.clone());
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    f.extend(ticks(2.0, 20, |_| boost(0.2)));
    assert!(run(&mut e, &f).iter().all(|(_, id)| id != "boost_low"));

    let bad = |id: &str, o: RuleOverride| {
        let mut m = BTreeMap::new();
        m.insert(id.to_owned(), o);
        let (r, w) = apply_overrides(&rules, &m);
        assert_eq!(r, rules, "a bad override changes nothing");
        assert_eq!(w.len(), 1);
        w[0].clone()
    };
    let rearm_wrong_side = RuleOverride {
        rearm: Some(0.1),
        ..RuleOverride::default()
    };
    assert!(bad("boost_low", rearm_wrong_side).contains("past the threshold"));
    let composite_value = RuleOverride {
        value: Some(3.0),
        ..RuleOverride::default()
    };
    assert!(bad("g_load", composite_value).contains("only a threshold"));
    let over_100 = RuleOverride {
        value: Some(1.5),
        ..RuleOverride::default()
    };
    assert!(bad("hull_half", over_100).contains("fraction"));
    let long_cooldown = RuleOverride {
        cooldown_s: Some(1e9),
        ..RuleOverride::default()
    };
    assert!(bad("hull_half", long_cooldown).contains("cooldown"));
    assert!(bad("no_such_rule", RuleOverride::default()).contains("no such"));
}

#[test]
fn set_rules_rebaselines_and_keeps_cooldowns() {
    let mut e = only(&["boost_low"]);
    let mut f = ticks(0.0, 20, |_| boost(0.8));
    f.extend(ticks(2.0, 2, |_| boost(0.2)));
    assert_eq!(run(&mut e, &f).len(), 1);
    run(&mut e, &ticks(2.5, 3, |_| boost(0.5)));
    // Rules changed while armed and above: the next low frame is a baseline (needs a new
    // crossing), and the cooldown from 2.0 still counts.
    let rules = e.rules().to_vec();
    e.set_rules(rules);
    assert!(run(&mut e, &ticks(3.0, 5, |_| boost(0.2))).is_empty());
    run(&mut e, &ticks(4.0, 3, |_| boost(0.5)));
    let fired = run(&mut e, &ticks(5.0, 130, |_| boost(0.2)));
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((fired[0].0 - 17.0).abs() < 0.05, "{fired:?}");
}

// ---- sc-telemetry tests/test_alerts.py, ported ------------------------------------------------
//
// The source runs its default-rule cases with settle 0 s; here the settle window is fixed
// (SETTLE_S), so each case first feeds its opening frame for 2 s and counts frames from there.

/// The default rules `ids` with cooldown and debounce 0 (sc-telemetry `_default_engine`).
fn only0(ids: &[&str]) -> AlertEngine {
    let rules: Vec<Rule> = defaults()
        .into_iter()
        .filter(|r| ids.contains(&r.id.as_str()))
        .map(|mut r| {
            r.cooldown_s = 0.0;
            r.debounce_s = 0.0;
            r
        })
        .collect();
    assert_eq!(rules.len(), ids.len());
    AlertEngine::new(rules)
}

/// `frames[0]` for 2 s, then each frame 0.1 s apart: (index into `frames`, rule) per alert.
fn steps(e: &mut AlertEngine, frames: &[Value]) -> Vec<(usize, String)> {
    let mut f = ticks(0.0, 20, |_| frames[0].clone());
    f.extend(
        frames
            .iter()
            .enumerate()
            .map(|(i, x)| (2.0 + i as f64 * 0.1, x.clone())),
    );
    run(e, &f)
        .into_iter()
        .map(|(t, id)| (((t - 2.0) * 10.0).round() as usize, id))
        .collect()
}

fn fired(v: &[(usize, &str)]) -> Vec<(usize, String)> {
    v.iter().map(|(i, s)| (*i, (*s).to_owned())).collect()
}

fn rule(v: Value) -> Rule {
    serde_json::from_value(v).expect("a valid rule")
}

/// sc-telemetry's `frame()`: a ship, engines and shields powered, the player its pilot.
fn pilot(boost: f64, name: &str) -> Value {
    json!({
        "vehicle": {"state": {
            "name": name,
            "power": {"engines": true, "shield_generators": true, "shield_emitters": true},
            "flight": {"instruments": {"boost": {"reserves": boost}}}
        }},
        "actor": {"state": {"crew_role": "ACTOR_CREW_ROLE_PILOT"}}
    })
}

fn vitals(temp: f64, rad: f64, health: f64) -> Value {
    let mut f = pilot(1.0, "SHIP_A_1");
    f["actor"]["vitals"] = json!({"health": {"current": health, "max": 100.0},
        "body_temperature": {"current": temp, "max": 100.0}});
    f["actor"]["environment"] = json!({"ambient_radiation_rate": rad});
    f
}

/// Countermeasures (`None`: the type is not listed), seat role and game state.
fn cm(decoys: Option<f64>, noise: Option<f64>, role: &str, game: Option<&str>) -> Value {
    let mut f = pilot(1.0, "SHIP_A_1");
    f["actor"]["state"]["crew_role"] = json!(role);
    if decoys.is_some() || noise.is_some() {
        let list: Vec<Value> = [("DECOY", decoys), ("NOISE", noise)]
            .iter()
            .filter_map(|(t, n)| {
                n.map(|n| json!({"type": format!("COUNTERMEASURE_TYPE_{t}"), "amount": n}))
            })
            .collect();
        f["weapons"] = json!({"countermeasures": list});
    }
    if let Some(g) = game {
        f["game"] = json!({"state": g, "menu_open": false});
    }
    f
}

const PILOT: &str = "ACTOR_CREW_ROLE_PILOT";
const IN_GAME: Option<&str> = Some("GAME_STATE_IN_GAME");

fn cm2(d: f64, n: f64) -> Value {
    cm(Some(d), Some(n), PILOT, IN_GAME)
}

#[test]
fn derived_countermeasures_by_type_and_food_drink() {
    let mut e = AlertEngine::default();
    let d = e.derive(&cm2(7.0, 0.0));
    assert_eq!((d.decoys, d.noise), (Some(7.0), Some(0.0)));
    let d = e.derive(&cm(None, Some(3.0), PILOT, IN_GAME));
    assert_eq!((d.decoys, d.noise), (None, Some(3.0))); // a type not listed has no count
    let d = e.derive(&pilot(1.0, "SHIP_A_1"));
    assert_eq!((d.decoys, d.noise), (None, None));
    let mut odd = pilot(1.0, "SHIP_A_1");
    odd["weapons"] = json!({"countermeasures": [null, {"type": 5, "amount": 1},
        {"type": "COUNTERMEASURE_TYPE_DECOY"}]});
    assert_eq!(e.derive(&odd).decoys, None);
    let food = |cur: f64, mx: f64| {
        json!({"actor": {"vitals": {"hunger": {"current": cur, "max": mx},
            "thirst": {"current": cur * 2.0, "max": mx}}}})
    };
    let d = e.derive(&food(25.0, 100.0));
    assert_eq!((d.hunger, d.thirst), (Some(0.25), Some(0.5)));
    let d = e.derive(&food(80.0, 50.0)); // clamped to full
    assert_eq!((d.hunger, d.thirst), (Some(1.0), Some(1.0)));
    let d = e.derive(&food(0.0, 0.0)); // not sent: no value
    assert_eq!((d.hunger, d.thirst), (None, None));
}

#[test]
fn composite_not_at_the_top() {
    let r = rule(
        json!({"id": "eng_off", "kind": "composite", "severity": "warn", "scope": "vehicle",
        "message": "Engines off at speed",
        "all": [{"path": "vehicle.state.flight.instruments.speed", "op": ">", "value": 50}],
        "not": {"path": "vehicle.state.power.engines", "op": "==", "value": true}}),
    );
    let f = |speed: f64, engines: bool| {
        json!({"vehicle": {"state": {"name": "X", "power": {"engines": engines},
            "flight": {"instruments": {"speed": speed}}}}})
    };
    let mut e = AlertEngine::new(vec![r]);
    let got = steps(
        &mut e,
        &[
            f(100.0, true),
            f(100.0, false),
            f(10.0, false),
            f(100.0, true),
            f(100.0, false),
        ],
    );
    assert_eq!(got, fired(&[(1, "eng_off"), (4, "eng_off")]));
    // A missing engines field: unknown, never fires.
    let mut e = AlertEngine::new(e.rules().to_vec());
    let bare =
        json!({"vehicle": {"state": {"name": "X", "flight": {"instruments": {"speed": 100.0}}}}});
    assert!(steps(&mut e, &[f(10.0, true), bare.clone(), bare]).is_empty());
}

/// sc-telemetry `test_missile_lock_minor_only_from_nominal`.
#[test]
fn default_missile_lock_minor_only_from_nominal() {
    let ann = |s: &str| {
        json!({"vehicle": {"state": {"name": "X",
            "annunciators": {"misl": format!("ANNUNCIATOR_STATE_{s}")}}}})
    };
    let go = |states: &[&str]| -> Vec<String> {
        let mut e = only0(&MISSILE_STAGES);
        let frames: Vec<Value> = states.iter().map(|s| ann(s)).collect();
        steps(&mut e, &frames)
            .into_iter()
            .map(|(_, id)| id)
            .collect()
    };
    // ON -> FLASHING is one lock.
    assert_eq!(
        go(&["NOMINAL", "MINOR_ON", "MINOR_FLASHING", "NOMINAL"]),
        ["missile_lock"]
    );
    assert_eq!(
        go(&["NOMINAL", "MINOR_ON", "MAJOR_ON", "MINOR_ON", "NOMINAL"]),
        ["missile_lock", "missile_locked"]
    );
    // Easing off MAJOR is not a new lock.
    assert_eq!(
        go(&["NOMINAL", "MAJOR_ON", "MINOR_FLASHING"]),
        ["missile_locked"]
    );
    assert_eq!(go(&["OFF", "MINOR_ON"]), ["missile_lock"]);
    // MINOR at baseline.
    assert!(go(&["MINOR_ON", "MINOR_ON"]).is_empty());
}

/// The three missile stages (lock, locked, inbound) on the lamp `misl`.
const MISSILE_STAGES: [&str; 3] = ["missile_lock", "missile_locked", "missile_incoming"];

fn misl(s: &str) -> Value {
    json!({"vehicle": {"state": {"name": "X",
        "annunciators": {"misl": format!("ANNUNCIATOR_STATE_{s}")}}}})
}

/// `(t, state)` steps after a 2 s NOMINAL baseline (the last one held 5 s), the real
/// cooldowns: (t, rule) fired.
fn missile_run(seq: &[(f64, &str)]) -> Vec<(f64, String)> {
    let mut e = only(&MISSILE_STAGES);
    let mut f = ticks(0.0, 20, |_| misl("NOMINAL"));
    // Each state holds (a frame every 0.1 s) until the next step.
    for (i, (t, s)) in seq.iter().enumerate() {
        let end = seq.get(i + 1).map_or(t + 5.0, |n| n.0);
        let n = ((end - t) * 10.0).round() as usize;
        f.extend(ticks(*t, n, |_| misl(s)));
    }
    run(&mut e, &f)
        .into_iter()
        .map(|(t, id)| ((t * 10.0).round() / 10.0, id))
        .collect()
}

fn at(v: &[(f64, &str)]) -> Vec<(f64, String)> {
    v.iter().map(|(t, s)| (*t, (*s).to_owned())).collect()
}

#[test]
fn missile_stages_escalate_once_each_in_order() {
    // 1 -> 2 -> 3: each stage once, in order.
    assert_eq!(
        missile_run(&[
            (2.0, "MINOR_ON"),
            (3.0, "MAJOR_ON"),
            (4.0, "MAJOR_FLASHING")
        ]),
        at(&[
            (2.0, "missile_lock"),
            (3.0, "missile_locked"),
            (4.0, "missile_incoming")
        ])
    );
    // The recorded order (two combat recordings): NOMINAL -> MAJOR_ON -> MAJOR_FLASHING.
    assert_eq!(
        missile_run(&[(2.0, "MAJOR_ON"), (2.6, "MAJOR_FLASHING"), (5.0, "NOMINAL")]),
        at(&[(2.0, "missile_locked"), (2.6, "missile_incoming")])
    );
    // Straight to MAJOR_FLASHING: stage 3 only.
    assert_eq!(
        missile_run(&[(2.0, "MAJOR_FLASHING")]),
        at(&[(2.0, "missile_incoming")])
    );
    // Back from fired to locked is not a new lock.
    assert_eq!(
        missile_run(&[
            (2.0, "MAJOR_ON"),
            (3.0, "MAJOR_FLASHING"),
            (4.0, "MAJOR_ON")
        ]),
        at(&[(2.0, "missile_locked"), (3.0, "missile_incoming")])
    );
}

#[test]
fn missile_stages_respect_cooldowns_and_never_hold_back_stage_3() {
    // Dropping back and locking again inside stage 2's 5 s: it waits for the cooldown and
    // fires then, as it still holds.
    assert_eq!(
        missile_run(&[(2.0, "MAJOR_ON"), (3.0, "NOMINAL"), (4.0, "MAJOR_ON")]),
        at(&[(2.0, "missile_locked"), (7.0, "missile_locked")])
    );
    // A stage 2 waiting for its cooldown never fires once the missile is in the air, and the
    // stage 3 that follows is not held back by it (its own cooldown is separate).
    assert_eq!(
        missile_run(&[
            (2.0, "MAJOR_ON"),
            (3.0, "NOMINAL"),
            (4.0, "MAJOR_ON"),
            (4.5, "MAJOR_FLASHING")
        ]),
        at(&[(2.0, "missile_locked"), (4.5, "missile_incoming")])
    );
    // Stage 1's 10 s cooldown never silences stage 2: separate rules.
    assert_eq!(
        missile_run(&[
            (2.0, "MINOR_ON"),
            (3.0, "NOMINAL"),
            (4.0, "MINOR_ON"),
            (5.0, "MAJOR_ON")
        ]),
        at(&[(2.0, "missile_lock"), (5.0, "missile_locked")])
    );
    // A second missile right after the first (flashing, steady, flashing a second later):
    // stage 3 again at once, its cooldown is 2 s.
    assert_eq!(
        missile_run(&[
            (2.0, "MAJOR_FLASHING"),
            (3.0, "MAJOR_ON"),
            (4.0, "MAJOR_FLASHING"),
            (8.0, "MAJOR_ON"),
            (13.0, "MAJOR_FLASHING")
        ]),
        at(&[
            (2.0, "missile_incoming"),
            (4.0, "missile_incoming"),
            (13.0, "missile_incoming")
        ])
    );
    // Inside the 2 s: it waits and fires once they are over, as the lamp still flashes.
    assert_eq!(
        missile_run(&[
            (2.0, "MAJOR_FLASHING"),
            (2.5, "MAJOR_ON"),
            (3.0, "MAJOR_FLASHING")
        ]),
        at(&[(2.0, "missile_incoming"), (4.0, "missile_incoming")])
    );
}

#[test]
fn transition_from_reads_the_last_value_outside_the_set() {
    let mk = |from: Option<Value>| {
        let mut v = json!({"id": "t", "kind": "transition", "severity": "warn",
            "path": "vehicle.state.annunciators.x", "to": ["B"], "message": "t"});
        if let Some(f) = from {
            v["from"] = f;
        }
        AlertEngine::new(vec![rule(v)])
    };
    let x = |s: &str| json!({"vehicle": {"state": {"name": "X", "annunciators": {"x": s}}}});
    let seq = [x("A"), x("C"), x("B"), x("A"), x("B"), x("C"), x("B")];
    // Last outside value C (not in `from`): ignored; A then B: fires.
    let mut e = mk(Some(json!(["A"])));
    assert_eq!(steps(&mut e, &seq), fired(&[(4, "t")]));
    // Without `from`, every entry into the set fires, as before.
    let mut e = mk(None);
    assert_eq!(steps(&mut e, &seq), fired(&[(2, "t"), (4, "t"), (6, "t")]));
}

#[test]
fn transition_from_round_trips_and_defaults_list_it_non_empty() {
    let r = defaults()
        .into_iter()
        .find(|r| r.id == "missile_lock")
        .expect("missile_lock is a default rule");
    assert!(!r.verified && r.enabled);
    let Trigger::Transition { to, from, .. } = &r.trigger else {
        panic!("missile_lock is a transition");
    };
    assert_eq!(to, &["MINOR_ON", "MINOR_FLASHING"]);
    assert_eq!(
        from.as_deref(),
        Some(&["NOMINAL".to_owned(), "OFF".to_owned()][..])
    );
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["from"], json!(["NOMINAL", "OFF"]));
    assert_eq!(serde_json::from_value::<Rule>(v).unwrap(), r);
    // Every default transition has a non-empty `to`, and a `from` (if any) is non-empty too.
    for r in defaults() {
        if let Trigger::Transition { to, from, .. } = &r.trigger {
            assert!(!to.is_empty(), "{}", r.id);
            assert!(from.as_ref().is_none_or(|f| !f.is_empty()), "{}", r.id);
        }
    }
}

#[test]
fn default_radiation_needs_a_real_dose_and_escalates() {
    let mut e = only0(&["radiation", "radiation_critical"]);
    let f: Vec<Value> = [0.0, 0.05, 0.29, 0.3, 0.5, 0.7, 0.25, 0.1, 0.4]
        .iter()
        .map(|r| vitals(36.5, *r, 100.0))
        .collect();
    // A trace is silent; 0.7 is the critical rule alone; the warning re-arms below 0.2.
    assert_eq!(
        steps(&mut e, &f),
        fired(&[
            (3, "radiation"),
            (5, "radiation_critical"),
            (8, "radiation")
        ])
    );
}

#[test]
fn default_body_temperature_bands_use_current_not_max() {
    let ids = [
        "body_cold",
        "body_cold_critical",
        "body_hot",
        "body_hot_critical",
    ];
    let temps = |t: &[f64]| -> Vec<Value> { t.iter().map(|x| vitals(*x, 0.0, 100.0)).collect() };
    assert!(steps(&mut only0(&ids), &temps(&[36.5, 35.4, 37.9, 38.9])).is_empty());
    assert_eq!(
        steps(&mut only0(&ids), &temps(&[36.5, 35.0, 34.0])),
        fired(&[(1, "body_cold"), (2, "body_cold_critical")])
    );
    assert_eq!(
        steps(&mut only0(&ids), &temps(&[36.5, 39.0, 40.2])),
        fired(&[(1, "body_hot"), (2, "body_hot_critical")])
    );
    // A corpse cooling is silent.
    let dead = [vitals(36.5, 0.0, 100.0), vitals(20.0, 0.0, 0.0)];
    assert!(steps(&mut only0(&ids), &dead).is_empty());
}

#[test]
fn default_countermeasures_empty_in_the_pilot_seat_only() {
    let ids = ["decoys_empty", "noise_empty"];
    let f: Vec<Value> = [
        (48.0, 20.0),
        (2.0, 20.0),
        (0.0, 20.0),
        (0.0, 0.0),
        (0.0, 0.0),
        (1.0, 0.0),
        (0.0, 0.0),
    ]
    .iter()
    .map(|(d, n)| cm2(*d, *n))
    .collect();
    // Re-armed at 1.
    assert_eq!(
        steps(&mut only0(&ids), &f),
        fired(&[(2, "decoys_empty"), (3, "noise_empty"), (6, "decoys_empty")])
    );
    // Gunner and crew seats always read 0: never "empty".
    let seats = [
        cm2(48.0, 20.0),
        cm(Some(0.0), Some(0.0), "ACTOR_CREW_ROLE_GUNNER", IN_GAME),
        cm(Some(0.0), Some(0.0), "ACTOR_CREW_ROLE_CREW", IN_GAME),
    ];
    assert!(steps(&mut only0(&ids), &seats).is_empty());
    // No countermeasures list, or the type missing from it: no value, no alert.
    let none = [
        cm(None, None, PILOT, IN_GAME),
        cm(None, None, PILOT, IN_GAME),
        cm(None, Some(20.0), PILOT, IN_GAME),
        cm(None, Some(20.0), PILOT, IN_GAME),
    ];
    assert!(steps(&mut only0(&ids), &none).is_empty());
}

#[test]
fn default_countermeasures_ignore_the_seat_entry_fill() {
    let mut e = only(&["decoys_empty", "noise_empty"]);
    // The game fills countermeasures over about 0.5 s after taking the seat (0 -> 10 -> 48).
    let mut seq = vec![(0.0, 0.0); 3];
    seq.extend([(10.0, 4.0); 2]);
    seq.extend([(48.0, 20.0); 30]);
    let f: Vec<(f64, Value)> = seq
        .iter()
        .enumerate()
        .map(|(i, (d, n))| (i as f64 * 0.1, cm2(*d, *n)))
        .collect();
    assert!(run(&mut e, &f).is_empty());
    // A one-frame 0 is held back by the 1 s debounce.
    let f: Vec<(f64, Value)> = (0..30)
        .map(|i| {
            let d = if i == 0 { 0.0 } else { 48.0 };
            (4.0 + i as f64 * 0.1, cm2(d, 20.0))
        })
        .collect();
    assert!(run(&mut e, &f).is_empty());
}

#[test]
fn default_crimestat_raised_then_high() {
    let cs = |n: Option<f64>, game: Option<&str>| {
        let mut f = cm(Some(48.0), Some(20.0), PILOT, game);
        if let Some(n) = n {
            f["actor"]["state"]["crime_stat"] = json!(n);
        }
        f
    };
    let ids = ["crimestat_raised", "crimestat_high"];
    let f: Vec<Value> = [0.0, 1.0, 2.0, 3.0, 4.0, 2.0, 0.0, 3.0]
        .iter()
        .map(|n| cs(Some(*n), IN_GAME))
        .collect();
    // 0 -> 3: the critical rule alone.
    assert_eq!(
        steps(&mut only0(&ids), &f),
        fired(&[
            (1, "crimestat_raised"),
            (3, "crimestat_high"),
            (7, "crimestat_high")
        ])
    );
    let mut e = only0(&ids);
    run(&mut e, &ticks(0.0, 20, |_| cs(Some(0.0), IN_GAME)));
    let a = e.evaluate(&cs(Some(1.0), IN_GAME), 2.0, 0);
    assert_eq!(
        (a[0].text.as_str(), a[0].severity),
        ("CrimeStat 1", Severity::Warn)
    );
    // The field absent (older schema), no game block, or a CrimeStat you had when it loaded.
    assert!(steps(&mut only0(&ids), &[cs(None, IN_GAME), cs(None, IN_GAME)]).is_empty());
    assert!(
        steps(
            &mut only0(&ids),
            &[cs(Some(0.0), None), cs(Some(3.0), None)]
        )
        .is_empty()
    );
    let loading = Some("GAME_STATE_LOADING");
    let f = [
        cs(Some(0.0), loading),
        cs(Some(3.0), loading),
        cs(Some(3.0), IN_GAME),
        cs(Some(3.0), IN_GAME),
    ];
    assert!(steps(&mut only0(&ids), &f).is_empty());
}

/// Game.debug block (unverified: no real frame has carried it yet).
fn dbg(sfps: f64, ping: f64, loss: f64, game: &str) -> Value {
    let mut f = cm2(48.0, 20.0);
    f["game"] = json!({"state": game, "menu_open": false, "debug": {"fps": 60.0,
        "network": {"ping_ms": ping, "packet_loss_percent": loss},
        "server": {"fps": sfps, "hitch_count": 0}}});
    f
}

#[test]
fn default_server_debug_rules() {
    let ids = ["server_fps_low", "ping_high", "packet_loss"];
    let g = "GAME_STATE_IN_GAME";
    let f: Vec<Value> = [30.0, 8.0, 12.0, 16.0, 9.0]
        .iter()
        .map(|s| dbg(*s, 40.0, 0.0, g))
        .collect();
    // Re-arms above 15.
    assert_eq!(
        steps(&mut only0(&ids), &f),
        fired(&[(1, "server_fps_low"), (4, "server_fps_low")])
    );
    let f: Vec<Value> = [
        (40.0, 0.0),
        (250.0, 3.0),
        (180.0, 1.5),
        (140.0, 0.5),
        (210.0, 2.0),
    ]
    .iter()
    .map(|(p, l)| dbg(30.0, *p, *l, g))
    .collect();
    assert_eq!(
        steps(&mut only0(&ids), &f),
        fired(&[
            (1, "ping_high"),
            (1, "packet_loss"),
            (4, "ping_high"),
            (4, "packet_loss")
        ])
    );
    // 0 server fps = not reported; no debug block (the cvar is off); not in game: all silent.
    let f = [
        dbg(30.0, 40.0, 0.0, g),
        dbg(0.0, 40.0, 0.0, g),
        dbg(0.0, 40.0, 0.0, g),
    ];
    assert!(steps(&mut only0(&ids), &f).is_empty());
    let f = [
        cm2(48.0, 20.0),
        cm2(48.0, 20.0),
        cm(Some(48.0), Some(20.0), PILOT, None),
    ];
    assert!(steps(&mut only0(&ids), &f).is_empty());
    let l = "GAME_STATE_LOADING";
    let f = [dbg(30.0, 40.0, 0.0, l), dbg(2.0, 900.0, 50.0, l)];
    assert!(steps(&mut only0(&ids), &f).is_empty());
    // The 5 s debounce: a short spike stays silent.
    let mut e = only(&ids);
    let pings: Vec<f64> = [
        vec![40.0; 20],
        vec![400.0; 40],
        vec![40.0; 5],
        vec![400.0; 60],
    ]
    .concat();
    let f: Vec<(f64, Value)> = pings
        .iter()
        .enumerate()
        .map(|(i, p)| (i as f64 * 0.1, dbg(30.0, *p, 0.0, g)))
        .collect();
    let got = run(&mut e, &f);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        (got[0].0 - 11.5).abs() < 1e-6 && got[0].1 == "ping_high",
        "{got:?}"
    );
}

#[test]
fn default_values_where_the_two_repos_differed() {
    let rules = defaults();
    let find = |id: &str| rules.iter().find(|r| r.id == id).unwrap();
    // Decision 11 of the port: sc-telemetry's newer values win.
    assert!(matches!(find("quantum_low").trigger,
        Trigger::Threshold { value, rearm: Some(x), .. } if value == 0.2 && x == 0.25));
    assert!(matches!(find("radiation").trigger,
        Trigger::Threshold { op: Op::Ge, value, rearm: Some(x), .. } if value == 0.3 && x == 0.2));
    assert_eq!(
        find("health_low").supersedes,
        vec!["health_half".to_owned()]
    );
}

#[test]
fn quantum_seen_is_per_vehicle() {
    let r = rule(
        json!({"id": "q", "kind": "threshold", "severity": "warn", "scope": "vehicle",
        "message": "m", "path": "vehicle.state.flight.instruments.quantum_fuel", "op": "<=",
        "value": 0.15, "rearm": 0.2, "when": {"path": "$quantum_seen", "op": "==", "value": true}}),
    );
    let fr = |q: f64, name: &str| {
        let mut f = pilot(1.0, name);
        f["vehicle"]["state"]["flight"]["instruments"]["quantum_fuel"] = json!(q);
        f
    };
    let mut e = AlertEngine::new(vec![r]);
    // Ships whose quantum fuel always reads 0 never alert.
    assert!(run(&mut e, &ticks(0.0, 25, |_| fr(0.0, "SHIP_A_1"))).is_empty());
    let got = run(
        &mut e,
        &[(3.0, fr(0.5, "SHIP_A_1")), (3.1, fr(0.1, "SHIP_A_1"))],
    );
    assert_eq!(got.len(), 1, "{got:?}");
    // A new vehicle: seen starts over.
    assert!(run(&mut e, &ticks(4.0, 30, |_| fr(0.0, "SHIP_B_2"))).is_empty());
}

#[test]
fn a_vehicle_rule_is_a_baseline_again_after_stepping_out() {
    let mut e = only0(&["boost_low"]);
    let onfoot = json!({"actor": {"state": {"locomotion": "ACTOR_LOCOMOTION_STATE_ON_FOOT"}}});
    // Back in the seat already low: a baseline, not a crossing.
    let f = [
        pilot(1.0, "SHIP_A_1"),
        onfoot.clone(),
        onfoot,
        pilot(0.1, "SHIP_A_1"),
        pilot(0.1, "SHIP_A_1"),
    ];
    assert!(steps(&mut e, &f).is_empty());
}

#[test]
fn food_drink_and_health_tiers() {
    let mut e = AlertEngine::default();
    let f = |health: f64, hunger: f64, thirst: f64, mx: f64| {
        json!({"actor": {"vitals": {"health": {"current": health, "max": 100.0},
            "hunger": {"current": hunger, "max": mx}, "thirst": {"current": thirst, "max": mx}}}})
    };
    // 60 frames 0.5 s apart: past settle and debounce.
    let go = |e: &mut AlertEngine, fr: Value, t0: f64| -> Vec<String> {
        let f: Vec<(f64, Value)> = (0..60).map(|i| (t0 + i as f64 * 0.5, fr.clone())).collect();
        run(e, &f).into_iter().map(|(_, id)| id).collect()
    };
    assert!(go(&mut e, f(100.0, 80.0, 80.0, 100.0), 0.0).is_empty());
    assert_eq!(
        go(&mut e, f(100.0, 24.0, 80.0, 100.0), 30.0),
        vec!["hunger_low"]
    );
    // The critical tier supersedes the warning.
    assert_eq!(
        go(&mut e, f(100.0, 24.0, 9.0, 100.0), 60.0),
        vec!["thirst_critical"]
    );
    assert_eq!(
        go(&mut e, f(48.0, 24.0, 9.0, 100.0), 90.0),
        vec!["health_half"]
    );
    // Dead: no food or drink callout.
    assert!(go(&mut e, f(0.0, 0.0, 0.0, 100.0), 120.0).is_empty());
    // Gauges not sent (max 0): no value.
    let mut e = AlertEngine::default();
    assert!(go(&mut e, f(100.0, 0.0, 0.0, 0.0), 0.0).is_empty());
}

#[test]
fn speech_matches_toast_and_no_health_low_at_death() {
    let mut e = AlertEngine::default();
    let ship = |b: f64| {
        json!({"vehicle": {"state": {"name": "S_1", "power": {"engines": true},
            "flight": {"instruments": {"boost": {"reserves": b}}}}}})
    };
    run(&mut e, &ticks(0.0, 20, |_| ship(1.0)));
    let a = e.evaluate(&ship(0.2), 2.0, 0);
    assert_eq!(a.len(), 1);
    assert_eq!(
        (a[0].rule.as_str(), a[0].text.as_str()),
        ("boost_low", "Boost 20%")
    );
    assert_eq!(a[0].speech.as_deref(), Some("Boost twenty percent"));
    assert_eq!(
        e.test_alert("corpse", 1).unwrap().text,
        "TEST: Corpse nearby: 3 items"
    );
    assert_eq!(
        e.test_alert("session_join", 1).unwrap().text,
        "TEST: Shard: example"
    );
    let me = |h: f64| json!({"actor": {"vitals": {"health": {"current": h}}}});
    let mut f = ticks(10.0, 20, |_| me(95.9));
    f.extend(
        [95.9, 0.0, 0.0, 100.0, 100.0, 25.0]
            .iter()
            .enumerate()
            .map(|(i, h)| (12.0 + i as f64 * 0.1, me(*h))),
    );
    let got: Vec<String> = run(&mut e, &f).into_iter().map(|(_, id)| id).collect();
    // Death (95.9 -> 0) is silent; real low health while alive fires.
    assert_eq!(got, vec!["health_low"]);
}

#[test]
fn active_now_lists_conditions_that_still_hold() {
    let mut e = AlertEngine::default();
    let f = |h: f64| json!({"actor": {"vitals": {"health": {"current": h, "max": 100.0}}}});
    for i in 0..10 {
        e.evaluate(&f(100.0), i as f64 * 0.5, 0);
    }
    assert!(e.active_now().is_empty());
    let mut fired = Vec::new();
    for i in 10..16 {
        fired.extend(
            e.evaluate(&f(20.0), i as f64 * 0.5, 0)
                .into_iter()
                .map(|a| a.rule),
        );
    }
    assert_eq!(fired, vec!["health_low"]);
    // Still low: keep showing both tiers.
    assert_eq!(e.active_now(), ["health_half", "health_low"]);
    e.evaluate(&f(90.0), 9.0, 0);
    assert!(e.active_now().is_empty()); // recovered
    e.evaluate(&f(20.0), 9.5, 0);
    assert!(!e.active_now().is_empty());
    e.evaluate(&json!(null), 10.0, 0);
    assert!(e.active_now().is_empty()); // no frame: nothing holds
    e.evaluate(&f(20.0), 10.5, 0);
    e.clear_active();
    assert!(e.active_now().is_empty()); // the stream went stale
}

fn event(kind: &str, t: f64, fields: Value) -> EventInput {
    EventInput {
        kind: kind.into(),
        t_s: Some(t),
        fields: fields.as_object().cloned().unwrap_or_default(),
    }
}

#[test]
fn event_rules_match_age_and_cooldown() {
    let rules = vec![
        rule(
            json!({"id": "arm", "kind": "event", "event": ["zone"], "match": {"armistice": false},
            "severity": "info", "message": "{detail}", "cooldown_s": 10}),
        ),
        rule(
            json!({"id": "qt", "kind": "event", "event": ["qt_arrived"], "match": {"own": true},
            "severity": "info", "message": "arrived {class}"}),
        ),
        rule(
            json!({"id": "sess", "kind": "event", "event": ["session_join", "session_shard_change"],
            "severity": "info", "message": "{detail}", "speech": null, "sound": null}),
        ),
    ];
    let mut e = AlertEngine::new(rules);
    let leave = |t: f64| {
        event(
            "zone",
            t,
            json!({"detail": "Leaving Armistice Zone - Caution", "armistice": false}),
        )
    };
    let texts = |a: Vec<Alert>| a.into_iter().map(|a| a.text).collect::<Vec<_>>();
    assert_eq!(
        texts(e.evaluate_event(&leave(100.0), 100.0, 0)),
        vec!["Leaving Armistice Zone - Caution"]
    );
    assert!(e.evaluate_event(&leave(105.0), 105.0, 0).is_empty()); // cooldown
    let enter = event(
        "zone",
        120.0,
        json!({"detail": "Entering Armistice Zone", "armistice": true}),
    );
    assert!(e.evaluate_event(&enter, 120.0, 0).is_empty());
    let other = event("qt_arrived", 100.0, json!({"own": false, "class": "X"}));
    assert!(e.evaluate_event(&other, 100.0, 0).is_empty());
    let mine = event(
        "qt_arrived",
        100.0,
        json!({"own": true, "class": "TEST_Ship"}),
    );
    assert_eq!(
        texts(e.evaluate_event(&mine, 100.0, 0)),
        vec!["arrived TEST_Ship"]
    );
    // A field the event lacks never matches.
    assert!(
        e.evaluate_event(&event("qt_arrived", 100.0, json!({})), 100.0, 0)
            .is_empty()
    );
    // Older than 30 s: a backlog.
    let old = event("session_join", 10.0, json!({"detail": "old"}));
    assert!(e.evaluate_event(&old, 100.0, 0).is_empty());
    let a = e.evaluate_event(
        &event("session_shard_change", 100.0, json!({"detail": "x 020"})),
        100.0,
        7,
    );
    assert_eq!(a.len(), 1);
    assert_eq!(
        (a[0].speech.clone(), a[0].sound.clone(), a[0].at_ms),
        (None, None, 7)
    );
    // Unknown kinds, and event rules never fire on frames.
    assert!(
        e.evaluate_event(&event("alert", 100.0, json!({})), 100.0, 0)
            .is_empty()
    );
    assert!(run(&mut e, &ticks(0.0, 30, |_| json!({"actor": {}}))).is_empty());
    assert!(e.active_now().is_empty());
    // A disabled rule is skipped.
    let mut r = e.rules().to_vec();
    r.iter_mut().for_each(|r| r.enabled = false);
    e.set_rules(r);
    assert!(e.evaluate_event(&mine, 200.0, 0).is_empty());
}

#[test]
fn corpse_burst_is_not_your_death_and_telemetry_death_events_are() {
    // sc-telemetry 2026-11-21 regression: a kill nearby streamed the victim's corpse items while
    // the player sat in their ship; the old corpse rule announced "You died".
    let mut e = AlertEngine::default();
    let corpse = e.rules().iter().find(|r| r.id == "corpse").unwrap();
    assert!(!corpse.enabled && !corpse.message.to_lowercase().contains("died"));
    let burst = event(
        "corpse_items",
        100.0,
        json!({"count": 39, "detail": "Corpse nearby: 39 items"}),
    );
    assert!(e.evaluate_event(&burst, 100.0, 0).is_empty());
    let died = e.evaluate_event(&EventInput::frame("GAME_EVENT_TYPE_ACTOR_DEAD"), 200.0, 0);
    assert_eq!(died.len(), 1);
    assert_eq!(
        (died[0].rule.as_str(), died[0].severity),
        ("you_died", Severity::Critical)
    );
    let down = e.evaluate_event(&EventInput::frame("ACTOR_DOWNED"), 300.0, 0);
    assert_eq!(
        down.iter().map(|a| a.rule.as_str()).collect::<Vec<_>>(),
        ["you_down"]
    );
    // Turned on, the corpse rule reads the count.
    let mut r = e.rules().to_vec();
    r.iter_mut()
        .filter(|r| r.id == "corpse")
        .for_each(|r| r.enabled = true);
    e.set_rules(r);
    let a = e.evaluate_event(&burst, 100.0, 0);
    assert_eq!(a[0].text, "Corpse nearby: 39 items");
}

#[test]
fn game_log_events_become_event_inputs() {
    use crate::gamelog::GameLog;
    use crate::gamelog::mock::iso;
    let t0: i64 = 1_795_000_000_000;
    let hud = |t: &str| {
        format!(
            "<{}> [Notice] <SHUDEvent_OnNotification> Added notification \"{t}: \" [3] to queue. New queue size: 1",
            iso(t0)
        )
    };
    let mut log = GameLog::new(false);
    log.fold_line(&hud("Entering Armistice Zone - Combat Prohibited"));
    log.fold_line(&hud("Leaving Armistice Zone - Caution Advised"));
    let v = log.view("game_log", true, 0);
    let evs: Vec<EventInput> = v.events.iter().map(EventInput::from_log).collect();
    assert_eq!(evs.len(), 2, "{evs:?}");
    assert_eq!(evs[0].kind, "zone");
    assert_eq!(evs[0].fields.get("armistice"), Some(&json!(true)));
    assert_eq!(evs[1].fields.get("armistice"), Some(&json!(false)));
    assert_eq!(evs[1].t_s, Some(t0 as f64 / 1000.0));
    assert!(!evs[1].fields.contains_key("seq") && !evs[1].fields.contains_key("t_ms"));
    assert_eq!(
        evs[1].fields.get("text"),
        evs[1].fields.get("detail"),
        "{evs:?}"
    );
    // The default rule fires on the leaving one only, while it is fresh.
    let mut e = AlertEngine::default();
    let now = t0 as f64 / 1000.0 + 1.0;
    assert!(e.evaluate_event(&evs[0], now, 0).is_empty());
    let a = e.evaluate_event(&evs[1], now, 0);
    assert_eq!(
        a.iter().map(|a| a.rule.as_str()).collect::<Vec<_>>(),
        ["leaving_armistice"]
    );
    let mut e = AlertEngine::default();
    assert!(e.evaluate_event(&evs[1], now + 60.0, 0).is_empty());
}

#[test]
fn contract_ready_fires_on_its_event_every_time_and_obeys_its_switch() {
    let mut e = only(&["contract_ready"]);
    let back = |t: f64, stage: &str, text: &str| {
        event(
            "contract_ready",
            t,
            json!({"detail": "Mock Courier Run", "stage": stage, "text": text}),
        )
    };
    let a = e.evaluate_event(&back(100.0, "up", "is back"), 100.0, 7);
    let [a] = a.as_slice() else { panic!("{a:?}") };
    assert_eq!(a.text, "Contract is back: Mock Courier Run");
    assert_eq!(
        (a.severity, a.sound.as_deref()),
        (Severity::Info, Some("info"))
    );
    // Cooldown 0: the tracker reports each stage once, the rule never holds one back.
    let b = e.evaluate_event(&back(100.0, "maybe", "may be back (estimate)"), 100.0, 7);
    assert_eq!(
        b[0].text,
        "Contract may be back (estimate): Mock Courier Run"
    );
    // Switched off by the user: nothing.
    let mut o = BTreeMap::new();
    o.insert(
        "contract_ready".to_owned(),
        RuleOverride {
            enabled: Some(false),
            ..RuleOverride::default()
        },
    );
    let (rules, w) = apply_overrides(&defaults(), &o);
    assert!(w.is_empty(), "{w:?}");
    let mut off = AlertEngine::new(rules);
    assert!(
        off.evaluate_event(&back(100.0, "up", "is back"), 100.0, 7)
            .is_empty()
    );
}

#[test]
fn refinery_done_toasts_the_station_from_a_game_log_notice() {
    use crate::gamelog::GameLog;
    use crate::gamelog::mock::iso;
    let t0: i64 = 1_795_000_000_000;
    let mut log = GameLog::new(false);
    log.fold_line(&format!(
        "<{}> [Notice] <SHUDEvent_OnNotification> Added notification \"A Refinery Work Order has been Completed at Mock Station Two: \" [3] to queue. New queue size: 1",
        iso(t0)
    ));
    let v = log.view("game_log", true, 0);
    let [ev] = v.events.as_slice() else {
        panic!("{:?}", v.events)
    };
    let input = EventInput::from_log(ev);
    assert_eq!(input.kind, "refinery_done");
    assert_eq!(input.fields.get("count"), Some(&json!(1)));
    assert_eq!(
        input.fields.get("station"),
        Some(&json!("Mock Station Two"))
    );
    let now = t0 as f64 / 1000.0 + 1.0;
    let mut e = only(&["refinery_done"]);
    let a = e.evaluate_event(&input, now, 7);
    let [a] = a.as_slice() else { panic!("{a:?}") };
    assert_eq!(a.text, "Refinery work order ready at Mock Station Two");
    assert_eq!(a.speech.as_deref(), Some("Refinery order ready"));
    assert_eq!(
        (a.severity, a.sound.as_deref()),
        (Severity::Info, Some("info"))
    );
    // Cooldown 0: orders ready at several stations arrive together at login, each toasts.
    let mut other = input.clone();
    other.fields.insert(
        "detail".into(),
        json!("Refinery work order ready at Mock Station Three"),
    );
    other
        .fields
        .insert("station".into(), json!("Mock Station Three"));
    let b = e.evaluate_event(&other, now, 7);
    let [b] = b.as_slice() else { panic!("{b:?}") };
    assert_eq!(b.text, "Refinery work order ready at Mock Station Three");
    // On by default; a notice read from an old log fires nothing.
    assert!(
        defaults()
            .iter()
            .any(|r| r.id == "refinery_done" && r.enabled && r.cooldown_s == 0.0)
    );
    let mut e = only(&["refinery_done"]);
    assert!(e.evaluate_event(&input, now + 60.0, 7).is_empty());
    // Switched off by the user: nothing.
    let mut o = BTreeMap::new();
    o.insert(
        "refinery_done".to_owned(),
        RuleOverride {
            enabled: Some(false),
            ..RuleOverride::default()
        },
    );
    let (rules, w) = apply_overrides(&defaults(), &o);
    assert!(w.is_empty(), "{w:?}");
    assert!(
        AlertEngine::new(rules)
            .evaluate_event(&input, now, 7)
            .is_empty()
    );
}

/// Every Game.log event kind sounds once at most: through its alert rule when one watches it,
/// else through its own event sound (docs/plans/specs/alert-sounds.md).
#[test]
fn event_sound_kinds_are_every_unwatched_log_event() {
    use crate::gamelog::EventKind as K;
    // Exhaustive: a new kind fails to compile here until it is sorted in.
    let all = [
        K::LogStarted,
        K::SessionJoin,
        K::SessionShardChange,
        K::SessionLeave,
        K::SessionSystem,
        K::SessionQueue,
        K::SessionHubDown,
        K::SessionHubUp,
        K::SessionDisconnect,
        K::SessionDropped,
        K::NearbyShip,
        K::QtRoute,
        K::QtArrived,
        K::Zone,
        K::VehicleReleased,
        K::VehicleDestroyed,
        K::CorpseItems,
        K::Spawned,
        K::Respawned,
        K::RefineryDone,
        K::Injury,
    ];
    match all[0] {
        K::LogStarted
        | K::SessionJoin
        | K::SessionShardChange
        | K::SessionLeave
        | K::SessionSystem
        | K::SessionQueue
        | K::SessionHubDown
        | K::SessionHubUp
        | K::SessionDisconnect
        | K::SessionDropped
        | K::NearbyShip
        | K::QtRoute
        | K::QtArrived
        | K::Zone
        | K::VehicleReleased
        | K::VehicleDestroyed
        | K::CorpseItems
        | K::Spawned
        | K::Respawned
        | K::RefineryDone
        | K::Injury => {}
    }
    let watched: HashSet<String> = defaults()
        .iter()
        .filter_map(|r| match &r.trigger {
            Trigger::Event { event, .. } => Some(event.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    let mut unwatched: Vec<String> = all
        .iter()
        .map(|k| {
            serde_json::to_value(k)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        })
        .filter(|k| !watched.contains(k))
        .collect();
    // And what the log tells without an event kind of its own: marks and the user's watches.
    unwatched.extend(
        crate::gamelog::marks::Mark::ALL
            .into_iter()
            .map(|m| m.key().to_owned())
            .filter(|k| EVENT_SOUND_KINDS.contains(&k.as_str())),
    );
    unwatched.extend((1..=8).map(|n| format!("watch{n}")));
    unwatched.sort();
    unwatched.dedup();
    let mut kinds: Vec<String> = EVENT_SOUND_KINDS.iter().map(|k| (*k).to_owned()).collect();
    kinds.sort();
    assert_eq!(kinds, unwatched);
    assert!(
        watched.contains("refinery_done"),
        "refinery sounds as its rule"
    );
    let a = event_sound("qt_route", &"x".repeat(500), 5, false);
    assert!(a.sound_only && a.plan.is_none() && a.text.chars().count() == TEXT_MAX);
    assert_eq!(a.rule, "event:qt_route");
}

/// Every bundled voice pack line is for a default rule that speaks (docs/plans/specs/alert-sounds.md
/// "Voice packs"): a line for a renamed or removed rule would never play.
#[test]
fn voice_pack_lines_name_rules_that_speak() {
    let rules = defaults();
    for p in starorg_core::telemetry::voice::packs() {
        for id in p.lines.keys() {
            let r = rules.iter().find(|r| &r.id == id);
            assert!(
                r.is_some_and(|r| r.speech.is_some()),
                "{}/{id}.ogg: no default rule with a callout",
                p.id
            );
        }
    }
}

/// A ship with a quantum drive (quantum fuel reads) in `mode` at `alt` metres.
fn climbing(mode: &str, alt: f64) -> Value {
    json!({"vehicle": {"state": {
        "name": "Test Ship",
        "master_mode": {"mode": format!("VEHICLE_MASTER_MODE_{mode}")},
        "flight": {"instruments": {"altitude": alt, "radar_altitude": alt, "quantum_fuel": 0.8}}
    }}})
}

/// Feed `(t, frame)` pairs with the floor `floor(t)` set before each, as the app does.
fn run_floor(
    e: &mut AlertEngine,
    frames: &[(f64, Value)],
    floor: impl Fn(f64) -> Option<(f64, &'static str)>,
) -> Vec<f64> {
    let mut out = Vec::new();
    for (t, f) in frames {
        e.set_qt_floor(floor(*t));
        out.extend(e.evaluate(f, *t, (*t * 1000.0) as u64).iter().map(|_| *t));
    }
    out
}

#[test]
fn qt_available_chimes_once_when_climbing_past_the_floor_in_nav() {
    let mut e = only(&["qt_available"]);
    e.set_qt_floor(Some((3000.0, "mock1")));
    // Below the floor, settle, then climb through it: one alert.
    let mut f = ticks(0.0, 30, |_| climbing("NAVIGATION", 1000.0));
    f.extend(ticks(3.0, 40, |t| {
        climbing("NAVIGATION", 1000.0 + (t - 3.0) * 1000.0)
    }));
    // Hover just around the floor: within the re-arm depth, no repeat.
    f.extend(ticks(7.0, 40, |t| {
        climbing(
            "NAVIGATION",
            3000.0
                + if (t * 10.0) as i64 % 2 == 0 {
                    100.0
                } else {
                    -200.0
                },
        )
    }));
    let fired = run(&mut e, &f);
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((5.0..6.5).contains(&fired[0].0), "{fired:?}");
}

#[test]
fn qt_available_stays_quiet_in_scm_without_a_floor_and_without_a_quantum_drive() {
    let mut e = only(&["qt_available"]);
    e.set_qt_floor(Some((3000.0, "mock1")));
    let mut f = ticks(0.0, 30, |_| climbing("SCM", 1000.0));
    f.extend(ticks(3.0, 40, |t| {
        climbing("SCM", 1000.0 + (t - 3.0) * 1000.0)
    }));
    assert!(run(&mut e, &f).is_empty(), "SCM");
    // Switching to NAV above the floor is a baseline, not a crossing.
    assert!(run(&mut e, &ticks(7.0, 20, |_| climbing("NAVIGATION", 5000.0))).is_empty());

    let mut e = only(&["qt_available"]);
    let mut f = ticks(0.0, 30, |_| climbing("NAVIGATION", 1000.0));
    f.extend(ticks(3.0, 40, |t| {
        climbing("NAVIGATION", 1000.0 + (t - 3.0) * 1000.0)
    }));
    assert!(
        run(&mut e, &f).is_empty(),
        "no floor: no body or no game data"
    );

    // No quantum fuel ever read on this vehicle: no drive, no chime.
    let mut e = only(&["qt_available"]);
    e.set_qt_floor(Some((3000.0, "mock1")));
    let no_drive = |alt: f64| {
        let mut v = climbing("NAVIGATION", alt);
        v["vehicle"]["state"]["flight"]["instruments"]["quantum_fuel"] = json!(0);
        v
    };
    let mut f = ticks(0.0, 30, |_| no_drive(1000.0));
    f.extend(ticks(3.0, 40, |t| no_drive(1000.0 + (t - 3.0) * 1000.0)));
    assert!(run(&mut e, &f).is_empty(), "no quantum drive");
}

#[test]
fn qt_available_rearms_after_dropping_well_below() {
    let mut e = only(&["qt_available"]);
    e.set_qt_floor(Some((2000.0, "mock1")));
    let mut f = ticks(0.0, 30, |_| climbing("NAVIGATION", 500.0));
    f.extend(ticks(3.0, 20, |_| climbing("NAVIGATION", 2500.0)));
    // Down 1 km (frames keep coming), back up after the 300 s cooldown.
    f.extend(ticks(5.0, 3050, |_| climbing("NAVIGATION", 1000.0)));
    f.extend(ticks(310.0, 20, |_| climbing("NAVIGATION", 2500.0)));
    let fired = run(&mut e, &f);
    assert_eq!(fired.len(), 2, "{fired:?}");
}

#[test]
fn qt_available_rearms_deeper_under_a_high_floor() {
    // A 6 km floor: the re-arm point is 15 % (900 m) below it, not 250 m.
    let mut e = only(&["qt_available"]);
    e.set_qt_floor(Some((6000.0, "mock1")));
    let mut f = ticks(0.0, 30, |_| climbing("NAVIGATION", 4000.0));
    f.extend(ticks(3.0, 20, |_| climbing("NAVIGATION", 6100.0))); // fires
    // Low flight around the floor, 600 m under it and back, for well over the cooldown.
    f.extend(ticks(5.0, 4000, |t| {
        climbing(
            "NAVIGATION",
            if (t as i64 / 20) % 2 == 0 {
                5400.0
            } else {
                6100.0
            },
        )
    }));
    assert_eq!(
        run(&mut e, &f).len(),
        1,
        "600 m under a 6 km floor does not re-arm"
    );
    // 1 km under it does.
    let mut g = ticks(405.0, 30, |_| climbing("NAVIGATION", 5000.0));
    g.extend(ticks(408.0, 20, |_| climbing("NAVIGATION", 6100.0)));
    assert_eq!(run(&mut e, &g).len(), 1);
}

#[test]
fn qt_available_is_silent_when_the_floor_arrives_or_the_body_changes() {
    // Armed below one body's floor, then no body known while climbing away, then another
    // body's floor arrives with the ship above it: no late chime.
    let mut e = only(&["qt_available"]);
    let mut f = ticks(0.0, 50, |_| climbing("NAVIGATION", 1000.0));
    f.extend(ticks(5.0, 100, |t| {
        climbing("NAVIGATION", 1000.0 + (t - 5.0) * 500.0)
    }));
    let fired = run_floor(&mut e, &f, |t| {
        if t < 5.0 {
            Some((3000.0, "mock1"))
        } else if t < 13.0 {
            None
        } else {
            Some((2000.0, "mock2"))
        }
    });
    assert!(fired.is_empty(), "late floor at another body: {fired:?}");

    // Level flight at 4 km from a body with a 6 km floor onto one with a 2 km floor: the
    // margin jumps from below to above without a climb.
    let mut e = only(&["qt_available"]);
    let f = ticks(0.0, 100, |_| climbing("NAVIGATION", 4000.0));
    let fired = run_floor(&mut e, &f, |t| {
        Some(if t < 5.0 {
            (6000.0, "mock1")
        } else {
            (2000.0, "mock2")
        })
    });
    assert!(fired.is_empty(), "body change: {fired:?}");

    // The same body's floor kept: a real climb still chimes.
    let mut e = only(&["qt_available"]);
    let mut f = ticks(0.0, 50, |_| climbing("NAVIGATION", 1000.0));
    f.extend(ticks(5.0, 50, |_| climbing("NAVIGATION", 4000.0)));
    assert_eq!(run_floor(&mut e, &f, |_| Some((3000.0, "mock1"))).len(), 1);
}

#[test]
fn qt_available_survives_frames_without_a_body_through_the_hold() {
    use crate::frames::{Frame, Snapshot};
    use crate::qtfloor::{QtFloors, QtHold};
    let floors = QtFloors::from_game_bodies(&json!({"quantumMinimumAltitude": 2000,
        "bodies": [{"name": "Mock Prime", "starmapRecord": "StarMapObject.Mock1"}]}))
    .unwrap();
    // Every 10th frame carries no location block.
    let frames: Vec<(f64, Value)> = ticks(0.0, 30, |_| climbing("NAVIGATION", 1000.0))
        .into_iter()
        .chain(ticks(3.0, 60, |t| {
            climbing("NAVIGATION", 1000.0 + (t - 3.0) * 1000.0)
        }))
        .enumerate()
        .map(|(i, (t, mut v))| {
            if i % 10 != 9 {
                v["actor"] = json!({"state": {"location": {"hierarchy": [
                    {"id": "Mock1", "display_name": "Mock Prime"}]}}});
            }
            (t, v)
        })
        .collect();
    let feed = |hold: bool| {
        let mut e = only(&["qt_available"]);
        let mut h = QtHold::default();
        let mut fired = 0;
        for (t, raw) in &frames {
            let f = Frame {
                seq: 0,
                received_ms: (*t * 1000.0) as u64,
                snapshot: Snapshot::from_json(raw),
                raw: raw.clone(),
                qt_floor: None,
                qt_no_data: false,
                guns: Vec::new(),
            };
            let q = if hold {
                h.floor(Some(&floors), &f)
            } else {
                floors.floor_of(raw)
            };
            e.set_qt_floor(q.as_ref().map(|q| (q.floor_m, q.id.as_str())));
            fired += e.evaluate(raw, *t, 0).len();
        }
        fired
    };
    assert_eq!(
        feed(false),
        0,
        "per-frame floors: a gap every second kills the debounce"
    );
    assert_eq!(feed(true), 1, "held floors: one chime");
}

/// A piloted spaceship at `height` m over the ground, moving at `vsi` m/s up.
fn sinking(height: f64, vsi: f64) -> Value {
    json!({
        "actor": {"state": {"crew_role": "ACTOR_CREW_ROLE_PILOT"}},
        "vehicle": {"state": {
            "name": "Test Ship",
            "type": "VEHICLE_TYPE_SPACESHIP",
            "quantum_travel": {"state": "QUANTUM_TRAVEL_STATE_IDLE"},
            "flight": {
                "instruments": {"radar_altitude": height, "vertical_speed_indicator": vsi},
                "state": {"gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED", "is_landed": false}
            }
        }}
    })
}

/// Level for 3 s, then sinking at `sink` from `from` m down to 20 m, each frame through `edit`.
fn dive(from: f64, sink: f64, edit: impl Fn(&mut Value)) -> Vec<(f64, Value)> {
    let mut f = ticks(0.0, 30, |_| sinking(from, 0.0));
    let n = ((from - 20.0) / sink * 10.0) as usize;
    f.extend(ticks(3.0, n, |t| sinking(from - (t - 3.0) * sink, -sink)));
    for (_, x) in &mut f {
        edit(x);
    }
    f
}

fn put(v: &mut Value, pointer: &str, x: Value) {
    *v.pointer_mut(pointer).expect("a path of the frame") = x;
}

#[test]
fn time_to_ground_is_height_over_sink_rate() {
    let ttg = |h, v| time_to_ground(&sinking(h, v)["vehicle"]["state"]);
    assert_eq!(ttg(400.0, -100.0), Some(4.0));
    // Level, climbing, sinking slowly, under the ground: not heading for it.
    for (h, v) in [(400.0, 0.0), (10.0, 60.0), (10.0, -19.9), (-3.0, -50.0)] {
        assert_eq!(ttg(h, v), Some(TTG_MAX_S), "{h} {v}");
    }
    assert_eq!(ttg(1e9, -20.0), Some(TTG_MAX_S));
    // No body below (the game's no-value marker), or no reading: none.
    assert_eq!(ttg(3.402_823_5e38, -100.0), None);
    assert_eq!(
        time_to_ground(&json!({"flight": {"instruments": {}}})),
        None
    );
    let mut jump = sinking(400.0, -100.0)["vehicle"]["state"].clone();
    put(
        &mut jump,
        "/quantum_travel/state",
        json!("QUANTUM_TRAVEL_STATE_TRAVELING"),
    );
    assert_eq!(time_to_ground(&jump), Some(TTG_MAX_S));
}

#[test]
fn pull_up_fires_once_about_four_seconds_from_the_ground() {
    let mut e = only(&["pull_up"]);
    // 100 m/s from 1000 m: 4 s to go at t = 9, plus the debounce.
    let fired = run(&mut e, &dive(1000.0, 100.0, |_| {}));
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert!((9.2..9.6).contains(&fired[0].0), "{fired:?}");
}

#[test]
fn pull_up_stays_quiet_where_it_would_be_a_false_alarm() {
    const GEAR: &str = "/vehicle/state/flight/state/gear";
    type Edit = Box<dyn Fn(&mut Value)>;
    let set = |p: &'static str, x: Value| -> Edit { Box::new(move |f| put(f, p, x.clone())) };
    let cases: Vec<(&str, f64, Edit)> = vec![
        ("a slow approach", 15.0, Box::new(|_| {})),
        (
            "landing: gear down",
            60.0,
            set(GEAR, json!("VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED")),
        ),
        (
            "gear on its way",
            60.0,
            set(GEAR, json!("VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYING")),
        ),
        (
            "landed (a lift going down)",
            60.0,
            set("/vehicle/state/flight/state/is_landed", json!(true)),
        ),
        (
            "quantum travel",
            60.0,
            set(
                "/vehicle/state/quantum_travel/state",
                json!("QUANTUM_TRAVEL_STATE_TRAVELING"),
            ),
        ),
        (
            "a ground vehicle",
            60.0,
            set("/vehicle/state/type", json!("VEHICLE_TYPE_GROUND")),
        ),
        (
            "a passenger",
            60.0,
            set("/actor/state/crew_role", json!("ACTOR_CREW_ROLE_CREW")),
        ),
        (
            "on foot",
            60.0,
            Box::new(|f| {
                f.as_object_mut().unwrap().remove("vehicle");
            }),
        ),
    ];
    for (what, sink, edit) in cases {
        let fired = run(&mut only(&["pull_up"]), &dive(1000.0, sink, edit));
        assert!(fired.is_empty(), "{what}: {fired:?}");
    }
    // One reading over a rock: under the debounce.
    let mut f = ticks(0.0, 30, |_| sinking(1000.0, -30.0));
    f.extend(ticks(3.0, 2, |_| sinking(60.0, -30.0)));
    f.extend(ticks(3.2, 20, |_| sinking(900.0, -30.0)));
    assert!(run(&mut only(&["pull_up"]), &f).is_empty());
}

#[test]
fn pull_up_fires_again_on_the_next_dive() {
    let mut e = only(&["pull_up"]);
    let first = dive(1000.0, 100.0, |_| {});
    let end = first.last().unwrap().0;
    let mut f = first;
    // Pulled out and climbing, then down again.
    f.extend(ticks(end + 0.1, 30, |_| sinking(300.0, 40.0)));
    f.extend(
        dive(1000.0, 100.0, |_| {})
            .into_iter()
            .map(|(t, x)| (t + end + 3.2, x)),
    );
    assert_eq!(run(&mut e, &f).len(), 2);
}

#[test]
fn the_heart_rate_warns_once_and_rearms_well_below() {
    // Off by default; on when the user wants it.
    let mut rules: Vec<Rule> = defaults();
    rules.retain(|r| r.id == "heart_rate_high");
    assert!(!rules[0].enabled);
    rules[0].enabled = true;
    let mut e = AlertEngine::new(rules);
    let pulse = |bpm: f64, seat: bool| {
        let mut f = json!({"actor": {"vitals": {"heart_rate": bpm, "health": {"current": 100.0}}}});
        if seat {
            f["vehicle"] = json!({"state": {"name": "Test Ship"}});
        }
        f
    };
    let mut f = ticks(0.0, 30, |_| pulse(80.0, false));
    f.extend(ticks(3.0, 60, |_| pulse(160.0, false)));
    // 140 is not back to normal: no second alert however long.
    f.extend(ticks(9.0, 1300, |_| pulse(140.0, false)));
    f.extend(ticks(139.0, 60, |_| pulse(160.0, false)));
    f.extend(ticks(145.0, 60, |_| pulse(80.0, true)));
    f.extend(ticks(151.0, 60, |_| pulse(160.0, true)));
    let at: Vec<f64> = run(&mut e, &f).iter().map(|x| x.0).collect();
    assert_eq!(at.len(), 2, "{at:?}");
    assert!(
        (5.9..6.3).contains(&at[0]) && (153.9..154.3).contains(&at[1]),
        "{at:?}"
    );
}

#[test]
fn the_team_rules_are_a_list_of_their_own() {
    let team = team_rules();
    let ids: Vec<&str> = team.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["team_down", "team_dead", "team_help"]);
    for r in &team {
        assert!(is_team_rule(&r.id) && !r.verified && r.enabled);
        assert_eq!(r.cooldown_s, 10.0);
        // Fixed words: nothing an event could fill in.
        assert!(!r.message.contains('{') && !r.speech.as_deref().unwrap_or("").contains('{'));
        assert_eq!(
            apply_override(r, &RuleOverride::default()).as_ref(),
            Ok(r),
            "{}",
            r.id
        );
    }
    // In no list another reader walks.
    assert!(defaults().iter().all(|r| !is_team_rule(&r.id)));
    assert!(ids.iter().all(|id| !EVENT_SOUND_KINDS.contains(id)));
    let mut e = AlertEngine::new(team);
    let mut fired = |kind, now| {
        e.evaluate_event(&EventInput::team(kind), now, 1)
            .into_iter()
            .map(|a| (a.text, a.sound))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        fired("team_down", 100.0),
        [("Teammate down".to_string(), Some("critical".to_string()))]
    );
    assert!(fired("team_down", 105.0).is_empty(), "cooldown");
    assert_eq!(
        fired("team_dead", 105.0),
        [("Teammate dead".to_string(), None)]
    );
    assert_eq!(
        fired("team_help", 105.0),
        [(
            "A teammate needs help".to_string(),
            Some("warn".to_string())
        )]
    );
}

#[test]
fn an_injury_notice_fires_its_severity_rule_with_the_part() {
    use crate::gamelog::GameLog;
    use crate::gamelog::mock::iso;
    let t0: i64 = 1_795_000_000_000;
    let mut log = GameLog::new(false);
    let line = |t: i64, text: &str| {
        format!(
            "<{}> [Notice] <SHUDEvent_OnNotification> Added notification \"{text}\" [26] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]",
            iso(t)
        )
    };
    log.fold_line(&line(
        t0,
        "Severe Injury Detected - Left arm - Tier 1 Treatment Required : ",
    ));
    log.fold_line(&line(
        t0 + 10,
        "Moderate Injury Detected - Right leg - Tier 2 Treatment Required : ",
    ));
    log.fold_line(&line(
        t0 + 20,
        "Minor Injury Detected - Head - Tier 3 Treatment Required : ",
    ));
    let v = log.view("game_log", true, 0);
    let [sev, moderate, minor] = v.events.as_slice() else {
        panic!("{:?}", v.events)
    };
    let input = EventInput::from_log(sev);
    assert_eq!(input.kind, "injury");
    assert_eq!(input.fields.get("severity"), Some(&json!("severe")));
    assert_eq!(input.fields.get("part"), Some(&json!("left_arm")));
    assert_eq!(input.fields.get("tier"), Some(&json!(1)));
    let now = t0 as f64 / 1000.0 + 1.0;
    let mut e = AlertEngine::new(defaults());
    let a = e.evaluate_event(&input, now, 7);
    let [a] = a.as_slice() else { panic!("{a:?}") };
    assert_eq!(a.rule, "injury_severe");
    assert_eq!(a.text, "Severe injury: left arm. Tier 1 treatment");
    assert_eq!(a.speech.as_deref(), Some("Severe injury, left arm"));
    assert_eq!(
        (a.severity, a.sound.as_deref()),
        (Severity::Critical, Some("critical"))
    );
    let a = e.evaluate_event(&EventInput::from_log(moderate), now, 7);
    let [a] = a.as_slice() else { panic!("{a:?}") };
    assert_eq!(a.rule, "injury_moderate");
    assert_eq!(a.severity, Severity::Warn);
    assert_eq!(a.text, "Moderate injury: right leg. Tier 2 treatment");
    // Minor is off by default; switched on, it fires.
    let minor = EventInput::from_log(minor);
    assert!(e.evaluate_event(&minor, now, 7).is_empty());
    let mut o = BTreeMap::new();
    o.insert(
        "injury_minor".to_owned(),
        RuleOverride {
            enabled: Some(true),
            ..RuleOverride::default()
        },
    );
    let (rules, w) = apply_overrides(&defaults(), &o);
    assert!(w.is_empty(), "{w:?}");
    let a = AlertEngine::new(rules).evaluate_event(&minor, now, 7);
    let [a] = a.as_slice() else { panic!("{a:?}") };
    assert_eq!(
        (a.rule.as_str(), a.severity),
        ("injury_minor", Severity::Info)
    );
    // A notice read from an old log fires nothing.
    let mut e = AlertEngine::new(defaults());
    assert!(e.evaluate_event(&input, now + 60.0, 7).is_empty());
}
