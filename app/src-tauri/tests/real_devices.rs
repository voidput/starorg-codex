//! Device lights on the real backend (docs/plans/specs/v2-devices-and-bindings.md, D12, D19)
//! against a synthetic fake install: off unless switched on, `[experimental] devices` is the
//! one key, bindings go into the channel's `profile.toml` next to the enhancements, and
//! `save_profile` keeps them. No device is opened: the default build has no HID transport, and
//! no binding is for a device that is plugged in. Synthetic ids only.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::devices::*;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_codex_app::contract::types::{ChannelRef, SaveProfileRequest};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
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

fn fake() -> Fake {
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
    let backend = Arc::new(RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(lib.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: DialogSlot::default(),
    }));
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
        .find(|p| p.id == "com.voidput.virpil")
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
