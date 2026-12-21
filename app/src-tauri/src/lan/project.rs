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
//! [`REMOTE_SERVED`]. The canary test in `lan/tests.rs` checks the bytes.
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

/// Commands that are never served in this version, named so no later change slips one in:
/// game actions (stage 5 of the spec), and everything that starts, stops, records, replays,
/// changes settings or reads files.
pub const REMOTE_NEVER: &[&str] = &[
    "telemetry_trigger",
    "telemetry_actions",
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
    "lan_status",
    "lan_configure",
];

/// Every command name that is not served (the router has no route for it: `404`).
pub fn remote_not_served() -> Vec<&'static str> {
    crate::contract::COMMAND_NAMES
        .iter()
        .copied()
        .filter(|n| !REMOTE_SERVED.contains(n))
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

/// `actor.state` without [`crate::bridge::MASKED`] and [`REMOTE_ACTOR_MASKED`], the rest of the
/// frame as the game sends it (the bridge's decision 5).
fn remote_raw(raw: &Value) -> Value {
    let mut v = raw.clone();
    crate::bridge::mask_frame(&mut v);
    if let Some(st) = v.pointer_mut("/actor/state").and_then(Value::as_object_mut) {
        for k in REMOTE_ACTOR_MASKED {
            st.remove(k);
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

/// One telemetry event as a paired device gets it.
pub fn remote_event(e: &TelemetryEvent) -> Value {
    let full = serde_json::to_value(e).unwrap_or(Value::Null);
    let frame = full.get("frame").filter(|f| !f.is_null()).map(|f| {
        json!({
            "seq": f.get("seq").cloned().unwrap_or(Value::Null),
            "received_ms": f.get("received_ms").cloned().unwrap_or(Value::Null),
            "snapshot": f.get("snapshot").cloned().unwrap_or(Value::Null),
            "raw": remote_raw(f.get("raw").unwrap_or(&Value::Null)),
        })
    });
    json!({
        "session": e.session,
        "status": e.status.as_ref().map(remote_link),
        "frame": frame,
        "replay": full.get("replay").filter(|r| !r.is_null()).map(remote_replay),
        "alerts": full.get("alerts").cloned().unwrap_or_else(|| json!([])),
        "gamelog": full.get("gamelog").filter(|g| !g.is_null()).map(remote_gamelog),
        "context": full.get("context").cloned().unwrap_or(Value::Null),
    })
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
