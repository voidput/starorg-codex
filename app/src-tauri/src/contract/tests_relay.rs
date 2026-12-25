//! Telemetry relay contract tests: samples for every relay command and the event, the TS
//! mirror's unions and command list, the commands over IPC, and the mock backend's promises
//! (off by default, a join link turns nothing on, the synthetic stream is never shared, no
//! secret in any answer). Synthetic values only; no socket, no browser, no keyring.

use super::Backend;
use super::mock::MockBackend;
use super::relay::*;
use super::telemetry::TelemetryBackend;
use super::tests::{app_src, names, ts_union};
use super::types::*;
use crate::relay::RelayHost;
use crate::relay::fake::{self, FakeAuth, FakeRelay, TOKEN};
use crate::telemetry::RelayFeed;
use serde_json::{Value, json};
use std::sync::Arc;

const RELAY: &str = "wss://relay.example.org";
const PASSWORD: &str = "synthetic-room-pass-4711";
const INVITE: &str = "0123456789abcdef0123456789abcdef";
const LINK: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef";

fn settings(enabled: bool, groups: RelayGroups) -> RelaySettings {
    RelaySettings {
        enabled,
        address: RELAY.into(),
        room: "alpha".into(),
        member_name: Some("Test Pilot".into()),
        groups,
    }
}

fn ship_location() -> RelayGroups {
    RelayGroups::none()
        .with(RelayGroup::Ship)
        .with(RelayGroup::Location)
}

fn save(b: &MockBackend, s: RelaySettings, password: Option<&str>) -> RelayStatus {
    b.set_relay_settings(RelaySettingsRequest {
        settings: s,
        password: password.map(str::to_string),
    })
    .unwrap()
}

/// The plugin switched off: no relay part shows.
fn plugin_off() -> RelayStatus {
    let b = MockBackend::default().with_relay_available(true);
    b.relay_host().set_plugin(false).unwrap();
    b.relay_status().unwrap()
}

/// A relay host sharing a live stream (stand-ins), for the "sharing" sample.
fn sharing() -> RelayStatus {
    let relay = FakeRelay::default();
    let h = RelayHost::with_availability(fake::deps(&relay, Arc::new(FakeAuth::default())), true);
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.set_settings(RelaySettingsRequest {
        settings: settings(true, ship_location()),
        password: Some(PASSWORD.into()),
    })
    .unwrap();
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    let schema = starorg_telemetry::mock::schema();
    let st = starorg_telemetry::mock::MockGame::default().state;
    let f = crate::telemetry::mock_frame(&schema, 42, 12.5, &st);
    h.feed(RelayFeed::Frame(Arc::new(f.raw)));
    h.feed(RelayFeed::GameLog(
        json!({"own_ship": {"display": "RSI Perseus"}, "zone": {"text": "Area18"}, "armistice": true}),
        json!({"system": "Stanton"}),
    ));
    // The link's own step may be reading the keyring now: "checking", the door not known yet.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut s = h.status();
    while s.sign_in.checking && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(5));
        s = h.status();
    }
    // A fixed connection for the sample (the stand-in reports it a moment later).
    s.publisher = RelayPublisher::Connected {
        room: "alpha".into(),
        member: Some("Test Pilot".into()),
        members: None,
    };
    s.frames_sent = 1;
    h.shutdown();
    s
}

/// The relay's samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn relay_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default().with_relay_available(true);
    let off = b.relay_status().unwrap();
    let saved = save(&b, settings(true, ship_location()), Some(PASSWORD));
    let signed = b.relay_sign_in().unwrap();
    let c = MockBackend::default().with_relay_available(true);
    save(&c, settings(false, RelayGroups::none()), None);
    let pasted = c
        .relay_paste_token(RelayTokenRequest {
            token: TOKEN.into(),
        })
        .unwrap();
    let out = c.relay_sign_out().unwrap();
    let d = MockBackend::default().with_relay_available(true);
    let link = d
        .relay_parse_link(RelayLinkRequest { link: LINK.into() })
        .unwrap();
    let refused = d
        .relay_parse_link(RelayLinkRequest {
            link: "https://relay.example.org/#room=alpha".into(),
        })
        .unwrap();
    let joined = d
        .relay_accept_join(RelayLinkRequest { link: LINK.into() })
        .unwrap();
    // A join link that opened the app (crate::deeplink), fetched by the UI.
    let e = MockBackend::default().with_relay_available(true);
    crate::deeplink::receive_at(e.relay_host(), LINK, std::time::Instant::now());
    let pending = e.relay_pending_link().unwrap();
    let pending_none = e.relay_pending_link().unwrap();
    let event = RelayEvent {
        publisher: RelayPublisher::Connected {
            room: "alpha".into(),
            member: Some("Test Pilot".into()),
            members: None,
        },
        frames_sent: 1200,
    };
    vec![
        ("relay_event", json!(RELAY_EVENT)),
        ("relay_status", json!(off)),
        ("relay_status_sharing", json!(sharing())),
        ("relay_status_plugin_off", json!(plugin_off())),
        (
            "relay_status_unavailable",
            json!(
                MockBackend::default()
                    .with_relay_available(false)
                    .relay_status()
                    .unwrap()
            ),
        ),
        ("set_relay_settings", json!(saved)),
        ("relay_sign_in", json!(signed)),
        (
            "relay_cancel_sign_in",
            json!(b.relay_cancel_sign_in().unwrap()),
        ),
        ("relay_paste_token", json!(pasted)),
        ("relay_sign_out", json!(out)),
        ("relay_retry", json!(b.relay_retry().unwrap())),
        ("relay_parse_link", json!(link)),
        ("relay_parse_link_refused", json!(refused)),
        ("relay_accept_join", json!(joined)),
        ("relay_event_connected", json!(event)),
        ("relay_link_event", json!(RELAY_LINK_EVENT)),
        ("relay_pending_link", json!(pending)),
        ("relay_pending_link_none", json!(pending_none)),
        ("relay_dismiss_link", json!(e.relay_dismiss_link().unwrap())),
        (
            "relay_event_unreachable",
            json!(RelayEvent {
                publisher: RelayPublisher::Unreachable {
                    reason: "the relay did not answer".into(),
                    retry_in_s: 8,
                },
                frames_sent: 0,
            }),
        ),
    ]
}

#[test]
fn no_secret_in_any_sample_or_debug_dump() {
    let samples = relay_samples();
    // The one exception: the join link the user opened goes back to the window as it came,
    // for `relay_accept_join` after Join. Its invite code is in `link` only, never in the view.
    let (_, pending) = samples
        .iter()
        .find(|(k, _)| *k == "relay_pending_link")
        .unwrap();
    assert_eq!(pending["link"], json!(LINK));
    assert!(!pending["check"].to_string().contains(INVITE));
    let all = json!(
        samples
            .into_iter()
            .filter(|(k, _)| *k != "relay_pending_link")
            .map(|(k, v)| (k.to_string(), v))
            .collect::<serde_json::Map<_, _>>()
    );
    let text = all.to_string();
    let payload = TOKEN.split('.').nth(1).unwrap();
    for secret in [TOKEN, payload, PASSWORD, INVITE] {
        assert!(!text.contains(secret), "a secret is in the samples");
    }
    // Debug of every answer and of a status with a token kept.
    let s = sharing();
    let dump = format!("{s:?}{:?}", s.sign_in);
    for secret in [TOKEN, payload, PASSWORD, INVITE] {
        assert!(!dump.contains(secret), "a secret is in Debug");
    }
    let t = starorg_relay::ClientToken::parse(TOKEN).unwrap();
    assert!(!format!("{t:?}").contains(payload));
}

#[test]
fn off_and_empty_by_default_on_the_mock() {
    let s = MockBackend::default()
        .with_relay_available(true)
        .relay_status()
        .unwrap();
    assert!(!s.settings.enabled);
    assert!(s.settings.address.is_empty() && s.settings.room.is_empty());
    assert_eq!(s.settings.groups, RelayGroups::none());
    assert!(!s.sign_in.signed_in && !s.telemetry_on && !s.live);
    assert_eq!(s.publisher, RelayPublisher::Off);
    assert!(s.blocked_by.contains(&RelayBlock::RelayOff));
    assert!(!s.never_sent.is_empty());
}

#[test]
fn a_join_link_turns_nothing_on_on_the_mock() {
    let b = MockBackend::default().with_relay_available(true);
    let check = b
        .relay_parse_link(RelayLinkRequest { link: LINK.into() })
        .unwrap();
    assert!(check.refused.is_none());
    assert_eq!(b.relay_status().unwrap().settings, RelaySettings::default());
    let s = b
        .relay_accept_join(RelayLinkRequest { link: LINK.into() })
        .unwrap();
    assert!(!s.settings.enabled);
    assert_eq!(s.settings.groups, RelayGroups::none());
    assert!(!s.sign_in.signed_in);
    assert!(!s.telemetry_on, "Live telemetry stays off");
    assert_eq!(s.door, Some(RelayDoorKind::Invite));
    assert!(!b.telemetry_status().unwrap().settings.enabled);
}

#[test]
fn the_mock_stream_is_never_shared() {
    let b = MockBackend::default().with_relay_available(true);
    let ptu = b
        .telemetry_status()
        .unwrap()
        .channels
        .into_iter()
        .find(|c| c.offered)
        .unwrap();
    let target = ChannelRef {
        install: ptu.install,
        channel: ptu.channel,
    };
    b.telemetry_configure(super::telemetry::TelemetryConfigureRequest {
        target: Some(target.clone()),
        settings: super::telemetry::TelemetrySettings {
            enabled: true,
            port: 2942,
            triggers: false,
            record: false,
            gamelog: true,
            people: false,
            sessions: false,
            missions: false,
        },
        replace_other: false,
    })
    .unwrap();
    save(&b, settings(true, ship_location()), Some(PASSWORD));
    b.relay_sign_in().unwrap();
    let s = b.relay_status().unwrap();
    assert!(s.telemetry_on && s.sign_in.signed_in);
    assert_eq!(s.blocked_by, [RelayBlock::NotLive]);
    b.telemetry_start(target, Arc::new(|_| {})).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(600));
    let s = b.relay_status().unwrap();
    assert!(!s.live, "the synthetic stream is not the game");
    assert_eq!(s.publisher, RelayPublisher::Off);
    assert!(s.preview.is_none());
    b.telemetry_stop().unwrap();
    // The relay's lines are in Activity, without the room, password or token.
    let log = b.activity(200).unwrap();
    let lines: Vec<&str> = log
        .iter()
        .map(|e| e.message.as_str())
        .filter(|m| m.starts_with("Telemetry relay"))
        .collect();
    assert!(!lines.is_empty());
    for l in lines {
        assert!(
            !l.contains(PASSWORD) && !l.contains(TOKEN) && !l.contains("alpha"),
            "{l}"
        );
    }
}

/// [`ipc`] on a mock with the relay available.
fn relay_ipc(cmd: &str, body: Value) -> Result<Value, Value> {
    super::tests::ipc_on(MockBackend::default().with_relay_available(true), cmd, body)
}

#[test]
fn relay_over_ipc_without_the_relay() {
    let b = MockBackend::default().with_relay_available(false);
    let v = super::tests::ipc_on(b, "relay_status", json!({})).unwrap();
    assert_eq!(v["available"], json!(false));
    let b = MockBackend::default().with_relay_available(false);
    let e = super::tests::ipc_on(b, "relay_sign_in", json!({})).unwrap_err();
    assert_eq!(e["code"], json!("not-implemented"));
}

#[test]
fn relay_over_ipc_takes_a_req() {
    let v = relay_ipc("relay_status", json!({})).unwrap();
    assert_eq!(v["settings"]["enabled"], json!(false));
    assert_eq!(v["publisher"]["state"], json!("off"));
    let e = relay_ipc("relay_paste_token", json!({"req": {"token": TOKEN}})).unwrap_err();
    assert_eq!(e["code"], json!("invalid"), "no address yet");
    assert!(!e.to_string().contains(TOKEN));
    let v = relay_ipc("relay_parse_link", json!({"req": {"link": LINK}})).unwrap();
    assert_eq!(v["join"]["host"], json!("relay.example.org"));
    assert!(!v.to_string().contains(INVITE));
    let v = relay_ipc(
        "set_relay_settings",
        json!({"req": {"settings": {"enabled": false, "address": RELAY, "room": "alpha", "member_name": null, "groups": {"ship": true}}, "password": null}}),
    )
    .unwrap();
    assert_eq!(v["settings"]["address"], json!("https://relay.example.org"));
    assert_eq!(v["settings"]["groups"]["ship"], json!(true));
    assert_eq!(v["settings"]["groups"]["pilot"], json!(false));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("relay.ts")).unwrap();
    assert_eq!(ts_union(&ts, "RelayBlock"), names(&RelayBlock::ALL));
    assert_eq!(ts_union(&ts, "RelayGroup"), names(&RelayGroup::ALL));
    assert_eq!(
        ts_union(&ts, "RelayDoorKind"),
        names(&[RelayDoorKind::Password, RelayDoorKind::Invite])
    );
    let states: Vec<String> = [
        RelayPublisher::Off,
        RelayPublisher::Connecting,
        RelayPublisher::Waiting,
        RelayPublisher::Connected {
            room: String::new(),
            member: None,
            members: None,
        },
        RelayPublisher::NeedsSignIn,
        RelayPublisher::Replaced,
        RelayPublisher::Refused {
            reason: String::new(),
        },
        RelayPublisher::Unreachable {
            reason: String::new(),
            retry_in_s: 0,
        },
    ]
    .iter()
    .map(|s| json!(s)["state"].as_str().unwrap().to_string())
    .collect();
    assert_eq!(ts_union(&ts, "RelayPublisherState"), states);
    for reason in [
        "not_a_join_link",
        "unsupported_version",
        "missing",
        "duplicate",
        "bad_relay",
        "bad_room",
        "bad_invite",
        "not_available",
    ] {
        assert!(
            ts_union(&ts, "RelayLinkRefusalReason").contains(&reason.to_string()),
            "{reason}"
        );
    }
    let start = ts
        .find("export const RELAY_COMMANDS = [")
        .expect("relay.ts has RELAY_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, RELAY_COMMAND_NAMES);
    assert!(ts.contains(&format!("RELAY_EVENT = '{RELAY_EVENT}'")));
    assert!(ts.contains(&format!("RELAY_LINK_EVENT = '{RELAY_LINK_EVENT}'")));
    let client = std::fs::read_to_string(app_src().join("client.ts")).unwrap();
    assert!(client.contains(&format!("RELAY_LINK_EVENT = '{RELAY_LINK_EVENT}'")));
}

#[test]
fn nothing_relay_related_in_the_cli_or_mcp_server() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for krate in ["crates/starorg-cli", "crates/starorg-mcp"] {
        let toml = std::fs::read_to_string(root.join(krate).join("Cargo.toml")).unwrap();
        assert!(
            !toml.contains("starorg-relay"),
            "{krate} depends on the relay"
        );
    }
}

#[test]
fn a_relay_command_never_writes_the_live_telemetry_switch() {
    // The telemetry settings command is the only writer: a relay command (the status poll
    // above all) that read the switch before it went off must not turn it back on.
    let b = MockBackend::default().with_relay_available(true);
    let ptu = b
        .telemetry_status()
        .unwrap()
        .channels
        .into_iter()
        .find(|c| c.offered)
        .unwrap();
    b.telemetry_configure(super::telemetry::TelemetryConfigureRequest {
        target: Some(ChannelRef {
            install: ptu.install,
            channel: ptu.channel,
        }),
        settings: super::telemetry::TelemetrySettings {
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
    assert!(b.relay_telemetry_on());
    assert!(b.relay_status().unwrap().telemetry_on);
    // The switch-off reached the host after this command read the switch as on.
    b.relay_host().set_telemetry_on(false);
    let s = b.relay_status().unwrap();
    assert!(!s.telemetry_on);
    assert!(s.blocked_by.contains(&RelayBlock::TelemetryOff));
}

#[test]
fn the_mock_without_the_relay_says_so_and_changes_nothing() {
    let b = MockBackend::default().with_relay_available(false);
    let s = b.relay_status().unwrap();
    assert_eq!(s, RelayStatus::unavailable());
    assert!(!s.available);
    for r in [
        b.set_relay_settings(RelaySettingsRequest {
            settings: settings(true, ship_location()),
            password: Some(PASSWORD.into()),
        }),
        b.relay_sign_in(),
        b.relay_paste_token(RelayTokenRequest {
            token: TOKEN.into(),
        }),
        b.relay_sign_out(),
        b.relay_accept_join(RelayLinkRequest { link: LINK.into() }),
    ] {
        assert_eq!(r.err().unwrap().code, ErrorCode::NotImplemented);
    }
    assert!(!b.relay_retry().unwrap().available);
    assert!(b.relay_pending_link().unwrap().is_none());
    let check = b
        .relay_parse_link(RelayLinkRequest { link: LINK.into() })
        .unwrap();
    assert_eq!(check.refused.unwrap().reason, "not_available");
    assert_eq!(b.relay_status().unwrap(), RelayStatus::unavailable());
}

#[test]
fn the_mock_follows_the_build_switch() {
    assert_eq!(
        MockBackend::default().relay_status().unwrap().available,
        crate::relay::RELAY_AVAILABLE
    );
}
