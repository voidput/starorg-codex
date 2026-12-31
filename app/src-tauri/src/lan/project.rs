//! What a paired device may see: the projections every served byte goes through, and the
//! commands served at all.
//!
//! Built by allowlist, not by removal: each projection makes a new JSON object from the
//! fields named here, so a field added to a type later is not served until it is named.
//! Never served: the game telemetry passphrase, any file path (`USER.cfg`, recordings, the
//! history files, the exe's schema origin, install folders), the wallet balance and the
//! player's name ([`crate::bridge::MASKED`]), People and every handle Game.log names, a
//! contract's giver (a player for a player-made contract) and the frame's
//! `actor.state.tracked_contract` (its details carry the giver), the recording names,
//! the launcher's variables, the loopback endpoint, settings, Activity, `USER.cfg`, alert
//! settings, start, stop, record, replay control, and every command not in
//! [`REMOTE_SERVED`] (game actions only through `super::actions`, to an allowed device). The
//! canary test in `lan/tests.rs` checks the bytes.
//!
//! Served as the game or Game.log writes it: a contract's title. The title of a contract
//! another player made can carry that player's handle, the same text the game shows; the spec
//! says so ("Served and not served").

use crate::contract::telemetry::{TelemetryEvent, TelemetryStatus};
use serde_json::{Map, Value, json};
use starorg_telemetry::live::LinkStatus;

/// The commands a paired device may call (`POST /api/c/<name>`), read-only views of the
/// running stream for the display pages.
pub const REMOTE_SERVED: &[&str] = &[
    "telemetry_status",
    "telemetry_missions",
    "telemetry_mission_cooldowns",
    "telemetry_sessions",
    "telemetry_usage",
    "telemetry_history",
    "telemetry_control_states",
];

/// Commands that are never served, named so no later change slips one in: everything that
/// starts, stops, records, replays, changes settings or reads files. Game actions are neither
/// here nor in [`REMOTE_SERVED`]: [`super::actions::REMOTE_ACTIONS`] serves them only to a
/// device allowed to press, through the Actions tab's own gate.
pub const REMOTE_NEVER: &[&str] = &[
    "telemetry_start",
    "telemetry_stop",
    "telemetry_release",
    "telemetry_configure",
    "telemetry_record",
    "telemetry_recordings",
    "telemetry_recording_delete",
    "telemetry_replay_start",
    "telemetry_replay_control",
    "telemetry_alerts",
    "telemetry_alerts_configure",
    "telemetry_alert_test",
    "telemetry_gamelog",
    "telemetry_people_clear",
    "telemetry_sessions_clear",
    "telemetry_mission_history",
    "telemetry_mission_history_clear",
    "telemetry_bridge_status",
    "telemetry_bridge_configure",
    "telemetry_bridge_triggers",
    "get_settings",
    "save_settings",
    "activity",
    // The PC's own LAN view management: pairing, a device's name and its "Allow actions"
    // switch, removing devices. Never from a device (no route: `404`).
    "lan_status",
    "lan_configure",
    "lan_pair_begin",
    "lan_pair_renew",
    "lan_pair_qr",
    "lan_pair_cancel",
    "lan_pair_decide",
    "lan_device_update",
    "lan_device_screen",
    "lan_device_remove",
    "lan_devices_clear",
    // The app's own switches in a cockpit: on the PC only, not even their states.
    "app_switches_get",
    "app_switch_set",
];

/// Every command name that is not served (the router has no route for it: `404`): all but
/// the read-only views and the two action routes.
pub fn remote_not_served() -> Vec<&'static str> {
    crate::contract::COMMAND_NAMES
        .iter()
        .copied()
        .filter(|n| !REMOTE_SERVED.contains(n) && !super::actions::REMOTE_ACTIONS.contains(n))
        .collect()
}

/// A link state with its reason replaced by a fixed text (a reason can name a path or an
/// address on the PC).
pub fn remote_link(l: &LinkStatus) -> Value {
    match l {
        LinkStatus::Disabled => json!({"state": "disabled"}),
        LinkStatus::NoSchema { .. } => json!({
            "state": "no_schema",
            "reason": "The PC cannot read this game build's telemetry yet.",
        }),
        LinkStatus::Connecting => json!({"state": "connecting"}),
        LinkStatus::Connected => json!({"state": "connected"}),
        LinkStatus::GameNotRunning => json!({"state": "game_not_running"}),
        // The sources tried by name only ("USER.cfg", "game profile", "typed"), never a value;
        // the passphrase is typed on the PC.
        LinkStatus::PassphraseRefused { tried } => {
            json!({"state": "passphrase_refused", "tried": tried})
        }
        LinkStatus::NoPassphraseYet => json!({"state": "no_passphrase_yet"}),
        LinkStatus::Unreachable { .. } => json!({
            "state": "unreachable",
            "reason": "The game's telemetry does not answer on the PC.",
        }),
    }
}

/// Keys of `actor.state` a device never gets beyond [`crate::bridge::MASKED`]: the tracked
/// contract's details name its giver, a player for a player-made contract (the pages read the
/// tracked contract from `telemetry_missions`, without the giver).
pub const REMOTE_ACTOR_MASKED: [&str; 1] = ["tracked_contract"];

/// `actor.state` without [`crate::bridge::MASKED`] and [`REMOTE_ACTOR_MASKED`], the guns' entity
/// names without the number of the one item (no page reads it; the bridge keeps the game's own
/// names for its programs), the rest of the frame as the game sends it (the bridge's decision 5).
fn remote_raw(raw: &Value) -> Value {
    let mut v = raw.clone();
    crate::bridge::mask_frame(&mut v);
    if let Some(st) = v.pointer_mut("/actor/state").and_then(Value::as_object_mut) {
        for k in REMOTE_ACTOR_MASKED {
            st.remove(k);
        }
    }
    let guns = v
        .pointer_mut("/weapons/weapons")
        .and_then(Value::as_array_mut);
    for name in guns.into_iter().flatten().filter_map(|g| g.get_mut("name")) {
        if let Some(s) = name.as_str() {
            *name = Value::from(starorg_telemetry::guns::without_item_number(s));
        }
    }
    v
}

fn pick(src: &Value, keys: &[&str]) -> Value {
    let mut m = Map::new();
    for k in keys {
        m.insert((*k).into(), src.get(*k).cloned().unwrap_or(Value::Null));
    }
    Value::Object(m)
}

/// The Game.log view without People (handles), every other field named.
fn remote_gamelog(v: &Value) -> Value {
    let mut g = pick(
        v,
        &[
            "source",
            "found",
            "rotations",
            "last_line_ms",
            "log_written_ms",
            "session",
            "signals",
            "events",
            "stint",
            "sessions_rev",
            "usage_rev",
        ],
    );
    g["people"] = Value::Null;
    g
}

/// A replay as a device sees it: no recording name.
fn remote_replay(v: &Value) -> Value {
    let mut r = pick(
        v,
        &[
            "start_ms",
            "position_ms",
            "duration_ms",
            "playing",
            "speed",
            "ended",
        ],
    );
    r["name"] = Value::from("");
    r
}

/// Ship class prefix (the game's manufacturer code) -> the ship maker theme's maker id, the same
/// table as `app/src/lib/makerTheme.ts` (`app/tests/fixtures/maker-classes.json` keeps them in
/// step; docs/plans/specs/maker-theme.md).
const MAKER_PREFIX: &[(&str, &str)] = &[
    ("AEGS", "aegis"),
    ("ANVL", "anvil"),
    ("DRAK", "drake"),
    ("ESPR", "esperia"),
    ("GAMA", "gatac"),
    ("KRIG", "kruger"),
    ("MRAI", "mirai"),
    ("ORIG", "origin"),
    ("RSI", "rsi"),
    ("MISC", "misc"),
];

/// The maker id of a ship class; `other` for a ship whose maker has no style; `None`: no ship.
pub fn maker_of_class(class: &str) -> Option<&'static str> {
    let c = class.trim();
    if c.is_empty() {
        return None;
    }
    let code = c.split('_').next().unwrap_or_default();
    Some(
        MAKER_PREFIX
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(code))
            .map_or("other", |(_, m)| m),
    )
}

/// The event's `maker` word: `null` while Appearance > Ship maker is Default; with Auto, the
/// maker id of the ship the event shows (the frame's class, else the context's while seated),
/// `other`, or `none` (no ship now: the page keeps the last one). Only this word is served, never
/// the setting or anything else of Appearance.
fn remote_maker(full: &Value, maker_auto: bool) -> Value {
    if !maker_auto {
        return Value::Null;
    }
    let frame_class = full
        .pointer("/frame/snapshot/ship/class_name")
        .and_then(Value::as_str);
    let seated = matches!(
        full.pointer("/context/mode").and_then(Value::as_str),
        Some("pilot" | "gunner" | "crew")
    );
    let context_class = full
        .pointer("/context/ship")
        .and_then(Value::as_str)
        .filter(|_| seated);
    let maker = frame_class
        .and_then(maker_of_class)
        .or_else(|| context_class.and_then(maker_of_class));
    Value::from(maker.unwrap_or("none"))
}

/// One telemetry event as a paired device gets it. `maker_auto`: Appearance > Ship maker is
/// Auto on the PC (the event then names the ship's maker, [`remote_maker`]).
pub fn remote_event(e: &TelemetryEvent, maker_auto: bool) -> Value {
    let full = serde_json::to_value(e).unwrap_or(Value::Null);
    let frame = full.get("frame").filter(|f| !f.is_null()).map(|f| {
        json!({
            "seq": f.get("seq").cloned().unwrap_or(Value::Null),
            "received_ms": f.get("received_ms").cloned().unwrap_or(Value::Null),
            "snapshot": f.get("snapshot").cloned().unwrap_or(Value::Null),
            "raw": remote_raw(f.get("raw").unwrap_or(&Value::Null)),
            "qt_floor": f.get("qt_floor").cloned().unwrap_or(Value::Null),
            "qt_no_data": f.get("qt_no_data").cloned().unwrap_or(Value::Bool(false)),
            // Model names and states, never the number of the item itself (guns.rs), as in `raw`.
            "guns": f.get("guns").cloned().unwrap_or_else(|| json!([])),
        })
    });
    json!({
        "session": e.session,
        "status": e.status.as_ref().map(remote_link),
        "frame": frame,
        "replay": full.get("replay").filter(|r| !r.is_null()).map(remote_replay),
        "alerts": remote_alerts(&full),
        "gamelog": full.get("gamelog").filter(|g| !g.is_null()).map(remote_gamelog),
        "context": full.get("context").cloned().unwrap_or(Value::Null),
        "maker": remote_maker(&full, maker_auto),
    })
}

/// The alerts of an event, without those about a teammate (they never leave this PC).
fn remote_alerts(full: &Value) -> Value {
    let mut a = full.get("alerts").cloned().unwrap_or_else(|| json!([]));
    if let Some(l) = a.as_array_mut() {
        l.retain(|a| a["local_only"] != json!(true));
    }
    a
}

/// `telemetry_status` as a paired device gets it: the switches the pages read, the channels
/// by name with an opaque install id, the link, the replay without its name. No path, no
/// endpoint, no dialling facts, no launcher text, no recording.
pub fn remote_status(s: &TelemetryStatus) -> Value {
    let full = serde_json::to_value(s).unwrap_or(Value::Null);
    // Install ids can be folder paths: each install gets a stable opaque id instead.
    let mut installs: Vec<String> = Vec::new();
    let mut opaque = |install: &str| -> String {
        let i = installs
            .iter()
            .position(|x| x == install)
            .unwrap_or_else(|| {
                installs.push(install.to_owned());
                installs.len() - 1
            });
        format!("install-{i}")
    };
    let line = |l: &Value| json!({"line": "", "state": l.get("state").cloned().unwrap_or(Value::Null), "value": null});
    let channels: Vec<Value> = s
        .channels
        .iter()
        .zip(full["channels"].as_array().into_iter().flatten())
        .map(|(c, raw)| {
            json!({
                "install": opaque(&c.install),
                "channel": c.channel,
                "game_version": c.game_version,
                "offered": c.offered,
                "reason": null,
                "user_cfg": "",
                "telemetry_line": line(&raw["telemetry_line"]),
                "triggers_line": line(&raw["triggers_line"]),
                "displayinfo_line": line(&raw["displayinfo_line"]),
                "exe_found": c.exe_found,
            })
        })
        .collect();
    let streaming = s
        .streaming
        .as_ref()
        .map(|t| json!({"install": opaque(&t.install), "channel": t.channel}));
    let st = &s.settings;
    json!({
        "settings": {
            "enabled": st.enabled,
            "port": 0,
            "triggers": st.triggers,
            "record": false,
            "gamelog": st.gamelog,
            "people": false,
            "sessions": st.sessions,
            "missions": st.missions,
        },
        "channels": channels,
        "help_os": full["help_os"],
        "env_help": "",
        "endpoint": "",
        // How the PC finds the game (addresses, ports, Game.log notes): the PC's only.
        "discovery": null,
        "link": remote_link(&s.link),
        "streaming": streaming,
        "session": s.session,
        "schema": s.schema.as_ref().map(|x| json!({"key": x.key, "origin": "", "files": x.files})),
        "ui_hz": s.ui_hz,
        "dangerous": s.dangerous,
        "mock": s.mock,
        "replay": full.get("replay").filter(|r| !r.is_null()).map(remote_replay),
        "recording": null,
        "record_error": null,
        // Where the PC keeps a passphrase and which port it chose: the PC's only.
        "passphrase_memory": {"remember": false, "saved": false, "store": null},
        "port_kept_over": null,
    })
}

/// `telemetry_missions`: [`scrub`], and no `map` of an open contract (its star map place or
/// system): the PC's own windows open the map. Nor its `steps`: a cockpit's logbook part lists them on
/// the PC only. The title and the current objective are served, in the game's own words, which can
/// name a place.
pub fn missions(v: Value) -> Value {
    let mut v = scrub(v);
    if let Some(a) = v.get_mut("active").and_then(Value::as_array_mut) {
        for m in a.iter_mut().filter_map(Value::as_object_mut) {
            m.remove("map");
            m.remove("steps");
        }
    }
    v
}

/// The other served views: every `path` emptied and every `error` text replaced (both can
/// name a file on the PC), every `giver` emptied (a player for a player-made contract), at any
/// depth.
pub fn scrub(mut v: Value) -> Value {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    match k.as_str() {
                        "path" | "giver" if !x.is_null() => *x = Value::Null,
                        "error" if x.is_string() => {
                            *x = Value::from("The PC could not read or write this.");
                        }
                        _ => walk(x),
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    v
}
