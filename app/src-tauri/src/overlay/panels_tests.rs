//! Panel overlay sources over a loopback server: what an open event stream does when the source,
//! its switches or sample data change, what the app counts, and how often the document is read.
//! Synthetic values only.

use super::{BackendRef, OverlayHost};
use crate::contract::cockpit::{CockpitBackend, CockpitDoc, CockpitLayoutsSave};
use crate::contract::mock::MockBackend;
use crate::contract::telemetry::TelemetryBackend;
use crate::telemetry_hub::BridgeHub;
use serde_json::{Value as Json, json};
use starorg_signals::{Batch, SignalId, Source, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Rig {
    b: Arc<MockBackend>,
    h: OverlayHost,
    port: u16,
    rev: u64,
}

fn id(s: &str) -> SignalId {
    SignalId::of(s).unwrap()
}

/// A panel reading speed, CrimeStat and the alert summaries, as the source `panel-1`.
fn rig() -> Rig {
    let b = Arc::new(MockBackend::default());
    b.telemetry_host()
        .signal_feed()
        .begin(1, Source::Mock, None, 1_795_000_000_000);
    let h = OverlayHost::with_availability(BridgeHub::default(), true);
    h.attach_backend(Arc::downgrade(&b) as BackendRef);
    h.sync(Some(0));
    let port = h.port().unwrap();
    let mut r = Rig { b, h, port, rev: 0 };
    r.save(false);
    r
}

impl Rig {
    fn save(&mut self, crime_stat: bool) {
        self.save_with(crime_stat, json!(null));
    }

    fn save_with(&mut self, crime_stat: bool, teammates: Json) {
        let mut doc = CockpitDoc::empty();
        doc.panels.insert(
            "p-1".into(),
            json!({"format": "starorg-codex-panel", "version": 1, "name": "Mine", "size": {"default": [8, 6]}, "elements": [
                {"kind": "readout", "at": [0, 0, 12, 12], "signal": "ship.speed"},
                {"kind": "readout", "at": [12, 0, 12, 12], "signal": "game.crime_stat"},
                {"kind": "readout", "at": [0, 12, 12, 12], "signal": "alert.active.count"},
                {"kind": "fleet", "at": [12, 12, 12, 12]},
            ]}),
        );
        doc.overlays.insert(
            "panel-1".into(),
            json!({"name": "Speed", "panel": "p-1", "look": "ops", "w": 640, "h": 360, "crime_stat": crime_stat, "teammates": teammates}),
        );
        self.b
            .cockpit_layouts_save(CockpitLayoutsSave {
                doc,
                base_rev: self.rev,
            })
            .unwrap();
        self.rev += 1;
    }

    fn set(&self, speed: f64, crime: u32) {
        let mut batch = Batch::new();
        batch
            .set(id("ship.speed"), Value::Number(speed))
            .set(id("game.crime_stat"), Value::Count(crime));
        let mut own = Batch::new();
        own.set(id("alert.active.count"), Value::Count(3));
        self.b.telemetry_host().signal_feed().frame(
            1,
            Arc::new(json!({})),
            |_| {},
            batch,
            // What the user's own screens would say: never what a stream shows.
            Some(own),
            1_795_000_000_000,
        );
    }

    fn open(&self, path: &str) -> Page {
        let mut c = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        c.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        write!(
            c,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            self.port
        )
        .unwrap();
        Page {
            c,
            raw: Vec::new(),
            taken: 0,
        }
    }
}

struct Page {
    c: TcpStream,
    raw: Vec<u8>,
    taken: usize,
}

impl Page {
    /// The next event with this name that `ok` accepts, within 6 s.
    fn wait(&mut self, name: &str, what: &str, ok: impl Fn(&Json) -> bool) -> Json {
        let until = Instant::now() + Duration::from_secs(6);
        loop {
            for (n, v) in self.events() {
                if n == name && ok(&v) {
                    return v;
                }
            }
            assert!(Instant::now() < until, "timed out: {name}, {what}");
        }
    }

    /// The events that arrive for `d`.
    fn during(&mut self, d: Duration) -> Vec<(String, Json)> {
        let until = Instant::now() + d;
        let mut out = Vec::new();
        while Instant::now() < until {
            out.extend(self.events());
        }
        out
    }

    /// The whole events not taken yet (reads for up to 50 ms).
    fn events(&mut self) -> Vec<(String, Json)> {
        let mut buf = [0u8; 8192];
        if let Ok(n) = self.c.read(&mut buf) {
            self.raw.extend_from_slice(&buf[..n]);
        }
        let text = String::from_utf8_lossy(&self.raw[self.taken..]).into_owned();
        let Some(end) = text.rfind("\n\n") else {
            return Vec::new();
        };
        self.taken += end + 2;
        let mut out = Vec::new();
        for block in text[..end].split("\n\n") {
            let field = |k: &str| {
                block
                    .lines()
                    .find_map(|l| l.strip_prefix(k))
                    .map(str::to_owned)
            };
            if let (Some(n), Some(d)) = (field("event: "), field("data: ")) {
                out.push((n, serde_json::from_str(&d).unwrap()));
            }
        }
        out
    }
}

fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(6), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Security review: the switch is not in the page's config, so a change of it alone never
/// reached an open stream.
#[test]
fn the_crime_stat_switch_reaches_an_open_stream_both_ways() {
    let mut r = rig();
    r.set(212.0, 47);
    let mut p = r.open("/p/panel-1/events");
    let v = p.wait("values", "the first values", |v| {
        v["values"]["ship.speed"] == json!(212.0)
    });
    assert!(v["values"].get("game.crime_stat").is_none(), "{v}");
    r.save(true);
    p.wait("values", "CrimeStat after its switch went on", |v| {
        v["values"]["game.crime_stat"] == json!(47)
    });
    r.save(false);
    p.wait("values", "no CrimeStat after its switch went off", |v| {
        v["values"].get("game.crime_stat").is_none()
    });
    r.set(213.0, 48);
    for (n, v) in p.during(Duration::from_millis(900)) {
        assert!(
            n != "values" || v["values"].get("game.crime_stat").is_none(),
            "{v}"
        );
    }
    r.h.shutdown();
}

/// Security review: sample data left panel sources on the real values.
#[test]
fn sample_data_replaces_every_real_value_on_a_panel_source() {
    let r = rig();
    r.set(212.0, 47);
    let mut p = r.open("/p/panel-1/events");
    p.wait("values", "real values", |v| {
        v["values"]["ship.speed"] == json!(212.0)
    });
    r.h.set_sample(true);
    p.wait("state", "sample", |v| v["link"] == json!("sample"));
    // An unmistakable real value: never on the page while sample data is on.
    r.set(987_654.0, 47);
    let got = p.during(Duration::from_millis(1500));
    let values: Vec<&Json> = got
        .iter()
        .filter(|(n, _)| n == "values")
        .map(|(_, v)| &v["values"])
        .collect();
    assert!(!values.is_empty(), "sample values arrive: {got:?}");
    for v in &values {
        assert!(v["ship.speed"].is_number(), "{v}");
        assert_ne!(v["ship.speed"], json!(987_654.0), "a real value: {v}");
        assert!(v.get("game.crime_stat").is_none(), "its switch is off: {v}");
    }
    r.h.set_sample(false);
    p.wait("values", "real values again", |v| {
        v["values"]["ship.speed"] == json!(987_654.0)
    });
    r.h.shutdown();
}

/// The alerts of the user's own screens (they run with Notifications Off) stay off a stream.
#[test]
fn a_panel_source_never_shows_the_alerts_of_the_users_own_screens() {
    let r = rig();
    r.set(212.0, 47);
    assert_eq!(
        r.b.telemetry_signals().unwrap().values["alert.active.count"],
        json!(3),
        "the user's own screens"
    );
    let mut p = r.open("/p/panel-1/events");
    let v = p.wait("values", "values", |v| {
        v["values"]["ship.speed"] == json!(212.0)
    });
    assert_ne!(v["values"]["alert.active.count"], json!(3), "{v}");
    r.h.shutdown();
}

#[test]
fn panel_pages_are_in_the_connected_count_and_its_events() {
    let r = rig();
    let seen: Arc<Mutex<Vec<u32>>> = Arc::default();
    let s = seen.clone();
    r.h.set_emitter(Arc::new(move |e| s.lock().unwrap().push(e.streams)));
    let mut p = r.open("/p/panel-1/events");
    p.wait("hello", "hello", |_| true);
    until("counted", || r.h.open_streams() == 1);
    until("an event with it", || {
        seen.lock().unwrap().last() == Some(&1)
    });
    assert_eq!(r.h.status(true, r.port, true).streams, 1);
    assert_eq!(r.h.held_pages(), 1);
    drop(p);
    until("gone", || {
        r.set(1.0, 1);
        r.h.open_streams() == 0 && r.h.held_pages() == 0
    });
    until("an event without it", || {
        seen.lock().unwrap().last() == Some(&0)
    });
    // Stopping the server leaves no page behind.
    let mut p = r.open("/p/panel-1/events");
    p.wait("hello", "hello", |_| true);
    r.h.sync(None);
    assert_eq!((r.h.open_streams(), r.h.held_pages()), (0, 0));
}

/// The document is read once a round, not once per slot.
#[test]
fn an_open_page_reads_the_layouts_document_once_a_round() {
    let r = rig();
    let mut p = r.open("/p/panel-1/events");
    p.wait("hello", "hello", |_| true);
    let before = r.b.cockpit_doc_reads.load(Ordering::Relaxed);
    p.during(Duration::from_millis(4500));
    let reads = r.b.cockpit_doc_reads.load(Ordering::Relaxed) - before;
    assert!((1..=4).contains(&reads), "{reads} reads in 4.5 s");
    r.h.shutdown();
}

/// Preset and panel pages change their counts from two threads: the hold ends on the real sum
/// (an older one set last let the stream go under an open page).
#[test]
fn the_hold_never_ends_on_an_older_page_count() {
    let h = OverlayHost::with_availability(BridgeHub::default(), true);
    let (a, b) = (h.core.clone(), h.core.clone());
    let preset = std::thread::spawn(move || {
        for i in 0..5000 {
            a.pages_now(i % 2);
        }
        a.pages_now(0);
    });
    let panel = std::thread::spawn(move || {
        for i in 0..5000 {
            b.panel_pages_now(i % 2);
            assert!(b.hold.count() >= i % 2, "an open page is not counted");
        }
        b.panel_pages_now(1);
    });
    preset.join().unwrap();
    panel.join().unwrap();
    assert_eq!(h.held_pages(), 1);
}

/// Teammates reach a stream only while that source's own switch is on, without where they are;
/// with it off the relay is not even asked.
#[test]
fn teammates_wait_for_their_switch() {
    let mut r = rig();
    let asked = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let n = asked.clone();
    r.h.set_team(move || {
        // Another count each time: an event each round, so a wait cannot miss the only one.
        let mut t = crate::contract::mock_relay::sample_team();
        t.team.count = 10 + n.fetch_add(1, Ordering::SeqCst);
        t
    });
    let mut p = r.open("/p/panel-1/events");
    let v = p.wait("hello", "the page opens", |_| true);
    assert!(!v.to_string().contains("fleet"), "{v}");
    let seen = p.during(Duration::from_millis(800));
    assert!(seen.iter().all(|(e, _)| e != "team"), "{seen:?}");
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "off: the relay is not asked"
    );

    r.save_with(false, json!(true));
    p.wait("config", "the part comes", |v| {
        v.to_string().contains("fleet")
    });
    let t = p.wait("team", "the teammates come", |_| true);
    let own = crate::contract::mock_relay::sample_team();
    let places: Vec<&String> = own
        .team
        .members
        .iter()
        .flat_map(|m| [&m.place, &m.system])
        .flatten()
        .collect();
    assert!(!places.is_empty() && t["members"].as_array().is_some_and(|m| !m.is_empty()));
    let text = t.to_string();
    for place in places {
        assert!(!text.contains(place.as_str()), "{place}: {text}");
    }
    assert!(t.get("help").is_none() && !text.contains("ship_class"));
    // Squads are the player's own screens' (docs/plans/specs/relay-squads.md): none on a stream.
    assert!(own.team.squads.iter().any(|q| q.name == "Alpha") && own.team.my_squad.is_some());
    assert!(own.team.members.iter().any(|m| m.squad.is_some() && m.lead));
    assert!(
        t.get("squads").is_none() && t.get("my_squad").is_none(),
        "{text}"
    );
    assert!(
        !text.contains("Alpha")
            && !text.contains("Bravo")
            && !text.contains("\"lead\"")
            && !text.contains("\"squad\""),
        "{text}"
    );

    // Off again: the part goes, and no more teammates after it.
    r.save(false);
    p.wait("config", "the part goes", |v| {
        !v.to_string().contains("fleet")
    });
    let seen = p.during(Duration::from_millis(800));
    assert!(seen.iter().all(|(e, _)| e != "team"), "{seen:?}");
    r.h.shutdown();
}

/// The server the player is on never goes to a stream: the part keeps its place, which the page
/// draws as "Not shown here", and no byte of the stream has the value.
#[test]
fn the_server_never_reaches_a_panel_source() {
    let r = rig();
    let _log =
        crate::contract::server_values::test_on_server(r.b.telemetry_host(), "mock_mark9z_1_777");
    let own = json!(r.b.telemetry_signals().unwrap()).to_string();
    assert!(own.contains("MARK9Z"), "the app's own window has it");
    let mut doc = CockpitDoc::empty();
    doc.panels.insert(
        "p-1".into(),
        json!({"format": "starorg-codex-panel", "version": 1, "name": "Mine", "size": {"default": [8, 6]}, "elements": crate::contract::server_values::test_parts()}),
    );
    // Every switch a source has is on.
    doc.overlays.insert(
        "panel-1".into(),
        json!({"name": "Server", "panel": "p-1", "look": "ops", "w": 640, "h": 360, "crime_stat": true, "teammates": true}),
    );
    r.b.cockpit_layouts_save(CockpitLayoutsSave {
        doc,
        base_rev: r.rev,
    })
    .unwrap();
    let mut p = r.open("/p/panel-1/events");
    let hello = p.wait("hello", "the page opens", |_| true).to_string();
    assert!(
        hello.contains("\"signal\":\"pc.shard\"") && hello.contains("\"signal\":\"pc.region\""),
        "the parts stay: {hello}"
    );
    p.during(Duration::from_millis(1500));
    let raw = String::from_utf8_lossy(&p.raw);
    assert!(raw.contains("event: values"), "{raw}");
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
        assert!(!raw.contains(never), "{never}: {raw}");
    }
    r.h.shutdown();
    r.b.telemetry_host().stop();
}
