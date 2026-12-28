//! Plugins list contract tests: samples for the four commands and the event (from the real
//! host over the mock's scripted plugins), the TS mirror's unions and command list, and the
//! commands over IPC. Synthetic values only; the host itself is tested in
//! `starorg-plugin-host`.

use super::mock::MockBackend;
use super::plugins::*;
use super::tests::{app_src, names, ts_union};
use serde_json::{Value, json};

fn row<'a>(l: &'a PluginList, id: &str) -> &'a PluginInfo {
    l.plugins.iter().find(|p| p.id == id).expect(id)
}

fn set(b: &MockBackend, id: &str, enabled: bool, confirm: bool) -> PluginSetResult {
    b.plugin_set_enabled(PluginSetRequest {
        id: id.into(),
        enabled,
        confirm,
    })
    .unwrap()
}

/// Plugins samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn plugin_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let list = b.plugins_list().unwrap();
    let confirm = set(&b, "tools.starorg.telemetry", false, false);
    let setup = set(&b, "tools.starorg.telemetry", true, false);
    let refused = set(&b, "com.example.lights", true, false);
    let mcp_on = set(&b, "tools.starorg.mcp", true, false);
    let retry = b
        .plugin_retry(PluginIdRequest {
            id: "com.example.overlay".into(),
        })
        .unwrap();
    let option = b
        .plugin_set_option(PluginOptionRequest {
            id: "com.example.panel".into(),
            key: "compact".into(),
            on: true,
            value: None,
        })
        .unwrap();
    let audit = b.plugins_audit().unwrap();
    vec![
        ("plugin_set_option", json!(option)),
        ("plugins_list", json!(list)),
        ("plugins_event", json!(list)),
        ("plugin_set_enabled", json!(mcp_on)),
        ("plugin_set_enabled_needs_confirm", json!(confirm)),
        ("plugin_set_enabled_needs_setup", json!(setup)),
        ("plugin_set_enabled_refused", json!(refused)),
        ("plugin_retry", json!(retry)),
        ("plugins_audit", json!(audit)),
    ]
}

#[test]
fn the_mock_shows_every_state() {
    let b = MockBackend::default();
    let l = b.plugins_list().unwrap();
    assert_eq!(l.api, "1");
    assert_eq!(l.error, None);
    let state = |id: &str| row(&l, id).state.clone();
    match state("tools.starorg.telemetry") {
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Own { reason },
        } => {
            assert_eq!(reason.code, "pick_channel");
            assert_eq!(reason.fix.as_deref(), Some("telemetry"));
        }
        s => panic!("{s:?}"),
    }
    match state("tools.starorg.bridge") {
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider {
                id, state, reason, ..
            },
        } => {
            assert_eq!(id, "tools.starorg.telemetry");
            assert_eq!(state, PluginProviderState::Waiting);
            assert_eq!(reason.unwrap().text, "pick a channel");
        }
        s => panic!("{s:?}"),
    }
    assert_eq!(state("tools.starorg.mcp"), PluginStateInfo::Off);
    assert!(matches!(
        state("com.example.overlay"),
        PluginStateInfo::Failed { .. }
    ));
    assert_eq!(
        state("com.example.lights"),
        PluginStateInfo::Unavailable {
            why: PluginUnavailable::NotInThisBuild,
            provider: None
        }
    );
    assert_eq!(state("com.example.clock"), PluginStateInfo::Running);
    assert_eq!(state("com.example.panel"), PluginStateInfo::Running);
    assert_eq!(row(&l, "com.example.clock").held_by, ["com.example.panel"]);
    // Start order: the provider before its dependents.
    let ids: Vec<&str> = l.plugins.iter().map(|p| p.id.as_str()).collect();
    let pos = |id| ids.iter().position(|x| *x == id).unwrap();
    assert!(pos("tools.starorg.telemetry") < pos("tools.starorg.bridge"));
    assert!(pos("com.example.clock") < pos("com.example.panel"));
    let t = row(&l, "tools.starorg.telemetry");
    assert_eq!(t.tier, "Built-in");
    assert_eq!(t.setup.as_deref(), Some("telemetry"));
    assert_eq!(
        t.note.as_deref(),
        Some("The telemetry line is removed from USER.cfg.")
    );
    assert_eq!(t.used_by[0].name, "Telemetry bridge");
    assert!(row(&l, "tools.starorg.mcp").session_only);
    // The two groups: the app's own, and integrations with others (examples: no party stated).
    assert_eq!(t.party, PluginParty::First);
    assert_eq!(row(&l, "tools.starorg.dumpers").party, PluginParty::Third);
    assert_eq!(row(&l, "com.example.clock").party, PluginParty::First);
    // Dumper's Repo: off until the backend is attached and its switch is on.
    assert!(!row(&l, "tools.starorg.dumpers").enabled);
}

/// Dumper's Repo's switch is `network.dumpers`: the list's switch saves the setting, a saved
/// setting moves the switch, and while it is off "Sync now" is refused (`network-off`) with
/// the key kept.
#[test]
fn dumpers_repo_is_the_network_switch() {
    use super::Backend;
    use super::types::{DumpersKeyRequest, ErrorCode};
    let b = builtins();
    let id = "tools.starorg.dumpers";
    let on = |b: &MockBackend| row(&b.plugins_list().unwrap(), id).enabled;
    assert!(!on(&b), "off by default");
    b.set_dumpers_key(DumpersKeyRequest {
        key: Some(format!("tp_{}", "c".repeat(48))),
    })
    .unwrap();
    assert_eq!(b.dumpers_sync().unwrap_err().code, ErrorCode::NetworkOff);
    let r = set(&b, id, true, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(b.get_settings().unwrap().network.dumpers);
    assert_eq!(row(&r.list, id).state, PluginStateInfo::Running);
    assert_eq!(b.dumpers_sync().unwrap().added, 3);
    // Settings, then the list: one value.
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = false;
    b.save_settings(s).unwrap();
    assert!(!on(&b));
    assert_eq!(b.dumpers_sync().unwrap_err().code, ErrorCode::NetworkOff);
    assert!(b.dumpers_status().unwrap().key_set, "off keeps the key");
    // 2.1's switch on: the plugin reads on.
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    b.save_settings(s).unwrap();
    assert!(on(&b));
}

#[test]
fn switching_a_provider_off_asks_first_and_pauses_on_confirm() {
    let b = MockBackend::default();
    let r = set(&b, "com.example.clock", false, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsConfirm);
    assert_eq!(r.pauses[0].id, "com.example.panel");
    assert_eq!(
        row(&r.list, "com.example.clock").state,
        PluginStateInfo::Running
    );
    let r = set(&b, "com.example.clock", false, true);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    let panel = row(&r.list, "com.example.panel");
    assert!(panel.enabled, "a paused dependent keeps its switch");
    assert!(matches!(
        &panel.state,
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider {
                state: PluginProviderState::Off,
                ..
            }
        }
    ));
    let r = set(&b, "com.example.clock", true, false);
    assert_eq!(
        row(&r.list, "com.example.panel").state,
        PluginStateInfo::Running
    );
    // Telemetry cannot be switched on in one click.
    let r = set(&b, "tools.starorg.telemetry", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsSetup);
    assert_eq!(r.setup.as_deref(), Some("telemetry"));
}

#[test]
fn the_audit_names_ids_and_counts_only() {
    let b = MockBackend::default();
    set(&b, "tools.starorg.mcp", true, false);
    set(&b, "tools.starorg.mcp", false, false);
    let a = b.plugins_audit().unwrap();
    assert!(
        a.entries
            .iter()
            .any(|e| e.plugin == "tools.starorg.mcp" && e.kind == "started")
    );
    for e in &a.entries {
        assert_eq!(e.at, "2026-12-23T04:26:40Z");
        assert!(e.count >= 1);
    }
}

/// Options: the `bool` fields of `[settings]`, with their defaults until set; an unknown key is
/// refused and nothing changes.
#[test]
fn options_show_on_the_row_and_change_without_starting_anything() {
    let b = MockBackend::default();
    let l = b.plugins_list().unwrap();
    let p = row(&l, "com.example.panel");
    let keys: Vec<(&str, bool)> = p.options.iter().map(|o| (o.key.as_str(), o.on)).collect();
    assert_eq!(keys, [("compact", false), ("seconds", true)]);
    let state = p.state.clone();
    let l = b
        .plugin_set_option(PluginOptionRequest {
            id: "com.example.panel".into(),
            key: "seconds".into(),
            on: false,
            value: None,
        })
        .unwrap();
    let p = row(&l, "com.example.panel");
    assert!(p.options.iter().any(|o| o.key == "seconds" && !o.on));
    assert_eq!(p.state, state);
    let e = b
        .plugin_set_option(PluginOptionRequest {
            id: "com.example.panel".into(),
            key: "nope".into(),
            on: true,
            value: None,
        })
        .unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::Invalid);
    assert!(
        row(&b.plugins_list().unwrap(), "tools.starorg.mcp")
            .options
            .is_empty()
    );
}

/// A choice (an `enum` field): Navigation's stop distance, 2 km until picked, only its own values.
#[test]
fn a_choice_shows_its_values_and_takes_only_one_of_them() {
    let b = MockBackend::default().with_builtin_plugins();
    let nav = |l: &PluginList| {
        row(l, crate::plugins::NAV_ID)
            .options
            .iter()
            .find(|o| o.key == "arrive")
            .cloned()
            .unwrap()
    };
    let o = nav(&b.plugins_list().unwrap());
    assert_eq!(o.choices, ["Off", "500 m", "1 km", "2 km", "5 km"]);
    assert_eq!((o.value.as_deref(), o.on), (Some("2 km"), false));
    let set = |value: &str| {
        b.plugin_set_option(PluginOptionRequest {
            id: crate::plugins::NAV_ID.into(),
            key: "arrive".into(),
            on: false,
            value: Some(value.into()),
        })
    };
    assert_eq!(nav(&set("5 km").unwrap()).value.as_deref(), Some("5 km"));
    assert_eq!(
        set("3 km").unwrap_err().code,
        super::types::ErrorCode::Invalid
    );
    assert_eq!(nav(&set("Off").unwrap()).value.as_deref(), Some("Off"));
    let json = serde_json::to_value(&o).unwrap();
    assert_eq!(json["value"], "2 km");
    let l = b.plugins_list().unwrap();
    let clip = row(&l, crate::plugins::NAV_ID)
        .options
        .iter()
        .find(|o| o.key == "clipboard")
        .unwrap();
    let switch = serde_json::to_value(clip).unwrap();
    assert!(
        switch.get("choices").is_none() && switch.get("value").is_none(),
        "a switch as before: {switch}"
    );
}

#[test]
fn plugins_over_ipc() {
    let v = super::tests::ipc("plugins_list", json!({})).unwrap();
    assert_eq!(v["api"], json!("1"));
    let v = super::tests::ipc(
        "plugin_set_enabled",
        json!({"req": {"id": "tools.starorg.mcp", "enabled": true}}),
    )
    .unwrap();
    assert_eq!(v["outcome"], json!("done"));
    let v = super::tests::ipc(
        "plugin_retry",
        json!({"req": {"id": "com.example.overlay"}}),
    )
    .unwrap();
    assert!(v["plugins"].is_array());
    let v = super::tests::ipc("plugins_audit", json!({})).unwrap();
    assert!(v["entries"].is_array());
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("plugins.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "PluginSetOutcome"),
        names(&[
            PluginSetOutcome::Done,
            PluginSetOutcome::NeedsConfirm,
            PluginSetOutcome::NeedsSetup,
            PluginSetOutcome::Refused,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginProviderState"),
        names(&[
            PluginProviderState::Off,
            PluginProviderState::Waiting,
            PluginProviderState::Failed,
            PluginProviderState::Unavailable,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginParty"),
        names(&[PluginParty::First, PluginParty::Third])
    );
    assert_eq!(
        ts_union(&ts, "PluginUnavailable"),
        names(&[
            PluginUnavailable::NotInThisBuild,
            PluginUnavailable::StoreBuild,
            PluginUnavailable::Platform,
            PluginUnavailable::Provider,
        ])
    );
    let start = ts
        .find("export const PLUGIN_COMMANDS = [")
        .expect("plugins.ts has PLUGIN_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, PLUGIN_COMMAND_NAMES);
    assert!(ts.contains(&format!("PLUGINS_EVENT = '{PLUGINS_EVENT}'")));
    for n in PLUGIN_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}

/// The mock with the compiled-in plugins over it, shared and attached as `crate::run` does.
fn builtins() -> std::sync::Arc<MockBackend> {
    let b = std::sync::Arc::new(MockBackend::default().with_builtin_plugins());
    let shared: std::sync::Arc<dyn super::Backend> = b.clone();
    b.plugins_attach(std::sync::Arc::downgrade(&shared));
    b
}

#[test]
fn old_and_new_paths_agree() {
    use super::Backend;
    use super::telemetry::{TelemetryBackend, TelemetryBridgeSettings};
    use super::types::McpToggle;
    let b = builtins();
    let l = b.plugins_list().unwrap();
    let ids: Vec<&str> = l.plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "tools.starorg.telemetry",
            "tools.starorg.bridge",
            "tools.starorg.mcp",
            "tools.starorg.virpil",
            "tools.starorg.relay",
            "tools.starorg.joysticks",
            "tools.starorg.nav",
            "tools.starorg.settingsbackup",
            "tools.starorg.devtools",
            "tools.starorg.dumpers"
        ]
    );
    // The mock starts with the relay plugin on, for the relay's own screens; config.toml's
    // default is off (tests/real_plugins.rs).
    let relay_on = |id: &str| crate::relay::RELAY_AVAILABLE && id == "tools.starorg.relay";
    assert!(
        l.plugins.iter().all(|p| p.enabled == relay_on(&p.id)),
        "all off by default"
    );
    // MCP: Settings' card switch, then the list.
    b.set_mcp_enabled(McpToggle { enabled: true }).unwrap();
    let mcp = |b: &MockBackend| row(&b.plugins_list().unwrap(), "tools.starorg.mcp").clone();
    assert!(mcp(&b).enabled);
    assert_eq!(mcp(&b).state, PluginStateInfo::Running);
    b.set_mcp_enabled(McpToggle { enabled: false }).unwrap();
    assert_eq!(mcp(&b).state, PluginStateInfo::Off);
    // And the list's switch, then the card.
    set(&b, "tools.starorg.mcp", true, false);
    assert!(b.mcp_status().unwrap().running);
    set(&b, "tools.starorg.mcp", false, false);
    assert!(!b.mcp_status().unwrap().running);
    // The bridge: the list's switch is `[bridge] enabled`.
    let r = set(&b, "tools.starorg.bridge", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(b.telemetry_bridge_prefs().enabled);
    assert!(matches!(
        &row(&r.list, "tools.starorg.bridge").state,
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider {
                state: PluginProviderState::Off,
                ..
            }
        }
    ));
    set(&b, "tools.starorg.bridge", false, false);
    assert!(!b.telemetry_bridge_prefs().enabled);
    // Settings' bridge section, then the list.
    b.telemetry_bridge_configure(TelemetryBridgeSettings {
        enabled: true,
        port: starorg_core::config::BRIDGE_PORT,
    })
    .unwrap();
    assert!(row(&b.plugins_list().unwrap(), "tools.starorg.bridge").enabled);
    // Live telemetry cannot be switched on from the list: it needs its setup.
    let r = set(&b, "tools.starorg.telemetry", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsSetup);
    assert_eq!(r.setup.as_deref(), Some("telemetry"));
    assert!(!b.telemetry_status().unwrap().settings.enabled);
    // On as Settings would leave it: the list follows, and switching it off there asks first
    // (the bridge pauses), then goes through Settings' own off path.
    b.tele().settings.enabled = true;
    let l = b.plugins_list().unwrap();
    assert!(row(&l, "tools.starorg.telemetry").enabled);
    let r = set(&b, "tools.starorg.telemetry", false, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsConfirm);
    assert_eq!(r.pauses[0].id, "tools.starorg.bridge");
    assert!(
        b.telemetry_status().unwrap().settings.enabled,
        "nothing changed"
    );
    let r = set(&b, "tools.starorg.telemetry", false, true);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(!b.telemetry_status().unwrap().settings.enabled);
    let bridge = row(&r.list, "tools.starorg.bridge");
    assert!(bridge.enabled, "a paused bridge keeps its switch");
    assert!(b.telemetry_bridge_prefs().enabled);
}

/// Developer tools' switch is Developer mode: the list's switch saves the setting, a saved
/// setting moves the switch, and its two export options are off until set.
#[test]
fn developer_tools_is_developer_mode() {
    use super::Backend;
    let b = builtins();
    let dev = |b: &MockBackend| row(&b.plugins_list().unwrap(), "tools.starorg.devtools").clone();
    let d = dev(&b);
    assert!(!d.enabled);
    assert_eq!(d.state, PluginStateInfo::Off);
    let opts: Vec<(&str, bool)> = d.options.iter().map(|o| (o.key.as_str(), o.on)).collect();
    assert_eq!(opts, [("model_exports", false), ("sound_exports", false)]);
    let r = set(&b, "tools.starorg.devtools", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(b.get_settings().unwrap().advanced.developer_mode);
    assert_eq!(dev(&b).state, PluginStateInfo::Running);
    let l = b
        .plugin_set_option(PluginOptionRequest {
            id: "tools.starorg.devtools".into(),
            key: "sound_exports".into(),
            on: true,
            value: None,
        })
        .unwrap();
    assert!(
        row(&l, "tools.starorg.devtools")
            .options
            .iter()
            .any(|o| o.key == "sound_exports" && o.on)
    );
    // Settings, then the list.
    let mut s = b.get_settings().unwrap();
    s.advanced.developer_mode = false;
    b.save_settings(s).unwrap();
    assert!(!dev(&b).enabled);
    assert!(!b.developer_mode());
}

#[test]
fn try_again_keeps_a_running_server_and_a_new_host_begins_with_mcp_off() {
    use super::Backend;
    let b = builtins();
    // "Try again" on a server that runs changes nothing (same server, same token).
    set(&b, "tools.starorg.mcp", true, false);
    let token = b.mcp_status().unwrap().token;
    assert!(token.is_some());
    let l = b.plugin_retry(PluginIdRequest {
        id: "tools.starorg.mcp".into(),
    });
    assert_eq!(
        row(&l.unwrap(), "tools.starorg.mcp").state,
        PluginStateInfo::Running
    );
    assert_eq!(b.mcp_status().unwrap().token, token);
    // A second host (a new app start) begins with MCP off.
    let again = builtins();
    assert!(!row(&again.plugins_list().unwrap(), "tools.starorg.mcp").enabled);
}
