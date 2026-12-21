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
            bind: Some("192.168.1.20".into()),
            port: 8766,
        },
        state: LanState::Listening,
        url: Some("http://192.168.1.20:8766/".into()),
        error: None,
        telemetry_on: true,
        devices: vec![LanDevice {
            id: "0011223344556677".into(),
            name: "Test tablet".into(),
            added_ms: 1_700_000_000_000,
            last_seen_ms: Some(1_700_000_060_000),
            allow_actions: false,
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
                ..l.clone()
            }),
        ),
        (
            "lan_event_request",
            json!(LanEvent {
                request: l.request.clone(),
            }),
        ),
    ]
}

/// Every shipped build is one without the `lan` feature.
#[test]
#[cfg(not(feature = "lan"))]
fn not_available_in_this_build() {
    const { assert!(!crate::lan::LAN_AVAILABLE, "no shipped build has LAN view") };
    assert!(!MockBackend::default().lan_host().available());
}

/// A host without LAN view (every shipped build), in any build.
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
    assert!(b.lan_devices_clear().is_err());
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

/// [`super::tests::ipc_on`] on a mock without LAN view (every shipped build), in any build.
#[test]
fn lan_over_ipc_without_lan_view() {
    let off = || MockBackend::default().with_lan_available(false);
    let v = super::tests::ipc_on(off(), "lan_status", json!({})).unwrap();
    assert_eq!(v["available"], json!(false));
    let e = super::tests::ipc_on(off(), "lan_pair_begin", json!({})).unwrap_err();
    assert_eq!(e["code"], json!("not-implemented"));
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

#[test]
fn nothing_lan_related_in_the_cli_or_mcp_server() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for krate in ["crates/starorg-cli", "crates/starorg-mcp"] {
        let toml = std::fs::read_to_string(root.join(krate).join("Cargo.toml")).unwrap();
        assert!(!toml.contains("starorg-lan"), "{krate} depends on it");
    }
    // The app's own feature is off by default: no shipped build has LAN view.
    let app = std::fs::read_to_string(root.join("app/src-tauri/Cargo.toml")).unwrap();
    let default = app
        .lines()
        .find(|l| l.trim_start().starts_with("default ="))
        .expect("a default feature list");
    assert!(!default.contains("lan"), "{default}");
}
