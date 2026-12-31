//! What leaves the PC: an allowlist per data group, nothing else.
//!
//! Each builder walks a fixed table of field paths (the spec's "Data contract", the fields
//! the relay's web UI reads in `renderCard`) and copies a value only when its group is on and
//! the value has the expected shape. Nothing is copied by default, nothing is passed
//! through: the player's handle, wallet balance (`uec_balance`), entity ids, the server address,
//! session ids and unknown fields cannot get out because no table names them. The shard is
//! named by its own group only.

use crate::groups::{Group, Selection};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy)]
enum Shape {
    /// A number with `|x| <= 1e30` (the game sends `3.4e38` for "absent").
    Num,
    Bool,
    /// An enum or class name: ASCII without spaces, up to 64 bytes.
    Enum,
    /// Short display text: no control characters, up to 128 bytes.
    Text,
}

struct Field {
    group: Group,
    /// Sent only while this group sends too.
    with: Option<Group>,
    path: &'static [&'static str],
    shape: Shape,
}

const fn f(group: Group, path: &'static [&'static str], shape: Shape) -> Field {
    Field {
        group,
        with: None,
        path,
        shape,
    }
}

use Group::{Flight, Location, Pilot, Shard, Ship};
use Shape::{Bool, Enum, Num, Text};

/// Kind `frame` (the game's telemetry frame).
const FRAME: &[Field] = &[
    // ship: class, hull, fuel, shields
    f(Ship, &["vehicle", "state", "class_name"], Enum),
    f(Ship, &["vehicle", "state", "health"], Num),
    f(Ship, &["vehicle", "state", "shields", "level"], Num),
    f(
        Ship,
        &["vehicle", "state", "power", "shield_generators"],
        Bool,
    ),
    f(Ship, &["vehicle", "state", "power", "powerplants"], Bool),
    f(
        Ship,
        &["vehicle", "state", "flight", "instruments", "hydrogen_fuel"],
        Num,
    ),
    f(
        Ship,
        &["vehicle", "state", "flight", "instruments", "quantum_fuel"],
        Num,
    ),
    // flight: speed, boost, master mode, gear (sent only together with ship)
    f(
        Flight,
        &["vehicle", "state", "flight", "instruments", "speed"],
        Num,
    ),
    f(
        Flight,
        &[
            "vehicle",
            "state",
            "flight",
            "instruments",
            "boost",
            "reserves",
        ],
        Num,
    ),
    f(
        Flight,
        &[
            "vehicle",
            "state",
            "flight",
            "instruments",
            "boost",
            "engaged",
        ],
        Bool,
    ),
    f(Flight, &["vehicle", "state", "master_mode", "mode"], Enum),
    f(
        Flight,
        &["vehicle", "state", "flight", "state", "is_landed"],
        Bool,
    ),
    f(
        Flight,
        &["vehicle", "state", "flight", "state", "gear"],
        Enum,
    ),
    // flight: the quantum jump. Where it goes says where you are, so that needs location on
    // too, and flight: alone it would make a `vehicle` that draws as a ship with empty bars.
    f(
        Flight,
        &["vehicle", "state", "quantum_travel", "state"],
        Enum,
    ),
    f(
        Flight,
        &["vehicle", "state", "quantum_travel", "spool_ratio"],
        Num,
    ),
    f(
        Flight,
        &["vehicle", "state", "quantum_travel", "calibration_ratio"],
        Num,
    ),
    f(
        Flight,
        &["vehicle", "state", "quantum_travel", "eta_seconds"],
        Num,
    ),
    f(
        Flight,
        &["vehicle", "state", "quantum_travel", "remaining_distance_m"],
        Num,
    ),
    Field {
        group: Location,
        with: Some(Flight),
        path: &[
            "vehicle",
            "state",
            "quantum_travel",
            "destination",
            "display_name",
        ],
        shape: Text,
    },
    // shard: in the frame only with the game's own displayinfo setting
    f(Shard, &["game", "debug", "shard_id"], Enum),
    f(Shard, &["game", "debug", "network", "ping_ms"], Num),
    f(
        Shard,
        &["game", "debug", "network", "packet_loss_percent"],
        Num,
    ),
    f(Shard, &["game", "debug", "server", "fps"], Num),
    // pilot: health, oxygen, vitals
    f(Pilot, &["actor", "vitals", "health", "current"], Num),
    f(Pilot, &["actor", "vitals", "health", "max"], Num),
    f(Pilot, &["actor", "vitals", "oxygen", "current"], Num),
    f(Pilot, &["actor", "vitals", "oxygen", "max"], Num),
    f(Pilot, &["actor", "vitals", "heart_rate"], Num),
    f(Pilot, &["actor", "state", "crew_role"], Enum),
    f(Pilot, &["actor", "state", "operator_mode"], Enum),
    f(
        Pilot,
        &["actor", "environment", "breathable_atmosphere"],
        Bool,
    ),
    // The own life state, written into the frame by the app (`downed`, `down` or `dead` and
    // whole seconds since; absent: ok). Never who, what or where.
    f(Pilot, &["actor", "life", "state"], Enum),
    f(Pilot, &["actor", "life", "age_s"], Num),
];

/// Kind `signals` (from Game.log). Never `nearby` or any other player's handle.
const SIGNALS: &[Field] = &[
    f(Ship, &["own_ship", "display"], Text),
    f(Location, &["zone", "text"], Text),
    f(Location, &["armistice"], Bool),
];

/// Kind `session` (from Game.log): the star system, and with the shard group the shard, its
/// region and since when. Never the server's address.
const SESSION: &[Field] = &[
    f(Location, &["system"], Text),
    f(Shard, &["shard"], Enum),
    f(Shard, &["shard_short"], Text),
    f(Shard, &["region_name"], Text),
    f(Shard, &["joined_at"], Text),
];

const MAX_ABS: f64 = 1e30;

/// Drop a trailing `_<6 or more digits>` (an entity id the game appends to names).
pub fn strip_entity_suffix(s: &str) -> &str {
    if let Some(i) = s.rfind('_') {
        let tail = &s[i + 1..];
        if tail.len() >= 6 && tail.bytes().all(|b| b.is_ascii_digit()) {
            return &s[..i];
        }
    }
    s
}

fn clean(v: &Value, shape: Shape) -> Option<Value> {
    match shape {
        Shape::Num => {
            let x = v.as_f64()?;
            (x.is_finite() && x.abs() <= MAX_ABS).then(|| v.clone())
        }
        Shape::Bool => v.as_bool().map(Value::Bool),
        Shape::Enum => {
            let s = strip_entity_suffix(v.as_str()?);
            let ok = !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic());
            ok.then(|| Value::String(s.to_string()))
        }
        Shape::Text => {
            let s = strip_entity_suffix(v.as_str()?.trim());
            let ok = !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control);
            ok.then(|| Value::String(s.to_string()))
        }
    }
}

fn get<'a>(src: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(src, |v, k| v.as_object()?.get(*k))
}

fn put(out: &mut Map<String, Value>, path: &[&str], value: Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = out;
    for k in parents {
        let entry = node
            .entry(k.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let Value::Object(m) = entry else { return };
        node = m;
    }
    node.insert(last.to_string(), value);
}

fn pick(src: &Value, table: &[Field], sel: &Selection) -> Map<String, Value> {
    let sending = sel.sending();
    let mut out = Map::new();
    let on = |g: &Group| sending.contains(g);
    for field in table
        .iter()
        .filter(|f| on(&f.group) && f.with.as_ref().is_none_or(on))
    {
        if let Some(v) = get(src, field.path).and_then(|v| clean(v, field.shape)) {
            put(&mut out, field.path, v);
        }
    }
    out
}

/// The `data` of a `frame` state message, or `None` when no group sends anything (then no
/// message at all). Carries `"shared": [...]` with the groups that send, so the relay's card
/// reads "Ship not shared" rather than "On foot" when ship is off.
pub fn frame_data(frame: &Value, sel: &Selection) -> Option<Value> {
    let sending = sel.sending();
    if sending.is_empty() {
        return None;
    }
    let mut out = pick(frame, FRAME, sel);
    out.insert(
        "shared".into(),
        Value::Array(
            sending
                .iter()
                .map(|g| Value::String(g.name().into()))
                .collect(),
        ),
    );
    Some(Value::Object(out))
}

/// The `data` of a `signals` state message: `own_ship.display` (ship), `zone.text` and
/// `armistice` (location). `None` when nothing of it is on or known.
pub fn signals_data(signals: &Value, sel: &Selection) -> Option<Value> {
    let out = pick(signals, SIGNALS, sel);
    (!out.is_empty()).then_some(Value::Object(out))
}

/// The `data` of a `session` state message: `system` (location) and the shard (shard). `None`
/// when nothing of it is on or known.
pub fn session_data(session: &Value, sel: &Selection) -> Option<Value> {
    let out = pick(session, SESSION, sel);
    (!out.is_empty()).then_some(Value::Object(out))
}

/// How long a call for help asks to be shown, in seconds.
pub const HELP_TTL_S: u64 = 120;

/// The `data` of a `help` state message, sent by a press whatever groups are on: the place and
/// system names the location group would send, or nothing where they are not known. `signals`
/// and `session` are the Game.log views the other kinds are built from; no table reads a
/// position.
pub fn help_data(signals: Option<&Value>, session: Option<&Value>, ttl_s: u64) -> Value {
    let name = |src: Option<&Value>, path: &[&str]| {
        src.and_then(|v| get(v, path)).and_then(|v| clean(v, Text))
    };
    let mut out = Map::new();
    out.insert("v".into(), 1.into());
    out.insert("ttl_s".into(), ttl_s.into());
    if let Some(p) = name(signals, &["zone", "text"]) {
        out.insert("place".into(), p);
    }
    if let Some(s) = name(session, &["system"]) {
        out.insert("system".into(), s);
    }
    Value::Object(out)
}

/// Every field a group sends, as `<kind>:<dotted path>`.
pub(crate) fn group_fields(g: Group) -> Vec<String> {
    [("frame", FRAME), ("signals", SIGNALS), ("session", SESSION)]
        .into_iter()
        .flat_map(|(kind, table)| {
            table
                .iter()
                .filter(move |f| f.group == g)
                .map(move |f| format!("{kind}:{}", f.path.join(".")))
        })
        .collect()
}

/// Test helpers, also for starorg-relay's tests (feature `test-support`).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code))]
#[doc(hidden)]
pub mod tests {
    use super::*;
    use serde_json::json;

    /// A synthetic frame stuffed with everything that must not leave the PC.
    pub fn stuffed_frame() -> Value {
        json!({
            "player": {"handle": "Secret_Handle_X", "name": "Secret_Handle_X", "geid": 987654321012u64},
            "account_id": "acct-SECRET-1",
            "server": {"address": "10.9.8.7:64090", "shard": "pub_use1b_SECRET_shard", "session_id": "sess-SECRET"},
            "unknown_top": {"anything": "LEAK-unknown-top"},
            "actor": {
                "name": "Secret_Handle_X",
                "id": 555444333222u64,
                "vitals": {
                    "health": {"current": 80.5, "max": 100.0},
                    "oxygen": {"current": 0.9, "max": 1.0},
                    "hunger": {"current": 12.0, "max": 100.0},
                    "heart_rate": 72.25,
                    "leak_vital": "LEAK-vital"
                },
                "state": {
                    "uec_balance": "15001986",
                    "balance": 424242,
                    "seat_name": "RSI_Perseus_Pilot_Seat_8776053",
                    "crew_role": "ACTOR_CREW_ROLE_PILOT",
                    "operator_mode": "ACTOR_OPERATOR_MODE_FLIGHT",
                    "locomotion": "LEAK_LOCOMOTION"
                },
                "environment": {"breathable_atmosphere": false, "external_temperature": 20.0}
            },
            "vehicle": {
                "id": 111222333444u64,
                "owner": "Secret_Handle_X",
                "state": {
                    "name": "RSI_Perseus_877605340580",
                    "class_name": "RSI_Perseus_877605340580",
                    "health": 0.75,
                    "shields": {"level": 0.5, "faces": [1, 2, 3, 4]},
                    "power": {"shield_generators": true, "powerplants": false, "weapons": true},
                    "master_mode": {"mode": "VEHICLE_MASTER_MODE_SCM", "spooled": true},
                    "quantum_travel": {
                        "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "spool_ratio": 1.0,
                        "calibration_ratio": 0.5, "eta_seconds": 42.5,
                        "remaining_distance_m": 8.0e9, "leak": "LEAK-qt",
                        "destination": {"id": "LEAK-dest-id", "display_name": "Demo Station"}
                    },
                    "flight": {
                        "state": {"is_landed": false, "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED", "vtol": "LEAK_VTOL"},
                        "instruments": {
                            "hydrogen_fuel": 0.8,
                            "quantum_fuel": 0.6,
                            "speed": 212.5,
                            "altitude": 3.4028235e38,
                            "g_meter": {"current": 1.2},
                            "boost": {"reserves": 0.4, "engaged": true, "output": 0.0}
                        }
                    }
                }
            },
            "game": {"state": "LEAK-state", "debug": {
                "fps": 61.5, "universe_time_unix_ms": "LEAK-time",
                "shard_id": "pub_use1b_0_020", "shard_name": "LEAK-shard-name",
                "network": {"ping_ms": 31.0, "packet_loss_percent": 0.5, "bits_per_second_in": 777777},
                "server": {"fps": 21.0, "hitch_count": 888888}
            }},
            "weapons": {"settings": {"precision_lines": true}}
        })
    }

    const FORBIDDEN: &[&str] = &[
        "Secret_Handle_X",
        "SECRET",
        "LEAK",
        "15001986",
        "424242",
        "uec_balance",
        "balance",
        "877605340580",
        "987654321012",
        "555444333222",
        "111222333444",
        "8776053",
        "10.9.8.7",
        "seat_name",
        "account_id",
        "hunger",
        "altitude",
        "g_meter",
        "weapons\":{\"settings",
        "61.5",
        "777777",
        "888888",
    ];

    fn assert_clean(text: &str) {
        for bad in FORBIDDEN {
            assert!(!text.contains(bad), "{bad} leaked into {text}");
        }
    }

    fn all_on() -> Selection {
        Group::ALL
            .into_iter()
            .fold(Selection::none(), |s, g| s.with(g))
    }

    #[test]
    fn everything_on_copies_only_the_allowlist() {
        let out = frame_data(&stuffed_frame(), &all_on()).unwrap();
        let text = serde_json::to_string(&out).unwrap();
        assert_clean(&text);
        assert_eq!(
            out,
            json!({
                "shared": ["ship", "pilot", "flight", "location", "shard"],
                "game": {"debug": {
                    "shard_id": "pub_use1b_0_020",
                    "network": {"ping_ms": 31.0, "packet_loss_percent": 0.5},
                    "server": {"fps": 21.0}
                }},
                "actor": {
                    "vitals": {
                        "health": {"current": 80.5, "max": 100.0},
                        "oxygen": {"current": 0.9, "max": 1.0},
                        "heart_rate": 72.25
                    },
                    "state": {
                        "crew_role": "ACTOR_CREW_ROLE_PILOT",
                        "operator_mode": "ACTOR_OPERATOR_MODE_FLIGHT"
                    },
                    "environment": {"breathable_atmosphere": false}
                },
                "vehicle": {"state": {
                    "class_name": "RSI_Perseus",
                    "health": 0.75,
                    "shields": {"level": 0.5},
                    "power": {"shield_generators": true, "powerplants": false},
                    "master_mode": {"mode": "VEHICLE_MASTER_MODE_SCM"},
                    "quantum_travel": {
                        "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "spool_ratio": 1.0,
                        "calibration_ratio": 0.5, "eta_seconds": 42.5,
                        "remaining_distance_m": 8.0e9,
                        "destination": {"display_name": "Demo Station"}
                    },
                    "flight": {
                        "state": {"is_landed": false, "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED"},
                        "instruments": {
                            "hydrogen_fuel": 0.8,
                            "quantum_fuel": 0.6,
                            "speed": 212.5,
                            "boost": {"reserves": 0.4, "engaged": true}
                        }
                    }
                }}
            })
        );
    }

    /// Where the player is (the app's `nav.*`, docs/plans/specs/nav-game-overlay.md) is in no table:
    /// put into each source as a bus answer would hold it, with every group on, it never gets out.
    #[test]
    fn the_players_position_never_leaves_whatever_is_on() {
        let nav = json!({
            "nav.dest": "LEAK-dest", "nav.distance": 12_345.0, "nav.bearing": 271.0,
            "nav.near1.name": "LEAK-near", "nav.quality": {"key": "fix"},
            "nav": {"x": 98_765.0, "dest": "LEAK-dest"}
        });
        let mut frame = stuffed_frame();
        let mut signals = json!({"zone.text": "Area18", "armistice": true});
        let mut session = json!({"system": "Stanton"});
        for v in [&mut frame, &mut signals, &mut session] {
            for (k, x) in nav.as_object().unwrap() {
                v[k] = x.clone();
            }
        }
        let out = [
            frame_data(&frame, &all_on()),
            signals_data(&signals, &all_on()),
            session_data(&session, &all_on()),
            Some(help_data(Some(&signals), Some(&session), HELP_TTL_S)),
        ];
        let text = serde_json::to_string(&out).unwrap();
        for bad in ["LEAK", "nav", "12345", "98765", "271"] {
            assert!(!text.contains(bad), "{bad} in {text}");
        }
    }

    #[test]
    fn every_group_alone_stays_clean() {
        for g in Group::ALL {
            let sel = Selection::none().with(g);
            if let Some(out) = frame_data(&stuffed_frame(), &sel) {
                assert_clean(&serde_json::to_string(&out).unwrap());
            }
        }
    }

    /// The jump goes with flight; where it goes needs location as well, and never makes a
    /// vehicle of its own.
    #[test]
    fn a_jump_names_its_destination_only_with_flight_and_location() {
        let jump = |sel: Selection| {
            frame_data(&stuffed_frame(), &sel).unwrap()["vehicle"]["state"]["quantum_travel"]
                .clone()
        };
        let flight = Selection::none().with(Group::Ship).with(Group::Flight);
        assert_eq!(jump(flight)["eta_seconds"], json!(42.5));
        assert!(jump(flight).get("destination").is_none());
        assert_eq!(
            jump(flight.with(Group::Location))["destination"],
            json!({"display_name": "Demo Station"})
        );
        let no_flight = Selection::none().with(Group::Ship).with(Group::Location);
        assert!(jump(no_flight).is_null());
        // Flight on without ship does not send, so it does not carry the destination either.
        let no_ship = Selection::none().with(Group::Flight).with(Group::Location);
        let out = frame_data(&stuffed_frame(), &no_ship).unwrap();
        assert_eq!(out, json!({"shared": ["location"]}));
    }

    #[test]
    fn the_shard_is_sent_only_with_its_own_group() {
        let session = json!({"system": "Stanton", "shard": "pub_use1b_0_020",
            "shard_short": "USE1B · 020", "region_name": "US East", "region_code": "LEAK",
            "joined_at": "2026-01-01T00:00:00.000Z", "server_address": "10.9.8.7"});
        let rest = Group::ALL
            .into_iter()
            .filter(|g| *g != Group::Shard)
            .fold(Selection::none(), |s, g| s.with(g));
        let text = json!([
            frame_data(&stuffed_frame(), &rest),
            session_data(&session, &rest)
        ])
        .to_string();
        for bad in ["use1b", "USE1B", "US East", "2026-01-01", "debug", "ping"] {
            assert!(!text.contains(bad), "{bad} in {text}");
        }
        let shard = Selection::none().with(Group::Shard);
        assert_eq!(
            session_data(&session, &shard).unwrap(),
            json!({"shard": "pub_use1b_0_020", "shard_short": "USE1B · 020",
                "region_name": "US East", "joined_at": "2026-01-01T00:00:00.000Z"})
        );
        let frame = frame_data(&stuffed_frame(), &shard).unwrap();
        assert!(frame.get("vehicle").is_none() && frame.get("actor").is_none());
        assert_eq!(frame["shared"], json!(["shard"]));
        assert_clean(&frame.to_string());
    }

    #[test]
    fn life_is_sent_only_with_pilot() {
        let mut f = stuffed_frame();
        f["actor"]["life"] = json!({"state": "downed", "age_s": 12, "killer": "Secret_Handle_X",
            "weapon": "LEAK-weapon", "cause": "LEAK-cause", "place": "LEAK-place"});
        let pilot = frame_data(&f, &Selection::none().with(Group::Pilot)).unwrap();
        assert_eq!(
            pilot["actor"]["life"],
            json!({"state": "downed", "age_s": 12})
        );
        assert_clean(&pilot.to_string());
        for g in Group::ALL.into_iter().filter(|g| *g != Group::Pilot) {
            if let Some(out) = frame_data(&f, &Selection::none().with(g)) {
                assert!(!out.to_string().contains("life"), "{g:?}");
            }
        }
        assert!(group_fields(Group::Pilot).contains(&"frame:actor.life.state".to_string()));
    }

    #[test]
    fn a_call_for_help_names_a_place_and_nothing_else() {
        let signals = json!({"zone": {"text": "Area18", "pos": [1.5, 2.5]}, "location": "LEAK",
            "nearby": [{"display": "Secret_Handle_X"}]});
        let session = json!({"system": "Stanton", "shard": "pub_use1b_SECRET"});
        assert_eq!(
            help_data(Some(&signals), Some(&session), HELP_TTL_S),
            json!({"v": 1, "ttl_s": 120, "place": "Area18", "system": "Stanton"})
        );
        // Unknown: left out.
        assert_eq!(
            help_data(None, Some(&json!({"system": null})), 40),
            json!({"v": 1, "ttl_s": 40})
        );
    }

    #[test]
    fn groups_off_means_no_message() {
        assert_eq!(frame_data(&stuffed_frame(), &Selection::none()), None);
        let only_unsent = Selection::none().with(Group::Crime).with(Group::Contract);
        assert_eq!(frame_data(&stuffed_frame(), &only_unsent), None);
        // Flight without ship sends nothing (it would draw as an empty ship).
        assert_eq!(
            frame_data(&stuffed_frame(), &Selection::none().with(Group::Flight)),
            None
        );
        assert_eq!(
            signals_data(&json!({"zone": {"text": "Area18"}}), &Selection::none()),
            None
        );
        assert_eq!(
            session_data(&json!({"system": "Stanton"}), &Selection::none()),
            None
        );
    }

    #[test]
    fn shared_marker_and_partial_groups() {
        let pilot = frame_data(&stuffed_frame(), &Selection::none().with(Group::Pilot)).unwrap();
        assert_eq!(pilot["shared"], json!(["pilot"]));
        assert!(pilot.get("vehicle").is_none(), "ship off: no vehicle");
        assert!(pilot["actor"]["vitals"]["heart_rate"].is_number());

        let ship = frame_data(&stuffed_frame(), &Selection::none().with(Group::Ship)).unwrap();
        assert_eq!(ship["shared"], json!(["ship"]));
        assert!(ship.get("actor").is_none());
        assert!(
            ship["vehicle"]["state"].get("master_mode").is_none(),
            "flight off"
        );
        assert!(
            ship["vehicle"]["state"]["flight"]["instruments"]
                .get("speed")
                .is_none()
        );
        assert_eq!(
            ship["vehicle"]["state"]["flight"]["instruments"]["hydrogen_fuel"],
            json!(0.8)
        );

        // Location only: a frame with just the marker keeps the card fresh ("Ship not shared").
        let loc = frame_data(&stuffed_frame(), &Selection::none().with(Group::Location)).unwrap();
        assert_eq!(loc, json!({"shared": ["location"]}));

        // On foot with ship shared: no vehicle, the marker lists ship ("On foot").
        let on_foot = json!({"actor": {"vitals": {"heart_rate": 60}}});
        let out = frame_data(&on_foot, &Selection::none().with(Group::Ship)).unwrap();
        assert_eq!(out, json!({"shared": ["ship"]}));
    }

    #[test]
    fn absent_floats_and_bad_shapes_are_dropped() {
        let frame = json!({"vehicle": {"state": {
            "class_name": {"nested": "LEAK"},
            "health": 3.4028235e38,
            "shields": {"level": -1e31},
            "power": {"shield_generators": "true", "powerplants": 1},
            "flight": {"instruments": {"hydrogen_fuel": 1e30, "quantum_fuel": "0.5"}},
            "master_mode": {"mode": "has space"}
        }}});
        let sel = Selection::none().with(Group::Ship).with(Group::Flight);
        let out = frame_data(&frame, &sel).unwrap();
        assert_eq!(
            out,
            json!({
                "shared": ["ship", "flight"],
                "vehicle": {"state": {"flight": {"instruments": {"hydrogen_fuel": 1e30}}}}
            })
        );
        // Not an object at all.
        assert_eq!(
            frame_data(&json!("LEAK"), &sel).unwrap(),
            json!({"shared": ["ship", "flight"]})
        );
    }

    #[test]
    fn entity_suffix() {
        assert_eq!(
            strip_entity_suffix("RSI_Perseus_877605340580"),
            "RSI_Perseus"
        );
        assert_eq!(strip_entity_suffix("ANVL_F7A_Mk2_123456"), "ANVL_F7A_Mk2");
        assert_eq!(
            strip_entity_suffix("ANVL_F7A_Mk2_12345"),
            "ANVL_F7A_Mk2_12345"
        );
        assert_eq!(strip_entity_suffix("RSI_Perseus"), "RSI_Perseus");
        assert_eq!(strip_entity_suffix("Ship_12345a678"), "Ship_12345a678");
        assert_eq!(strip_entity_suffix("_1234567"), "");
    }

    #[test]
    fn signals_and_session_choices() {
        let signals = json!({
            "zone": {"kind": "armistice", "text": "Area18", "since_ms": 1},
            "armistice": true,
            "jurisdiction": "LEAK-jurisdiction",
            "location": "LEAK-location",
            "own_ship": {"class": "RSI_Perseus", "display": "RSI Perseus", "source": "LEAK-source"},
            "nearby": [{"class": "Secret_Handle_X", "display": "Secret_Handle_X"}],
            "deaths": 3
        });
        let session = json!({
            "system": "Stanton",
            "shard_short": "USE1B · 020",
            "shard": "pub_use1b_SECRET",
            "region_code": "use1",
            "build": "9999999",
            "queue_name": "LEAK"
        });

        let loc = Selection::none().with(Group::Location);
        let s = signals_data(&signals, &loc).unwrap();
        assert_eq!(s, json!({"zone": {"text": "Area18"}, "armistice": true}));
        let ses = session_data(&session, &loc).unwrap();
        assert_eq!(ses, json!({"system": "Stanton"}));
        let text = serde_json::to_string(&(s, ses)).unwrap();
        assert_clean(&text);
        assert!(!text.contains("USE1B") && !text.contains("use1"), "{text}");

        let ship = Selection::none().with(Group::Ship);
        assert_eq!(
            signals_data(&signals, &ship).unwrap(),
            json!({"own_ship": {"display": "RSI Perseus"}})
        );
        assert_eq!(session_data(&session, &ship), None);
        // Pilot sends neither.
        let pilot = Selection::none().with(Group::Pilot);
        assert_eq!(signals_data(&signals, &pilot), None);
        assert_eq!(session_data(&session, &pilot), None);
        // Location on but nothing known yet.
        assert_eq!(session_data(&json!({"system": null}), &loc), None);
    }

    #[test]
    fn group_field_lists() {
        assert!(group_fields(Group::Ship).contains(&"frame:vehicle.state.class_name".to_string()));
        assert!(group_fields(Group::Ship).contains(&"signals:own_ship.display".to_string()));
        assert_eq!(
            group_fields(Group::Location),
            vec![
                "frame:vehicle.state.quantum_travel.destination.display_name",
                "signals:zone.text",
                "signals:armistice",
                "session:system"
            ]
        );
        assert!(group_fields(Group::Crime).is_empty());
    }
}
