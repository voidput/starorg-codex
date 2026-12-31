//! Overlay designs over a loopback server: what a page of `/d/<slot>` gets as values, rules, page
//! logic, sample data and the saved design change. Synthetic values only.

use super::super::{BackendRef, OverlayHost};
use crate::contract::cockpit::{CockpitBackend, CockpitDoc, CockpitLayoutsSave};
use crate::contract::mock::MockBackend;
use crate::contract::telemetry::TelemetryBackend;
use crate::lan::assets::MemoryAssets;
use crate::telemetry_hub::BridgeHub;
use serde_json::{Value as Json, json};
use starorg_signals::{Batch, SignalId, Source, Value};
use starorg_telemetry::alerts::{Alert, Notifications, Severity};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Rig {
    b: Arc<MockBackend>,
    h: OverlayHost,
    hub: BridgeHub,
    port: u16,
    rev: u64,
}

fn id(s: &str) -> SignalId {
    SignalId::of(s).unwrap()
}

fn assets() -> Arc<MemoryAssets> {
    let f = |p: &str, b: &str| (p.to_owned(), b.as_bytes().to_vec(), "x".to_owned());
    Arc::new(MemoryAssets(vec![
        f(
            crate::served_assets::MANIFEST,
            r#"{"overlay.html": {"file": "assets/o.js", "imports": ["_s.js"]}, "design-overlay.html": {"file": "assets/d.js", "imports": ["_s.js"]}, "_s.js": {"file": "assets/s.js"}}"#,
        ),
        f("overlay.html", "<!doctype html><title>o</title>"),
        f("design-overlay.html", "<!doctype html><title>d</title>"),
        f("assets/o.js", "o"),
        f("assets/d.js", "d"),
        f("assets/s.js", "s"),
    ]))
}

/// Two pages: flight (speed, G while fast, the alerts) and on foot (CrimeStat); page logic at once.
fn design(more: &Json) -> Json {
    let mut v = json!({
        "kind": "overlay", "name": "Stream", "w": 1920, "h": 1080, "look": "ops",
        "pages": [
            {"id": "fly", "parts": [
                {"id": "speed", "panel": "p-1", "x": 0, "y": 0, "w": 0.2, "h": 0.2},
                {"id": "fast", "panel": "p-2", "x": 0.3, "y": 0, "w": 0.2, "h": 0.2, "show": {"signal": "ship.speed", "above": 100}},
                {"id": "cards", "alerts": true, "x": 0.7, "y": 0, "w": 0.3, "h": 0.3}
            ]},
            {"id": "foot", "parts": [{"id": "law", "panel": "p-3", "x": 0, "y": 0, "w": 0.2, "h": 0.2}]}
        ],
        "logic": {"rules": [{"when": {"signal": "game.on_foot", "is": true}, "page": "foot"}], "wait_ms": 0}
    });
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn rig(more: &Json) -> Rig {
    let b = Arc::new(MockBackend::default());
    b.telemetry_host()
        .signal_feed()
        .begin(1, Source::Mock, None, 1_795_000_000_000);
    let hub = BridgeHub::default();
    hub.begin("grpc 127.0.0.1:1", crate::telemetry_hub::status::STARTING);
    hub.push_frame(&json!({}));
    let h = OverlayHost::with_availability(hub.clone(), true);
    h.set_assets(assets());
    h.attach_backend(Arc::downgrade(&b) as BackendRef);
    h.sync(Some(0));
    let port = h.port().unwrap();
    let mut r = Rig {
        b,
        h,
        hub,
        port,
        rev: 0,
    };
    r.save(Some(design(more)));
    r
}

impl Rig {
    fn save(&mut self, design: Option<Json>) {
        let mut doc = CockpitDoc::empty();
        for (k, signal) in [
            ("p-1", "ship.speed"),
            ("p-2", "ship.g"),
            ("p-3", "game.crime_stat"),
        ] {
            doc.panels.insert(k.into(), json!({"format": "starorg-codex-panel", "version": 1, "name": k, "size": {"default": [8, 6]}, "elements": [
                {"kind": "readout", "at": [0, 0, 12, 12], "signal": signal},
                {"kind": "readout", "at": [12, 0, 12, 12], "signal": "identity.balance"},
                {"kind": "button", "at": [0, 12, 12, 12], "action": "v_self_destruct", "state": "control.lights"}
            ]}));
        }
        if let Some(d) = design {
            doc.overlay_designs.insert("overlay-1".into(), d);
        }
        self.b
            .cockpit_layouts_save(CockpitLayoutsSave {
                doc,
                base_rev: self.rev,
            })
            .unwrap();
        self.rev += 1;
    }

    fn set(&self, speed: f64, foot: bool) {
        let mut batch = Batch::new();
        batch
            .set(id("ship.speed"), Value::Number(speed))
            .set(id("ship.g"), Value::Number(1.5))
            .set(id("game.on_foot"), Value::Bool(foot))
            .set(id("identity.balance"), Value::Number(987_654_321.0))
            .set(id("game.crime_stat"), Value::Count(47));
        self.b.telemetry_host().signal_feed().frame(
            1,
            Arc::new(json!({})),
            |_| {},
            batch,
            None,
            1_795_000_000_000,
        );
    }

    fn get(&self, method: &str, path: &str) -> (u16, String) {
        let mut c = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            c,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\n\r\n",
            self.port
        )
        .unwrap();
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        let s = String::from_utf8_lossy(&out).into_owned();
        (s.split(' ').nth(1).unwrap().parse().unwrap(), s)
    }

    fn open(&self) -> Page {
        let mut c = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        c.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        write!(
            c,
            "GET /d/overlay-1/events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            self.port
        )
        .unwrap();
        Page {
            c,
            raw: String::new(),
            taken: 0,
            next: VecDeque::new(),
        }
    }
}

struct Page {
    c: TcpStream,
    raw: String,
    taken: usize,
    /// Events read but not looked at yet: several come in one read.
    next: VecDeque<(String, Json)>,
}

impl Page {
    fn wait(&mut self, name: &str, what: &str, ok: impl Fn(&Json) -> bool) -> Json {
        let until = Instant::now() + Duration::from_secs(6);
        loop {
            while let Some((n, v)) = self.next.pop_front() {
                if n == name && ok(&v) {
                    return v;
                }
            }
            let more = self.events();
            self.next.extend(more);
            assert!(
                Instant::now() < until,
                "timed out: {name}, {what}: {}",
                self.raw
            );
        }
    }

    fn during(&mut self, d: Duration) -> Vec<(String, Json)> {
        let until = Instant::now() + d;
        let mut out: Vec<_> = self.next.drain(..).collect();
        while Instant::now() < until {
            out.extend(self.events());
        }
        out
    }

    fn events(&mut self) -> Vec<(String, Json)> {
        let mut buf = [0u8; 65536];
        if let Ok(n) = self.c.read(&mut buf) {
            self.raw.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        let text = self.raw[self.taken..].to_owned();
        let Some(end) = text.rfind("\n\n") else {
            return Vec::new();
        };
        self.taken += end + 2;
        text[..end]
            .split("\n\n")
            .filter_map(|b| {
                let field = |k: &str| b.lines().find_map(|l| l.strip_prefix(k));
                Some((
                    field("event: ")?.to_owned(),
                    serde_json::from_str(field("data: ")?).unwrap(),
                ))
            })
            .collect()
    }
}

#[test]
fn the_page_and_its_files_answer_only_for_a_saved_design() {
    let r = rig(&json!({}));
    assert_eq!(r.get("GET", "/d/overlay-1").0, 200);
    assert_eq!(r.get("GET", "/d/overlay-1/probe").0, 204);
    assert_eq!(r.get("GET", "/assets/d.js").0, 200);
    assert_eq!(r.get("GET", "/assets/s.js").0, 200);
    for p in [
        "/d/overlay-2",
        "/d/overlay-2/events",
        "/d/overlay-9",
        "/d/",
        "/d/../o/full",
    ] {
        assert_eq!(r.get("GET", p).0, 404, "{p}");
    }
    assert_ne!(r.get("POST", "/d/overlay-1").0, 200);
    r.h.shutdown();
}

#[test]
fn a_page_gets_the_parts_that_show_and_only_their_values() {
    let r = rig(&json!({}));
    r.set(50.0, false);
    let mut p = r.open();
    let hello = p.wait("hello", "hello", |_| true);
    assert_eq!(hello["design"]["w"], 1920);
    let v = p.wait("view", "slow", |v| v["values"]["ship.speed"] == json!(50.0));
    assert_eq!(v["parts"], json!(["speed", "cards"]));
    assert_eq!(v["page"], "fly");
    assert_eq!(v["link"], "streaming");
    assert!(v["values"].get("ship.g").is_none(), "{v}");
    r.set(200.0, false);
    let v = p.wait("view", "fast", |v| {
        v["parts"] == json!(["speed", "fast", "cards"])
    });
    assert_eq!(v["values"]["ship.g"], json!(1.5), "with the part: {v}");
    r.set(201.0, false);
    p.wait("values", "only values", |v| {
        v["values"]["ship.speed"] == json!(201.0)
    });
    // On foot: the other page, CrimeStat kept back.
    r.set(0.0, true);
    let v = p.wait("view", "on foot", |v| v["page"] == "foot");
    assert_eq!(v["parts"], json!(["law"]));
    assert!(v["values"].get("ship.speed").is_none(), "{v}");
    p.during(Duration::from_millis(600));
    for never in [
        "987654321",
        "v_self_destruct",
        "\"action\"",
        "\"game.crime_stat\":",
        "game.on_foot",
        "\"show\"",
        "\"logic\"",
    ] {
        assert!(!p.raw.contains(never), "{never}: {}", p.raw);
    }
    r.h.shutdown();
}

#[test]
fn a_changed_design_reaches_an_open_page_and_a_removed_one_closes_it() {
    let mut r = rig(&json!({}));
    r.set(50.0, true);
    let mut p = r.open();
    p.wait("view", "first", |v| v["page"] == "foot");
    r.save(Some(design(&json!({"crime_stat": true, "h": 1440}))));
    p.wait("config", "the new size", |v| v["h"] == 1440);
    p.wait("view", "CrimeStat with its switch on", |v| {
        v["values"]["game.crime_stat"] == json!(47)
    });
    r.save(None);
    let until = Instant::now() + Duration::from_secs(6);
    while r.h.open_streams() > 0 {
        assert!(Instant::now() < until, "the page stays open");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.h.held_pages(), 0);
    assert_eq!(r.get("GET", "/d/overlay-1").0, 404);
    r.h.shutdown();
}

#[test]
fn alert_cards_come_with_a_sound_only_where_it_is_on_and_only_while_the_part_shows() {
    let mut r = rig(&json!({"sound": true}));
    r.set(50.0, false);
    let mut p = r.open();
    p.wait("view", "first", |v| v["page"] == "fly");
    assert_eq!(r.h.alert_pages(), 1);
    r.h.test_alert(Some("overlay-1"), None);
    let a = p.wait("alert", "a card", |_| true);
    assert_eq!(a["rule"], "hull_critical");
    assert_eq!(a["sound"]["fallback_tone"], "critical");
    // A CrimeStat alert keeps back with its switch off; so does one for another overlay.
    r.h.test_alert(None, Some("crimestat_high"));
    r.h.test_alert(Some("overlay-2"), None);
    r.h.test_alert(Some("alerts"), None);
    let got = p.during(Duration::from_millis(900));
    assert!(!got.iter().any(|(n, _)| n == "alert"), "{got:?}");
    r.save(Some(design(&json!({"sound": false}))));
    p.wait("config", "sound off", |v| v["sound"] == false);
    r.h.test_alert(None, None);
    let a = p.wait("alert", "a silent card", |_| true);
    assert!(a.get("sound").is_none(), "{a}");
    // On foot the page has no alerts part.
    r.set(0.0, true);
    p.wait("view", "on foot", |v| v["page"] == "foot");
    r.h.test_alert(None, None);
    let got = p.during(Duration::from_millis(900));
    assert!(!got.iter().any(|(n, _)| n == "alert"), "{got:?}");
    r.h.shutdown();
}

/// Real alerts (not test ones, which skip these checks): only while Notifications is on, only
/// those raised after the page opened, none while Sample data is on and none of them later.
#[test]
fn a_real_alert_reaches_a_page_once_and_only_while_it_may() {
    let r = rig(&json!({}));
    let raise = |rule: &str| {
        r.hub.push_alerts(&[Alert {
            rule: rule.into(),
            severity: Severity::Critical,
            text: "x".into(),
            speech: None,
            sound: None,
            value: Some(0.2),
            at_ms: 1,
            test: false,
            plan: None,
            pc_sound: false,
            stream_plan: None,
            sound_only: false,
            local_only: false,
        }]);
    };
    let cards = |got: Vec<(String, Json)>| -> Vec<String> {
        got.into_iter()
            .filter(|(n, _)| n == "alert")
            .map(|(_, v)| v["rule"].as_str().unwrap().to_owned())
            .collect()
    };
    let round = Duration::from_millis(900);
    r.b.tele().alerts.notifications = Notifications::InApp;
    r.set(50.0, false);
    raise("quantum_low");
    let mut p = r.open();
    p.wait("view", "first", |v| v["page"] == "fly");
    assert!(cards(p.during(round)).is_empty(), "raised before the page");
    raise("hull_critical");
    assert_eq!(cards(p.during(round)), ["hull_critical"]);
    r.b.tele().alerts.notifications = Notifications::Off;
    raise("shields_low");
    assert!(cards(p.during(round)).is_empty(), "notifications off");
    r.b.tele().alerts.notifications = Notifications::InApp;
    r.h.set_sample(true);
    p.wait("view", "sample", |v| v["link"] == "sample");
    raise("hydrogen_low");
    assert!(cards(p.during(round)).is_empty(), "sample data");
    r.h.set_sample(false);
    p.wait("view", "real again", |v| v["link"] != "sample");
    assert!(cards(p.during(round)).is_empty(), "no late burst");
    r.h.shutdown();
}

#[test]
fn sample_data_replaces_every_real_value_and_steers_the_rules() {
    let r = rig(&json!({"logic": null}));
    r.set(987_654.0, false);
    let mut p = r.open();
    p.wait("view", "real", |v| {
        v["values"]["ship.speed"] == json!(987_654.0)
    });
    r.h.set_sample(true);
    p.wait("view", "sample", |v| v["link"] == "sample");
    let got = p.during(Duration::from_millis(1200));
    assert!(got.iter().any(|(n, _)| n == "values"), "{got:?}");
    for (_, v) in &got {
        assert_ne!(v["values"]["ship.speed"], json!(987_654.0));
    }
    r.h.shutdown();
}

#[test]
fn at_most_four_pages_of_one_design() {
    let r = rig(&json!({}));
    let mut open: Vec<Page> = (0..4).map(|_| r.open()).collect();
    for p in &mut open {
        p.wait("hello", "hello", |_| true);
    }
    assert_eq!(r.get("GET", "/d/overlay-1/events").0, 503);
    assert_eq!(r.h.status(true, r.port, true).streams, 4);
    r.h.shutdown();
}

/// A design with the server's parts, open as a browser source: they stay, their values never come.
#[test]
fn the_server_never_reaches_a_stream() {
    let mut r = rig(&json!({}));
    let _log =
        crate::contract::server_values::test_on_server(r.b.telemetry_host(), "mock_mark9z_1_777");
    let given = json!(r.b.telemetry_server_over_game()).to_string();
    assert!(given.contains("MARK9Z"), "the overlay over the game has it");
    let mut doc = CockpitDoc::empty();
    doc.panels.insert(
        "p-1".into(),
        json!({"format": "starorg-codex-panel", "version": 1, "name": "Server", "size": {"default": [8, 6]}, "elements": crate::contract::server_values::test_parts()}),
    );
    // Nor does the file open the way by a switch of its own.
    let mut d = design(&json!({"crime_stat": true, "server": true, "position": true}));
    d["pages"] = json!([{"id": "fly", "parts": [{"id": "where", "panel": "p-1", "x": 0, "y": 0, "w": 0.2, "h": 0.2}]}]);
    doc.overlay_designs.insert("overlay-1".into(), d);
    r.b.cockpit_layouts_save(CockpitLayoutsSave {
        doc,
        base_rev: r.rev,
    })
    .unwrap();
    r.rev += 1;
    let mut p = r.open();
    let hello = p.wait("hello", "hello", |_| true).to_string();
    assert!(hello.contains("\"signal\":\"pc.shard\""), "{hello}");
    p.during(Duration::from_millis(1500));
    for never in [
        "MARK9Z",
        "mark9z",
        "777",
        "\"pc.shard\":",
        "\"pc.region\":",
        "\"pc.server\":",
        "\"pc.channel\":",
        "\"pc.server.time\":",
    ] {
        assert!(!p.raw.contains(never), "{never}: {}", p.raw);
    }
    r.h.shutdown();
    r.b.telemetry_host().stop();
}
