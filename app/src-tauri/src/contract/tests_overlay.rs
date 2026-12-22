//! Stream overlay contract tests: samples for the commands and the event, the TS mirror's
//! unions and command list, the commands over IPC, and the mock backend's promises (not
//! available in this build: nothing read, nothing listening, every change refused). Synthetic
//! values only; the server itself is tested in `crate::overlay::tests`.

use super::mock::MockBackend;
use super::overlay::*;
use super::tests::{app_src, names, ts_union};
use serde_json::{Value, json};

/// A mock with the overlay available whatever the build, and Live telemetry on.
fn on() -> MockBackend {
    let b = MockBackend::default().with_overlay_available(true);
    b.tele().settings.enabled = true;
    b
}

/// An available host's status with the switch on and nothing listening (stable for samples).
fn waiting() -> OverlayStatus {
    let b = MockBackend::default().with_overlay_available(true);
    b.overlay_configure(OverlayConfigureRequest {
        enabled: true,
        port: starorg_core::config::OVERLAY_PORT,
    })
    .unwrap()
}

/// Stream overlay samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn overlay_samples() -> Vec<(&'static str, Value)> {
    let off = MockBackend::default().with_overlay_available(false);
    let w = waiting();
    let mut listening = w.clone();
    listening.state = OverlayState::Listening;
    listening.telemetry_on = true;
    listening.streams = 2;
    listening.views[0].connected.pages = 2;
    let mut in_use = w.clone();
    in_use.state = OverlayState::PortInUse;
    in_use.telemetry_on = true;
    in_use.error = Some("Port 8768 is in use by another program.".into());
    vec![
        (
            "overlay_event",
            json!(OverlayEvent {
                streams: 2,
                sample: false
            }),
        ),
        (
            "overlay_status_unavailable",
            json!(off.overlay_status().unwrap()),
        ),
        ("overlay_status_waiting", json!(w)),
        ("overlay_status", json!(listening)),
        ("overlay_status_port_in_use", json!(in_use)),
    ]
}

/// Every shipped build is one without the `overlay` feature.
#[test]
#[cfg(not(feature = "overlay"))]
fn not_available_in_this_build() {
    const {
        assert!(
            !crate::overlay::OVERLAY_AVAILABLE,
            "no shipped build has the overlay"
        )
    };
    assert!(!MockBackend::default().overlay_host().available());
    assert!(!overlay_wants_background(
        &starorg_core::config::OverlayPrefs {
            enabled: true,
            ..Default::default()
        },
        crate::overlay::OVERLAY_AVAILABLE
    ));
}

#[test]
fn not_available_on_the_mock() {
    let b = MockBackend::default().with_overlay_available(false);
    assert_eq!(b.overlay_status().unwrap(), OverlayStatus::unavailable());
    let e = b
        .overlay_configure(OverlayConfigureRequest {
            enabled: true,
            port: 8768,
        })
        .unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::NotImplemented);
    assert_eq!(e.message, crate::overlay::NOT_AVAILABLE);
    assert!(b.overlay_sample(OverlaySampleRequest { on: true }).is_err());
    assert!(
        b.overlay_test_alert(OverlayTestAlertRequest { id: None })
            .is_err()
    );
    assert!(
        b.overlay_url(OverlayUrlRequest {
            id: "ship-bar".into(),
            with_options: false
        })
        .is_err()
    );
    // Nothing saved, nothing listening, the stream not kept running for it.
    assert_eq!(
        b.overlay_prefs(),
        starorg_core::config::OverlayPrefs::default()
    );
    b.overlay_sync();
    assert!(b.overlay_host().port().is_none());
}

#[test]
fn configure_checks_the_port_and_waits_for_telemetry() {
    let b = MockBackend::default().with_overlay_available(true);
    let set =
        |enabled: bool, port: u16| b.overlay_configure(OverlayConfigureRequest { enabled, port });
    let (_, live, bridge, lan) = b.overlay_ports();
    for port in [80, 1023, live, bridge, lan] {
        let e = set(true, port).unwrap_err();
        assert_eq!(e.code, super::types::ErrorCode::Invalid, "{port}");
    }
    assert_eq!(
        b.overlay_prefs(),
        starorg_core::config::OverlayPrefs::default()
    );
    // Live telemetry is off on the mock: saved, not listening.
    let s = set(true, 8768).unwrap();
    assert_eq!(s.state, OverlayState::WaitingForTelemetry);
    assert!(b.overlay_host().port().is_none());
    assert!(b.overlay_prefs().enabled);
    let s = set(false, 8768).unwrap();
    assert_eq!(s.state, OverlayState::Off);
}

#[test]
fn a_refused_port_typed_into_the_config_does_not_block_switching_off() {
    let b = MockBackend::default().with_overlay_available(true);
    let (_, _, bridge, _) = b.overlay_ports();
    b.overlay_save(&starorg_core::config::OverlayPrefs {
        enabled: true,
        port: bridge,
        ..Default::default()
    })
    .unwrap();
    let set =
        |enabled: bool, port: u16| b.overlay_configure(OverlayConfigureRequest { enabled, port });
    // On with it, or off with another refused port: still refused.
    assert!(set(true, bridge).is_err());
    assert!(set(false, 80).is_err());
    // Off with the saved port: saved, off.
    let s = set(false, bridge).unwrap();
    assert_eq!(s.state, OverlayState::Off);
    assert!(!b.overlay_prefs().enabled);
}

#[test]
fn listens_on_loopback_and_stops_with_the_switch() {
    let b = on();
    // A free port of our own: other loopback tests run alongside.
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let s = b
        .overlay_configure(OverlayConfigureRequest {
            enabled: true,
            port,
        })
        .unwrap();
    assert_eq!(s.state, OverlayState::Listening, "{s:?}");
    assert_eq!(b.overlay_host().port(), Some(port));
    assert_eq!(s.views.len(), crate::overlay::views::PRESET_IDS.len());
    assert_eq!(
        s.views[0].url,
        format!("http://127.0.0.1:{port}/o/ship-bar")
    );
    // Live telemetry off: it stops; on again: it is back on the same port.
    b.tele().settings.enabled = false;
    b.overlay_sync();
    assert!(b.overlay_host().port().is_none());
    assert_eq!(
        b.overlay_status().unwrap().state,
        OverlayState::WaitingForTelemetry
    );
    b.tele().settings.enabled = true;
    b.overlay_sync();
    assert_eq!(b.overlay_host().port(), Some(port));
    let s = b
        .overlay_configure(OverlayConfigureRequest {
            enabled: false,
            port,
        })
        .unwrap();
    assert_eq!(s.state, OverlayState::Off);
    assert!(b.overlay_host().port().is_none());
}

#[test]
fn views_update_duplicate_reset_and_url() {
    let b = MockBackend::default().with_overlay_available(true);
    let up = |id: &str, privacy: Value| {
        b.overlay_view_update(OverlayViewUpdate {
            id: id.into(),
            widgets: None,
            cosmetics: None,
            privacy: Some(privacy),
            alerts: None,
        })
    };
    let s = up("ship-bar", json!({"location": true})).unwrap();
    let v = &s.views[0];
    assert!(v.privacy.location && v.changed);
    assert_eq!(v.sensitive, vec!["location".to_owned()]);
    assert!(up("ship-bar", json!({"wallet": true})).is_err());
    assert!(up("nope", json!({})).is_err());
    assert!(up("ship-bar", json!("x")).is_err());
    let e = b
        .overlay_view_update(OverlayViewUpdate {
            id: "alerts".into(),
            widgets: Some(json!({"alerts": false})),
            cosmetics: None,
            privacy: None,
            alerts: None,
        })
        .unwrap_err();
    assert!(e.message.contains("widget"), "{e:?}");
    // A privacy switch is never in a URL.
    let u = b
        .overlay_url(OverlayUrlRequest {
            id: "ship-bar".into(),
            with_options: true,
        })
        .unwrap();
    assert!(u.starts_with("http://127.0.0.1:8768/o/ship-bar?v=1&") && !u.contains("location"));
    // Copy into a custom slot; the slot is then in use.
    let dup = |from: &str, to: &str| {
        b.overlay_view_duplicate(OverlayDuplicateRequest {
            from: from.into(),
            to: to.into(),
        })
    };
    let s = dup("ship-bar", "custom-1").unwrap();
    let c = s.views.iter().find(|v| v.id == "custom-1").unwrap();
    assert!(c.custom && c.privacy.location && c.from.as_deref() == Some("ship-bar"));
    assert!(dup("ship-bar", "custom-1").is_err());
    assert!(dup("custom-1", "custom-2").is_err());
    assert!(dup("alerts", "ship-card").is_err());
    let s = b
        .overlay_view_reset(OverlayViewRef {
            id: "custom-1".into(),
        })
        .unwrap();
    assert!(s.views.iter().all(|v| v.id != "custom-1"));
    let s = b
        .overlay_view_reset(OverlayViewRef {
            id: "ship-bar".into(),
        })
        .unwrap();
    assert!(!s.views[0].changed && !s.views[0].privacy.location);
    assert!(
        b.overlay_prefs().views.is_empty(),
        "defaults are not stored"
    );
}

#[test]
fn the_overlay_keeps_the_stream_running_only_while_on() {
    use super::telemetry::TelemetryBackend;
    let b = MockBackend::default().with_overlay_available(true);
    assert!(!b.telemetry_overlay_wants());
    b.overlay_configure(OverlayConfigureRequest {
        enabled: true,
        port: 8768,
    })
    .unwrap();
    assert!(b.telemetry_overlay_wants());
    let off = MockBackend::default().with_overlay_available(false);
    off.tele().overlay.enabled = true;
    assert!(
        !off.telemetry_overlay_wants(),
        "a build without it never asks"
    );
}

/// The mock's PTU (5.0, offered).
fn ptu() -> super::types::ChannelRef {
    super::types::ChannelRef {
        install: "inst-7f3a".into(),
        channel: "PTU".into(),
    }
}

/// A free loopback port of our own (never the default 8768 a running app may hold).
fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Live telemetry on for PTU (its USER.cfg lines written; with `line` false the telemetry line
/// is taken out again, as by hand) and the overlay on, listening.
fn streaming_overlay(line: bool) -> MockBackend {
    use super::telemetry::*;
    let b = MockBackend::default().with_overlay_available(true);
    b.telemetry_configure(TelemetryConfigureRequest {
        target: Some(ptu()),
        settings: TelemetrySettings {
            enabled: true,
            port: 2942,
            triggers: false,
            record: false,
            gamelog: false,
            people: false,
            sessions: false,
            missions: false,
        },
        replace_other: false,
    })
    .unwrap();
    if !line {
        b.tele().lines.insert(
            "inst-7f3a/PTU".into(),
            super::mock_telemetry::MockLines::default(),
        );
    }
    let s = b
        .overlay_configure(OverlayConfigureRequest {
            enabled: true,
            port: free_port(),
        })
        .unwrap();
    assert_eq!(s.state, OverlayState::Listening, "{s:?}");
    b
}

/// The Live page's sink (its events are not looked at here).
fn page_sink() -> super::telemetry::Sink {
    std::sync::Arc::new(|_| {})
}

/// The hub keeps getting frames (the overlay pump reads only the hub).
fn frames_go_on(b: &MockBackend) {
    use super::telemetry::TelemetryBackend;
    let hub = b.telemetry_host().hub();
    let n = hub.snapshot(|_| None).frames_total;
    let t0 = std::time::Instant::now();
    while hub.snapshot(|_| None).frames_total <= n + 2 {
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(5),
            "frames stopped"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn the_overlay_keeps_the_pages_stream_when_the_live_page_closes() {
    use super::telemetry::*;
    let b = streaming_overlay(true);
    let host = b.telemetry_host().clone();
    // Started for the overlay with the page closed: PTU carries the telemetry line.
    assert_eq!(host.target(), Some(ptu()));
    assert!(!host.attached());
    assert!(!b.overlay_status().unwrap().no_channel);
    // The Live page takes it over, then closes: the stream goes on for the overlay.
    let holds = ScreenHolds::default();
    let session = host.session();
    start_for(&b, &holds, "main", ptu(), page_sink()).unwrap();
    assert!(host.attached());
    assert_eq!(host.session(), session, "taken over, not started again");
    let st = release_for(&b, &holds, "main").unwrap();
    assert!(st.streaming.is_none(), "no screen any more");
    assert_eq!(host.target(), Some(ptu()));
    assert!(!host.attached());
    frames_go_on(&b);
}

#[test]
fn the_overlay_keeps_a_channel_without_the_telemetry_line_the_page_streamed() {
    use super::telemetry::*;
    // PTU's line does not read as set (taken out by hand, or a line the app reads otherwise):
    // no channel is set up, so nothing starts with the page closed, and the card says why.
    let b = streaming_overlay(false);
    let host = b.telemetry_host().clone();
    assert!(
        host.target().is_none(),
        "never a channel that is not set up"
    );
    assert!(host.background().is_none());
    let s = b.overlay_status().unwrap();
    assert!(s.no_channel, "{s:?}");
    // The Live page streams PTU anyway; it closes: that stream goes on for the overlay.
    let holds = ScreenHolds::default();
    start_for(&b, &holds, "main", ptu(), page_sink()).unwrap();
    assert!(host.attached());
    release_for(&b, &holds, "main").unwrap();
    assert_eq!(host.target(), Some(ptu()), "kept for the overlay");
    assert!(!host.attached());
    frames_go_on(&b);
    assert!(!b.overlay_status().unwrap().no_channel);
    // The overlay off: the stream run for it alone stops.
    let port = b.overlay_prefs().port;
    b.overlay_configure(OverlayConfigureRequest {
        enabled: false,
        port,
    })
    .unwrap();
    assert!(host.target().is_none());
}

#[test]
fn overlay_over_ipc_without_the_overlay() {
    let off = || MockBackend::default().with_overlay_available(false);
    let v = super::tests::ipc_on(off(), "overlay_status", json!({})).unwrap();
    assert_eq!(v["available"], json!(false));
    let e = super::tests::ipc_on(
        off(),
        "overlay_configure",
        json!({"req": {"enabled": true, "port": 8768}}),
    )
    .unwrap_err();
    assert_eq!(e["code"], json!("not-implemented"));
    let e =
        super::tests::ipc_on(off(), "overlay_sample", json!({"req": {"on": true}})).unwrap_err();
    assert_eq!(e["code"], json!("not-implemented"));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("overlay.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "OverlayState"),
        names(&[
            OverlayState::Off,
            OverlayState::WaitingForTelemetry,
            OverlayState::Listening,
            OverlayState::PortInUse,
            OverlayState::Failed,
        ])
    );
    let start = ts
        .find("export const OVERLAY_COMMANDS = [")
        .expect("overlay.ts has OVERLAY_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, OVERLAY_COMMAND_NAMES);
    assert!(ts.contains(&format!("OVERLAY_EVENT = '{OVERLAY_EVENT}'")));
    for n in OVERLAY_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}

#[test]
fn nothing_overlay_related_in_the_cli_or_mcp_server() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for krate in ["crates/starorg-cli", "crates/starorg-mcp"] {
        let dir = root.join(krate).join("src");
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let s = std::fs::read_to_string(&p).unwrap();
                    assert!(!s.contains("overlay_"), "{}", p.display());
                }
            }
        }
    }
    // The app's own feature is off by default: no shipped build has the overlay.
    let app = std::fs::read_to_string(root.join("app/src-tauri/Cargo.toml")).unwrap();
    let default = app
        .lines()
        .find(|l| l.trim_start().starts_with("default ="))
        .expect("a default feature list");
    assert!(!default.contains("overlay"), "{default}");
}
