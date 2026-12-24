//! Device lights contract tests (D12, D13, V9): samples for every command from the real
//! registry and engine over the mock device, the states the screen tells apart, the checks on
//! what a binding may be, the TS mirror's unions and command list, and the commands over IPC.
//! Synthetic ids only; the engine and the registry are tested in their crates.

use super::devices::*;
use super::mock::MockBackend;
use super::mock_devices::{NO_ACCESS_PRODUCT, UNTESTED_PRODUCT, VIRPIL_LIKE, live};
use super::tests::{app_src, names, ts_union};
use serde_json::{Value, json};
use starorg_devices::mock::MockEvent;

const PANEL: &str = "ffff:0001:ff00/SN-0001";
const STRIP: &str = "ffff:0002:ff00";
const REMEMBERED: &str = "ffff:0003:ff00/SN-0003";

fn virpil(product: u16, serial: &str) -> String {
    format!("{VIRPIL_LIKE:04x}:{product:04x}:ff00/{serial}")
}

fn req(device: &str) -> DeviceRequest {
    DeviceRequest {
        channel: live(),
        device: device.into(),
    }
}

fn row<'a>(s: &'a DevicesStatus, id: &str) -> &'a DeviceSummary {
    s.devices.iter().find(|d| d.id == id).expect(id)
}

fn one_click(output: &str, signal: &str) -> BindingInput {
    BindingInput {
        output: output.into(),
        signal: signal.into(),
        enabled: true,
        priority: None,
        rules: None,
    }
}

fn save(
    b: &MockBackend,
    device: &str,
    input: BindingInput,
    index: Option<u32>,
) -> CmdResult<DeviceBindings> {
    b.device_binding_save(DeviceBindingSaveRequest {
        channel: live(),
        device: device.into(),
        binding: input,
        index,
        expect: index.map(|i| expect(b, device, i)),
    })
}

/// The binding at `i` as the screen would name it.
fn expect(b: &MockBackend, device: &str, i: u32) -> BindingExpect {
    let l = b.device_bindings(req(device)).unwrap();
    l.bindings
        .get(i as usize)
        .map(|x| BindingExpect {
            output: x.output.clone(),
            signal: x.signal.clone(),
        })
        .unwrap_or(BindingExpect {
            output: "led.0".into(),
            signal: "control.gear".into(),
        })
}

use super::types::CmdResult;

/// Devices samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn device_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let list = b
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    let panel = b.device_outputs(req(PANEL)).unwrap();
    let strip = b.device_outputs(req(STRIP)).unwrap();
    let remembered = b.device_outputs(req(REMEMBERED)).unwrap();
    let no_access = b
        .device_outputs(req(&virpil(NO_ACCESS_PRODUCT, "MOCK-V3")))
        .unwrap();
    let untested = b
        .device_outputs(req(&virpil(UNTESTED_PRODUCT, "MOCK-V2")))
        .unwrap();
    let unknown = b.device_outputs(req(&virpil(0x8001, "MOCK-V1"))).unwrap();
    let bindings = b.device_bindings(req(PANEL)).unwrap();
    let saved = save(&b, PANEL, one_click("led.4", "control.lights"), None).unwrap();
    let deleted = b
        .device_binding_delete(DeviceBindingDeleteRequest {
            channel: live(),
            device: PANEL.into(),
            index: 3,
            expect: Some(expect(&b, PANEL, 3)),
        })
        .unwrap();
    let options = b
        .device_options_save(DeviceOptionsRequest {
            channel: live(),
            device: STRIP.into(),
            label: Some("Desk strip".into()),
            idle: DeviceIdle::Off,
            accept: vec![DeviceSource::Game, DeviceSource::Replay, DeviceSource::Mock],
        })
        .unwrap();
    let forgot = b.device_forget(req(REMEMBERED)).unwrap();
    let catalogue = b.signals_catalogue().unwrap();
    let retried = b.device_retry(req(STRIP)).unwrap();
    let exported = b.device_layout_export(req(PANEL)).unwrap();
    b.devices.set_open(exported.path.as_deref());
    let preview = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: None,
        })
        .unwrap();
    let token = preview.preview.as_ref().unwrap().token.clone();
    let imported = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: Some(token),
        })
        .unwrap();
    let hotfix = super::types::ChannelRef {
        install: live().install,
        channel: "HOTFIX".into(),
    };
    let copied = b
        .device_bindings_copy(DevicesCopyRequest {
            from: live(),
            to: hotfix,
        })
        .unwrap();

    let off = MockBackend::default();
    off.devices.set_switch(false);
    let off_list = off
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    let na = MockBackend::default();
    na.devices
        .set_availability(DevicesAvailability::NotInThisBuild);
    let na_list = na
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    let w = MockBackend::default();
    w.devices.set_provider(DeviceProvider {
        state: DeviceProviderState::Waiting,
        reason: Some("pick a channel".into()),
        setup: Some("telemetry".into()),
    });
    let waiting = w
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    vec![
        ("devices_list", json!(list)),
        ("devices_list_off", json!(off_list)),
        ("devices_list_unavailable", json!(na_list)),
        ("devices_list_provider_waiting", json!(waiting)),
        ("device_outputs", json!(panel)),
        ("device_outputs_strip", json!(strip)),
        ("device_outputs_remembered", json!(remembered)),
        ("device_outputs_no_access", json!(no_access)),
        ("device_outputs_untested", json!(untested)),
        ("device_outputs_unknown", json!(unknown)),
        ("device_bindings", json!(bindings)),
        ("device_binding_save", json!(saved)),
        ("device_binding_delete", json!(deleted)),
        ("device_options_save", json!(options)),
        ("device_forget", json!(forgot)),
        ("device_test_output", json!(null)),
        ("device_try", json!(null)),
        ("device_retry", json!(retried)),
        ("device_layout_export", json!(exported)),
        ("device_layout_import_preview", json!(preview)),
        ("device_layout_import", json!(imported)),
        ("device_bindings_copy", json!(copied)),
        ("signals_catalogue", json!(catalogue)),
        (
            "devices_event",
            json!(DevicesEvent {
                reason: "devices".into()
            }),
        ),
    ]
}

#[test]
fn the_mock_shows_every_state() {
    let b = MockBackend::default();
    let s = b
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    assert_eq!(s.availability, DevicesAvailability::Available);
    assert!(s.enabled);
    assert_eq!(s.provider.state, DeviceProviderState::Running);
    assert_eq!(s.driving.as_ref(), Some(&live()));
    assert_eq!(row(&s, PANEL).state, DeviceStateName::Connected);
    assert_eq!(row(&s, PANEL).label.as_deref(), Some("Right panel"));
    assert_eq!(row(&s, PANEL).model.as_deref(), Some("Test panel"));
    // The one-click and the mapped binding share led.0; the unknown signal does not count.
    assert_eq!(row(&s, PANEL).bound, 1);
    assert!(row(&s, PANEL).remembered);
    assert_eq!(row(&s, STRIP).state, DeviceStateName::Connected);
    assert!(!row(&s, STRIP).remembered);
    let r = row(&s, REMEMBERED);
    assert_eq!(r.state, DeviceStateName::Disconnected);
    assert_eq!(r.connected, 0);
    assert_eq!(r.label.as_deref(), Some("Left panel"));
    let na = row(&s, &virpil(NO_ACCESS_PRODUCT, "MOCK-V3"));
    assert_eq!(na.state, DeviceStateName::NoAccess);
    let unknown = row(&s, &virpil(0x8001, "MOCK-V1"));
    assert_eq!(
        unknown.support.as_ref().unwrap().status,
        DeviceSupportStatus::Unknown
    );
    assert!(!unknown.support.as_ref().unwrap().lights_work);
    let untested = row(&s, &virpil(UNTESTED_PRODUCT, "MOCK-V2"));
    assert_eq!(
        untested.support.as_ref().unwrap().status,
        DeviceSupportStatus::Untested
    );
    // Connected rows come first, the remembered one last.
    assert_eq!(s.devices.last().unwrap().id, REMEMBERED);
    // The game is not streaming: the panel waits for it.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let s = b
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    assert_eq!(row(&s, PANEL).mode, Some(DeviceMode::Idle));
}

#[test]
fn outputs_say_what_each_light_can_show_and_the_no_access_card_has_the_linux_rule() {
    let b = MockBackend::default();
    let d = b.device_outputs(req(PANEL)).unwrap();
    assert!(d.mapped);
    assert_eq!(d.outputs.len(), 10);
    assert_eq!(d.groups.len(), 2);
    assert_eq!(d.outputs[0].colours.len(), 63);
    assert!(d.outputs[0].bindable);
    assert_eq!(d.outputs[0].bindings, 2);
    assert!(d.linux_rule.is_none());
    let strip = b.device_outputs(req(STRIP)).unwrap();
    assert!(!strip.mapped);
    let bar = strip.outputs.iter().find(|o| o.id == "bar").unwrap();
    assert_eq!(bar.kind, OutputKindName::Level);
    assert!(
        !bar.bindable,
        "level outputs wait for a real device (Open 7)"
    );
    let na = b
        .device_outputs(req(&virpil(NO_ACCESS_PRODUCT, "MOCK-V3")))
        .unwrap();
    let rule = na.linux_rule.expect("the rule card");
    assert!(rule.file.ends_with("70-starorg-codex-virpil.rules"));
    assert!(rule.rule.contains("3344") && rule.rule.contains("uaccess"));
    assert!(na.outputs.is_empty());
    let untested = b
        .device_outputs(req(&virpil(UNTESTED_PRODUCT, "MOCK-V2")))
        .unwrap();
    assert!(!untested.mapped);
    assert_eq!(untested.outputs.len(), 8);
    assert_eq!(
        b.device_outputs(req("ffff:00ff:ff00")).unwrap_err().code,
        super::types::ErrorCode::NotFound
    );
}

#[test]
fn bindings_carry_effective_rules_and_why_one_is_skipped() {
    let b = MockBackend::default();
    let l = b.device_bindings(req(PANEL)).unwrap();
    assert_eq!(l.bindings.len(), 3);
    let gear = &l.bindings[0];
    assert!(gear.rules.is_none());
    assert!(!gear.defaults.is_empty());
    assert!(!gear.seed.is_empty());
    assert_eq!(gear.effective_priority, 0);
    let missile = &l.bindings[1];
    assert_eq!(missile.effective_priority, 150);
    let rules = missile.rules.as_ref().unwrap();
    assert_eq!(rules[0].show, "#ff0000");
    assert_eq!(rules[0].shown.as_deref(), Some("#ff0000"));
    assert_eq!(rules[0].blink, RuleBlink::Fast);
    assert_eq!(l.bindings[2].skipped, Some(BindingSkip::UnknownSignal));
}

#[test]
fn a_binding_joins_a_known_signal_to_a_light_and_nothing_else() {
    let b = MockBackend::default();
    let bad = |input: BindingInput| save(&b, PANEL, input, None).unwrap_err().message;
    assert!(bad(one_click("led.0", "control.not_a_signal")).contains("unknown signal"));
    let identity = starorg_signals::SignalId::all()
        .find(|s| s.def().class == starorg_signals::Class::Identity)
        .unwrap();
    assert!(bad(one_click("led.0", identity.as_str())).contains("cannot light"));
    assert!(bad(one_click("led.99", "control.gear")).contains("no such light"));
    let strip = save(&b, STRIP, one_click("bar", "control.gear"), None).unwrap_err();
    assert!(strip.message.contains("cannot be bound"));
    let many = BindingInput {
        rules: Some(
            (0..17)
                .map(|_| BindingRule {
                    when: RuleWhen::Any,
                    show: "off".into(),
                    blink: RuleBlink::None,
                    shown: None,
                })
                .collect(),
        ),
        ..one_click("led.3", "control.gear")
    };
    assert!(bad(many).contains("16 rules"));
    let bad_colour = BindingInput {
        rules: Some(vec![BindingRule {
            when: RuleWhen::Any,
            show: "#12345".into(),
            blink: RuleBlink::None,
            shown: None,
        }]),
        ..one_click("led.3", "control.gear")
    };
    assert!(bad(bad_colour).contains("not a colour"));
    // Over IPC, a key that names an action is refused before anything is read.
    let e = super::tests::ipc(
        "device_binding_save",
        json!({"req": {"channel": {"install": "inst-7f3a", "channel": "LIVE"}, "device": PANEL,
            "binding": {"output": "led.3", "signal": "control.gear", "action": "eject"}}}),
    );
    assert!(e.is_err(), "{e:?}");
}

#[test]
fn save_replace_delete_options_and_forget_write_the_profile_sparse() {
    let b = MockBackend::default();
    save(&b, PANEL, one_click("led.5", "control.vtol"), None).unwrap();
    let mapped = BindingInput {
        priority: Some(7),
        rules: Some(vec![BindingRule {
            when: RuleWhen::State { key: "ON".into() },
            show: "#00ff00".into(),
            blink: RuleBlink::Slow,
            shown: None,
        }]),
        ..one_click("led.5", "control.vtol")
    };
    let l = save(&b, PANEL, mapped, Some(3)).unwrap();
    assert_eq!(l.bindings.len(), 4);
    assert_eq!(l.bindings[3].priority, Some(7));
    let profile = b.devices_profile(&live()).unwrap();
    let text = toml::to_string(&profile).unwrap();
    assert!(text.contains("control.vtol"));
    assert!(text.contains("blink = \"slow\""));
    assert!(
        !text.contains("enabled"),
        "a key at its default is not written"
    );
    let l = b
        .device_binding_delete(DeviceBindingDeleteRequest {
            channel: live(),
            device: PANEL.into(),
            index: 3,
            expect: Some(expect(&b, PANEL, 3)),
        })
        .unwrap();
    assert_eq!(l.bindings.len(), 3);
    assert!(
        b.device_binding_delete(DeviceBindingDeleteRequest {
            channel: live(),
            device: PANEL.into(),
            index: 9,
            expect: Some(expect(&b, PANEL, 9)),
        })
        .is_err()
    );
    let d = b
        .device_options_save(DeviceOptionsRequest {
            channel: live(),
            device: STRIP.into(),
            label: Some("  Desk strip  ".into()),
            idle: DeviceIdle::Off,
            accept: vec![DeviceSource::Game, DeviceSource::Replay],
        })
        .unwrap();
    assert_eq!(d.options.label.as_deref(), Some("Desk strip"));
    assert_eq!(d.options.idle, DeviceIdle::Off);
    assert!(
        b.device_options_save(DeviceOptionsRequest {
            channel: live(),
            device: STRIP.into(),
            label: Some("x".repeat(65)),
            idle: DeviceIdle::Off,
            accept: vec![DeviceSource::Game],
        })
        .is_err()
    );
    let s = b.device_forget(req(REMEMBERED)).unwrap();
    assert!(s.devices.iter().all(|d| d.id != REMEMBERED));
    let text = toml::to_string(&b.devices_profile(&live()).unwrap()).unwrap();
    assert!(!text.contains("SN-0003"));
}

/// Every command that writes, on LIVE.
fn every_change(b: &MockBackend, token: &str) -> Vec<(&'static str, super::types::AppError)> {
    let e = |r: CmdResult<DeviceBindings>| r.unwrap_err();
    vec![
        (
            "save",
            e(save(b, PANEL, one_click("led.6", "control.gear"), None)),
        ),
        (
            "delete",
            e(b.device_binding_delete(DeviceBindingDeleteRequest {
                channel: live(),
                device: PANEL.into(),
                index: 0,
                expect: Some(BindingExpect {
                    output: "led.0".into(),
                    signal: "control.gear".into(),
                }),
            })),
        ),
        (
            "options",
            b.device_options_save(DeviceOptionsRequest {
                channel: live(),
                device: PANEL.into(),
                label: Some("Mine".into()),
                idle: DeviceIdle::Off,
                accept: vec![DeviceSource::Game],
            })
            .unwrap_err(),
        ),
        ("forget", b.device_forget(req(REMEMBERED)).unwrap_err()),
        (
            "copy to it",
            b.device_bindings_copy(DevicesCopyRequest {
                from: super::types::ChannelRef {
                    install: live().install,
                    channel: "PTU".into(),
                },
                to: live(),
            })
            .unwrap_err(),
        ),
        (
            "import",
            b.device_layout_import(DeviceLayoutImportRequest {
                channel: live(),
                device: PANEL.into(),
                token: Some(token.into()),
            })
            .unwrap_err(),
        ),
    ]
}

/// A layout of the panel, previewed: its token.
fn previewed(b: &MockBackend) -> String {
    let path = b.device_layout_export(req(PANEL)).unwrap().path;
    b.devices.set_open(path.as_deref());
    b.device_layout_import(DeviceLayoutImportRequest {
        channel: live(),
        device: PANEL.into(),
        token: None,
    })
    .unwrap()
    .preview
    .unwrap()
    .token
}

#[test]
fn a_table_from_a_newer_version_is_shown_and_never_changed() {
    let b = MockBackend::default();
    let token = previewed(&b);
    let mut p = b.devices_profile(&live()).unwrap();
    p["devices"]["format"] = toml::Value::Integer(2);
    b.devices_profile_save(&live(), &p).unwrap();
    let s = b
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    assert!(s.read_only);
    assert!(row(&s, PANEL).remembered, "still shown");
    for (what, e) in every_change(&b, &token) {
        assert!(e.message.contains("newer version"), "{what}: {e}");
    }
    assert_eq!(b.devices_profile(&live()).unwrap(), p, "not written");
    // A table with an action in it is refused as a whole, and nothing changes it.
    let token = {
        let good = MockBackend::default().devices_profile(&live()).unwrap();
        b.devices_profile_save(&live(), &good).unwrap();
        previewed(&b)
    };
    p["devices"]["format"] = toml::Value::Integer(1);
    p["devices"]["device"][0]["binding"][0]
        .as_table_mut()
        .unwrap()
        .insert("action".into(), "eject".into());
    b.devices_profile_save(&live(), &p).unwrap();
    let s = b
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    assert!(s.load_error.as_deref().unwrap().contains("action"));
    assert!(s.read_only);
    for (what, e) in every_change(&b, &token) {
        assert!(e.message.contains("action"), "{what}: {e}");
    }
    assert_eq!(b.devices_profile(&live()).unwrap(), p, "not written");
}

/// Off, or in a build that has no device plugin: no device is even looked for.
#[test]
fn off_and_not_in_this_build_never_touch_the_transport() {
    for (on, a) in [
        (false, DevicesAvailability::Available),
        (true, DevicesAvailability::NotInThisBuild),
        (true, DevicesAvailability::StoreBuild),
    ] {
        let b = MockBackend::default();
        b.devices.set_switch(on);
        b.devices.set_availability(a);
        let s = b
            .devices_list(DevicesListRequest { channel: live() })
            .unwrap();
        assert_eq!((s.enabled, s.availability), (on, a));
        let ids: Vec<&str> = s.devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, [PANEL, REMEMBERED], "what the profile remembers");
        assert!(
            s.devices
                .iter()
                .all(|d| d.state == DeviceStateName::Disconnected)
        );
        assert!(
            b.device_test_output(DeviceTestRequest {
                device: PANEL.into(),
                output: "led.0".into(),
            })
            .is_err()
        );
        b.device_retry(req(PANEL)).unwrap();
        b.device_outputs(req(PANEL)).unwrap();
        assert!(!b.devices_runtime().running(), "no engine thread: {a:?}");
        assert_eq!(b.devices.transport().looked(), (0, 0), "{on} {a:?}");
    }
    // The same calls with it on do look.
    let b = MockBackend::default();
    b.devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    let (listed, opened) = b.devices.transport().looked();
    assert!(listed > 0 && opened > 0);
}

/// An editor left open over another binding, or another window's change, must not overwrite
/// the binding that is at that index now.
#[test]
fn a_change_names_the_binding_it_changes() {
    let b = MockBackend::default();
    let before = b.devices_profile(&live()).unwrap();
    let wrong = |x: Option<BindingExpect>| {
        let saved = b
            .device_binding_save(DeviceBindingSaveRequest {
                channel: live(),
                device: PANEL.into(),
                binding: one_click("led.0", "control.lights"),
                index: Some(0),
                expect: x.clone(),
            })
            .unwrap_err();
        let deleted = b
            .device_binding_delete(DeviceBindingDeleteRequest {
                channel: live(),
                device: PANEL.into(),
                index: 0,
                expect: x,
            })
            .unwrap_err();
        [saved.code, deleted.code]
    };
    use super::types::ErrorCode;
    let other = |o: &str, s: &str| {
        Some(BindingExpect {
            output: o.into(),
            signal: s.into(),
        })
    };
    assert_eq!(wrong(None), [ErrorCode::Invalid; 2]);
    assert_eq!(wrong(other("led.1", "control.gear")), [ErrorCode::Stale; 2]);
    assert_eq!(wrong(other("led.0", "control.vtol")), [ErrorCode::Stale; 2]);
    assert_eq!(b.devices_profile(&live()).unwrap(), before);
}

/// The preview's count is what the import replaces: a light bound since makes it stale.
#[test]
fn an_import_replaces_only_what_its_preview_counted() {
    let b = MockBackend::default();
    let token = previewed(&b);
    save(&b, PANEL, one_click("led.8", "control.lights"), None).unwrap();
    let e = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: Some(token),
        })
        .unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::Stale);
    assert_eq!(b.device_bindings(req(PANEL)).unwrap().bindings.len(), 4);
}

#[test]
fn test_lights_the_mock_panel_white_through_the_registry() {
    let b = MockBackend::default();
    b.devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    let t = b.devices.transport().clone();
    t.take("mock:0");
    b.device_test_output(DeviceTestRequest {
        device: PANEL.into(),
        output: "led.7".into(),
    })
    .unwrap();
    b.devices_runtime().registry().flush();
    let frames = t.frames("mock:0");
    let last = frames.last().expect("a frame");
    assert_eq!(
        last[7].1,
        starorg_devices::OutputState::Colour(starorg_devices::Rgb8::new(255, 255, 255))
    );
    let d = b.device_outputs(req(PANEL)).unwrap();
    assert!(d.outputs[7].testing);
    // Switching off releases every device and ends the engine's thread.
    b.devices.set_switch(false);
    b.devices_runtime().tick(&b);
    assert!(!b.devices_runtime().running());
    assert!(t.take("mock:0").contains(&MockEvent::Release));
}

#[test]
fn try_this_device_only_for_an_untested_model() {
    let b = MockBackend::default();
    let id = virpil(UNTESTED_PRODUCT, "MOCK-V2");
    b.device_try(DeviceTryRequest {
        device: id.clone(),
        works: true,
    })
    .unwrap();
    let s = b
        .devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    assert!(row(&s, &id).support.as_ref().unwrap().tried);
    assert!(
        b.device_try(DeviceTryRequest {
            device: PANEL.into(),
            works: true,
        })
        .is_err()
    );
}

#[test]
fn the_diagnostics_report_names_devices_without_a_serial() {
    use super::Backend;
    let b = MockBackend::default();
    b.devices_list(DevicesListRequest { channel: live() })
        .unwrap();
    let text = b.export_diagnostics().unwrap().text;
    assert!(
        text.contains("## Devices\nswitch on, available\n"),
        "{text}"
    );
    assert!(text.contains("ffff:0001:ff00: connected"), "{text}");
    assert!(text.contains("3344:8002:ff00: connected, 1 unit(s); tools.starorg.virpil untested"));
    for serial in ["SN-0001", "MOCK-V1", "MOCK-V2", "MOCK-V3", "Right panel"] {
        assert!(!text.contains(serial), "{serial} in {text}");
    }
}

#[test]
fn devices_over_ipc() {
    let ch = json!({"install": "inst-7f3a", "channel": "LIVE"});
    let v = super::tests::ipc("devices_list", json!({"req": {"channel": ch}})).unwrap();
    assert!(v["devices"].is_array());
    let v = super::tests::ipc("signals_catalogue", json!({})).unwrap();
    assert!(v["signals"].is_array());
    let v = super::tests::ipc(
        "device_bindings",
        json!({"req": {"channel": ch, "device": PANEL}}),
    )
    .unwrap();
    assert_eq!(v["bindings"].as_array().unwrap().len(), 3);
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("devices.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "DevicesAvailability"),
        names(&[
            DevicesAvailability::Available,
            DevicesAvailability::NotInThisBuild,
            DevicesAvailability::StoreBuild,
        ])
    );
    assert_eq!(
        ts_union(&ts, "DeviceStateName"),
        names(&[
            DeviceStateName::Connected,
            DeviceStateName::Disconnected,
            DeviceStateName::NoAccess,
            DeviceStateName::Busy,
            DeviceStateName::Error,
            DeviceStateName::Refused,
        ])
    );
    assert_eq!(
        ts_union(&ts, "DeviceProviderState"),
        names(&[
            DeviceProviderState::Running,
            DeviceProviderState::Off,
            DeviceProviderState::Waiting,
            DeviceProviderState::Failed,
            DeviceProviderState::Unavailable,
        ])
    );
    assert_eq!(
        ts_union(&ts, "DeviceMode"),
        names(&[
            DeviceMode::Live,
            DeviceMode::Idle,
            DeviceMode::Released,
            DeviceMode::Unbound,
        ])
    );
    assert_eq!(
        ts_union(&ts, "DeviceSupportStatus"),
        names(&[
            DeviceSupportStatus::Measured,
            DeviceSupportStatus::Untested,
            DeviceSupportStatus::Unknown,
            DeviceSupportStatus::NoLeds,
        ])
    );
    assert_eq!(
        ts_union(&ts, "BindingSkip"),
        names(&[
            BindingSkip::UnknownSignal,
            BindingSkip::NoSuchOutput,
            BindingSkip::IdentitySignal,
            BindingSkip::NotBindable,
        ])
    );
    assert_eq!(
        ts_union(&ts, "OutputKindName"),
        names(&[
            OutputKindName::Indicator,
            OutputKindName::Level,
            OutputKindName::Text,
            OutputKindName::Image,
            OutputKindName::Haptic,
        ])
    );
    let start = ts
        .find("export const DEVICE_COMMANDS = [")
        .expect("devices.ts has DEVICE_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, DEVICE_COMMAND_NAMES);
    assert!(ts.contains(&format!("DEVICES_EVENT = '{DEVICES_EVENT}'")));
    for n in DEVICE_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}

#[test]
fn a_layout_goes_out_without_the_serial_and_comes_back_only_on_confirm() {
    let b = MockBackend::default();
    let out = b.device_layout_export(req(PANEL)).unwrap();
    assert_eq!(out.lights, 3);
    let path = out.path.unwrap();
    let text = b.devices.file(&path).unwrap();
    assert!(!text.contains("SN-0001"), "{text}");
    assert!(!text.contains("Right panel"), "the label stays on this PC");
    assert!(text.starts_with("[layout]"), "{text}");
    // Import onto the same model: a preview first, nothing changed yet.
    b.device_binding_delete(DeviceBindingDeleteRequest {
        channel: live(),
        device: PANEL.into(),
        index: 0,
        expect: Some(expect(&b, PANEL, 0)),
    })
    .unwrap();
    b.devices.set_open(Some(&path));
    let p = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: None,
        })
        .unwrap()
        .preview
        .unwrap();
    assert_eq!((p.lights, p.replaces), (2, 2));
    assert_eq!(
        p.skipped.len(),
        1,
        "the unknown signal is listed and skipped"
    );
    assert_eq!(p.skipped[0].why, BindingSkip::UnknownSignal);
    assert_eq!(b.device_bindings(req(PANEL)).unwrap().bindings.len(), 2);
    let done = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: Some(p.token.clone()),
        })
        .unwrap();
    assert_eq!(done.bindings.unwrap().bindings.len(), 2);
    // A token is used once.
    assert!(
        b.device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: Some(p.token),
        })
        .is_err()
    );
    // Another model refuses it; a cancelled dialog changes nothing.
    b.devices.set_open(Some(&path));
    let e = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: STRIP.into(),
            token: None,
        })
        .unwrap_err();
    assert!(e.message.contains("another device"), "{}", e.message);
    b.devices.set_open(None);
    let none = b
        .device_layout_import(DeviceLayoutImportRequest {
            channel: live(),
            device: PANEL.into(),
            token: None,
        })
        .unwrap();
    assert!(none.preview.is_none() && none.bindings.is_none());
}

#[test]
fn copying_lights_from_another_channel_replaces_its_devices_table() {
    let b = MockBackend::default();
    let ptu = super::types::ChannelRef {
        install: live().install,
        channel: "PTU".into(),
    };
    assert!(
        b.devices_list(DevicesListRequest {
            channel: ptu.clone()
        })
        .unwrap()
        .devices
        .iter()
        .all(|d| !d.remembered)
    );
    let s = b
        .device_bindings_copy(DevicesCopyRequest {
            from: live(),
            to: ptu.clone(),
        })
        .unwrap();
    assert_eq!(s.channel, ptu);
    assert!(s.devices.iter().any(|d| d.id == REMEMBERED && d.remembered));
    assert_eq!(
        b.device_bindings(DeviceRequest {
            channel: ptu.clone(),
            device: PANEL.into()
        })
        .unwrap()
        .bindings
        .len(),
        3
    );
    assert!(
        b.device_bindings_copy(DevicesCopyRequest {
            from: ptu.clone(),
            to: ptu,
        })
        .is_err()
    );
}
