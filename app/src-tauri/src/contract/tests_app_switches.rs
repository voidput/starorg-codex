//! App switches: the closed list, what each one does on the mock, that starting to share only
//! asks, that the answer tells nothing but words, and the guard of a display. Synthetic values.

use super::*;
use crate::contract::mock::MockBackend;
use crate::contract::overlay::OverlayBackend;
use crate::contract::plugins::PluginBackend;
use crate::contract::relay::{RelayBackend, RelayGroups, RelaySettings, RelaySettingsRequest};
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
    let on = crate::contract::overlay::OverlayConfigureRequest {
        enabled: true,
        port,
    };
    b.overlay_configure(on).unwrap();
    assert_eq!(of(&b, AppSwitch::StreamOverlay).on, Some(true));
    press(&b, AppSwitch::StreamOverlay, false).unwrap();
    let st = b.overlay_status().unwrap();
    assert_eq!((st.enabled, st.port), (false, port));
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

const PHASES: [AppSwitchPhase; 3] = [
    AppSwitchPhase::Waiting,
    AppSwitchPhase::NotConnected,
    AppSwitchPhase::Failed,
];

/// The switch in the app's own list, which a display has no command for.
fn in_the_app(b: &MockBackend, id: AppSwitch, on: bool) {
    let r = b
        .plugin_set_enabled(PluginSetRequest {
            id: id.plugin().unwrap().to_owned(),
            enabled: on,
            confirm: true,
        })
        .unwrap();
    assert_eq!(r.outcome, PluginSetOutcome::Done, "{id:?}: {:?}", r.message);
}

/// The mock with its plugins able to reach it, as in the app.
fn attached() -> Arc<MockBackend> {
    let b = Arc::new(with_relay(false).with_overlay_available(true));
    let weak: std::sync::Weak<dyn Backend> = Arc::downgrade(&(b.clone() as Arc<dyn Backend>));
    b.plugins_attach(weak);
    b
}

/// What a display's press for "on" does, for every switch. A new one fails here until somebody
/// has decided whether it may start without a question.
#[test]
fn what_serves_or_sends_never_starts_from_a_display_without_a_question() {
    use TurningOn::{Asks, AtOnce, IfItRan};
    let decided = [
        (AppSwitch::Telemetry, AtOnce),
        (AppSwitch::AlertSounds, AtOnce),
        (AppSwitch::GameOverlay, AtOnce),
        (AppSwitch::StreamOverlay, Asks),
        (AppSwitch::Relay, Asks),
        (AppSwitch::PluginBridge, Asks),
        (AppSwitch::PluginJoysticks, IfItRan),
        (AppSwitch::PluginNav, IfItRan),
        (AppSwitch::PluginTrades, IfItRan),
        (AppSwitch::PluginSettingsBackup, IfItRan),
        (AppSwitch::PluginDumpers, Asks),
    ];
    assert_eq!(decided.map(|(id, _)| id), AppSwitch::ALL);
    let b = attached();
    for (id, how) in decided {
        assert_eq!(id.turning_on(), how, "{id:?}");
        if how == AtOnce {
            assert!(!of(&b, id).asks, "{id:?}");
            continue;
        }
        if id.plugin().is_some() {
            // The mock starts with the bridge on.
            if of(&b, id).on == Some(true) {
                in_the_app(&b, id, false);
            }
            // None ran yet but that one, which asks always: so each one asks.
            let was = of(&b, id);
            assert_eq!((was.on, was.asks), (Some(false), true), "{id:?}");
        }
        for _ in 0..2 {
            assert_eq!(press(&b, id, true), Ok(AppSwitchOutcome::Asked), "{id:?}");
            assert_eq!(of(&b, id).on, Some(false), "{id:?} stays off");
        }
        if id.plugin().is_none() {
            continue;
        }
        // Once on in the app: off from a display is at once, on again only for the quiet ones.
        in_the_app(&b, id, true);
        assert_eq!(of(&b, id).on, Some(true), "{id:?}");
        assert_eq!(press(&b, id, false), Ok(AppSwitchOutcome::Done), "{id:?}");
        assert_eq!(of(&b, id).on, Some(false), "{id:?}");
        let (want, on) = match how {
            Asks => (AppSwitchOutcome::Asked, false),
            _ => (AppSwitchOutcome::Done, true),
        };
        assert_eq!(of(&b, id).asks, how == Asks, "{id:?}");
        assert_eq!(press(&b, id, true), Ok(want), "{id:?}");
        assert_eq!(of(&b, id).on, Some(on), "{id:?}");
    }
}

/// On is the player's switch, not "it works": that is the phase, and off stays possible.
#[test]
fn on_and_not_working_says_so_and_can_still_be_switched_off() {
    let b = with_relay(true).with_overlay_available(true);
    let s = of(&b, AppSwitch::Relay);
    assert_eq!((s.on, s.available), (Some(true), true));
    assert!(s.phase.is_some(), "no game, no connection: {s:?}");
    press(&b, AppSwitch::Relay, false).unwrap();
    assert_eq!(of(&b, AppSwitch::Relay).phase, None, "off has no phase");
    let port = b.overlay_status().unwrap().port;
    b.overlay_configure(crate::contract::overlay::OverlayConfigureRequest {
        enabled: true,
        port,
    })
    .unwrap();
    let s = of(&b, AppSwitch::StreamOverlay);
    assert_eq!(
        (s.on, s.phase),
        (Some(true), Some(AppSwitchPhase::Waiting)),
        "nothing to serve yet"
    );
    let row = |state: PluginStateInfo| {
        let mut p = attached().plugins_list().unwrap().plugins;
        p.retain(|p| p.id == ids::NAV_ID);
        p[0].enabled = true;
        p[0].state = state;
        plugin(AppSwitch::PluginNav, Some(&p)).unwrap().phase
    };
    let text = "at 127.0.0.1".to_owned();
    assert_eq!(row(PluginStateInfo::Running), None);
    assert_eq!(
        row(PluginStateInfo::Failed { text }),
        Some(AppSwitchPhase::Failed)
    );
}

/// Dumper's Repo is a third party's site: the row is ours all the same, and no other row of
/// another party is taken for a switch.
#[test]
fn only_the_plugin_with_its_own_party_is_the_switch() {
    let b = attached();
    let list = b.plugins_list().unwrap().plugins;
    for id in AppSwitch::ALL.into_iter().filter(|s| s.plugin().is_some()) {
        let mut p = list.clone();
        p.retain(|p| p.id == id.plugin().unwrap());
        assert_eq!(p.len(), 1, "{id:?}");
        assert!(plugin(id, Some(&p)).is_some(), "{id:?}");
        p[0].party = match p[0].party {
            PluginParty::First => PluginParty::Third,
            PluginParty::Third => PluginParty::First,
        };
        assert!(plugin(id, Some(&p)).is_none(), "{id:?}");
    }
}

/// The relay as a plugin the user installs: what is missing, by its own row.
#[test]
fn a_relay_plugin_that_is_not_at_work_says_why() {
    let b = attached();
    let all = crate::contract::tests_plugins::packages_list(&b.plugins_list().unwrap()).plugins;
    let row = |state: &str| {
        let of = |p: &&PluginInfo| p.package.as_ref().is_some_and(|k| k.state == state);
        all.iter().find(of).cloned().unwrap()
    };
    let (ready, held) = (row("ready"), row("blocked_by_starorg"));
    let off = |p: &PluginInfo| PluginInfo {
        enabled: false,
        ..p.clone()
    };
    for (p, want) in [
        (&row("not_installed"), "Install its plugin in the app first"),
        (&held, "Its plugin cannot run now"),
        (&off(&ready), "Turn on its plugin in the app first"),
        (&off(&held), "Turn on its plugin in the app first"),
    ] {
        assert_eq!(relay_plugin_off(Some(p)), want);
    }
    assert_eq!(
        relay_plugin_off(None),
        "Turn on its plugin in the app first"
    );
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
        assert_eq!(
            keys,
            ["asks", "available", "id", "name", "on", "phase", "reason"]
        );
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
    assert_eq!(ts_union(&ts, "AppSwitchPhase"), names(&PHASES));
}
