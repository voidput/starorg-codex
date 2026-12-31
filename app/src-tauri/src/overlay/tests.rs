//! Stream overlay tests (docs/plans/specs/obs-overlay.md, "Tests"): canaries over every
//! projection and every switch combination, the allowlist shape, the URL grammar, ports, and
//! the real server on loopback (headers, guard, served files, methods, caps, events, rate,
//! sample data, the Notifications gate). Synthetic values only.

use super::project::*;
use super::views::*;
use super::*;
use crate::lan::assets::MemoryAssets;
use serde_json::json;
use starorg_telemetry::alerts::Alert;
use starorg_telemetry::frames::{
    ActorInfo, Lamp, LampLevel, Place, Quantum, QuantumState, Ship, Snapshot, Vitals,
};
use starorg_telemetry::gamelog::GameLog;
use starorg_telemetry::gamelog::missions::{ActiveMission, MissionLimitBasis, MissionsState};
use std::io::{Read, Write};
use std::net::TcpStream;

// ---------------------------------------------------------------------------------------
// Canaries
// ---------------------------------------------------------------------------------------

const HANDLE: &str = "CanaryHandleQx";
const BALANCE: &str = "987654321";
const SHARD: &str = "CANARYSHARD";
const PLACE: &str = "Canaryville";
const GIVER: &str = "CanaryGiverCorp";
const PLAYER_TITLE: &str = "CanaryPlayerJob";
/// Another player's handle written into their own contract's objective.
const OTHER_HANDLE: &str = "CanaryOtherPlayerZz";
const SHIP_NAME: &str = "CanaryBoat";
const PASSPHRASE: &str = "canary-passphrase-77";
const USER_CFG: &str = "C:/Canary/StarCitizen/LIVE/USER.cfg";
const SEAT: &str = "CanarySeat_1234567";
const VICTIM: &str = "CanaryVictimVw";
const ALERT_TEXT: &str = "CanaryAlertFreeText";
const CRIME: u32 = 47;

fn snapshot() -> Snapshot {
    Snapshot {
        vitals: Vitals {
            health: Some(80.0),
            oxygen: Some(0.9),
            ..Vitals::default()
        },
        ship: Some(Ship {
            name: Some(format!("{SHIP_NAME}_1234567")),
            class_name: Some("ANVL_Arrow".into()),
            speed: Some(212.4),
            hydrogen_fuel: Some(0.5),
            quantum_fuel: Some(0.75),
            hull: Some(0.9),
            shield: Some(0.6),
            g: Some(2.34),
            shield_faces: vec![0.987, 0.5, 0.25, 0.0],
            lamps: ["pwr", "shld", "radr", "hit"]
                .map(|k| Lamp {
                    key: k.into(),
                    level: if k == "shld" {
                        LampLevel::Minor
                    } else {
                        LampLevel::Nominal
                    },
                    flashing: false,
                })
                .to_vec(),
            quantum: Some(Quantum {
                state: QuantumState::Traveling,
                spool: 1.0,
                calibration: 1.0,
                destination: Some(format!("{PLACE} Station")),
                eta_s: Some(95),
                distance_m: Some(1.0e6),
            }),
            ..Ship::default()
        }),
        actor: ActorInfo {
            seat: Some(SEAT.into()),
            operator_mode: Some("flight".into()),
            locomotion: Some("seated".into()),
            crime_stat: Some(CRIME),
        },
        place: Some(Place {
            path: vec!["Stanton".into(), PLACE.into()],
            name: Some(PLACE.into()),
            jurisdiction: None,
            armistice: None,
        }),
        perf: None,
    }
}

fn mission(known: bool) -> MissionIn {
    MissionIn {
        title: Some(if known {
            format!("Deliver to {PLACE}")
        } else {
            PLAYER_TITLE.into()
        }),
        objective: Some(if known {
            format!("Go to {PLACE} and wait")
        } else {
            format!("Escort {OTHER_HANDLE} to {PLACE} and wait")
        }),
        done: Some(2),
        total: Some(5),
        ends_at_ms: Some(1_900_000_000_000),
        known,
        blueprint_count: Some(3),
        reward_auec: Some(12_500),
    }
}

fn session() -> SessionIn {
    SessionIn {
        played_s: Some(3600.4),
        deaths: Some(2),
        ships_lost: Some(1),
        missions_done: Some(3),
        missions_accepted: Some(4),
        kills: None,
        earned: Some(55_000),
        net: Some(-1_200),
        partial: false,
        shard: Some(SHARD.into()),
        shard_count: Some(2),
        handle: Some(HANDLE.into()),
    }
}

fn hub_alert(rule: &str, sev: Severity, value: Option<f64>) -> HubAlert {
    HubAlert {
        id: 7,
        rule: rule.into(),
        severity: sev,
        text: format!("{ALERT_TEXT} {PLACE} {HANDLE} {SHARD}"),
        speech: Some(ALERT_TEXT.into()),
        sound: Some("warn".into()),
        t: 1.0,
        value,
        test: false,
        boot: "b".into(),
        supersedes: vec![],
        plan: None,
    }
}

fn places() -> Vec<String> {
    vec![PLACE.into(), "Stanton".into()]
}

/// Everything one overlay with privacy `p` would serve for the canary inputs.
fn served(p: &Privacy, places: Option<&[String]>) -> String {
    let all = AlertFilter {
        min_severity: MinSeverity::Info,
        ship: true,
        combat: true,
        mission: true,
        session: true,
    };
    let mut out = String::new();
    out.push_str(&overlay_frame(&snapshot(), Some("pilot"), Some("Arrow"), p, false).to_string());
    for known in [true, false] {
        out.push_str(&overlay_mission(Some(&mission(known)), p, places).to_string());
    }
    out.push_str(&overlay_session(&session(), p).to_string());
    for rule in alert_text::TABLE.iter().map(|(id, _)| *id) {
        if let Some(a) = overlay_alert(&hub_alert(rule, Severity::Critical, Some(0.42)), &all, p) {
            out.push_str(&a.to_string());
        }
    }
    out
}

const NEVER: [&str; 7] = [
    BALANCE, PASSPHRASE, USER_CFG, SEAT, VICTIM, ALERT_TEXT, GIVER,
];

#[test]
fn every_switch_combination_serves_no_never_canary_and_only_its_own() {
    for bits in 0..=255u8 {
        let p = Privacy::from_bits(bits);
        for list in [Some(places()), None] {
            let s = served(&p, list.as_deref());
            for c in NEVER {
                assert!(!s.contains(c), "{c} served with {p:?}");
            }
            let has = |c: &str| s.contains(c);
            // The bar's place and QT destination follow Location; mission text too with a
            // place list, and fails closed without one.
            assert_eq!(
                has(PLACE),
                p.location,
                "place with {p:?} list {}",
                list.is_some()
            );
            // The maker id follows the Accent setting, never a privacy switch.
            assert!(!has("\"maker\"") && !has("anvil"), "maker with {p:?}");
            if list.is_some() {
                assert_eq!(has(PLAYER_TITLE), p.other_names, "player title with {p:?}");
            } else {
                assert_eq!(
                    has(PLAYER_TITLE),
                    p.other_names && p.location,
                    "player title (no list) with {p:?}"
                );
            }
            // A player's objective is free text by another player: only with Other players'
            // names on (and, without a place list, Location on too).
            assert_eq!(
                has(OTHER_HANDLE),
                p.other_names && (list.is_some() || p.location),
                "player objective with {p:?} list {}",
                list.is_some()
            );
            // An alert that says roughly where you are follows Location.
            assert_eq!(
                has("Leaving armistice"),
                p.location,
                "armistice alert with {p:?}"
            );
            assert_eq!(has(SHIP_NAME), p.ship_name, "ship name with {p:?}");
            assert_eq!(has("\"crime_stat\""), p.crime_stat, "crime stat with {p:?}");
            assert_eq!(has("CrimeStat"), p.crime_stat, "crime alerts with {p:?}");
            // A handle in the input is never served while no source is wired (the switch, Shows
            // and the warning line do not exist for it).
            assert_eq!(
                has(HANDLE),
                p.own_handle && HANDLE_SERVED,
                "handle with {p:?}"
            );
            assert_eq!(has(SHARD), p.shard, "shard with {p:?}");
            assert_eq!(has("\"earned\""), p.earnings, "earnings with {p:?}");
            assert_eq!(
                has("\"blueprint_count\""),
                p.mission_rewards,
                "rewards with {p:?}"
            );
            assert_eq!(has("\"reward_auec\""), p.mission_rewards, "aUEC with {p:?}");
        }
    }
}

#[test]
fn the_maker_accent_adds_only_the_maker_id_in_every_switch_state() {
    for bits in 0..=255u8 {
        let p = Privacy::from_bits(bits);
        let plain = overlay_frame(&snapshot(), Some("pilot"), Some("Arrow"), &p, false);
        let with = overlay_frame(&snapshot(), Some("pilot"), Some("Arrow"), &p, true);
        assert_eq!(with["maker"], json!("anvil"), "{p:?}");
        let mut rest = with.clone();
        rest.as_object_mut().unwrap().remove("maker");
        assert_eq!(
            rest, plain,
            "the maker accent changed another key with {p:?}"
        );
        // The raw class id the maker comes from is never served.
        let s = with.to_string();
        assert!(!s.contains("ANVL"), "raw class id with {p:?}: {s}");
        for c in NEVER {
            assert!(!s.contains(c), "{c} served with {p:?}");
        }
    }
}

#[test]
fn presets_serve_no_sensitive_canary() {
    for id in PRESET_IDS {
        let (_, c) = preset(id).unwrap();
        let s = served(&c.privacy, Some(&places()));
        for x in [PLACE, SHIP_NAME, HANDLE, SHARD, PLAYER_TITLE, OTHER_HANDLE] {
            assert!(!s.contains(x), "{id} serves {x}");
        }
        assert!(!s.contains("\"crime_stat\""));
        assert!(c.privacy.earnings && c.privacy.mission_rewards, "{id}");
    }
}

#[test]
fn bar_keys_are_pinned_per_switch_state() {
    let keys = |p: &Privacy| {
        let v = overlay_frame(&snapshot(), Some("pilot"), Some("Arrow"), p, false);
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };
    let mut base: Vec<String> = BAR_KEYS.iter().map(|s| (*s).to_owned()).collect();
    base.sort();
    assert_eq!(keys(&Privacy::none()), base);
    assert_eq!(keys(&Privacy::default()), base);
    let mut all = base.clone();
    all.extend(["crime_stat", "place", "qt_destination", "ship_name"].map(String::from));
    all.sort();
    assert_eq!(keys(&Privacy::from_bits(255)), all);
    let v = overlay_frame(&snapshot(), Some("pilot"), None, &Privacy::none(), false);
    assert!(
        v["class"].is_null(),
        "no game data: no class, never the ship's name"
    );
    assert_eq!(v["speed"], json!(212.0));
    assert_eq!(v["g"], json!(2.3));
    assert_eq!(v["qt_eta_s"], json!(95));
}

#[test]
fn bar_graphic_values_are_bounded_and_the_maker_needs_its_accent() {
    let v = overlay_frame(
        &snapshot(),
        Some("pilot"),
        Some("Arrow"),
        &Privacy::none(),
        false,
    );
    assert_eq!(v["shield_faces"], json!([0.99, 0.5, 0.25, 0.0]));
    assert_eq!(v["shield_off"], json!(false));
    assert_eq!(v["qt_spool"], json!(1.0));
    // Only the six system lamps; radar, proximity, hit and missile are not served.
    assert_eq!(v["systems"], json!({"pwr": "nominal", "shld": "minor"}));
    assert!(
        v.get("maker").is_none(),
        "no maker without the maker accent"
    );
    let m = overlay_frame(
        &snapshot(),
        Some("pilot"),
        Some("Arrow"),
        &Privacy::none(),
        true,
    );
    assert_eq!(m["maker"], json!("anvil"));
    // With the maker on, the bar's keys are the pinned ones plus `maker` and nothing else.
    let mut keys: Vec<&str> = m.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want: Vec<&str> = BAR_KEYS.iter().copied().chain(["maker"]).collect();
    want.sort_unstable();
    assert_eq!(keys, want);
    // No ship: null; many faces are cut; the emitters off.
    let foot = Snapshot {
        ship: None,
        ..snapshot()
    };
    let f = overlay_frame(&foot, Some("onfoot"), None, &Privacy::none(), true);
    assert!(f["maker"].is_null());
    assert_eq!(f["shield_faces"], json!([]));
    assert_eq!(f["systems"], json!({}));
    let mut s = snapshot();
    if let Some(sh) = s.ship.as_mut() {
        sh.shield_faces = vec![2.0; 12];
        sh.power_off = vec!["shield_emitters".into()];
    }
    let v = overlay_frame(&s, Some("pilot"), None, &Privacy::none(), false);
    assert_eq!(v["shield_faces"].as_array().unwrap().len(), MAX_FACES);
    assert_eq!(v["shield_faces"][0], json!(1.0));
    assert_eq!(v["shield_off"], json!(true));
    // Sample data: a maker only with the maker accent.
    assert!(
        sample_frame(1.0, &Privacy::none(), false)
            .get("maker")
            .is_none()
    );
    assert_eq!(
        sample_frame(1.0, &Privacy::none(), true)["maker"],
        json!("aegis")
    );
}

#[test]
fn maker_of_class_follows_the_shared_fixture() {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/maker-classes.json");
    let f: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    for c in f["cases"].as_array().unwrap() {
        let class = c[0].as_str().unwrap();
        assert_eq!(maker_of_class(class), c[1].as_str(), "{class}");
    }
}

#[test]
fn bar_off_the_pilot_seat_reads_no_fuel() {
    let mut s = snapshot();
    if let Some(sh) = s.ship.as_mut() {
        sh.hydrogen_fuel = None;
        sh.quantum_fuel = Some(0.0);
    }
    let v = overlay_frame(&s, Some("gunner"), None, &Privacy::none(), false);
    assert_eq!(v["seat_pilot"], json!(false));
    assert!(v["hydrogen"].is_null() && v["quantum_fuel"].is_null());
    let foot = Snapshot {
        ship: None,
        ..snapshot()
    };
    let v = overlay_frame(
        &foot,
        Some("onfoot"),
        Some("Arrow"),
        &Privacy::none(),
        false,
    );
    assert_eq!(v["mode"], json!("foot"));
    assert_eq!(v["health"], json!(0.8));
    assert!(v["class"].is_null());
}

#[test]
fn no_game_data_fails_closed() {
    let p = Privacy::none();
    let v = overlay_mission(Some(&mission(true)), &p, None);
    assert_eq!(v["title"], json!("Contract"));
    assert!(v.get("objective").is_none());
    let v = overlay_mission(Some(&mission(false)), &p, None);
    assert_eq!(v["title"], json!("Player contract"));
    assert_eq!(overlay_mission(None, &p, None), json!({"tracked": false}));
}

#[test]
fn mission_redaction_with_a_place_list() {
    let p = Privacy::none();
    let v = overlay_mission(Some(&mission(true)), &p, Some(&places()));
    assert_eq!(v["title"], json!("Deliver to a location"));
    assert!(
        v["objective"]
            .as_str()
            .unwrap()
            .starts_with("Go to a location")
    );
    let lower = MissionIn {
        title: Some("deliver to canaryVILLE".into()),
        ..mission(true)
    };
    let v = overlay_mission(Some(&lower), &p, Some(&places()));
    assert_eq!(v["title"], json!("deliver to a location"));
    let v = overlay_mission(Some(&mission(false)), &p, Some(&places()));
    assert_eq!(v["title"], json!("Player contract"));
    assert!(
        v.get("objective").is_none(),
        "a player's objective is never served with Other players' names off"
    );
    // Location on does not open it either.
    let loc = Privacy {
        location: true,
        ..p
    };
    let v = overlay_mission(Some(&mission(false)), &loc, Some(&places()));
    assert!(v.get("objective").is_none() && !v.to_string().contains(OTHER_HANDLE));
    let on = Privacy {
        other_names: true,
        ..p
    };
    let v = overlay_mission(Some(&mission(false)), &on, Some(&places()));
    assert_eq!(v["title"], json!(PLAYER_TITLE));
    assert_eq!(
        v["objective"],
        json!(format!("Escort {OTHER_HANDLE} to a location and wait"))
    );
}

#[test]
fn mission_in_reads_the_tracked_row_and_never_the_giver() {
    let mut view = MissionsState::default().view();
    assert!(mission_in(&view, &|_| true).is_none());
    view.active.push(ActiveMission {
        key: "k1".into(),
        title: PLAYER_TITLE.into(),
        contract: Some("CanaryContract".into()),
        mission_type: None,
        giver: Some(GIVER.into()),
        accepted_ms: None,
        shared: false,
        blueprint: false,
        objective: Some("Do it".into()),
        objectives_done: Some(1),
        objectives_total: Some(3),
        steps: Vec::new(),
        expires_ms: Some(5),
        expires_basis: MissionLimitBasis::default(),
        tracked: Some(true),
        details: None,
        rewards: None,
        map: None,
    });
    let m = mission_in(&view, &|c| c == "CanaryContract").unwrap();
    assert!(m.known && m.done == Some(1) && m.total == Some(3));
    let m = mission_in(&view, &|_| false).unwrap();
    assert!(
        !m.known,
        "no game data: every contract counts as a player's"
    );
    assert!(!format!("{m:?}").contains(GIVER));
    view.active[0].shared = true;
    let m = mission_in(&view, &|_| true).unwrap();
    assert!(!m.known, "a shared contract counts as a player's");
}

/// The quantum spool is progress: cut to whole percent, never rounded up to full.
#[test]
fn qt_spool_is_cut_not_rounded() {
    assert_eq!(progress(Some(0.996)), json!(0.99));
    assert_eq!(progress(Some(0.9999)), json!(0.99));
    assert_eq!(progress(Some(0.995)), json!(0.99));
    assert_eq!(progress(Some(1.0)), json!(1.0));
    assert_eq!(progress(Some(0.29)), json!(0.29));
    assert_eq!(progress(Some(0.0)), json!(0.0));
    assert_eq!(progress(Some(1.7)), json!(1.0));
    assert_eq!(progress(Some(-0.2)), json!(0.0));
    assert_eq!(progress(None), Value::Null);
    assert_eq!(progress(Some(f64::NAN)), Value::Null);
    let mut s = snapshot();
    if let Some(q) = s.ship.as_mut().and_then(|sh| sh.quantum.as_mut()) {
        q.spool = 0.996;
    } else {
        panic!("the canary snapshot has a quantum drive");
    }
    let bar = overlay_frame(&s, Some("pilot"), Some("Arrow"), &Privacy::default(), false);
    assert_eq!(bar["qt_spool"], json!(0.99));
}

/// Nothing serves a handle (decision 21): with the saved switch on, neither "Shows" nor the
/// warning line claims the overlay shows it, and the session from real sources carries none.
#[test]
fn own_handle_is_not_claimed_while_nothing_serves_it() {
    const { assert!(!HANDLE_SERVED) };
    let view = MissionsState::default().view();
    assert!(session_in(Some(&view), None).handle.is_none());
    let (_, mut c) = preset("full").unwrap();
    c.privacy.own_handle = true;
    assert!(
        !shows(&c).iter().any(|s| s.contains("handle")),
        "{:?}",
        shows(&c)
    );
    assert!(c.privacy.sensitive_on().is_empty());
    // The other sensitive switches are still listed.
    c.privacy.shard = true;
    assert_eq!(c.privacy.sensitive_on(), ["shard"]);
    assert!(shows(&c).iter().any(|s| s == "shard"));
}

#[test]
fn session_in_and_out() {
    let mut log = GameLog::new(false).view("game_log", true, 0);
    log.session.shard_short = Some(SHARD.into());
    let view = MissionsState::default().view();
    let s = session_in(Some(&view), Some(&log));
    assert_eq!(s.shard.as_deref(), Some(SHARD));
    assert!(s.handle.is_none() && s.kills.is_none());
    let v = overlay_session(&s, &Privacy::default());
    assert!(v.get("shard").is_none() && v.get("kills").is_none());
    assert!(v.get("earned").is_some());
    let s = session_in(None, None);
    let v = overlay_session(&s, &Privacy::default());
    assert!(v["deaths"].is_null(), "unknown is null, never 0");
    // Play time moves only when the page's text would: seconds under an hour, then minutes.
    let played = |x: f64| {
        overlay_session(
            &SessionIn {
                played_s: Some(x),
                ..SessionIn::default()
            },
            &Privacy::default(),
        )["played_s"]
            .clone()
    };
    assert_eq!(played(725.9), json!(725));
    assert_eq!(played(5_025.0), json!(4_980));
    assert_eq!(played(5_025.0), played(5_039.0));
    assert_ne!(played(5_039.0), played(5_041.0));
}

#[test]
fn alert_words_come_from_the_table_and_filters_apply() {
    let p = Privacy::default();
    let f = AlertFilter::default();
    let a = overlay_alert(
        &hub_alert("hull_critical", Severity::Critical, Some(0.23)),
        &f,
        &p,
    )
    .unwrap();
    assert_eq!(a["title"], json!("Hull critical"));
    assert_eq!(a["text"], json!("Hull 23%"));
    assert_eq!(a["ttl_ms"], json!(10_000));
    let mut keys: Vec<&String> = a.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["rule", "seq", "severity", "text", "title", "ttl_ms"]);
    // Below the minimum severity, a session-category rule, an unknown rule, CrimeStat off.
    assert!(overlay_alert(&hub_alert("qt_arrived", Severity::Info, None), &f, &p).is_none());
    assert!(overlay_alert(&hub_alert("ping_high", Severity::Warn, Some(300.0)), &f, &p).is_none());
    assert!(
        overlay_alert(
            &hub_alert("event:qt_route", Severity::Critical, None),
            &f,
            &p
        )
        .is_none()
    );
    assert!(
        overlay_alert(
            &hub_alert("crimestat_high", Severity::Critical, Some(3.0)),
            &f,
            &p
        )
        .is_none()
    );
    // Leaving armistice tells roughly where you are: Location on, or nothing.
    let all = AlertFilter { session: true, ..f };
    let arm = hub_alert("leaving_armistice", Severity::Warn, None);
    assert!(overlay_alert(&arm, &all, &p).is_none());
    let loc = Privacy {
        location: true,
        ..p
    };
    assert!(overlay_alert(&arm, &all, &loc).is_some());
    let mut t = hub_alert("ping_high", Severity::Warn, Some(300.0));
    t.test = true;
    assert!(
        overlay_alert(&t, &f, &p).is_some(),
        "a test card passes the category filter"
    );
}

// ---------------------------------------------------------------------------------------
// Views and URLs
// ---------------------------------------------------------------------------------------

fn plan(
    tone: Option<&str>,
    speech: Option<&str>,
    file: Option<&str>,
    voice: Option<(&str, &str)>,
) -> starorg_telemetry::alerts::SoundPlan {
    starorg_telemetry::alerts::SoundPlan {
        tone: tone.map(Into::into),
        speech: speech.map(Into::into),
        file: file.map(Into::into),
        fallback_tone: "critical".into(),
        voice: voice.map(|(pack, rule)| starorg_core::telemetry::sounds::VoiceLine {
            pack: pack.into(),
            rule: rule.into(),
        }),
    }
}

#[test]
fn overlay_sound_never_carries_words_and_keeps_only_the_apps_own_ids() {
    let words = format!("{ALERT_TEXT} {PLACE} {HANDLE} {SHARD}");
    // Tone and spoken words: the tone, `spoken`, never the words.
    let s = overlay_sound(&plan(Some("siren"), Some(&words), None, None)).unwrap();
    assert_eq!(
        s,
        json!({"tone": "siren", "voice": null, "fallback_tone": "critical", "spoken": true})
    );
    // A bundled pack's line: its ids only.
    let s = overlay_sound(&plan(
        None,
        Some(&words),
        None,
        Some(("butler", "hull_critical")),
    ))
    .unwrap();
    assert_eq!(
        s["voice"],
        json!({"pack": "butler", "rule": "hull_critical"})
    );
    assert_eq!(s["tone"], Value::Null);
    // Spoken alone with no line: nothing but the stand-in's tone id goes (the page plays it).
    let s = overlay_sound(&plan(None, Some(&words), None, None)).unwrap();
    assert_eq!(s["spoken"], true);
    assert_eq!(s["tone"], Value::Null);
    // An own file stays on the PC: its severity's tone instead.
    let s = overlay_sound(&plan(None, None, Some("0123456789abcdef"), None)).unwrap();
    assert_eq!(s["tone"], "critical");
    assert!(!s.to_string().contains("0123456789abcdef"));
    // Ids that are not the app's own are left out.
    assert!(overlay_sound(&plan(Some("<script>"), None, None, None)).is_none());
    let s = overlay_sound(&plan(
        Some("warn"),
        Some(&words),
        None,
        Some(("nope", "hull_critical")),
    ))
    .unwrap();
    assert_eq!(s["voice"], Value::Null);
    let mut bad = plan(Some("warn"), None, None, None);
    bad.fallback_tone = "../x".into();
    assert!(overlay_sound(&bad).is_none());
    // Words never reach the JSON in any of these.
    for p in [
        plan(
            Some("siren"),
            Some(&words),
            None,
            Some(("butler", "hull_critical")),
        ),
        plan(None, Some(&words), None, None),
    ] {
        let t = overlay_sound(&p).unwrap().to_string();
        for canary in [ALERT_TEXT, PLACE, HANDLE, SHARD] {
            assert!(!t.contains(canary), "{t}");
        }
    }
}

#[test]
fn presets_are_safe_and_sized_as_the_spec_says() {
    let sizes = [
        ("ship-bar", 1280, 64),
        ("ship-card", 320, 200),
        ("shields", 220, 220),
        ("hull-fuel", 360, 140),
        ("speed", 280, 210),
        ("alerts", 480, 240),
        ("mission", 440, 160),
        ("session", 360, 180),
        ("full", 1920, 1080),
    ];
    for (id, w, h) in sizes {
        let (_, c) = preset(id).unwrap();
        assert_eq!((c.cosmetics.w, c.cosmetics.h), (w, h), "{id}");
        assert_eq!(c.privacy, Privacy::default());
        assert_eq!(c.alerts.min_severity, MinSeverity::Warn);
        assert!(!c.alerts.session);
        assert!(c.privacy.sensitive_on().is_empty());
        // New overlays draw the graphic look, with the overlay's own accent and motion on.
        assert_eq!(c.cosmetics.style, Style::Graphic, "{id}");
        assert_eq!(c.cosmetics.accent, Accent::Default, "{id}");
        assert_eq!(c.cosmetics.anim, Anim::On, "{id}");
    }
    // The element presets draw one part of the ship bar each.
    let w = |id: &str| preset(id).unwrap().1.widgets;
    assert_eq!(w("shields").names(), ["shields"]);
    assert_eq!(w("hull-fuel").names(), ["hull_fuel"]);
    assert_eq!(w("speed").names(), ["speed"]);
    assert!(w("speed").ship() && !w("alerts").ship());
    assert_eq!(
        list(&toml::Table::new()).len(),
        PRESET_IDS.len(),
        "custom slots appear once used"
    );
}

#[test]
fn saved_views_store_only_differences_and_refuse_unknown_keys() {
    let v = find(&toml::Table::new(), "ship-bar").unwrap();
    let c = apply(
        &v,
        &json!({"cosmetics": {"bg": 40}, "privacy": {"location": true}}),
    )
    .unwrap();
    let t = to_table(&c, &base_of(&v), None);
    let text = toml::to_string(&t).unwrap();
    assert!(
        text.contains("bg = 40") && text.contains("location = true"),
        "{text}"
    );
    assert!(!text.contains("scale"), "defaults are not stored: {text}");
    let mut saved = toml::Table::new();
    saved.insert("ship-bar".into(), toml::Value::Table(t));
    let back = find(&saved, "ship-bar").unwrap();
    assert_eq!(back.config, c);
    assert!(back.changed);
    assert!(apply(&v, &json!({"privacy": {"wallet": true}})).is_err());
    assert!(apply(&v, &json!({"cosmetics": {"w": 50}})).is_err());
    assert!(apply(&v, &json!({"secret": {}})).is_err());
    // A custom slot needs a known preset to copy from.
    let mut saved = toml::Table::new();
    let mut c1 = toml::Table::new();
    c1.insert("from".into(), toml::Value::String("alerts".into()));
    saved.insert("custom-1".into(), toml::Value::Table(c1));
    let mut c2 = toml::Table::new();
    c2.insert("from".into(), toml::Value::String("custom-1".into()));
    saved.insert("custom-2".into(), toml::Value::Table(c2));
    let ids: Vec<String> = list(&saved).into_iter().map(|v| v.id).collect();
    assert!(ids.contains(&"custom-1".to_owned()) && !ids.contains(&"custom-2".to_owned()));
    // A hand-broken table falls back to the preset.
    let mut bad = toml::Table::new();
    let mut b = toml::Table::new();
    b.insert("cosmetics".into(), toml::Value::String("x".into()));
    bad.insert("alerts".into(), toml::Value::Table(b));
    assert_eq!(
        find(&bad, "alerts").unwrap().config,
        preset("alerts").unwrap().1
    );
}

fn fixture() -> Value {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/overlay-url-options.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn url_options_follow_the_shared_fixture() {
    let f = fixture();
    let saved: Cosmetics = serde_json::from_value(f["saved"].clone()).unwrap();
    for c in f["cases"].as_array().unwrap() {
        let want: Cosmetics = serde_json::from_value(c["want"].clone()).unwrap();
        let got = parse_options(c["url"].as_str().unwrap(), &saved);
        assert_eq!(got, want, "{}", c["name"]);
    }
}

#[test]
fn url_builder_is_short_by_default_and_never_carries_a_secret() {
    let full = preset("full").unwrap().1;
    assert_eq!(
        url(8768, "full", &full, false),
        "http://127.0.0.1:8768/o/full"
    );
    let mut all = full;
    all.privacy = Privacy::from_bits(255);
    all.cosmetics.bg = 35;
    for id in all_ids() {
        for with in [false, true] {
            let u = url(8768, id, &all, with);
            assert!(u.starts_with("http://127.0.0.1:8768/o/") && !u.contains("localhost"));
            for k in PRIVACY_KEYS {
                assert!(!u.contains(k), "{u} carries {k}");
            }
            for bad in ["token", "key=", "sound", "widgets", "port=", "host="] {
                assert!(!u.contains(bad), "{u}");
            }
            let mut run = 0;
            let mut longest = 0;
            for ch in u.chars() {
                run = if ch.is_ascii_hexdigit() { run + 1 } else { 0 };
                longest = longest.max(run);
            }
            assert!(longest < 16, "{u} has a hex run");
            assert!(
                u.split(['/', '?', '&', '=']).all(|p| p.len() < 20),
                "{u} has a long base64-like part"
            );
            if with {
                let back = parse_options(&u, &preset("ship-bar").unwrap().1.cosmetics);
                assert_eq!(back.bg, 35);
            }
        }
    }
    let ship = preset("ship-bar").unwrap().1;
    let u = url(8768, "ship-bar", &ship, true);
    assert!(u.contains("foot=") && !u.contains("empty="), "{u}");
    assert!(
        u.contains("style=graphic") && u.contains("accent=default") && u.contains("anim=on"),
        "{u}"
    );
    let u = url(8768, "alerts", &preset("alerts").unwrap().1, true);
    assert!(
        !u.contains("accent="),
        "accent only with a ship widget: {u}"
    );
    let u = url(8768, "shields", &preset("shields").unwrap().1, true);
    assert!(u.contains("accent=") && !u.contains("foot="), "{u}");
}

#[test]
fn port_problems() {
    assert!(overlay_port_problem(80, 64444, 8765, 8766).is_some());
    assert!(overlay_port_problem(64444, 64444, 8765, 8766).is_some());
    assert!(overlay_port_problem(8765, 64444, 8765, 8766).is_some());
    assert!(overlay_port_problem(8766, 64444, 8765, 8766).is_some());
    assert!(overlay_port_problem(8768, 64444, 8765, 8766).is_none());
    assert_eq!(starorg_core::config::OVERLAY_PORT, 8768);
}

#[test]
fn background_is_wanted_only_with_live_telemetry_and_a_consumer() {
    use crate::contract::telemetry::background_wanted;
    assert!(!background_wanted(false, true, true, true));
    assert!(!background_wanted(true, false, false, false));
    assert!(background_wanted(true, false, false, true));
    assert!(background_wanted(true, true, false, false));
}

#[test]
fn no_action_in_the_overlay_sources() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![dir.join("overlay.rs")];
    for e in std::fs::read_dir(dir.join("overlay")).unwrap() {
        files.push(e.unwrap().path());
    }
    for f in files {
        if f.ends_with("tests.rs") {
            continue;
        }
        let s = std::fs::read_to_string(&f).unwrap();
        for bad in [
            ".trigger(",
            "telemetry_trigger",
            "telemetry_bridge_press",
            ".post(",
            "post_json(",
        ] {
            assert!(!s.contains(bad), "{} has {bad}", f.display());
        }
    }
}

// ---------------------------------------------------------------------------------------
// The server on loopback
// ---------------------------------------------------------------------------------------

const MANIFEST_JSON: &str = r#"{
 "overlay.html": {"file": "assets/overlay-a1.js", "css": ["assets/overlay-b2.css"], "imports": ["_shared-c3.js"]},
 "_shared-c3.js": {"file": "assets/shared-c3.js", "assets": ["assets/v-1.ogg"]},
 "remote.html": {"file": "assets/remote-d4.js", "imports": ["_shared-c3.js"]},
 "index.html": {"file": "assets/index-e5.js"}
}"#;

fn assets() -> Arc<MemoryAssets> {
    let f = |p: &str, b: &str| (p.to_owned(), b.as_bytes().to_vec(), "x".to_owned());
    Arc::new(MemoryAssets(vec![
        f(crate::served_assets::MANIFEST, MANIFEST_JSON),
        f("overlay.html", "<!doctype html><title>o</title>"),
        f("assets/overlay-a1.js", "js"),
        f("assets/overlay-b2.css", "css"),
        f("assets/shared-c3.js", "shared"),
        f("assets/v-1.ogg", "voice"),
        f("assets/remote-d4.js", "remote"),
        f("assets/index-e5.js", "main"),
        f("index.html", "<html>main</html>"),
    ]))
}

fn host() -> (OverlayHost, BridgeHub, u16) {
    let hub = BridgeHub::default();
    let h = OverlayHost::with_availability(hub.clone(), true);
    h.set_assets(assets());
    let ch = h.sync(Some(0));
    assert!(
        matches!(ch.as_slice(), [OverlayChange::Started { .. }]),
        "{ch:?}"
    );
    let port = h.port().unwrap();
    (h, hub, port)
}

struct Answer {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
    }
}

fn send(port: u16, raw: &str) -> Answer {
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(raw.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(out[..split].to_vec()).unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    Answer {
        status,
        head,
        body: out[split + 4..].to_vec(),
    }
}

fn req(port: u16, method: &str, path: &str, extra: &str) -> Answer {
    send(
        port,
        &format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{extra}\r\n"),
    )
}

fn get(port: u16, path: &str) -> Answer {
    req(port, "GET", path, "")
}

fn secure(a: &Answer) {
    assert_eq!(
        a.header("content-security-policy").as_deref(),
        Some(CSP),
        "{}",
        a.head
    );
    assert_eq!(
        a.header("x-content-type-options").as_deref(),
        Some("nosniff")
    );
    assert_eq!(a.header("referrer-policy").as_deref(), Some("no-referrer"));
    assert_eq!(
        a.header("cross-origin-resource-policy").as_deref(),
        Some("same-origin")
    );
    assert_eq!(a.header("access-control-allow-origin"), None);
}

fn empty_page(a: &Answer) {
    assert_eq!(a.body, starorg_bridge::EMPTY_HTML.as_bytes(), "{}", a.head);
    assert_eq!(
        a.header("content-type").as_deref(),
        Some("text/html; charset=utf-8")
    );
}

/// Opens an event stream; returns the socket and what came with the head.
fn stream(port: u16, id: &str) -> (TcpStream, String) {
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        c,
        "GET /o/{id}/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .unwrap();
    let mut got = String::new();
    read_until(&mut c, &mut got, "\r\n\r\n");
    (c, got)
}

fn read_until(c: &mut TcpStream, have: &mut String, needle: &str) {
    let mut buf = [0u8; 4096];
    while !have.contains(needle) {
        let n = c.read(&mut buf).unwrap_or(0);
        assert!(n > 0, "stream ended before {needle:?}; had {have}");
        have.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
}

/// Whatever arrives within `ms`.
fn drain(c: &mut TcpStream, ms: u64) -> String {
    c.set_read_timeout(Some(Duration::from_millis(ms))).unwrap();
    let mut out = String::new();
    let mut buf = [0u8; 8192];
    while let Ok(n) = c.read(&mut buf) {
        if n == 0 {
            break;
        }
        out.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    out
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A raw frame with canaries the projection must never read.
fn raw_frame(speed: f64) -> Value {
    json!({
        "vehicle": {"state": {
            "name": format!("{SHIP_NAME}_1234567"),
            "class_name": "ANVL_Arrow_1234567",
            "health": 0.9,
            "flight": {"instruments": {"speed": speed}},
        }},
        "actor": {"state": {
            "player_name": HANDLE,
            "uec_balance": BALANCE,
            "seat_name": SEAT,
            "crime_stat": CRIME,
            "tracked_contract": {"title": PLAYER_TITLE, "giver": GIVER},
        }},
        "server": {"address": "10.0.0.9:64090", "session_id": PASSPHRASE},
        "game": {"debug": {"shard_id": SHARD}},
        "paths": [USER_CFG, VICTIM],
    })
}

#[test]
fn serves_the_page_and_its_closure_only_with_its_headers() {
    let (h, _hub, port) = host();
    let a = get(port, "/o/ship-bar");
    assert_eq!(a.status, 200);
    secure(&a);
    assert_eq!(a.header("cache-control").as_deref(), Some("no-store"));
    assert_eq!(a.body, b"<!doctype html><title>o</title>");
    let a = get(port, "/assets/overlay-a1.js");
    assert_eq!(a.status, 200);
    secure(&a);
    assert!(a.header("cache-control").unwrap().contains("immutable"));
    assert_eq!(
        get(port, "/assets/shared-c3.js").status,
        200,
        "shared chunks belong to both"
    );
    // A voice line: read on its first request, then the same bytes.
    for _ in 0..2 {
        let v = get(port, "/assets/v-1.ogg");
        assert_eq!(v.status, 200);
        assert_eq!(v.header("content-type").as_deref(), Some("audio/ogg"));
        assert_eq!(v.body, b"voice");
    }
    for p in [
        "/assets/index-e5.js",
        "/assets/remote-d4.js",
        "/index.html",
        "/remote-manifest.json",
        "/",
        "/o/",
        "/o/nope",
        "/assets/../index.html",
        "/assets/%2e%2e/index.html",
        "//assets/overlay-a1.js",
        "/o/ship-bar/",
        "/o/custom-1",
        "/o/custom-1/events",
    ] {
        let a = get(port, p);
        assert_eq!(a.status, 404, "{p}");
        secure(&a);
        empty_page(&a);
    }
    assert_eq!(get(port, "/o/alerts/probe").status, 204);
    // Query strings are split off before routing.
    assert_eq!(get(port, "/o/ship-bar?w=500&bg=30").status, 200);
    drop(h);
}

#[test]
fn only_get_is_served() {
    let (_h, _hub, port) = host();
    for m in ["POST", "PUT", "DELETE", "OPTIONS", "HEAD", "PATCH"] {
        for p in [
            "/o/ship-bar",
            "/o/ship-bar/events",
            "/assets/overlay-a1.js",
            "/api/trigger",
        ] {
            let a = req(port, m, p, "Content-Length: 0\r\n");
            assert!(matches!(a.status, 404 | 405), "{m} {p}: {}", a.status);
            assert_eq!(a.header("access-control-allow-origin"), None);
        }
    }
}

#[test]
fn guard_refuses_foreign_hosts_origins_and_cross_site_fetches() {
    let (_h, _hub, port) = host();
    let raw =
        |path: &str, headers: &str| send(port, &format!("GET {path} HTTP/1.1\r\n{headers}\r\n"));
    for path in ["/o/ship-bar", "/o/ship-bar/events", "/o/alerts/probe"] {
        for headers in [
            "Host: evil.example:8768\r\n".to_owned(),
            "Host: 127.0.0.1:1\r\n".to_owned(),
            format!("Host: 127.0.0.1:{port}\r\nOrigin: http://evil.example\r\n"),
            format!("Host: 127.0.0.1:{port}\r\nOrigin: null\r\n"),
            format!("Host: 127.0.0.1:{port}\r\nOrigin: http://absolute\r\n"),
            format!("Host: 127.0.0.1:{port}\r\nSec-Fetch-Site: cross-site\r\n"),
        ] {
            let a = raw(path, &headers);
            assert_eq!(a.status, 403, "{path} {headers}");
            secure(&a);
            empty_page(&a);
        }
        let a = raw(
            path,
            &format!("Host: 127.0.0.1:{port}\r\nHost: 127.0.0.1:{port}\r\n"),
        );
        assert_eq!(a.status, 400, "duplicate Host");
    }
    assert_eq!(
        raw("/o/ship-bar", &format!("Host: localhost:{port}\r\n")).status,
        200
    );
    assert_eq!(
        raw(
            "/o/ship-bar",
            &format!("Host: 127.0.0.1:{port}\r\nSec-Fetch-Site: none\r\n")
        )
        .status,
        200
    );
    assert_eq!(
        raw(
            "/o/ship-bar",
            &format!(
                "Host: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nSec-Fetch-Site: same-origin\r\n"
            )
        )
        .status,
        200
    );
}

#[test]
fn a_taken_port_is_an_error_and_no_other_port_is_tried() {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let p = taken.local_addr().unwrap().port();
    let h = OverlayHost::with_availability(BridgeHub::default(), true);
    let ch = h.sync(Some(p));
    assert!(
        matches!(ch.as_slice(), [OverlayChange::Failed { .. }]),
        "{ch:?}"
    );
    assert!(h.port().is_none());
    assert_eq!(h.status(true, p, true).state, OverlayState::PortInUse);
    // The same failure again: no second Activity line.
    assert!(h.sync(Some(p)).is_empty());
}

#[test]
fn unavailable_host_never_listens() {
    let h = OverlayHost::with_availability(BridgeHub::default(), false);
    assert!(h.sync(Some(0)).is_empty());
    assert!(h.port().is_none());
    assert!(!h.status(true, 8768, true).available);
    assert_eq!(OVERLAY_AVAILABLE, cfg!(feature = "overlay"));
}

#[test]
fn events_say_hello_then_serve_the_projection_only() {
    let (h, hub, port) = host();
    let (mut c, mut got) = stream(port, "ship-bar");
    assert!(got.contains("Content-Type: text/event-stream"));
    assert!(got.contains("Cache-Control: no-store"));
    assert!(got.contains(&format!("Content-Security-Policy: {CSP}")));
    read_until(&mut c, &mut got, "retry: 2000\n\n");
    read_until(&mut c, &mut got, "event: hello\n");
    read_until(&mut c, &mut got, "event: state\ndata: {\"link\":\"idle\"}");
    wait("connected", || h.open_streams() == 1);
    hub.begin("grpc 127.0.0.1:1", crate::telemetry_hub::status::STARTING);
    hub.push_frame(&raw_frame(150.0));
    read_until(&mut c, &mut got, "event: bar\n");
    read_until(&mut c, &mut got, "\"speed\":150");
    read_until(&mut c, &mut got, "{\"link\":\"streaming\"}");
    for x in [
        HANDLE,
        BALANCE,
        SEAT,
        PLAYER_TITLE,
        GIVER,
        PASSPHRASE,
        SHARD,
        USER_CFG,
        VICTIM,
        SHIP_NAME,
        "10.0.0.9",
    ] {
        assert!(!got.contains(x), "served {x}: {got}");
    }
    // A switch turned on reaches the open page as `config`, and the next bar carries it.
    let mut saved = toml::Table::new();
    saved.insert(
        "ship-bar".into(),
        toml::Value::Table(toml::from_str("[privacy]\nship_name = true\n").unwrap()),
    );
    assert!(
        !got.contains("\"maker\""),
        "no maker with the default accent"
    );
    h.set_views(saved);
    read_until(&mut c, &mut got, "event: config\n");
    hub.push_frame(&raw_frame(151.0));
    read_until(&mut c, &mut got, SHIP_NAME);
    assert!(
        !got.contains("\"maker\""),
        "no maker with the default accent"
    );
    // The ship maker accent, saved for this overlay: the bar names the maker, and only then.
    let mut saved = toml::Table::new();
    saved.insert(
        "ship-bar".into(),
        toml::Value::Table(toml::from_str("[cosmetics]\naccent = \"maker\"\n").unwrap()),
    );
    h.set_views(saved);
    hub.push_frame(&raw_frame(152.0));
    read_until(&mut c, &mut got, "\"maker\":\"anvil\"");
    let st = h.status(true, port, true);
    assert_eq!(st.streams, 1);
    assert_eq!(st.views[0].connected.pages, 1);
    // Back to the default accent while the page is open: the next bar drops the maker.
    h.set_views(toml::Table::new());
    let mark = got.len();
    read_until(&mut c, &mut got, "event: config\n");
    hub.push_frame(&raw_frame(153.0));
    read_until(&mut c, &mut got, "\"speed\":153");
    let after = &got[mark..];
    let last_bar = &after[after.rfind("event: bar\n").expect("a bar after the change")..];
    assert!(
        !last_bar.contains("\"maker\""),
        "maker after the accent went back to default: {last_bar}"
    );
}

/// `accent=maker` in the source URL is the page's own option: with the overlay saved with the
/// default accent the app still serves no maker field, whatever the page's or the stream's URL says.
#[test]
fn a_url_maker_accent_on_a_default_accent_overlay_serves_no_maker() {
    let (h, hub, port) = host();
    assert_eq!(get(port, "/o/ship-bar?accent=maker").status, 200);
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        c,
        "GET /o/ship-bar/events?accent=maker HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .unwrap();
    let mut got = String::new();
    read_until(&mut c, &mut got, "event: hello\n");
    read_until(&mut c, &mut got, "\"accent\":\"default\"");
    wait("connected", || h.open_streams() == 1);
    hub.begin("grpc 127.0.0.1:1", crate::telemetry_hub::status::STARTING);
    for speed in [150.0, 151.0] {
        hub.push_frame(&raw_frame(speed));
        read_until(&mut c, &mut got, &format!("\"speed\":{speed}"));
    }
    assert!(got.contains("event: bar\n"), "{got}");
    assert!(
        !got.contains("\"maker\""),
        "maker served without the saved maker accent: {got}"
    );
    assert!(!got.contains("anvil"), "maker id served: {got}");
}

#[test]
fn element_presets_get_the_bar_and_nothing_else() {
    let (h, hub, port) = host();
    // Every switch the bar's title line follows is on for the three elements: they still get no
    // title key (class, ship name, place, QT destination, CrimeStat), as they draw none.
    let mut saved = toml::Table::new();
    for id in ["shields", "hull-fuel", "speed"] {
        saved.insert(
            id.into(),
            toml::Value::Table(
                toml::from_str("[privacy]\nship_name = true\nlocation = true\ncrime_stat = true\n")
                    .unwrap(),
            ),
        );
    }
    h.set_views(saved);
    let mut pages: Vec<(TcpStream, String)> = ["shields", "hull-fuel", "speed"]
        .into_iter()
        .map(|id| {
            let (mut c, mut got) = stream(port, id);
            read_until(&mut c, &mut got, "event: hello\n");
            (c, got)
        })
        .collect();
    hub.begin("grpc 127.0.0.1:1", crate::telemetry_hub::status::STARTING);
    hub.push_frame(&raw_frame(150.0));
    for (c, got) in &mut pages {
        read_until(c, got, "event: bar\n");
        read_until(c, got, "\"speed\":150");
        got.push_str(&drain(c, 300));
        for e in ["event: mission", "event: session", "event: alert"] {
            assert!(!got.contains(e), "{e}: {got}");
        }
        let bar = &got[got.find("event: bar\n").unwrap()..];
        let bar = &bar[..bar.find("\n\n").unwrap_or(bar.len())];
        for k in TITLE_KEYS {
            assert!(
                !bar.contains(&format!("\"{k}\"")),
                "{k} served to an element: {bar}"
            );
        }
        for x in [SHIP_NAME, PLACE] {
            assert!(!got.contains(x), "{x} served to an element: {got}");
        }
    }
}

#[test]
fn bar_rate_is_capped_and_unchanged_values_send_nothing() {
    let (_h, hub, port) = host();
    let (mut c, mut got) = stream(port, "ship-card");
    read_until(&mut c, &mut got, "event: hello\n");
    hub.begin("grpc 127.0.0.1:1", crate::telemetry_hub::status::STARTING);
    let t0 = Instant::now();
    for i in 0..100 {
        hub.push_frame(&raw_frame(100.0 + f64::from(i)));
        std::thread::sleep(Duration::from_millis(10));
    }
    let spent = t0.elapsed().as_secs_f64();
    got.push_str(&drain(&mut c, 600));
    let bars = got.matches("event: bar\n").count();
    let cap = (spent / 0.25).ceil() as usize + 2;
    assert!(
        bars >= 1 && bars <= cap,
        "{bars} bars in {spent:.2} s (cap {cap})"
    );
    // The same picture again and again: at most the one bar that catches up.
    for _ in 0..8 {
        hub.push_frame(&raw_frame(199.0));
        std::thread::sleep(Duration::from_millis(60));
    }
    let more = drain(&mut c, 600);
    assert!(more.matches("event: bar\n").count() <= 1, "{more}");
}

#[test]
fn per_id_cap_refuses_with_an_empty_page() {
    let (h, _hub, port) = host();
    let mut open = Vec::new();
    for _ in 0..STREAMS_PER_ID {
        let (mut c, mut got) = stream(port, "alerts");
        read_until(&mut c, &mut got, "event: hello\n");
        open.push(c);
    }
    let a = get(port, "/o/alerts/events");
    assert_eq!(a.status, 503);
    secure(&a);
    empty_page(&a);
    // Another id still has room.
    let (mut c, mut got) = stream(port, "mission");
    read_until(&mut c, &mut got, "event: hello\n");
    drop(open);
    wait("a slot frees", || h.open_streams() <= 1);
    let (mut c2, mut got2) = stream(port, "alerts");
    read_until(&mut c2, &mut got2, "event: hello\n");
}

#[test]
fn notifications_gate_lets_only_test_alerts_through_without_a_backend() {
    let (h, hub, port) = host();
    let (mut c, mut got) = stream(port, "alerts");
    read_until(&mut c, &mut got, "event: hello\n");
    wait("connected", || h.open_streams() == 1);
    std::thread::sleep(Duration::from_millis(300));
    hub.push_alerts(&[Alert {
        rule: "hull_critical".into(),
        severity: Severity::Critical,
        text: ALERT_TEXT.into(),
        speech: None,
        sound: None,
        value: Some(0.2),
        at_ms: 1,
        test: false,
        plan: None,
        pc_sound: false,
        stream_plan: None,
        sound_only: false,
        local_only: false,
    }]);
    std::thread::sleep(Duration::from_millis(600));
    h.test_alert(Some("alerts"), None);
    read_until(&mut c, &mut got, "event: alert\n");
    read_until(&mut c, &mut got, "\"title\":\"Hull critical\"");
    got.push_str(&drain(&mut c, 400));
    assert_eq!(got.matches("event: alert\n").count(), 1, "{got}");
    assert!(!got.contains(ALERT_TEXT));
}

#[test]
fn alert_sounds_reach_only_an_overlay_that_plays_them_and_shows_the_alert() {
    let (h, hub, port) = host();
    let b = Arc::new(crate::contract::mock::MockBackend::default());
    b.tele().alerts.notifications = starorg_telemetry::alerts::Notifications::InAppSound;
    h.attach_backend(Arc::downgrade(&b) as BackendRef);
    let mut saved = toml::Table::new();
    let on: toml::Table = toml::from_str("[sound]\nplay = true").unwrap();
    saved.insert("alerts".into(), toml::Value::Table(on.clone()));
    // The full overlay plays too, but its filter leaves warnings out.
    let mut full = on;
    full.insert(
        "alerts".into(),
        toml::Value::Table(toml::from_str("min_severity = \"critical\"").unwrap()),
    );
    saved.insert("full".into(), toml::Value::Table(full));
    h.set_views(saved);
    let (mut c, mut got) = stream(port, "alerts");
    read_until(&mut c, &mut got, "\"sound\":true");
    let (mut q, mut quiet) = stream(port, "mission");
    read_until(&mut q, &mut quiet, "event: hello\n");
    let (mut f, mut fgot) = stream(port, "full");
    read_until(&mut f, &mut fgot, "event: hello\n");
    wait("connected", || h.open_streams() == 3);
    std::thread::sleep(Duration::from_millis(400));
    let mut a = real_alert("shields_low", Severity::Warn, 0.2);
    a.stream_plan = Some(plan(Some("siren"), Some(ALERT_TEXT), None, None));
    hub.push_alerts(&[a]);
    read_until(&mut c, &mut got, "event: alert\n");
    read_until(&mut c, &mut got, "\"spoken\":true");
    assert!(got.contains("\"tone\":\"siren\""), "{got}");
    assert!(!got.contains(ALERT_TEXT), "words served: {got}");
    fgot.push_str(&drain(&mut f, 600));
    assert!(!fgot.contains("event: alert\n"), "filtered out: {fgot}");
    assert!(
        !fgot.contains("siren"),
        "a filtered alert is not heard: {fgot}"
    );
    quiet.push_str(&drain(&mut q, 200));
    assert!(!quiet.contains("siren") && !quiet.contains("\"sound\":true"));
    // Turned off: the next alert comes without a sound.
    h.set_views(toml::Table::new());
    read_until(&mut c, &mut got, "\"sound\":false");
    let mut a = real_alert("hull_critical", Severity::Critical, 0.2);
    a.stream_plan = Some(plan(Some("pulse"), None, None, None));
    hub.push_alerts(&[a]);
    read_until(&mut c, &mut got, "\"Hull critical\"");
    got.push_str(&drain(&mut c, 300));
    assert!(!got.contains("pulse"), "{got}");
}

#[test]
fn a_test_card_plays_a_tone_only_where_sounds_are_on() {
    let (h, _hub, port) = host();
    let mut saved = toml::Table::new();
    saved.insert(
        "alerts".into(),
        toml::Value::Table(toml::from_str("[sound]\nplay = true").unwrap()),
    );
    h.set_views(saved);
    let (mut c, mut got) = stream(port, "alerts");
    read_until(&mut c, &mut got, "event: hello\n");
    let (mut f, mut fgot) = stream(port, "full");
    read_until(&mut f, &mut fgot, "event: hello\n");
    wait("connected", || h.open_streams() == 2);
    std::thread::sleep(Duration::from_millis(300));
    h.test_alert(None, None);
    read_until(&mut c, &mut got, "event: alert\n");
    read_until(&mut c, &mut got, "\"fallback_tone\":\"critical\"");
    read_until(&mut f, &mut fgot, "event: alert\n");
    fgot.push_str(&drain(&mut f, 300));
    assert!(!fgot.contains("fallback_tone"), "{fgot}");
    // Any alert, with the sound set apart for the stream.
    let b = Arc::new(crate::contract::mock::MockBackend::default());
    {
        use starorg_telemetry::alerts::SoundChoice;
        let mut t = b.tele();
        let own = &mut t.alerts.sounds.rules;
        own.insert("shields_low".into(), SoundChoice::tone("rise"));
        let stream = &mut t.alerts.sounds.stream.rules;
        stream.insert("shields_low".into(), Some(SoundChoice::tone("knock")));
    }
    h.attach_backend(Arc::downgrade(&b) as BackendRef);
    h.test_alert(None, Some("shields_low"));
    read_until(&mut c, &mut got, "\"rule\":\"shields_low\"");
    read_until(&mut c, &mut got, "\"tone\":\"knock\"");
    assert!(!got.contains("rise"), "{got}");
}

#[test]
fn sample_data_never_mixes_with_real_values() {
    let (h, hub, port) = host();
    hub.begin("grpc 127.0.0.1:1", crate::telemetry_hub::status::STARTING);
    hub.push_frame(&raw_frame(321.0));
    h.set_sample(true);
    assert!(h.sample());
    let (mut c, mut got) = stream(port, "full");
    read_until(&mut c, &mut got, "{\"link\":\"sample\"}");
    read_until(&mut c, &mut got, "Sample ship");
    read_until(&mut c, &mut got, "event: session\n");
    for _ in 0..5 {
        hub.push_frame(&raw_frame(321.0));
        std::thread::sleep(Duration::from_millis(100));
    }
    got.push_str(&drain(&mut c, 300));
    assert!(!got.contains("\"speed\":321"), "{got}");
    h.set_sample(false);
    hub.push_frame(&raw_frame(322.0));
    read_until(&mut c, &mut got, "{\"link\":\"streaming\"}");
    // Turning the overlay off turns sample data off too.
    h.set_sample(true);
    h.sync(None);
    assert!(!h.sample());
}

#[test]
fn stop_and_restart_on_the_same_port() {
    let (h, _hub, port) = host();
    let (mut c, mut got) = stream(port, "ship-bar");
    read_until(&mut c, &mut got, "event: hello\n");
    let ch = h.sync(None);
    assert!(matches!(ch.as_slice(), [OverlayChange::Stopped { .. }]));
    let mut buf = [0u8; 256];
    let mut ended = false;
    for _ in 0..50 {
        match c.read(&mut buf) {
            Ok(0) | Err(_) => {
                ended = true;
                break;
            }
            Ok(_) => {}
        }
    }
    assert!(ended, "the page's stream ends when the overlay stops");
    let ch = h.sync(Some(port));
    assert!(
        matches!(ch.as_slice(), [OverlayChange::Started { .. }]),
        "{ch:?}"
    );
    assert_eq!(h.port(), Some(port));
    assert_eq!(get(port, "/o/ship-bar").status, 200);
    h.shutdown();
    assert!(h.port().is_none());
    assert!(h.sync(Some(port)).is_empty(), "never again after shutdown");
}

#[test]
fn activity_lines_name_the_loopback_port_only() {
    assert_eq!(
        OverlayChange::Started { port: 8768 }.activity_line(),
        "Stream overlay: listening (127.0.0.1:8768)"
    );
    assert!(OverlayChange::Failed { error: "x".into() }.is_failure());
}

fn real_alert(rule: &str, severity: Severity, value: f64) -> Alert {
    Alert {
        rule: rule.into(),
        severity,
        text: ALERT_TEXT.into(),
        speech: None,
        sound: None,
        value: Some(value),
        at_ms: 1,
        test: false,
        plan: None,
        pc_sound: false,
        stream_plan: None,
        sound_only: false,
        local_only: false,
    }
}

/// The `seq` of every `alert` event in `got`, in the order sent.
fn alert_seqs(got: &str) -> Vec<u64> {
    got.split("event: alert\ndata: ")
        .skip(1)
        .map(|rest| {
            let line = rest.lines().next().unwrap();
            serde_json::from_str::<Value>(line).unwrap()["seq"]
                .as_u64()
                .unwrap()
        })
        .collect()
}

#[test]
fn alerts_in_one_tick_go_out_oldest_first_and_none_is_dropped() {
    let (h, hub, port) = host();
    let b = Arc::new(crate::contract::mock::MockBackend::default());
    b.tele().alerts.notifications = starorg_telemetry::alerts::Notifications::InApp;
    h.attach_backend(Arc::downgrade(&b) as BackendRef);
    let (mut c, mut got) = stream(port, "alerts");
    read_until(&mut c, &mut got, "event: hello\n");
    wait("connected", || h.open_streams() == 1);
    // The pump reads the Notifications choice on its first tick with a page.
    std::thread::sleep(Duration::from_millis(400));
    let rules = [
        ("hydrogen_low", Severity::Warn),
        ("quantum_low", Severity::Warn),
        ("shields_low", Severity::Warn),
        ("boost_low", Severity::Warn),
        ("hull_critical", Severity::Critical),
    ];
    let burst: Vec<Alert> = rules.iter().map(|(r, s)| real_alert(r, *s, 0.2)).collect();
    hub.push_alerts(&burst);
    while alert_seqs(&got).len() < rules.len() {
        let more = drain(&mut c, 300);
        assert!(!more.is_empty(), "alerts missing: {got}");
        got.push_str(&more);
    }
    let seqs = alert_seqs(&got);
    assert_eq!(seqs.len(), rules.len(), "{got}");
    assert!(
        seqs.windows(2).all(|w| w[0] < w[1]),
        "oldest first: {seqs:?}"
    );
    assert!(got.find("\"Hydrogen low\"") < got.find("\"Hull critical\""));
    assert!(!got.contains(ALERT_TEXT));
}

/// The pump thread starts late (held here): an alert raised once a page is open still reaches
/// it, and one raised before the page opened does not.
#[test]
fn a_late_pump_still_sends_what_came_after_the_page_opened() {
    let hub = BridgeHub::default();
    let h = OverlayHost::with_availability(hub.clone(), true);
    h.set_assets(assets());
    let (go_tx, go) = std::sync::mpsc::channel::<()>();
    h.hold_next_pump(move || {
        let _ = go.recv();
    });
    let ch = h.sync(Some(0));
    assert!(
        matches!(ch.as_slice(), [OverlayChange::Started { .. }]),
        "{ch:?}"
    );
    let port = h.port().unwrap();
    let b = Arc::new(crate::contract::mock::MockBackend::default());
    b.tele().alerts.notifications = starorg_telemetry::alerts::Notifications::InApp;
    h.attach_backend(Arc::downgrade(&b) as BackendRef);
    hub.push_alerts(&[real_alert("hydrogen_low", Severity::Warn, 0.2)]);
    let (mut c, mut got) = stream(port, "alerts");
    read_until(&mut c, &mut got, "event: hello\n");
    wait("connected", || h.open_streams() == 1);
    hub.push_alerts(&[real_alert("hull_critical", Severity::Critical, 0.2)]);
    go_tx.send(()).unwrap();
    read_until(&mut c, &mut got, "event: alert\n");
    got.push_str(&drain(&mut c, 600));
    assert_eq!(alert_seqs(&got), [2], "{got}");
    assert!(got.contains("\"Hull critical\"") && !got.contains("\"Hydrogen low\""));
}

#[test]
fn test_alerts_without_a_page_are_not_kept_for_later() {
    let (h, _hub, port) = host();
    for _ in 0..5 {
        h.test_alert(None, None);
    }
    let (mut c, mut got) = stream(port, "alerts");
    read_until(&mut c, &mut got, "event: hello\n");
    wait("connected", || h.open_streams() == 1);
    got.push_str(&drain(&mut c, 700));
    assert_eq!(got.matches("event: alert\n").count(), 0, "{got}");
    // With a page: one press, one card, and its seq is exact in JavaScript (below 2^53).
    h.test_alert(None, None);
    read_until(&mut c, &mut got, "event: alert\n");
    got.push_str(&drain(&mut c, 400));
    let seqs = alert_seqs(&got);
    assert_eq!(seqs.len(), 1, "{got}");
    assert!(seqs[0] > TEST_ALERT_BASE && seqs[0] < (1 << 53));
}

#[test]
fn sample_mission_and_session_are_sent_once_while_unchanged() {
    let (h, _hub, port) = host();
    h.set_sample(true);
    let (mut c, mut got) = stream(port, "full");
    read_until(&mut c, &mut got, "event: mission\n");
    read_until(&mut c, &mut got, "event: session\n");
    // Longer than a slow read (2 s): the countdown's end does not move, nothing is re-sent.
    // (The bar moves 4 times a second, so read for a fixed time, not until it goes quiet.)
    let end = Instant::now() + Duration::from_millis(2_600);
    while Instant::now() < end {
        got.push_str(&drain(&mut c, 100));
    }
    assert_eq!(got.matches("event: mission\n").count(), 1, "{got}");
    assert_eq!(got.matches("event: session\n").count(), 1, "{got}");
}
