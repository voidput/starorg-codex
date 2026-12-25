//! Device lights on the real backend (docs/plans/specs/v2-devices-and-bindings.md, D12, D19)
//! against a synthetic fake install: off unless switched on, `[experimental] devices` is the
//! one key, bindings go into the channel's `profile.toml` next to the enhancements, and
//! `save_profile` keeps them. No device is opened: the default build has no HID transport, and
//! no binding is for a device that is plugged in. Synthetic ids only.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::devices::*;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_codex_app::contract::telemetry::TelemetryBackend;
use starorg_codex_app::contract::types::{
    ChannelRef, FleetViewRequest, SaveProfileRequest, SaveShipNamesRequest, ShipNamesScope,
};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use starorg_devices::Registry;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

struct Fake {
    _t: tempfile::TempDir,
    base: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
}

/// No device at all, whatever the build: these tests never list the PC's own.
fn fake() -> Fake {
    fake_with(Registry::new(Arc::new(
        starorg_codex_app::devices::NoDevices,
    )))
}

fn fake_with(registry: Registry) -> Fake {
    // Never dial a real game that may be listening on this PC.
    let closed: Vec<u16> = (0..5)
        .map(|_| {
            std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port()
        })
        .collect();
    starorg_core::telemetry::discover::test_set_fixed_ports(Some(closed));
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let lib = base.join("games/StarCitizen");
    let d = lib.join("PTU");
    std::fs::create_dir_all(d.join("Data")).unwrap();
    std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
    std::fs::write(
        d.join("build_manifest.id"),
        r#"{"Data":{"Branch":"sc-alpha-5.0.0-ptu","RequestedP4ChangeNum":"13189690","Version":"5.0.0.1"}}"#,
    )
    .unwrap();
    std::fs::write(d.join("USER.cfg"), "g_language = english\r\n").unwrap();
    let dirs = AppDirs::under(&base.join("app"));
    let backend = Arc::new(
        RealBackend::new(RealConfig {
            ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
            discovery: DiscoveryRequest {
                game_dir: Some(lib.clone()),
                prefix: None,
            },
            env: DiscoveryEnv::from_process(),
            source: Arc::new(NoSource),
            dialogs: DialogSlot::default(),
        })
        .with_device_registry(registry),
    );
    Fake {
        _t: t,
        base,
        dirs,
        backend,
    }
}

impl Fake {
    fn ptu(&self) -> ChannelRef {
        ChannelRef {
            install: self.backend.overview().unwrap().installs[0].id.clone(),
            channel: "PTU".into(),
        }
    }
}

fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

#[test]
fn devices_are_off_until_switched_on_and_bindings_share_the_profile() {
    let f = fake();
    let b = &f.backend;
    let ptu = f.ptu();
    let s = b
        .devices_list(DevicesListRequest {
            channel: ptu.clone(),
        })
        .unwrap();
    let want = if cfg!(feature = "store") {
        DevicesAvailability::StoreBuild
    } else if cfg!(feature = "virpil") {
        DevicesAvailability::Available
    } else {
        DevicesAvailability::NotInThisBuild
    };
    assert_eq!(s.availability, want);
    assert!(!s.enabled, "off in a new config");
    assert!(s.devices.is_empty());
    assert!(!b.devices_runtime().running(), "no engine thread while off");
    // The Plugins list row of the device plugin says the same.
    let shared: Arc<dyn Backend> = b.clone();
    b.plugins_attach(Arc::downgrade(&shared));
    let l = b.plugins_list().unwrap();
    let row = l
        .plugins
        .iter()
        .find(|p| p.id == "tools.starorg.virpil")
        .unwrap();
    assert!(!row.enabled);
    match (&row.state, want) {
        (
            PluginStateInfo::Unavailable {
                why: PluginUnavailable::NotInThisBuild,
                ..
            },
            DevicesAvailability::NotInThisBuild,
        )
        | (
            PluginStateInfo::Unavailable {
                why: PluginUnavailable::StoreBuild,
                ..
            },
            DevicesAvailability::StoreBuild,
        )
        | (PluginStateInfo::Off, DevicesAvailability::Available) => {}
        (s, w) => panic!("{s:?} in a build where devices are {w:?}"),
    }

    // `[experimental] devices`: written when on, removed when off.
    b.devices_set_switch(true).unwrap();
    let cfg = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(
        cfg.contains("[experimental]") && cfg.contains("devices = true"),
        "{cfg}"
    );
    b.devices_set_switch(false).unwrap();
    let cfg = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(!cfg.contains("devices"), "{cfg}");

    // A binding for a device that is not plugged in goes into the channel's profile.
    let saved = b
        .device_binding_save(DeviceBindingSaveRequest {
            channel: ptu.clone(),
            device: "ffff:0001:ff00/SN-0001".into(),
            binding: BindingInput {
                output: "led.0".into(),
                signal: "control.gear".into(),
                enabled: true,
                priority: None,
                rules: None,
            },
            index: None,
            expect: None,
        })
        .unwrap();
    assert_eq!(saved.bindings.len(), 1);
    let profile = find(&f.base.join("app"), "profile.toml").expect("profile.toml");
    let text = std::fs::read_to_string(&profile).unwrap();
    assert!(
        text.contains("[devices]") && text.contains("control.gear"),
        "{text}"
    );
    // The Enhancements screen's save keeps them.
    let p = b.get_profile(ptu.clone()).unwrap();
    b.save_profile(SaveProfileRequest {
        target: ptu.clone(),
        profile: p,
    })
    .unwrap();
    let text = std::fs::read_to_string(&profile).unwrap();
    assert!(text.contains("control.gear"), "{text}");
    let s = b.devices_list(DevicesListRequest { channel: ptu }).unwrap();
    let d = &s.devices[0];
    assert!(d.remembered);
    assert_eq!(d.state, DeviceStateName::Disconnected);
    // The diagnostics report: the switch, never a serial.
    let diag = b.export_diagnostics().unwrap().text;
    assert!(diag.contains("## Devices\nswitch off"), "{diag}");
    assert!(!diag.contains("SN-0001"));
}

/// Review finding: saving ship names loaded and saved the whole profile without the profile
/// lock, so a light saved in between was lost, or the ship names were.
#[test]
fn ship_names_and_lights_saved_at_once_both_stay() {
    let f = fake();
    let ptu = f.ptu();
    let save = |b: &RealBackend, ch: &ChannelRef, i: usize| {
        b.device_binding_save(DeviceBindingSaveRequest {
            channel: ch.clone(),
            device: "ffff:0001:ff00/SN-0001".into(),
            binding: BindingInput {
                output: format!("led.{i}"),
                signal: "control.gear".into(),
                enabled: true,
                priority: None,
                rules: None,
            },
            index: None,
            expect: None,
        })
        .unwrap()
    };
    save(&f.backend, &ptu, 0);
    let ptu = f.ptu();
    let settings = f
        .backend
        .fleet_view(FleetViewRequest {
            target: ptu.clone(),
            read_game_data: false,
        })
        .unwrap()
        .settings;
    let (b, ch) = (f.backend.clone(), ptu.clone());
    let names = std::thread::spawn(move || {
        for i in 0..60 {
            b.save_ship_names(SaveShipNamesRequest {
                target: ch.clone(),
                scope: if i % 2 == 0 {
                    ShipNamesScope::Channel
                } else {
                    ShipNamesScope::Off
                },
                settings: settings.clone(),
            })
            .unwrap();
        }
    });
    for i in 1..=60 {
        assert_eq!(save(&f.backend, &ptu, i).bindings.len(), i + 1, "light {i}");
    }
    names.join().unwrap();
    let left = f
        .backend
        .device_bindings(DeviceRequest {
            channel: ptu,
            device: "ffff:0001:ff00/SN-0001".into(),
        })
        .unwrap();
    assert_eq!(left.bindings.len(), 61);
}

/// The switches of the Plugins list and Settings write the same `config.toml`: none undoes
/// another's.
#[test]
fn config_switches_saved_at_once_all_stay() {
    let f = fake();
    f.ptu();
    for round in 0..40 {
        let on = round % 2 == 0;
        std::thread::scope(|s| {
            s.spawn(|| f.backend.devices_set_switch(on).unwrap());
            s.spawn(|| {
                f.backend
                    .telemetry_bridge_save(starorg_core::config::BridgePrefs {
                        enabled: on,
                        ..f.backend.telemetry_bridge_prefs()
                    })
                    .unwrap()
            });
        });
        assert_eq!(f.backend.devices_switch(), on, "round {round}");
        assert_eq!(
            f.backend.telemetry_bridge_prefs().enabled,
            on,
            "round {round}"
        );
    }
}

/// The whole way on and off on the real backend, with the mock transport: nothing is looked for
/// before the switch, a light is lit while it is on, and switching off gives it back before the
/// command returns.
#[cfg(all(feature = "virpil", not(feature = "store")))]
#[test]
fn switched_on_it_lights_and_switched_off_it_releases_first() {
    use starorg_devices::mock::{MockEvent, MockTransport};
    let t = MockTransport::new();
    let registry = Registry::new(Arc::new(t.clone()));
    registry.add_driver(t.driver("mock:devices")).unwrap();
    let panel = t.plug_panel();
    let f = fake_with(registry);
    let b = &f.backend;
    let ptu = f.ptu();
    let list = || {
        b.devices_list(DevicesListRequest {
            channel: ptu.clone(),
        })
        .unwrap()
    };
    let shared: Arc<dyn Backend> = b.clone();
    b.plugins_attach(Arc::downgrade(&shared));
    assert!(list().devices.is_empty());
    assert_eq!(t.looked(), (0, 0), "off: nothing is listed or opened");
    let set = |on: bool| {
        let r = b
            .plugin_set_enabled(PluginSetRequest {
                id: "tools.starorg.virpil".into(),
                enabled: on,
                confirm: false,
            })
            .unwrap();
        assert_eq!(r.outcome, PluginSetOutcome::Done);
    };
    set(true);
    let s = list();
    assert!(s.enabled && !s.lights_work);
    assert_eq!(s.devices[0].state, DeviceStateName::Connected);
    let id = s.devices[0].id.clone();
    b.device_test_output(DeviceTestRequest {
        device: id,
        output: "led.0".into(),
    })
    .unwrap();
    b.devices_runtime().registry().flush();
    assert!(!t.frames(&panel).is_empty(), "lit");
    set(false);
    assert!(!b.devices_runtime().running());
    assert!(t.take(&panel).contains(&MockEvent::Release), "given back");
    let looked = t.looked();
    list();
    assert_eq!(t.looked(), looked, "off again: not looked for");
}
