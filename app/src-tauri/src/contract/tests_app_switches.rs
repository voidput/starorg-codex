//! App switches: the closed list, what each one does on the mock, that starting to share only
//! asks, that the answer tells nothing but words, and the guard of a display. Synthetic values.

use super::*;
use crate::contract::mock::MockBackend;
use crate::contract::overlay::OverlayBackend;
use crate::contract::relay::{RelayBackend, RelayGroups, RelaySettings};
use crate::contract::telemetry::TelemetryBackend;
use crate::contract::tests::{app_src, ipc_on, names, ts_union};
use serde_json::Value;
use std::sync::Arc;

const ADDRESS: &str = "https://relay.example.org";
const ROOM: &str = "alpha-synthetic";
const PASSWORD: &str = "synthetic-room-pass-4711";
const MEMBER: &str = "Test Pilot";

fn press(b: &MockBackend, id: AppSwitch, on: bool) -> CmdResult<AppSwitchOutcome> {
    set(
        b,
        &ScreenHolds::default(),
        "telemetry-display",
        Arc::new(|_| {}),
        id,
        on,
    )
}

fn of(b: &MockBackend, id: AppSwitch) -> AppSwitchState {
    read(b).into_iter().find(|s| s.id == id).unwrap()
}

/// A relay filled in, sharing or not.
fn with_relay(enabled: bool) -> MockBackend {
    let b = MockBackend::default().with_relay_available(true);
    b.set_relay_settings(RelaySettingsRequest {
        settings: RelaySettings {
            enabled,
            address: ADDRESS.into(),
            room: ROOM.into(),
            member_name: Some(MEMBER.into()),
            groups: RelayGroups {
                ship: true,
                ..RelayGroups::none()
            },
            ..RelaySettings::default()
        },
        password: Some(PASSWORD.into()),
    })
    .unwrap();
    b
}

/// Merged into samples.gen.json by `tests::samples`.
pub(crate) fn app_switch_samples() -> Vec<(&'static str, Value)> {
    let b = with_relay(true).with_overlay_available(true);
    let get = AppSwitches { switches: read(&b) };
    let outcome = press(&b, AppSwitch::AlertSounds, true).unwrap();
    let done = AppSwitchSetResult {
        outcome,
        switches: read(&b),
    };
    press(&b, AppSwitch::Relay, false).unwrap();
    let outcome = press(&b, AppSwitch::Relay, true).unwrap();
    let asked = AppSwitchSetResult {
        outcome,
        switches: read(&b),
    };
    let id = AppSwitch::Relay;
    vec![
        ("app_switches_get", json!(get)),
        ("app_switch_set", json!(done)),
        ("app_switch_set_asked", json!(asked)),
        ("app_switch_ask_event", json!(AppSwitchAsk { id, on: true })),
    ]
}

#[test]
fn the_list_is_closed_and_an_unknown_id_is_refused() {
    let ids: Vec<&str> = AppSwitch::ALL.iter().map(|s| s.id()).collect();
    assert_eq!(names(&AppSwitch::ALL), ids, "the id is the serde name");
    for s in AppSwitch::ALL {
        assert_eq!(AppSwitch::parse(s.id()), Some(s));
    }
    for id in [
        "",
        "Relay",
        "page_follow",
        "plugin_mcp",
        "plugin_devtools",
        "plugin_telemetry",
        ids_of_a_plugin(),
        "com.example.clock",
        "set_relay_settings",
        "relay ",
    ] {
        assert_eq!(AppSwitch::parse(id), None, "{id}");
        let e = ipc_on(
            MockBackend::default(),
            "app_switch_set",
            json!({"req": {"id": id, "on": true}}),
        )
        .unwrap_err();
        assert_eq!(e["code"], "invalid", "{id}");
    }
    // The two plugins that let something else in are behind no switch, nor is the relay's own.
    let plugins: Vec<&str> = AppSwitch::ALL.iter().filter_map(|s| s.plugin()).collect();
    for id in [
        ids::MCP_ID,
        ids::DEVTOOLS_ID,
        ids::RELAY_ID,
        ids::TELEMETRY_ID,
    ] {
        assert!(!plugins.contains(&id), "{id}");
    }
}

fn ids_of_a_plugin() -> &'static str {
    ids::NAV_ID
}

#[test]
fn a_switch_changes_the_part_it_names_and_reports_what_that_says() {
    let b = MockBackend::default().with_overlay_available(true);
    assert_eq!(of(&b, AppSwitch::AlertSounds).on, Some(false));
    assert_eq!(
        press(&b, AppSwitch::AlertSounds, true),
        Ok(AppSwitchOutcome::Done)
    );
    assert_eq!(of(&b, AppSwitch::AlertSounds).on, Some(true));
    let port = b.overlay_status().unwrap().port;
    press(&b, AppSwitch::StreamOverlay, true).unwrap();
    let st = b.overlay_status().unwrap();
    assert_eq!((st.enabled, st.port), (true, port));
    press(&b, AppSwitch::PluginNav, true).unwrap();
    assert_eq!(of(&b, AppSwitch::PluginNav).on, Some(true));
    press(&b, AppSwitch::PluginNav, false).unwrap();
    assert_eq!(of(&b, AppSwitch::PluginNav).on, Some(false));
    // On again as they were heard: the critical ones only.
    b.telemetry_alerts_mute(TelemetryAlertsMute {
        muted: false,
        critical_only: Some(true),
    })
    .unwrap();
    press(&b, AppSwitch::AlertSounds, false).unwrap();
    assert_eq!(of(&b, AppSwitch::AlertSounds).on, Some(false));
    press(&b, AppSwitch::AlertSounds, true).unwrap();
    assert!(b.telemetry_alerts().unwrap().settings.sounds.critical_only);
}

/// What cannot be done says why in the app's words, and the state stays what it was.
#[test]
fn a_switch_that_cannot_be_used_says_why_and_changes_nothing() {
    let b = MockBackend::default();
    let g = of(&b, AppSwitch::GameOverlay);
    if g.reason.is_some() {
        assert!(!g.available);
        assert!(press(&b, AppSwitch::GameOverlay, true).is_err());
        assert_eq!(of(&b, AppSwitch::GameOverlay).on, Some(false));
    }
    let t = of(&b, AppSwitch::Telemetry);
    assert_eq!((t.on, t.available), (Some(false), false), "{t:?}");
    let e = press(&b, AppSwitch::Telemetry, true).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(e.message.contains("Live telemetry"), "{}", e.message);
    // Not in this build: left out, and refused.
    let b = MockBackend::default()
        .with_relay_available(false)
        .with_overlay_available(false);
    for id in [AppSwitch::Relay, AppSwitch::StreamOverlay] {
        assert!(read(&b).iter().all(|s| s.id != id), "{id:?}");
        assert!(press(&b, id, true).is_err(), "{id:?}");
    }
}

#[test]
fn sharing_stops_at_once_and_starts_only_by_a_question() {
    let b = with_relay(true);
    let on = of(&b, AppSwitch::Relay);
    assert_eq!((on.on, on.asks), (Some(true), true));
    assert_eq!(
        press(&b, AppSwitch::Relay, false),
        Ok(AppSwitchOutcome::Done)
    );
    let s = b.relay_status().unwrap().settings;
    assert!(!s.enabled);
    assert_eq!((s.address.as_str(), s.room.as_str()), (ADDRESS, ROOM));
    assert!(b.relay_status().unwrap().door.is_some(), "the door is kept");
    for _ in 0..3 {
        assert_eq!(
            press(&b, AppSwitch::Relay, true),
            Ok(AppSwitchOutcome::Asked)
        );
        assert!(
            !b.relay_status().unwrap().settings.enabled,
            "never by itself"
        );
    }
}

#[test]
fn the_answer_tells_nothing_but_the_switches() {
    let b = with_relay(true).with_overlay_available(true);
    let mut texts = vec![json!(read(&b)).to_string()];
    for on in [false, true] {
        for id in AppSwitch::ALL {
            match press(&b, id, on) {
                Ok(o) => texts.push(json!(o).to_string()),
                Err(e) => texts.push(json!(e).to_string()),
            }
            texts.push(json!(read(&b)).to_string());
        }
    }
    for t in &texts {
        for secret in [ADDRESS, "example.org", ROOM, PASSWORD, MEMBER, "127.0.0.1"] {
            assert!(!t.contains(secret), "{secret} in {t}");
        }
    }
    for s in read(&b) {
        let keys: Vec<String> = json!(s).as_object().unwrap().keys().cloned().collect();
        let mut keys = keys;
        keys.sort();
        assert_eq!(keys, ["asks", "available", "id", "name", "on", "reason"]);
    }
}

#[test]
fn a_display_switches_only_through_the_pair_and_a_device_never() {
    use crate::display::{DISPLAY_LABEL, display_may_call};
    for n in APP_SWITCH_COMMAND_NAMES {
        assert!(display_may_call(DISPLAY_LABEL, n), "{n}");
        assert!(!display_may_call(crate::game_overlay::LABEL, n), "{n}");
        assert!(crate::lan::project::REMOTE_NEVER.contains(n), "{n}");
        assert!(crate::lan::project::remote_not_served().contains(n), "{n}");
        assert!(super::super::COMMAND_NAMES.contains(n), "{n}");
    }
}

#[test]
fn the_ts_mirror_lists_every_switch_and_command() {
    let ts = std::fs::read_to_string(app_src().join("appSwitches.ts")).unwrap();
    assert_eq!(ts_union(&ts, "AppSwitchId"), names(&AppSwitch::ALL));
    assert_eq!(
        ts_union(&ts, "AppSwitchOutcome"),
        names(&[AppSwitchOutcome::Done, AppSwitchOutcome::Asked])
    );
    for n in APP_SWITCH_COMMAND_NAMES {
        assert!(ts.contains(&format!("'{n}'")), "{n}");
    }
    assert!(ts.contains(&format!("'{APP_SWITCH_ASK_EVENT}'")));
}
