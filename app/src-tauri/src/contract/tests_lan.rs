//! LAN view contract tests: samples for the commands and the event, the TS mirror's unions and
//! command list, the commands over IPC, and the mock backend's promises (not available in this
//! build: nothing read, nothing listening, every change refused). Synthetic values only; the
//! sockets are in `crate::lan::tests`.

use super::lan::*;
use super::mock::MockBackend;
use super::tests::{app_src, names, ts_union};
use serde_json::{Value, json};

/// An available host's status (hand-built: a real one carries a random pairing secret).
fn listening() -> LanStatus {
    LanStatus {
        available: true,
        settings: LanSettings {
            enabled: true,
            bind: None,
            port: 8766,
        },
        state: LanState::Listening,
        address: Some("192.168.1.20".into()),
        address_source: LanAddressSource::Automatic,
        url: Some("http://192.168.1.20:8766/".into()),
        error: None,
        telemetry_on: true,
        devices: vec![LanDevice {
            id: "0011223344556677".into(),
            name: "Test tablet".into(),
            added_ms: 1_700_000_000_000,
            last_seen_ms: Some(1_700_000_060_000),
            allow_actions: false,
            screens: true,
            screen: Some("builtin-design-dashboard-phone".into()),
            paired_by: "qr".into(),
            connected: true,
        }],
        max_devices: 8,
        pairing: Some(LanPairing {
            url: "http://192.168.1.20:8766/#q=AAAAAAAAAAAAAAAAAAAAAA".into(),
            plain_url: "http://192.168.1.20:8766/".into(),
            code: "2345-6789".into(),
            expires_ms: 1_700_000_120_000,
        }),
        pair_ended: None,
        request: Some(LanPairRequest {
            request: "00112233445566778899aabb".into(),
            name: "Test phone".into(),
            check: "0427".into(),
            from: "192.168.1.31".into(),
        }),
        streams: 1,
        never_served: crate::lan::NEVER_SERVED
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    }
}

/// LAN view's samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn lan_samples() -> Vec<(&'static str, Value)> {
    // Unavailable whatever the build (the `lan` feature makes the default host available).
    let b = MockBackend::default().with_lan_available(false);
    let l = listening();
    // Nothing listening: no device is connected.
    let idle: Vec<LanDevice> = l
        .devices
        .iter()
        .map(|d| LanDevice {
            connected: false,
            ..d.clone()
        })
        .collect();
    vec![
        ("lan_event", json!(LAN_EVENT)),
        ("lan_status_unavailable", json!(b.lan_status().unwrap())),
        ("lan_status", json!(l)),
        (
            "lan_status_port_in_use",
            json!(LanStatus {
                state: LanState::PortInUse,
                url: None,
                error: Some("Port 8766 is in use by another program.".into()),
                pairing: None,
                request: None,
                streams: 0,
                devices: idle.clone(),
                ..l.clone()
            }),
        ),
        (
            "lan_status_not_private",
            json!(LanStatus {
                state: LanState::NoAddress,
                address: None,
                url: None,
                error: Some(crate::lan::NOT_PRIVATE.into()),
                pairing: None,
                request: None,
                streams: 0,
                devices: idle.clone(),
                ..l.clone()
            }),
        ),
        (
            "lan_status_manual",
            json!(LanStatus {
                settings: LanSettings {
                    bind: Some("192.168.1.20".into()),
                    ..l.settings.clone()
                },
                address_source: LanAddressSource::Manual,
                pairing: None,
                request: None,
                ..l.clone()
            }),
        ),
        (
            "lan_status_pair_expired",
            json!(LanStatus {
                pairing: None,
                pair_ended: Some("expired".into()),
                request: None,
                ..l.clone()
            }),
        ),
        (
            "lan_event_request",
            json!(LanEvent {
                request: l.request.clone(),
            }),
        ),
        ("lan_pair_qr", json!(fake_qr(&l))),
        ("lan_pair_qr_closed", json!(b.lan_pair_qr().unwrap())),
    ]
}

/// The QR code of the hand-built status's window (its fixed fake URL, never a real secret).
fn fake_qr(l: &LanStatus) -> LanPairQr {
    let p = l.pairing.as_ref().expect("the sample has a window open");
    LanPairQr {
        svg: crate::lan::qr::svg(&p.url).expect("the fake URL encodes"),
        expires_ms: p.expires_ms,
    }
}

/// A build without the `lan` feature (`--no-default-features`).
#[test]
#[cfg(not(feature = "lan"))]
fn not_available_in_this_build() {
    const {
        assert!(
            !crate::lan::LAN_AVAILABLE,
            "a build without the lan feature"
        )
    };
    assert!(!MockBackend::default().lan_host().available());
}

/// Every shipped build has the `lan` feature (it is in `default`): LAN view there, and off.
#[test]
#[cfg(feature = "lan")]
fn available_in_this_build_and_off_until_turned_on() {
    const {
        assert!(
            crate::lan::LAN_AVAILABLE,
            "every shipped build has LAN view"
        )
    };
    let b = MockBackend::default();
    assert!(b.lan_host().available());
    let s = b.lan_status().unwrap();
    assert!(s.available);
    assert!(!s.settings.enabled);
    assert_eq!(s.state, LanState::Off);
    assert_eq!(s.streams, 0);
}

/// A host without LAN view (a build without the feature), in any build.
#[test]
fn not_available_on_the_mock() {
    let b = MockBackend::default().with_lan_available(false);
    let s = b.lan_status().unwrap();
    assert_eq!(s, LanStatus::unavailable());
    let e = b
        .lan_configure(LanConfigureRequest {
            settings: LanSettings {
                enabled: true,
                bind: Some("192.168.1.20".into()),
                port: 8767,
            },
        })
        .unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::NotImplemented);
    assert_eq!(e.message, crate::lan::NOT_AVAILABLE);
    assert!(b.lan_pair_begin().is_err());
    assert_eq!(b.lan_pair_qr().unwrap(), None, "no window, no code");
    assert!(b.lan_devices_clear().is_err());
    let screen = LanDeviceScreen {
        id: "0011223344556677".into(),
        screen: None,
    };
    let e = b.lan_device_screen(screen).unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::NotImplemented);
    assert!(
        b.lan_device_remove(LanDeviceRef {
            id: "0011223344556677".into()
        })
        .is_err()
    );
    // Nothing was saved and nothing listens.
    assert_eq!(b.lan_prefs(), starorg_core::config::LanPrefs::default());
    assert!(b.lan_host().addr().is_none());
}

#[test]
fn configure_checks_the_port_and_address_and_waits_for_telemetry() {
    let mut b = MockBackend::default();
    b.telemetry
        .set_lan(crate::lan::LanHost::loopback_for_tests());
    let set = |enabled: bool, bind: Option<&str>, port: u16| {
        b.lan_configure(LanConfigureRequest {
            settings: LanSettings {
                enabled,
                bind: bind.map(str::to_owned),
                port,
            },
        })
    };
    for (bind, port) in [
        (Some("192.168.1.20"), 80),
        (Some("0.0.0.0"), 8767),
        (Some("127.0.0.1"), 8767),
        (Some("8.8.8.8"), 8767),
        (Some("fe80::1"), 8767),
    ] {
        let e = set(true, bind, port).unwrap_err();
        assert_eq!(e.code, super::types::ErrorCode::Invalid, "{bind:?} {port}");
    }
    assert_eq!(b.lan_prefs(), starorg_core::config::LanPrefs::default());
    // Live telemetry is off on the mock: saved, not listening.
    let s = set(true, Some(" 192.168.1.20 "), 8767).unwrap();
    assert_eq!(s.state, LanState::WaitingForTelemetry);
    assert_eq!(s.settings.bind.as_deref(), Some("192.168.1.20"));
    assert!(s.url.is_none() && b.lan_host().addr().is_none());
    let s = set(false, None, 8767).unwrap();
    assert_eq!(s.state, LanState::Off);
}

/// LAN view refuses the stream overlay's port (the default 8768 and a configured one), as the
/// overlay refuses LAN view's; a clash already saved does not keep the switch from going off.
#[test]
fn configure_refuses_the_overlay_port() {
    let mut b = MockBackend::default();
    b.telemetry
        .set_lan(crate::lan::LanHost::loopback_for_tests());
    let set = |enabled: bool, port: u16| {
        b.lan_configure(LanConfigureRequest {
            settings: LanSettings {
                enabled,
                bind: None,
                port,
            },
        })
    };
    let overlay = b.tele().overlay.port;
    assert_eq!(overlay, 8768, "the overlay's default");
    let e = set(true, overlay).unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::Invalid);
    assert!(e.message.contains("stream overlay"), "{}", e.message);
    let e = set(false, overlay).unwrap_err();
    assert_eq!(
        e.code,
        super::types::ErrorCode::Invalid,
        "a new port is checked even off"
    );
    assert_eq!(b.lan_prefs(), starorg_core::config::LanPrefs::default());

    // The overlay moved to 9000: that is refused now, 8768 is free.
    b.tele().overlay.port = 9000;
    assert!(set(true, 9000).is_err());
    assert!(set(false, 8768).is_ok());

    // A clash typed into config.toml (LAN view on the overlay's port): turning off still works.
    b.tele().lan = starorg_core::config::LanPrefs {
        enabled: true,
        bind: None,
        port: 9000,
    };
    let s = set(false, 9000).unwrap();
    assert_eq!(s.state, LanState::Off);
    assert!(!b.lan_prefs().enabled);
}

/// No typed address: the PC's own address is used, looked up at every start; a VPN's is
/// refused plainly and nothing listens; a typed one wins and "Use automatic" (null) stores no
/// key.
#[test]
fn the_address_is_automatic_unless_typed() {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Arc;
    let mut b = MockBackend::default();
    b.telemetry
        .set_lan(crate::lan::LanHost::loopback_for_tests());
    b.tele().settings.enabled = true;
    let found = |ip: [u8; 4]| -> crate::lan::AddressFinder {
        Arc::new(move || Some(IpAddr::V4(Ipv4Addr::from(ip))))
    };
    let set = |bind: Option<&str>| {
        b.lan_configure(LanConfigureRequest {
            settings: LanSettings {
                enabled: true,
                bind: bind.map(str::to_owned),
                port: 8767,
            },
        })
    };
    b.lan_host().set_finder(found([100, 64, 0, 1]));
    let s = set(None).unwrap();
    assert_eq!(s.state, LanState::NoAddress);
    assert_eq!(s.address_source, LanAddressSource::Automatic);
    assert_eq!(s.error.as_deref(), Some(crate::lan::NOT_PRIVATE));
    assert!(s.address.is_none() && s.url.is_none() && b.lan_host().addr().is_none());
    assert_eq!(b.lan_prefs().bind, None, "automatic stores no address");

    // Back on the home network: found again at the next start.
    b.lan_host().set_finder(found([10, 0, 0, 7]));
    let s = set(None).unwrap();
    assert_eq!(s.state, LanState::Listening, "{s:?}");
    assert_eq!(s.address_source, LanAddressSource::Automatic);
    // (Tests bind loopback whatever is asked: the address shown is the bound one.)
    let bound = b.lan_host().addr().unwrap();
    assert_eq!(s.address, Some(bound.ip().to_string()));
    assert_eq!(s.url, Some(format!("http://{bound}/")));

    let s = set(Some("192.168.1.20")).unwrap();
    assert_eq!(s.address_source, LanAddressSource::Manual);
    assert_eq!(b.lan_prefs().bind.as_deref(), Some("192.168.1.20"));
    let s = set(Some("  ")).unwrap();
    assert_eq!(s.address_source, LanAddressSource::Automatic);
    assert_eq!(
        b.lan_prefs().bind,
        None,
        "Use automatic clears the typed address"
    );
    let s = set(None).unwrap();
    assert_eq!(s.state, LanState::Listening);

    // No network at all.
    b.lan_host().set_finder(Arc::new(|| None));
    b.lan_sync();
    let s = b.lan_status().unwrap();
    assert_eq!(s.state, LanState::NoAddress);
    assert_eq!(s.error.as_deref(), Some(crate::lan::NO_NETWORK));
    assert!(b.lan_host().addr().is_none());
}

/// An automatic address that is gone at bind time (a new lease): looked up once more and the
/// new one is used. A typed address that is gone is never replaced (no second lookup).
#[test]
fn a_gone_automatic_address_is_looked_up_again() {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut b = MockBackend::default();
    b.telemetry
        .set_lan(crate::lan::LanHost::loopback_for_tests());
    b.tele().settings.enabled = true;
    let old = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7));
    let new = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 8));
    let typed = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    // The first lookup finds the old lease, every later one the new.
    b.lan_host().set_finder(Arc::new(move || {
        Some(if c.fetch_add(1, Ordering::SeqCst) == 0 {
            old
        } else {
            new
        })
    }));
    b.lan_host().gone_for_tests(old);
    b.lan_host().gone_for_tests(typed);
    let set = |bind: Option<&str>| {
        b.lan_configure(LanConfigureRequest {
            settings: LanSettings {
                enabled: true,
                bind: bind.map(str::to_owned),
                // Its own port: the other loopback tests run alongside.
                port: 8771,
            },
        })
        .unwrap()
    };

    let s = set(None);
    assert_eq!(s.state, LanState::Listening, "{s:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 2, "looked up once more");
    assert_eq!(b.lan_host().tried_for_tests(), vec![old, new]);

    let s = set(Some("192.168.1.20"));
    assert_eq!(s.state, LanState::AddressGone, "{s:?}");
    assert_eq!(s.address_source, LanAddressSource::Manual);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "a typed address is not looked up"
    );
    assert_eq!(b.lan_host().tried_for_tests(), vec![old, new, typed]);
    assert!(b.lan_host().addr().is_none());
}

/// [`super::tests::ipc_on`] on a mock without LAN view (a build without the feature), in any build.
#[test]
fn lan_over_ipc_without_lan_view() {
    let off = || MockBackend::default().with_lan_available(false);
    let v = super::tests::ipc_on(off(), "lan_status", json!({})).unwrap();
    assert_eq!(v["available"], json!(false));
    let e = super::tests::ipc_on(off(), "lan_pair_begin", json!({})).unwrap_err();
    assert_eq!(e["code"], json!("not-implemented"));
    let v = super::tests::ipc_on(off(), "lan_pair_qr", json!({})).unwrap();
    assert_eq!(v, Value::Null);
    let e = super::tests::ipc_on(
        off(),
        "lan_configure",
        json!({"req": {"settings": {"enabled": true, "bind": "192.168.1.20", "port": 8767}}}),
    )
    .unwrap_err();
    assert_eq!(e["code"], json!("not-implemented"));
}

#[test]
fn no_pairing_secret_in_a_debug_dump() {
    let l = listening();
    let dump = format!("{l:?}");
    assert!(!dump.contains("#q="), "{dump}");
    assert!(!dump.contains("2345-6789"), "{dump}");
    let dump = format!("{:?}", fake_qr(&l));
    assert!(!dump.contains("svg") && !dump.contains("path"), "{dump}");
}

/// The window shows the QR code as an `<img>` data URL: the main window's CSP allows `data:`
/// images and nothing more than before; the card never inserts it as markup.
#[test]
fn the_main_window_csp_allows_data_images_only() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let conf: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("tauri.conf.json")).unwrap())
            .unwrap();
    let csp = &conf["app"]["security"]["csp"];
    assert_eq!(csp["img-src"], json!("'self' data:"));
    assert_eq!(csp["default-src"], json!("'self'"));
    assert_eq!(csp["script-src"], json!("'self'"));
    // The QR code is drawn by the one pairing panel (the LAN view card and the "Pair a device"
    // drawer both mount it) from the data URL the shared LAN store makes.
    let read = |p: &str| std::fs::read_to_string(root.join("../src").join(p)).unwrap();
    for p in [
        "components/settings/PairingPanel.svelte",
        "components/settings/LanSection.svelte",
        "components/telemetry/PairDrawer.svelte",
    ] {
        assert!(
            !read(p).contains("{@html"),
            "{p}: the QR code is an <img>, not markup"
        );
    }
    assert!(read("components/settings/PairingPanel.svelte").contains("<img src={qr.src}"));
    assert!(read("lib/stores/lan.svelte.ts").contains("lanQrSrc("));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("lan.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "LanState"),
        names(&[
            LanState::Off,
            LanState::WaitingForTelemetry,
            LanState::NoAddress,
            LanState::Listening,
            LanState::PortInUse,
            LanState::AddressGone,
            LanState::Failed,
        ])
    );
    assert_eq!(
        ts_union(&ts, "LanAddressSource"),
        names(&[LanAddressSource::Automatic, LanAddressSource::Manual])
    );
    let start = ts
        .find("export const LAN_COMMANDS = [")
        .expect("lan.ts has LAN_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, LAN_COMMAND_NAMES);
    assert!(ts.contains(&format!("LAN_EVENT = '{LAN_EVENT}'")));
    let client = std::fs::read_to_string(app_src().join("client.ts")).unwrap();
    assert!(client.contains(&format!("LAN_EVENT = '{LAN_EVENT}'")));
    for n in LAN_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}

/// Only the PC's own windows manage devices: the telemetry display may call none of these.
#[test]
fn the_display_window_may_call_no_lan_command() {
    use crate::display::{DISPLAY_LABEL, display_may_call};
    for n in LAN_COMMAND_NAMES {
        assert!(!display_may_call(DISPLAY_LABEL, n), "{n}");
        assert!(display_may_call("main", n), "{n}");
    }
}

#[test]
fn nothing_lan_related_in_the_cli_or_mcp_server() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for krate in ["crates/starorg-cli", "crates/starorg-mcp"] {
        let toml = std::fs::read_to_string(root.join(krate).join("Cargo.toml")).unwrap();
        assert!(!toml.contains("starorg-lan"), "{krate} depends on it");
    }
    // The app's own feature is in `default`: every shipped build has LAN view (off until the
    // user turns it on).
    let app = std::fs::read_to_string(root.join("app/src-tauri/Cargo.toml")).unwrap();
    let default = app
        .lines()
        .find(|l| l.trim_start().starts_with("default ="))
        .expect("a default feature list");
    assert!(default.contains("\"lan\""), "{default}");
}
