//! The bridge's routes over a real loopback socket (a port the system picks), on the mock
//! backend and hand-fed hub state. Synthetic values only: the balance, the name and every
//! handle below are made up.

use super::*;
use crate::contract::mock::MockBackend;
use crate::telemetry_hub::status;
use serde_json::json;
use starorg_telemetry::alerts::{Alert, Severity};
use std::io::{Read, Write};
use std::net::TcpStream;

const FAKE_BALANCE: &str = "987650001";
const FAKE_NAME: &str = "Fake_Pilot_Zq9";

/// A seated pilot in a made-up ship, carrying a fake balance and a fake player name.
fn secret_frame() -> Value {
    json!({
        "game": {"state": "GAME_STATE_IN_GAME"},
        "actor": {
            "state": {
                "uec_balance": FAKE_BALANCE,
                "player_name": FAKE_NAME,
                "crew_role": "ACTOR_CREW_ROLE_PILOT",
                "locomotion": "ACTOR_LOCOMOTION_STATE_SEATED"
            },
            "vitals": {"heart_rate": 71.5}
        },
        "vehicle": {"state": {
            "name": "TEST_Ship",
            "class_name": "TEST_Ship",
            "type": "VEHICLE_TYPE_SPACESHIP",
            "health": 0.9,
            "lights_enabled": true,
            "flight": {"instruments": {"speed": 120.0, "radar_altitude": 3.4028235e38}}
        }}
    })
}

/// The mock backend behind an `Arc` (the routes hold it weakly), and its bridge listening on
/// a port the system picks.
struct Served {
    b: Arc<MockBackend>,
    port: u16,
}

impl Served {
    fn new() -> Self {
        Self::starting(|_| {})
    }

    /// [`Self::new`], with `before` run on the bridge just before it starts listening.
    fn starting(before: impl FnOnce(&BridgeHost)) -> Self {
        let b = Arc::new(MockBackend::default());
        let weak: BackendRef = Arc::downgrade(&b) as _;
        let bridge = b.telemetry_host().bridge();
        bridge.attach_backend(weak);
        before(bridge);
        bridge.sync(Some(0));
        let port = bridge.status().port.expect("listening");
        Self { b, port }
    }

    fn hub(&self) -> BridgeHub {
        self.b.telemetry_host().hub()
    }

    fn notifications(&self, n: Notifications) {
        self.b
            .telemetry_alerts_configure(AlertSettings {
                notifications: n,
                ..AlertSettings::default()
            })
            .unwrap();
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.b.telemetry_host().bridge().sync(None);
    }
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

fn connect(port: u16) -> TcpStream {
    let c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c
}

fn request(port: u16, method: &str, path: &str, extra: &str) -> Answer {
    let mut c = connect(port);
    let body = if method == "GET" {
        ""
    } else {
        "Content-Type: application/json\r\nContent-Length: 2\r\n"
    };
    let tail = if method == "GET" { "" } else { "{}" };
    write!(
        c,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{body}{extra}\r\n{tail}"
    )
    .unwrap();
    let mut raw = Vec::new();
    let _ = c.read_to_end(&mut raw);
    let text = String::from_utf8(raw).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").expect("a full answer");
    Answer {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.to_owned(),
        body: body.to_owned(),
    }
}

fn get(port: u16, path: &str) -> Answer {
    request(port, "GET", path, "")
}

/// Opens `/events` and reads until `n` event blocks came (or 5 s passed): the head and the
/// blocks, each without its blank line.
fn sse(port: u16, n: usize, during: impl FnOnce()) -> (String, Vec<String>) {
    let mut c = connect(port);
    write!(
        c,
        "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/event-stream\r\n\r\n"
    )
    .unwrap();
    let mut buf = String::new();
    let mut chunk = [0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut during = Some(during);
    loop {
        let parts: Vec<&str> = buf.splitn(2, "\r\n\r\n").collect();
        if parts.len() == 2 {
            if let Some(f) = during.take() {
                f();
            }
            let blocks: Vec<String> = parts[1]
                .split("\n\n")
                .filter(|b| !b.is_empty())
                .map(str::to_owned)
                .collect();
            let complete = if parts[1].ends_with("\n\n") {
                blocks.len()
            } else {
                blocks.len().saturating_sub(1)
            };
            if complete >= n || Instant::now() > deadline {
                return (parts[0].to_owned(), blocks[..complete.min(n)].to_vec());
            }
        }
        match c.read(&mut chunk) {
            Ok(0) | Err(_) => {
                let (head, rest) = buf.split_once("\r\n\r\n").unwrap_or((&buf, ""));
                let blocks = rest
                    .split("\n\n")
                    .filter(|b| !b.is_empty())
                    .map(str::to_owned)
                    .collect();
                return (head.to_owned(), blocks);
            }
            Ok(k) => buf.push_str(std::str::from_utf8(&chunk[..k]).unwrap()),
        }
    }
}

fn data_of(block: &str) -> Value {
    let data: String = block
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .collect();
    serde_json::from_str(&data).unwrap()
}

fn alert(rule: &str, text: &str) -> Alert {
    Alert {
        rule: rule.into(),
        severity: Severity::Warn,
        text: text.into(),
        speech: None,
        sound: None,
        value: Some(0.2),
        at_ms: 1_700_000_000_123,
        test: false,
        plan: None,
        pc_sound: false,
        stream_plan: None,
        sound_only: false,
        local_only: false,
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t0 = Instant::now();
    while !f() {
        assert!(t0.elapsed() < Duration::from_secs(5), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The handles a synthetic Game.log names, and its view (with People).
fn mock_gamelog() -> (GameLogView, Vec<String>) {
    let mut log = starorg_telemetry::gamelog::GameLog::new(true);
    for l in starorg_telemetry::gamelog::mock::session_lines(1_000_000, true) {
        log.fold_line(&l);
    }
    let view = log.view("mock", true, 0);
    let people = view.people.as_ref().expect("the fixture lists people");
    let mut handles: Vec<String> = people.people.iter().map(|p| p.name.clone()).collect();
    handles.extend(people.self_name.clone());
    assert!(!handles.is_empty());
    (view, handles)
}

#[test]
fn every_served_route_never_carries_the_balance_the_name_or_a_handle() {
    let s = Served::new();
    s.notifications(Notifications::InApp);
    let hub = s.hub();
    let (view, handles) = mock_gamelog();
    hub.begin("mock", status::STREAMING);
    hub.set_gamelog(Some(&view), &view.events);
    hub.push_frame(&secret_frame());
    hub.push_alerts(&[alert("boost_low", "Boost 20%")]);
    // The hub keeps the frame as the game sent it: masking is the routes' job.
    let raw = hub.snapshot(|_| None).frame.unwrap();
    assert_eq!(raw["actor"]["state"]["uec_balance"], json!(FAKE_BALANCE));

    let mut forbidden: Vec<String> = vec![
        FAKE_BALANCE.into(),
        FAKE_NAME.into(),
        "uec_balance".into(),
        "player_name".into(),
    ];
    forbidden.extend(handles);
    let check = |what: &str, text: &str| {
        for f in &forbidden {
            assert!(!text.contains(f.as_str()), "{what} carries {f:?}");
        }
    };
    let mut walked = 0;
    for path in SERVED.iter().filter(|p| **p != "/events") {
        let a = get(s.port, path);
        assert_eq!(a.status, 200, "{path}");
        check(path, &a.body);
        walked += 1;
    }
    let a = get(s.port, "/api/ships?class=TEST_Ship");
    check("/api/ships?class=", &a.body);
    assert_eq!(walked, SERVED.len() - 1);

    // The event stream: the first snapshot, then an alert and the snapshot it brings.
    let (head, blocks) = sse(s.port, 3, || {
        hub.push_alerts(&[alert("boost_low", "Boost 10%")]);
    });
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(blocks.len(), 3, "{blocks:?}");
    for b in &blocks {
        check("/events", b);
    }
    let snap = data_of(&blocks[0]);
    assert_eq!(snap["frame"]["actor"]["vitals"]["heart_rate"], json!(71.5));
    assert!(snap["frame"]["actor"]["state"].get("uec_balance").is_none());
    assert!(snap["frame"]["actor"]["state"].get("player_name").is_none());
    assert!(snap["people"].is_null());
    // The hub's frame is untouched.
    let raw = hub.snapshot(|_| None).frame.unwrap();
    assert_eq!(raw["actor"]["state"]["player_name"], json!(FAKE_NAME));
}

/// The player's refinery orders as saved now: station, time and status, never the note or ores.
#[test]
fn refinery_serves_the_saved_orders_without_their_note() {
    use crate::contract::refinery::RefineryBackend as _;
    use crate::contract::refinery::tests::{list, order};
    let s = Served::new();
    let v = get(s.port, "/api/refinery").json();
    assert_eq!(v["available"], json!(true));
    assert_eq!(v["orders"], json!([]));
    s.b.refinery_orders_save(list(vec![
        order("r1", "Test Station", now_ms() + 3_600_000, false),
        order("r2", "Other Station", 1, true),
    ]))
    .unwrap();
    let a = get(s.port, "/api/refinery");
    assert_eq!(a.status, 200);
    assert!(!a.body.contains("private note") && !a.body.contains("Mockite"));
    let v = a.json();
    assert_eq!(v["orders"][0]["station"], json!("Other Station"));
    assert_eq!(v["orders"][0]["status"], json!("ready"));
    assert_eq!(v["orders"][1]["status"], json!("running"));
    let left = v["orders"][1]["left_s"].as_i64().unwrap();
    assert!((3_500..=3_600).contains(&left), "{left}");
}

/// The timers need no stream: a bare bridge serves the hangar cycle and what was started.
#[test]
fn timers_are_served_without_a_stream() {
    use crate::contract::timers::TimersBackend as _;
    use starorg_core::timers::Change;
    let s = Served::new();
    let v = get(s.port, "/api/timers").json();
    assert_eq!(v["available"], json!(true));
    assert_eq!(v["hangar"]["lights"].as_array().unwrap().len(), 5);
    assert_eq!((&v["countdowns"], &v["vault"]), (&json!([]), &Value::Null));
    for c in [
        Change::VaultOpened,
        Change::Start {
            id: "ruin-crypt".into(),
        },
    ] {
        s.b.timers_change(c).unwrap();
    }
    let v = get(s.port, "/api/timers").json();
    assert_eq!(v["vault"]["open"], json!(true));
    assert_eq!(v["countdowns"][0]["status"], json!("running"));
    let left = v["countdowns"][0]["left_s"].as_i64().unwrap();
    assert!((1_700..=1_800).contains(&left), "{left}");
}

#[test]
fn missions_serves_only_the_server_health_and_only_with_missions_on() {
    let b = Arc::new(MockBackend::default());
    let bridge = b.telemetry_host().bridge().clone();
    bridge.attach_backend(Arc::downgrade(&b) as BackendRef);
    b.tele_set_bridge(starorg_core::config::BridgePrefs {
        enabled: true,
        port: 0,
        allow_triggers: false,
        approved: Vec::new(),
    });
    let target = crate::contract::types::ChannelRef {
        install: "inst-7f3a".into(),
        channel: "PTU".into(),
    };
    let configure = |missions| {
        b.telemetry_configure(crate::contract::telemetry::TelemetryConfigureRequest {
            target: Some(target.clone()),
            settings: crate::contract::telemetry::TelemetrySettings {
                enabled: true,
                port: 2942,
                triggers: false,
                record: false,
                gamelog: true,
                people: false,
                sessions: false,
                missions,
            },
            replace_other: false,
        })
        .unwrap();
    };
    configure(false);
    let port = bridge.status().port.expect("listening");
    let a = get(port, "/api/missions");
    assert_eq!(a.status, 200);
    assert_eq!(a.json(), json!({"available": false}), "no reader");
    let sink: crate::telemetry::Sink = Arc::new(|_| {});
    b.telemetry_start(target.clone(), sink).unwrap();
    until("the reader", || b.telemetry_host().gamelog_view().is_some());
    assert_eq!(
        get(port, "/api/missions").json(),
        json!({"available": false})
    );
    configure(true);
    until("the missions fold", || {
        b.telemetry_host().missions_health().is_some()
    });
    let v = get(port, "/api/missions").json();
    let o = v.as_object().unwrap();
    assert_eq!(o.keys().collect::<Vec<_>>(), ["available", "server"]);
    assert_eq!(v["available"], json!(true));
    let server = v["server"].as_object().unwrap();
    assert_eq!(server.keys().collect::<Vec<_>>(), ["health"]);
    let h = &v["server"]["health"];
    assert!(["ok", "degraded", "bad", "unknown"].contains(&h["level"].as_str().unwrap()));
    assert!(h["score"].as_u64().unwrap() <= 100);
    // Nothing of the contracts, runs or wallet (the mock's titles and givers).
    let text = v.to_string();
    for bad in ["Mock", "Hauler", "TestPilot", "payout", "net", "key"] {
        assert!(!text.contains(bad), "{bad} in {text}");
    }
    b.telemetry_stop().unwrap();
    b.telemetry_shutdown();
}

#[test]
fn routes_not_served_answer_404() {
    let s = Served::new();
    for path in NOT_SERVED {
        assert_eq!(get(s.port, path).status, 404, "GET {path}");
    }
    for path in [
        "/api/alerts/test",
        "/api/alerts/mute",
        "/api/alerts/audio-client",
    ] {
        let st = request(s.port, "POST", path, "").status;
        assert!(st == 404 || st == 405, "POST {path}: {st}");
    }
    for path in [
        "/api/alerts/rules",
        "/api/alerts/audio",
        "/api/people/settings",
    ] {
        let st = request(s.port, "PUT", path, "").status;
        assert!(st == 404 || st == 405, "PUT {path}: {st}");
    }
    let a = get(s.port, "/api/people");
    assert_eq!(a.json(), json!({"detail": "Not Found"}));
}

#[test]
fn snapshot_shape_status_and_sentinels() {
    let s = Served::new();
    let hub = s.hub();
    let j = get(s.port, "/api/snapshot").json();
    assert_eq!(j["status"], json!("starting"));
    assert!(j["stale"] == json!(true) && j["frame"].is_null());
    assert!(j["session"].is_null() && j["signals"].is_null() && j["people"].is_null());
    assert_eq!(j["sentinels"], json!([]));
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&secret_frame());
    let j = get(s.port, "/api/snapshot").json();
    for k in [
        "status",
        "source",
        "hz",
        "frames_total",
        "age_s",
        "stale",
        "events",
        "frame",
        "session",
        "signals",
        "people",
        "capabilities",
        "sample",
        "context",
        "sentinels",
    ] {
        assert!(j.get(k).is_some(), "{k}");
    }
    assert_eq!(
        (j["status"].clone(), j["source"].clone(), j["stale"].clone()),
        (json!("streaming"), json!("mock"), json!(false))
    );
    assert_eq!(
        j["sentinels"],
        json!(["vehicle.state.flight.instruments.radar_altitude"])
    );
    assert_eq!(
        j["frame"]["vehicle"]["state"]["flight"]["instruments"]["radar_altitude"],
        json!(3.4028235e38),
        "the frame keeps the marker"
    );
    assert_eq!(j["sample"]["speed"], json!(120.0));
    assert!(j["capabilities"].is_null(), "no game data in the mock");
}

#[test]
fn session_is_the_public_view_and_signals_carry_no_ids() {
    let s = Served::new();
    assert_eq!(get(s.port, "/api/session").json(), json!({"session": null}));
    assert_eq!(get(s.port, "/api/signals").json(), json!({"signals": null}));
    let (view, _) = mock_gamelog();
    let hub = s.hub();
    hub.set_gamelog(Some(&view), &view.events);
    let sess = get(s.port, "/api/session").json()["session"].clone();
    assert_eq!(sess["has_server_address"], json!(false));
    assert_eq!(sess["has_session_ids"], json!(false));
    for k in ["server_address", "server_port", "session_id", "env_session"] {
        assert!(sess.get(k).is_none(), "{k}");
    }
    assert_eq!(sess["source"], json!("mock"));
    assert!(sess["log_age_s"].is_null(), "the mock has no file");
    assert_eq!(sess["shard_short"], json!(view.session.shard_short));
    let sig = get(s.port, "/api/signals").json()["signals"].clone();
    for k in [
        "zone",
        "armistice",
        "jurisdiction",
        "nearby",
        "nearby_count",
        "nearby_classes",
        "own_ship",
    ] {
        assert!(sig.get(k).is_some(), "{k}");
    }
    let row_keys = ["class", "count", "display", "first_seen", "last_seen"];
    for n in sig["nearby"].as_array().unwrap() {
        let mut keys: Vec<&str> = n.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, row_keys, "classes, counts and times only");
    }
    // The same parts ride on the snapshot; the event list carries the Game.log events.
    let snap = get(s.port, "/api/snapshot").json();
    assert_eq!(snap["session"], sess);
    assert!(snap["events"].as_array().unwrap().iter().any(|e| {
        e["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("SESSION_"))
    }));
}

/// `/api/medical` and the snapshot's `medical`: the downed flag, and the injuries in body
/// order; `injuries` is `null` while Game.log is not read.
#[test]
fn medical_is_the_downed_flag_and_the_injuries_in_body_order() {
    use starorg_telemetry::gamelog::injuries::InjuryView;
    assert_eq!(
        public_medical(None, None, 0),
        json!({"downed": false, "downed_since": null, "injuries": null})
    );
    let (mut view, _) = mock_gamelog();
    let row = |part: &str, severity: &str, tier: Option<u8>, last_ms: Option<i64>| InjuryView {
        part: part.into(),
        part_text: "Words Of The Notice".into(),
        severity: severity.into(),
        severity_text: "Word".into(),
        tier,
        first_ms: Some(1),
        last_ms,
    };
    view.signals.injuries.clear();
    assert_eq!(
        public_medical(Some(12.3456), Some(&view), 0),
        json!({"downed": true, "downed_since": 12.346, "injuries": []})
    );
    // Worst first, as the reader lists them; a part or severity outside the lists and a
    // notice without a tier are left out.
    view.signals.injuries = vec![
        row("torso", "severe", Some(1), Some(2_000_000_500)),
        row("other", "severe", Some(1), Some(2_000_000_000)),
        row("left_leg", "other", Some(2), Some(2_000_000_000)),
        row("right_arm", "moderate", None, Some(2_000_000_000)),
        row(
            "left_arm",
            "moderate",
            Some(2),
            Some(2_000_000_000 - 1_800_001),
        ),
        row("head", "minor", Some(3), None),
    ];
    let v = public_medical(None, Some(&view), 2_000_000_500);
    assert_eq!(
        v["injuries"],
        json!([
            {"part": "head", "severity": "minor", "tier": 3, "since": null, "stale": false},
            {"part": "torso", "severity": "severe", "tier": 1, "since": 2_000_000.5, "stale": false},
            {"part": "left_arm", "severity": "moderate", "tier": 2, "since": 1_998_199.999, "stale": true},
        ])
    );
    assert!(!v.to_string().contains("Word"), "never the notice's words");

    // Served: the route and the snapshot agree.
    let s = Served::new();
    let hub = s.hub();
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&json!({"events": {"events": [{"type": "GAME_EVENT_TYPE_ACTOR_DOWNED"}]}}));
    let m = get(s.port, "/api/medical").json();
    assert_eq!(m["downed"], json!(true));
    assert!(m["downed_since"].as_f64().is_some_and(|t| t > 0.0));
    assert!(m["injuries"].is_null(), "Game.log is not read");
    assert_eq!(get(s.port, "/api/snapshot").json()["medical"], m);
}

#[test]
fn control_states_context_and_ship() {
    let s = Served::new();
    let hub = s.hub();
    let r = get(s.port, "/api/control-states").json();
    assert_eq!(
        (r["stale"].clone(), r["frame_age_s"].clone()),
        (json!(true), json!(null))
    );
    let controls = r["controls"].as_array().unwrap();
    assert!(!controls.is_empty());
    assert!(
        controls
            .iter()
            .all(|c| c["available"] == json!(false) && c["reason"] == json!("no data"))
    );
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&secret_frame());
    let r = get(s.port, "/api/control-states").json();
    assert_eq!(r["stale"], json!(false));
    assert!(r["frame_age_s"].is_f64());
    let lights = r["controls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["action_name"] == json!("v_lights"))
        .unwrap()
        .clone();
    for k in [
        "action_name",
        "group",
        "text",
        "tone",
        "on",
        "lit",
        "caution",
        "verified",
        "available",
        "reason",
    ] {
        assert!(lights.get(k).is_some(), "{k}");
    }
    assert_eq!(
        (
            lights["text"].clone(),
            lights["on"].clone(),
            lights["lit"].clone()
        ),
        (json!("ON"), json!(true), json!(true))
    );
    let ctx = get(s.port, "/api/context").json();
    assert_eq!(ctx["mode"], json!("pilot"));
    assert_eq!(ctx["ship"], json!("TEST_Ship"));
    let ship = get(s.port, "/api/ship").json();
    assert_eq!(ship["class"], json!("TEST_Ship"));
    assert!(ship["capabilities"].is_null(), "no game data in the mock");
    let a = get(s.port, "/api/ships?class=TEST_Ship");
    assert_eq!(a.status, 404);
    assert_eq!(a.json()["capabilities"], json!(null));
    assert_eq!(get(s.port, "/api/ships").json()["classes"], json!([]));
}

#[test]
fn actions_and_action_states_carry_an_etag() {
    let s = Served::new();
    let a = get(s.port, "/api/actions").json();
    assert_eq!(a["dangerous"].as_array().unwrap().len(), 9);
    assert!(a["actions"].is_array());
    let m = get(s.port, "/api/action-states").json();
    let embedded: Value = serde_json::from_str(starorg_telemetry::controls::MAP_JSON).unwrap();
    assert_eq!(m, embedded, "the map verbatim");
    for path in ["/api/actions", "/api/action-states"] {
        let r = get(s.port, path);
        let tag = r.header("etag").unwrap();
        assert!(r.status == 200 && tag.starts_with('"'), "{path}");
        let r2 = request(s.port, "GET", path, &format!("If-None-Match: {tag}\r\n"));
        assert_eq!(r2.status, 304, "{path}");
        assert!(r2.body.is_empty());
        assert_eq!(r2.header("etag").as_deref(), Some(tag.as_str()));
        let r3 = request(
            s.port,
            "GET",
            path,
            &format!("If-None-Match: \"other\", W/{tag}\r\n"),
        );
        assert_eq!(r3.status, 304, "{path}");
        let r4 = request(s.port, "GET", path, "If-None-Match: \"other\"\r\n");
        assert_eq!(r4.status, 200, "{path}");
    }
}

#[test]
fn actions_of_the_synthetic_stream_are_listed_with_null_keybinds() {
    let s = Served::new();
    let host = s.b.telemetry_host().clone();
    host.start_mock(
        crate::contract::types::ChannelRef {
            install: "inst-test".into(),
            channel: "PTU".into(),
        },
        Arc::new(|_| {}),
    );
    let a = get(s.port, "/api/actions").json();
    assert_eq!(a["source"], json!("fake"));
    let list = a["actions"].as_array().unwrap();
    assert!(!list.is_empty());
    assert!(list.iter().all(|x| x["keybind"].is_null()
        && x["action_name"].is_string()
        && x["category"].is_string()
        && x["holdable"].is_boolean()));
    host.stop();
}

#[test]
fn history_samples_every_series_four_times_a_second() {
    let s = Served::new();
    let hub = s.hub();
    let h = get(s.port, "/api/history").json();
    assert_eq!(h["interval_s"], json!(0.25));
    assert_eq!(h["t"], json!([]), "nothing before the first frame");
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&secret_frame());
    until("samples", || {
        get(s.port, "/api/history").json()["t"]
            .as_array()
            .is_some_and(|t| t.len() >= 2)
    });
    let h = get(s.port, "/api/history").json();
    let n = h["t"].as_array().unwrap().len();
    let series = h["series"].as_object().unwrap();
    assert_eq!(series.len(), SERIES.len());
    for (name, _) in SERIES {
        assert_eq!(series[name].as_array().unwrap().len(), n, "{name}");
    }
    assert_eq!(series["heart_rate"][0], json!(71.5));
    assert!(series["boost"][0].is_null());
}

#[test]
fn events_stream_is_text_event_stream_with_a_heartbeat() {
    let s = Served::new();
    let (head, blocks) = sse(s.port, 2, || {});
    let a = Answer {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.clone(),
        body: String::new(),
    };
    assert_eq!(a.status, 200);
    assert_eq!(
        a.header("content-type").as_deref(),
        Some("text/event-stream")
    );
    // Nothing changed: the second snapshot is the 1 Hz heartbeat.
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    for b in &blocks {
        assert!(b.starts_with("data: "), "unnamed: {b}");
        assert_eq!(data_of(b)["status"], json!("starting"));
    }
}

// ---- D8: alerts (test_alerts_api.py) -----------------------------------------------------

#[test]
fn alerts_reach_the_event_list_recent_and_the_stream_as_toasts() {
    let s = Served::new();
    s.notifications(Notifications::InApp);
    let hub = s.hub();
    let boot = hub.boot();
    hub.push_alerts(&[alert("boost_low", "Boost 20%")]);
    let ev = hub.events();
    assert_eq!(ev[0].kind, "ALERT");
    assert_eq!(ev[0].detail.as_deref(), Some("Boost 20%"));
    assert_eq!(ev[0].fields["rule"], json!("boost_low"));
    assert_eq!(ev[0].fields["severity"], json!("warn"));
    let j = get(s.port, "/api/alerts").json();
    let r = &j["recent"][0];
    assert_eq!(r["id"], json!(1));
    assert_eq!(r["rule"], json!("boost_low"));
    assert_eq!(r["t"], json!(1_700_000_000.123));
    assert_eq!(r["boot"], json!(boot));
    assert!(r["supersedes"].is_array());
    assert_eq!(j["boot"], json!(boot));
    assert_eq!(j["notifications"], json!("in_app"));
    assert_eq!(j["active"], json!([]), "no live frame");
    let rules = j["rules"].as_array().unwrap();
    let boost = rules
        .iter()
        .find(|x| x["id"] == json!("boost_low"))
        .unwrap();
    for k in [
        "id",
        "kind",
        "enabled",
        "severity",
        "scope",
        "verified",
        "description",
        "message",
        "speech",
    ] {
        assert!(boost.get(k).is_some(), "{k}");
    }
    assert_eq!(boost["kind"], json!("threshold"));
    // `?n=` caps the list.
    hub.push_alerts(&[alert("boost_low", "Boost 10%")]);
    let j = get(s.port, "/api/alerts?n=1").json();
    assert_eq!(j["recent"].as_array().unwrap().len(), 1);
    assert_eq!(j["recent"][0]["id"], json!(2), "newest first");
    // Live only on the stream: a new alert comes as a named toast, then the snapshot.
    let (_, blocks) = sse(s.port, 3, || {
        hub.push_alerts(&[alert("missile_incoming", "Missile inbound")]);
    });
    let named: Vec<&String> = blocks
        .iter()
        .filter(|b| b.starts_with("event: alert\n"))
        .collect();
    assert_eq!(named.len(), 1, "{blocks:?}");
    let toast = data_of(named[0]);
    assert_eq!(toast["kind"], json!("toast"));
    assert_eq!(toast["seq"], json!(3));
    assert_eq!(toast["alert"]["rule"], json!("missile_incoming"));
    assert_eq!(toast["alert"]["boot"], json!(boot));
    assert!(toast.get("play").is_none() && toast.get("target").is_none());
}

/// The pump thread starts late (held here): an alert raised once a stream is open still comes
/// to it as a toast, and one raised before it opened does not (it is in the first snapshot).
#[test]
fn a_late_pump_still_toasts_what_came_after_the_stream_opened() {
    let (go_tx, go) = std::sync::mpsc::channel::<()>();
    let s = Served::starting(|bridge| {
        bridge.hold_next_pump(move || {
            let _ = go.recv();
        })
    });
    s.notifications(Notifications::InApp);
    let hub = s.hub();
    hub.push_alerts(&[alert("boost_low", "Boost 20%")]);
    let (_, blocks) = sse(s.port, 3, || {
        hub.push_alerts(&[alert("missile_warning", "Missile warning")]);
        let _ = go_tx.send(());
    });
    let named: Vec<&String> = blocks
        .iter()
        .filter(|b| b.starts_with("event: alert\n"))
        .collect();
    assert_eq!(named.len(), 1, "{blocks:?}");
    let toast = data_of(named[0]);
    assert_eq!(toast["alert"]["rule"], json!("missile_warning"));
    assert_eq!(toast["seq"], json!(2));
}

#[test]
fn nothing_while_notifications_is_off() {
    let s = Served::new();
    let hub = s.hub();
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&secret_frame());
    // Pushed past the app's own check: the bridge still serves none of it.
    hub.push_alerts(&[alert("boost_low", "Boost 20%")]);
    let j = get(s.port, "/api/alerts").json();
    assert_eq!(j["notifications"], json!("off"));
    assert_eq!(
        (j["recent"].clone(), j["active"].clone()),
        (json!([]), json!([]))
    );
    assert!(!j["rules"].as_array().unwrap().is_empty());
    let (_, blocks) = sse(s.port, 2, || {
        hub.push_alerts(&[alert("missile_incoming", "Missile inbound")]);
    });
    assert!(blocks.iter().all(|b| b.starts_with("data: ")), "{blocks:?}");
}

#[test]
fn the_server_follows_the_switches_and_stops_for_good_at_quit() {
    use crate::contract::telemetry::TelemetryBackend;
    let b = Arc::new(MockBackend::default());
    let bridge = b.telemetry_host().bridge().clone();
    let prefs = |enabled| starorg_core::config::BridgePrefs {
        enabled,
        port: 0,
        allow_triggers: false,
        approved: Vec::new(),
    };
    // No backend attached: nothing starts.
    bridge.sync(Some(0));
    assert_eq!(bridge.status().port, None);
    bridge.attach_backend(Arc::downgrade(&b) as BackendRef);
    // The bridge switch alone: telemetry is off, no channel streams.
    b.tele_set_bridge(prefs(true));
    assert_eq!(bridge.status().port, None);
    b.telemetry_configure(crate::contract::telemetry::TelemetryConfigureRequest {
        target: Some(crate::contract::types::ChannelRef {
            install: "inst-7f3a".into(),
            channel: "PTU".into(),
        }),
        settings: crate::contract::telemetry::TelemetrySettings {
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
    let port = bridge.status().port.expect("both switches on: listening");
    assert_eq!(get(port, "/api/snapshot").status, 200);
    assert_eq!(bridge.status().error, None);
    // The bridge switch off: the port is free again.
    b.tele_set_bridge(prefs(false));
    assert_eq!(bridge.status().port, None);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    b.tele_set_bridge(prefs(true));
    assert!(bridge.status().port.is_some());
    // Quit: stopped, and no sync starts it again.
    b.telemetry_shutdown();
    assert_eq!(bridge.status().port, None);
    b.telemetry_bridge_sync().unwrap();
    bridge.sync(Some(0));
    assert_eq!(bridge.status().port, None);
}

#[test]
fn a_taken_port_is_an_error_and_never_another_port() {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let b = Arc::new(MockBackend::default());
    let bridge = b.telemetry_host().bridge().clone();
    bridge.attach_backend(Arc::downgrade(&b) as BackendRef);
    let changes = bridge.sync(Some(port));
    let st = bridge.status();
    assert_eq!(st.port, None);
    assert!(st.port_in_use, "{st:?}");
    assert!(
        st.error
            .as_deref()
            .is_some_and(|e| e.contains(&port.to_string()) && e.contains("already in use")),
        "{st:?}"
    );
    assert!(
        matches!(changes.as_slice(), [BridgeChange::Failed { error }] if Some(error) == st.error.as_ref()),
        "{changes:?}"
    );
    // Tried again on the next sync, but the same failure is noted once.
    assert_eq!(bridge.sync(Some(port)), vec![]);
    drop(taken);
    assert_eq!(
        bridge.sync(Some(port)),
        vec![BridgeChange::Started { port }],
        "tried again"
    );
    assert_eq!(bridge.status().port, Some(port));
    assert_eq!(bridge.status().error, None);
    assert!(!bridge.status().port_in_use);
    // Kept: nothing to note.
    assert_eq!(bridge.sync(Some(port)), vec![]);
    assert_eq!(bridge.sync(None), vec![BridgeChange::Stopped { port }]);
    assert_eq!(bridge.sync(None), vec![]);
}

#[test]
fn activity_lines_name_only_the_loopback_port() {
    assert_eq!(
        BridgeChange::Started { port: 8765 }.activity_line(),
        "Telemetry bridge: listening on 127.0.0.1:8765"
    );
    assert_eq!(
        BridgeChange::Stopped { port: 8766 }.activity_line(),
        "Telemetry bridge: stopped (127.0.0.1:8766)"
    );
    let failed = BridgeChange::Failed {
        error: "Port 8765 is already in use by another program, so the bridge is off.".into(),
    }
    .activity_line();
    assert!(failed.starts_with("Telemetry bridge: not started: Port 8765"));
}

#[test]
fn frame_fields_served_as_the_game_sends_them_are_pinned() {
    // Synthetic values only. Decision 5 masks the balance and the player name; these are
    // served as sent, and the docs say so. A change here must change the docs too.
    let s = Served::new();
    let hub = s.hub();
    let mut f = secret_frame();
    f["vehicle"]["state"]["name"] = json!("TEST_Ship_100000000001");
    f["actor"]["state"]["seat_name"] = json!("TEST_Seat_100000000002");
    f["actor"]["state"]["tracked_contract"] =
        json!({"details": {"contract_id": "c-test-1", "title": "Test mission"}});
    f["game"]["debug"] = json!({"shard_id": "test_shard_0", "shard_name": "TEST-SHARD"});
    f["header"] = json!({"game_time_unix_ms": 1_700_000_000_000_i64});
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&f);
    let snap = get(s.port, "/api/snapshot").json();
    let served = &snap["frame"];
    for p in FRAME_SERVED_AS_SENT {
        assert_eq!(served.pointer(p), f.pointer(p), "{p}");
        assert!(served.pointer(p).is_some(), "{p}");
    }
    for k in MASKED {
        assert!(served["actor"]["state"].get(k).is_none(), "{k}");
    }
}

#[test]
fn alert_events_leave_the_snapshot_while_notifications_is_off() {
    let s = Served::new();
    let hub = s.hub();
    hub.begin("mock", status::STREAMING);
    hub.push_frame(&secret_frame());
    s.notifications(Notifications::InApp);
    hub.push_alerts(&[alert("boost_low", "Boost 20%")]);
    let kinds = |port| -> Vec<String> {
        get(port, "/api/snapshot").json()["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["type"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    assert!(kinds(s.port).iter().any(|k| k == "ALERT"));
    s.notifications(Notifications::Off);
    until("ALERT events gone", || {
        kinds(s.port).iter().all(|k| k != "ALERT")
    });
    // Kept in the hub: back once Notifications is on again.
    s.notifications(Notifications::InApp);
    until("ALERT events back", || {
        kinds(s.port).iter().any(|k| k == "ALERT")
    });
}

#[test]
fn an_empty_action_list_is_kept_for_a_few_seconds() {
    let s = Served::new();
    // No stream: the game lists nothing.
    let a = get(s.port, "/api/actions").json();
    assert_eq!(a["actions"], json!([]));
    // The synthetic stream starts and would list some, but the empty answer is still kept,
    // so a page hitting the route cannot make the app ask the game on every request.
    let host = s.b.telemetry_host().clone();
    host.start_mock(
        crate::contract::types::ChannelRef {
            install: "inst-test".into(),
            channel: "PTU".into(),
        },
        Arc::new(|_| {}),
    );
    let a = get(s.port, "/api/actions").json();
    assert_eq!(a["actions"], json!([]), "kept");
    host.stop();
}

#[test]
fn a_hand_edited_port_settings_would_refuse_shows_as_failed() {
    use crate::contract::telemetry::TelemetryBackend;
    let b = Arc::new(MockBackend::default());
    let bridge = b.telemetry_host().bridge().clone();
    bridge.attach_backend(Arc::downgrade(&b) as BackendRef);
    b.telemetry_configure(crate::contract::telemetry::TelemetryConfigureRequest {
        target: Some(crate::contract::types::ChannelRef {
            install: "inst-7f3a".into(),
            channel: "PTU".into(),
        }),
        settings: crate::contract::telemetry::TelemetrySettings {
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
    for (port, says) in [(80, "1024"), (2942, "Live telemetry gives the game")] {
        b.tele_set_bridge(starorg_core::config::BridgePrefs {
            enabled: true,
            port,
            allow_triggers: false,
            approved: Vec::new(),
        });
        let st = bridge.status();
        assert_eq!(st.port, None, "{port}");
        assert!(!st.port_in_use);
        assert!(
            st.error.as_deref().is_some_and(|e| e.contains(says)),
            "{port}: {st:?}"
        );
        assert!(
            b.telemetry_host().background().is_none(),
            "no stream for it"
        );
    }
    // The bridge switch off: no error left.
    b.tele_set_bridge(starorg_core::config::BridgePrefs::default());
    assert_eq!(bridge.status().error, None);
    assert_eq!(
        crate::contract::telemetry::bridge_port_problem(8765, 2942),
        None
    );
}

#[test]
fn status_does_not_wait_while_the_server_stops() {
    let s = Served::new();
    // An idle connection keeps the stop waiting (up to 2 s).
    let _idle = connect(s.port);
    let bridge = s.b.telemetry_host().bridge().clone();
    // Counted by the server (accepted by its thread), not only by the system: a stop before
    // that has nothing to wait for.
    until("the idle connection is open", || {
        bridge.open_connections() == 1
    });
    let b2 = bridge.clone();
    let stopping = std::thread::spawn(move || {
        let t = Instant::now();
        b2.sync(None);
        t.elapsed()
    });
    std::thread::sleep(Duration::from_millis(200));
    let t = Instant::now();
    let st = bridge.status();
    assert!(
        t.elapsed() < Duration::from_millis(300),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(st.port, None);
    let took = stopping.join().unwrap();
    assert!(
        took >= Duration::from_millis(500),
        "the stop did wait: {took:?}"
    );
}

#[test]
fn mask_frame_removes_only_the_two_fields() {
    let mut f = secret_frame();
    mask_frame(&mut f);
    let st = f["actor"]["state"].as_object().unwrap();
    assert!(!st.contains_key("uec_balance") && !st.contains_key("player_name"));
    assert_eq!(st["crew_role"], json!("ACTOR_CREW_ROLE_PILOT"));
    let mut none = json!({"vehicle": {}});
    mask_frame(&mut none);
    assert_eq!(none, json!({"vehicle": {}}));
}

// ---- D7: key presses (POST /api/trigger) -------------------------------------------------

/// A `POST /api/trigger` with raw headers (after `Host`) and body.
fn post_raw(port: u16, headers: &str, body: &[u8]) -> Answer {
    let mut c = connect(port);
    let mut raw = format!(
        "POST /api/trigger HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{headers}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    c.write_all(&raw).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let text = String::from_utf8(out).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").expect("a full answer");
    Answer {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.to_owned(),
        body: body.to_owned(),
    }
}

fn press(port: u16, body: &Value) -> Answer {
    post_raw(
        port,
        "Content-Type: application/json\r\n",
        body.to_string().as_bytes(),
    )
}

/// `(http, status)` of an answer, checking its `{status, message}` shape.
fn verdict(a: &Answer) -> (u16, String) {
    let j = a.json();
    assert!(j["message"].is_string(), "{}", a.body);
    (a.status, j["status"].as_str().unwrap().to_owned())
}

/// The mock backend with Live telemetry on (its synthetic stream running for the bridge),
/// "Allow game actions" as given, and the bridge on with key presses and approvals as given.
/// Returns the port the bridge listens on.
fn keys(s: &Served, game_actions: bool, allow: bool, approved: &[&str]) -> u16 {
    s.b.telemetry_configure(crate::contract::telemetry::TelemetryConfigureRequest {
        target: Some(crate::contract::types::ChannelRef {
            install: "inst-7f3a".into(),
            channel: "PTU".into(),
        }),
        settings: crate::contract::telemetry::TelemetrySettings {
            enabled: true,
            port: 2942,
            triggers: game_actions,
            record: false,
            gamelog: false,
            people: false,
            sessions: false,
            missions: false,
        },
        replace_other: false,
    })
    .unwrap();
    s.b.tele_set_bridge(starorg_core::config::BridgePrefs {
        enabled: true,
        port: 0,
        allow_triggers: allow,
        approved: approved.iter().map(|a| (*a).to_owned()).collect(),
    });
    let host = s.b.telemetry_host();
    until("the bridge's stream", || host.target().is_some());
    host.bridge().status().port.expect("listening")
}

/// The Activity lines the key press requests wrote, oldest first.
fn press_lines(s: &Served) -> Vec<String> {
    use crate::contract::Backend;
    let mut v: Vec<String> =
        s.b.activity(500)
            .unwrap()
            .into_iter()
            .map(|e| e.message)
            .filter(|m| m.starts_with("Telemetry bridge: key press"))
            .collect();
    v.reverse();
    v
}

#[test]
fn trigger_full_ladder() {
    let s = Served::new();
    let port = keys(&s, true, true, &["v_self_destruct"]);
    let ok = json!({"action_name": "v_lights"});
    // The Host/Origin guard, before anything else.
    let a = {
        let mut c = connect(port);
        let body = ok.to_string();
        write!(
            c,
            "POST /api/trigger HTTP/1.1\r\nHost: rebind.example:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        let _ = c.read_to_string(&mut out);
        out
    };
    assert!(a.starts_with("HTTP/1.1 403"), "not refused with 403");
    assert!(
        a.contains("\"FORBIDDEN\""),
        "no FORBIDDEN code in the answer"
    );
    let a = post_raw(
        port,
        &format!("Content-Type: application/json\r\nOrigin: http://evil.example:{port}\r\n"),
        ok.to_string().as_bytes(),
    );
    assert_eq!(verdict(&a), (403, "FORBIDDEN".into()));
    // Media type, then size.
    let a = post_raw(
        port,
        "Content-Type: text/plain\r\n",
        ok.to_string().as_bytes(),
    );
    assert_eq!(verdict(&a), (415, "UNSUPPORTED_MEDIA_TYPE".into()));
    let big = format!(
        r#"{{"action_name":"v_lights","pad":"{}"}}"#,
        "x".repeat(2000)
    );
    let a = press_bytes(port, big.as_bytes());
    assert_eq!(verdict(&a), (413, "PAYLOAD_TOO_LARGE".into()));
    // Body, name, hold.
    for bad in [&b"not json"[..], b"[1,2]", b"\"v_lights\""] {
        assert_eq!(
            verdict(&press_bytes(port, bad)),
            (400, "BAD_REQUEST".into())
        );
    }
    for body in [
        json!({}),
        json!({"action_name": "V-Lights"}),
        json!({"action_name": ""}),
        json!({"action_name": "x".repeat(65)}),
        json!({"action_name": 7}),
        json!({"action_name": "v_invoke_ping", "hold_ms": 0}),
        json!({"action_name": "v_invoke_ping", "hold_ms": 10001}),
        json!({"action_name": "v_invoke_ping", "hold_ms": true}),
        json!({"action_name": "v_invoke_ping", "hold_ms": 1.5}),
        json!({"action_name": "v_invoke_ping", "hold_ms": "500"}),
    ] {
        assert_eq!(
            verdict(&press(port, &body)),
            (400, "BAD_REQUEST".into()),
            "{body}"
        );
    }
    // Dangerous: not approved, approved without the client's confirm.
    let a = press(port, &json!({"action_name": "v_eject", "confirm": true}));
    assert_eq!(verdict(&a), (409, "CONFIRM_REQUIRED".into()));
    assert!(a.json()["message"].as_str().unwrap().contains("approve"));
    let a = press(port, &json!({"action_name": "v_self_destruct"}));
    assert_eq!(verdict(&a), (409, "CONFIRM_REQUIRED".into()));
    let a = press(
        port,
        &json!({"action_name": "v_self_destruct", "confirm": "yes"}),
    );
    assert_eq!(verdict(&a), (409, "CONFIRM_REQUIRED".into()), "only true");
    // The gate: not listed, not holdable, then the press, then the debounce.
    let a = press(port, &json!({"action_name": "v_not_a_real_action"}));
    assert_eq!(
        verdict(&a),
        (200, "TRIGGER_GAME_ACTION_STATUS_UNKNOWN_ACTION".into())
    );
    let a = press(port, &json!({"action_name": "v_lights", "hold_ms": 500}));
    assert_eq!(
        verdict(&a),
        (200, "TRIGGER_GAME_ACTION_STATUS_HOLD_NOT_ALLOWED".into())
    );
    let a = press(port, &ok);
    assert_eq!(verdict(&a), (200, "TRIGGER_GAME_ACTION_STATUS_OK".into()));
    assert!(
        a.json()["message"].as_str().unwrap().starts_with("mock:"),
        "the synthetic stream answered, not a game"
    );
    let a = press(port, &ok);
    assert_eq!(verdict(&a), (429, "RATE_LIMITED".into()));
    assert_eq!(a.json()["message"], json!("bridge debounce"));
    let a = press(
        port,
        &json!({"action_name": "v_invoke_ping", "hold_ms": 1500, "confirm": false}),
    );
    assert_eq!(verdict(&a), (200, "TRIGGER_GAME_ACTION_STATUS_OK".into()));
    // An approved dangerous action with the client's confirm goes through.
    let a = press(
        port,
        &json!({"action_name": "v_self_destruct", "confirm": true}),
    );
    assert_eq!(verdict(&a), (200, "TRIGGER_GAME_ACTION_STATUS_OK".into()));
    // A GET is not a press.
    assert_eq!(get(port, "/api/trigger").status, 405);

    // One Activity line per accepted press (200); the first refusal has its own line, the
    // other 20 within the window are counted. Nothing the client sent but a valid action
    // name.
    let lines = press_lines(&s);
    assert_eq!(
        lines,
        [
            "Telemetry bridge: key press ?: FORBIDDEN (403)",
            "Telemetry bridge: key press v_not_a_real_action: UNKNOWN_ACTION (200)",
            "Telemetry bridge: key press v_lights (hold 500 ms): HOLD_NOT_ALLOWED (200)",
            "Telemetry bridge: key press v_lights: OK (200)",
            "Telemetry bridge: key press v_invoke_ping (hold 1500 ms): OK (200)",
            "Telemetry bridge: key press v_self_destruct: OK (200)",
        ]
    );
    for l in &lines {
        for bad in ["rebind", "evil", "V-Lights", "xxxx", "\"", "mock:"] {
            assert!(!l.contains(bad), "{l}");
        }
    }
    // The count goes out as one line when the server stops (or the window ends).
    s.b.telemetry_host().bridge().sync(None);
    assert_eq!(summary_lines(&s), [refused_summary(20)]);
}

/// The refused-presses summary lines in Activity, oldest first.
fn summary_lines(s: &Served) -> Vec<String> {
    use crate::contract::Backend;
    let mut v: Vec<String> =
        s.b.activity(500)
            .unwrap()
            .into_iter()
            .map(|e| e.message)
            .filter(|m| m.contains("more key press"))
            .collect();
    v.reverse();
    v
}

#[test]
fn a_flood_of_refused_presses_is_one_line_and_one_count() {
    let s = Served::new();
    let port = keys(&s, true, true, &[]);
    // What a web page can send: a no-cors POST with its own Origin, refused by the guard.
    for _ in 0..40 {
        let a = post_raw(
            port,
            "Content-Type: application/json\r\nOrigin: http://page.example\r\n",
            b"{}",
        );
        assert_eq!(a.status, 403);
    }
    assert_eq!(
        press_lines(&s),
        ["Telemetry bridge: key press ?: FORBIDDEN (403)"]
    );
    // An accepted press still gets its own line inside the window.
    let a = press(port, &json!({"action_name": "v_lights"}));
    assert_eq!(verdict(&a), (200, "TRIGGER_GAME_ACTION_STATUS_OK".into()));
    assert_eq!(press_lines(&s).len(), 2);
    s.b.telemetry_host().bridge().sync(None);
    assert_eq!(summary_lines(&s), [refused_summary(39)]);
}

#[test]
fn refused_lines_count_within_the_window_and_summarise_once_per_window() {
    let t0 = Instant::now();
    let mut r = RefusedLines::default();
    assert_eq!(r.flush(t0, false), None, "nothing yet");
    assert!(r.note(t0), "the first is written");
    assert!(!r.note(t0 + Duration::from_secs(1)));
    assert!(!r.note(t0 + Duration::from_secs(9)));
    assert_eq!(
        r.flush(t0 + Duration::from_secs(5), false),
        None,
        "window open"
    );
    let end = t0 + REFUSED_WINDOW;
    assert_eq!(r.flush(end, false), Some(refused_summary(2)));
    // A flood that goes on: counted again, one summary per window.
    assert!(!r.note(end + Duration::from_secs(1)));
    assert_eq!(r.flush(end + Duration::from_secs(2), false), None);
    let end2 = end + REFUSED_WINDOW;
    assert_eq!(r.flush(end2, false), Some(refused_summary(1)));
    // A quiet window closes it: the next refusal is written again.
    assert_eq!(r.flush(end2 + REFUSED_WINDOW, false), None);
    assert!(r.note(end2 + REFUSED_WINDOW + Duration::from_secs(1)));
    // Forced (the server stops): out at once.
    assert!(!r.note(end2 + REFUSED_WINDOW + Duration::from_secs(2)));
    assert_eq!(
        r.flush(end2 + REFUSED_WINDOW + Duration::from_secs(3), true),
        Some(refused_summary(1))
    );
    assert_eq!(
        refused_summary(1),
        "Telemetry bridge: 1 more key press refused (counted, not listed one by one, within 10 s)"
    );
}

fn press_bytes(port: u16, body: &[u8]) -> Answer {
    post_raw(port, "Content-Type: application/json\r\n", body)
}

#[test]
fn trigger_refused_while_either_switch_is_off() {
    let ok = json!({"action_name": "v_lights"});
    // Key presses from the bridge off (the default), game actions on.
    let s = Served::new();
    let port = keys(&s, true, false, &[]);
    let a = press(port, &ok);
    assert_eq!(verdict(&a), (403, "FORBIDDEN".into()));
    assert!(a.json()["message"].as_str().unwrap().contains("Settings"));
    // Even an approved, confirmed dangerous action.
    drop(s);
    let s = Served::new();
    let port = keys(&s, true, false, &["v_self_destruct"]);
    let a = press(
        port,
        &json!({"action_name": "v_self_destruct", "confirm": true}),
    );
    assert_eq!(verdict(&a), (403, "FORBIDDEN".into()));
    drop(s);
    // Allowed on the bridge, but "Allow game actions" off: the gate refuses.
    let s = Served::new();
    let port = keys(&s, false, true, &[]);
    let a = press(port, &ok);
    assert_eq!(verdict(&a), (403, "FORBIDDEN".into()));
    assert!(
        a.json()["message"]
            .as_str()
            .unwrap()
            .contains("game actions")
    );
    assert_eq!(
        press_lines(&s),
        ["Telemetry bridge: key press v_lights: FORBIDDEN (403)"]
    );
}

#[test]
fn trigger_without_a_stream_never_reaches_a_game() {
    // A replay, or no stream at all: there is no game to send to.
    let s = Served::new();
    let port = keys(&s, true, true, &[]);
    s.b.telemetry_host().stop();
    let a = press(port, &json!({"action_name": "v_lights"}));
    assert_eq!(verdict(&a), (502, "BRIDGE_ERROR".into()));
    assert!(
        a.json()["message"]
            .as_str()
            .unwrap()
            .contains("not running")
    );
}

#[test]
fn gate_refusals_map_to_the_sources_statuses() {
    use crate::contract::telemetry::TelemetryRefusal;
    use starorg_telemetry::trigger::Refusal;
    let cases = [
        (Refusal::Disabled, 403, "FORBIDDEN"),
        (
            Refusal::NotListed,
            200,
            "TRIGGER_GAME_ACTION_STATUS_UNKNOWN_ACTION",
        ),
        (
            Refusal::HoldNotAllowed,
            200,
            "TRIGGER_GAME_ACTION_STATUS_HOLD_NOT_ALLOWED",
        ),
        (Refusal::NeedsConfirm, 409, "CONFIRM_REQUIRED"),
        (Refusal::InFlight, 429, "RATE_LIMITED"),
        (Refusal::Debounced, 429, "RATE_LIMITED"),
        (Refusal::InvalidName, 400, "BAD_REQUEST"),
        (Refusal::InvalidHold, 400, "BAD_REQUEST"),
    ];
    for (r, http, status) in cases {
        let t = TelemetryRefusal::of(&r);
        let (h, st, _) = gate_refusal(&t);
        assert_eq!((h, st.as_str()), (http, status), "{r:?}");
    }
    let t = TelemetryRefusal::of(&Refusal::InFlight);
    assert_eq!(gate_refusal(&t).2, "bridge: previous call still pending");
}

#[test]
fn trigger_activity_line_names_only_a_valid_action() {
    assert_eq!(
        trigger_line(Some("v_lights"), None, "TRIGGER_GAME_ACTION_STATUS_OK", 200),
        "Telemetry bridge: key press v_lights: OK (200)"
    );
    assert_eq!(
        trigger_line(Some("Bad Name <x>"), Some(5), "BAD_REQUEST", 400),
        "Telemetry bridge: key press ? (hold 5 ms): BAD_REQUEST (400)"
    );
}

#[test]
fn root_page_is_static_and_lists_routes() {
    let s = Served::new();
    let a = get(s.port, "/");
    assert_eq!(a.status, 200);
    assert_eq!(
        a.header("content-type").as_deref(),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        a.header("content-security-policy").as_deref(),
        Some(starorg_bridge::HTML_CSP)
    );
    assert_eq!(a.header("x-frame-options").as_deref(), Some("DENY"));
    assert_eq!(a.body, ROOT_PAGE);
    for bad in [
        "<script", "<style", "style=", "<img", "<iframe", "<form", "<link",
    ] {
        assert!(!ROOT_PAGE.contains(bad), "{bad}");
    }
    // No inline event handler (onclick=, onload=, ...).
    assert!(
        !ROOT_PAGE
            .split_whitespace()
            .any(|w| w.starts_with("on") && w.contains('=')),
        "an inline handler"
    );
    // Every route the router serves is named on the page (and nothing about the port).
    let weak: BackendRef = Arc::downgrade(&s.b) as _;
    let ctx = Arc::new(Ctx::new(s.hub(), weak));
    let listed = routes(&ctx).routes();
    assert!(listed.len() > 10);
    for (method, path) in &listed {
        if path == "/" {
            continue;
        }
        assert!(
            ROOT_PAGE.contains(path.as_str()),
            "{method} {path} missing from the page"
        );
    }
    assert!(!ROOT_PAGE.contains(&s.port.to_string()));
    // No data: the same bytes after a frame with personal values arrives.
    s.hub().push_frame(&secret_frame());
    assert_eq!(get(s.port, "/").body, ROOT_PAGE);
    // A query string changes nothing; other methods and other files are not served.
    assert_eq!(get(s.port, "/?x=1").status, 200);
    assert_eq!(request(s.port, "POST", "/", "").status, 405);
    assert_eq!(get(s.port, "/favicon.ico").status, 404);
    assert_eq!(get(s.port, "/index.html").status, 404);
    // A cross-site page cannot load it.
    let x = request(s.port, "GET", "/", "Sec-Fetch-Site: cross-site\r\n");
    assert_eq!(x.status, 403);
}

/// The server parts of a panel (`contract::server_values`) add nothing to what the bridge sends: no
/// route and no event has them, and the shard is named where it was before: in the session, which
/// `/api/session`, `/api/snapshot` and `/events` carry.
#[test]
fn no_route_has_the_server_parts_of_a_panel() {
    let s = Served::new();
    let host = s.b.telemetry_host();
    let _log = crate::contract::server_values::test_on_server(host, "mock_mark9z_1_777");
    assert!(
        json!(s.b.telemetry_signals().unwrap())
            .to_string()
            .contains("MARK9Z")
    );
    until("the log at the bridge", || {
        get(s.port, "/api/session").body.contains("MARK9Z")
    });
    let mut texts: Vec<(String, String)> = SERVED
        .iter()
        .filter(|p| **p != "/events")
        .map(|p| ((*p).to_owned(), get(s.port, p).body))
        .collect();
    let (_, blocks) = sse(s.port, 1, || {});
    texts.extend(blocks.into_iter().map(|b| ("/events".to_owned(), b)));
    for (path, text) in texts {
        for never in ["\"pc.", "server_values", "identity."] {
            assert!(!text.contains(never), "{path} carries {never}");
        }
        assert_eq!(
            text.contains("MARK9Z"),
            ["/api/session", "/api/snapshot", "/events"].contains(&path.as_str()),
            "{path}"
        );
    }
    host.stop();
}
