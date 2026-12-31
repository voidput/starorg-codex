//! The golden harness of the live-telemetry path (docs/plans/specs/v2-signals.md task S1,
//! v2-telemetry-plugin.md LT1, v2-bridge-and-mcp-plugins.md B1): it pins what today's code
//! hands to every consumer of a stream, so a later change to [`TelemetryHost::forward`] (S8,
//! the signal-bus publisher) can show it changed nothing.
//!
//! Inputs, all synthetic: the mock generator's frames ([`mock::frame`], the default
//! [`mock::MockState`]) at fixed times `k * STEP_S` with `received_ms = BASE_MS + t`, and
//! the synthetic Game.log lines ([`gamelog::mock::session_lines`]) at `BASE_MS`. Never a
//! recording of a real session, never a real handle, ship name or shard.
//!
//! Driven without a thread, a socket to the game or the wall clock where the code allows it:
//! - frames and link changes go through the real [`TelemetryHost::forward`], in order, on the
//!   test's thread; the session is opened as [`TelemetryHost::start_mock`] opens it
//!   ([`TelemetryHost::begin`] + [`Source::Mock`]) but no generator thread is spawned;
//! - the alert engine's clock is pinned per frame: [`AlertHub::epoch`] is set to
//!   `Instant::now() - t` just before each frame, so `epoch.elapsed()` reads `t` plus
//!   microseconds (the frame step, [`STEP_S`], is chosen so no difference of two frame times
//!   lands on a whole debounce or cooldown);
//! - the Game.log reader thread is not run (its clock is the wall clock and it polls every
//!   500 ms): a thread-less [`GameLogTask`] is installed, so `forward()` feeds it the frame's
//!   vehicle as it does in the app, and [`emit_gamelog`] makes the calls the reader's emit
//!   step makes (`BridgeHub::set_gamelog`, the event rules, `BridgeHub::push_alerts`, the
//!   window event) with a fixed time;
//! - the bridge is the real server on a loopback port the system picks, over the mock
//!   backend, asked once every route after the run.
//!
//! What still reads the wall clock (the bridge hub's frame times, its context and rate, the
//! link-change context, `log_age_s`) is replaced before comparing, by [`normalize`]: every
//! number within [`WALL_WINDOW_S`] of now (as Unix seconds or ms), and the values of
//! [`VOLATILE_KEYS`]. Anything else must match byte for byte.
//!
//! Regenerate with `UPDATE_GOLDEN=1 cargo test -p starorg-codex-app golden` after a change
//! that is meant to change what a consumer gets; review the diff of
//! `app/src-tauri/tests/fixtures/` like code.

use super::*;
use crate::contract::mock::MockBackend;
use crate::contract::telemetry::TelemetryBackend;
use serde_json::{Value, json};
use starorg_telemetry::gamelog::LogEvent;
use std::io::{Read, Write};
use std::net::TcpStream;

/// The synthetic stream's start: 2026-01-01T00:00:00Z (far from any test run's wall clock).
const BASE_MS: u64 = 1_767_225_600_000;
/// Seconds between two frames, about the UI rate. Not a round number on purpose: no two frame
/// times differ by a whole debounce or cooldown, so the pinned alert clock's microseconds of
/// slack never decide whether a rule fires.
const STEP_S: f64 = 0.1037;
/// Frames of the main run: about 41 s of the mock, enough for its shield and quantum cycles to
/// fire alerts.
pub(super) const FRAMES: u64 = 400;
/// Frames of the live-game run (relay feed only).
const LIVE_FRAMES: u64 = 6;
/// Events kept whole in the `*-first.json` files (the rest is one digest line each).
const FULL_EVENTS: usize = 6;
/// A number this close to the wall clock (seconds) is a wall-clock time.
const WALL_WINDOW_S: f64 = 2.0 * 86_400.0;
/// Keys whose values depend on the wall clock or the process (replaced when not `null`):
/// the hub's frame age and rate, the control states' frame age, the alert id series (start
/// time and process id), the Game.log age.
const VOLATILE_KEYS: [&str; 5] = ["age_s", "hz", "frame_age_s", "boot", "log_age_s"];

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Compare `text` with the golden file `name` (or write it with `UPDATE_GOLDEN`).
fn check(name: &str, text: &str) {
    let path = fixtures().join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("fixtures folder");
        std::fs::write(&path, text).expect("golden written");
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!("{name} is missing: run UPDATE_GOLDEN=1 cargo test -p starorg-codex-app golden")
    });
    // Line endings are not what is pinned (a checkout may convert them).
    let want = want.replace("\r\n", "\n");
    if want != text {
        let line = want
            .lines()
            .zip(text.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| want.lines().count().min(text.lines().count()));
        panic!(
            "{name} differs from its golden file from line {} on:\n  golden: {}\n  now:    {}\n\
             If the change is meant, run UPDATE_GOLDEN=1 cargo test -p starorg-codex-app golden \
             and review the diff.",
            line + 1,
            want.lines().nth(line).unwrap_or("<end>"),
            text.lines().nth(line).unwrap_or("<end>"),
        );
    }
}

/// FNV-1a 64 of `s`: a short, stable stand-in for a big body in the digest files.
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn wall_s() -> f64 {
    now_ms() as f64 / 1000.0
}

/// Replace what depends on the wall clock or the process (see the module docs).
fn normalize(v: &mut Value, wall: f64) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if VOLATILE_KEYS.contains(&k.as_str()) && !x.is_null() {
                    *x = Value::from("<volatile>");
                } else {
                    normalize(x, wall);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| normalize(x, wall)),
        Value::Number(n) => {
            if let Some(f) = n.as_f64()
                && ((f - wall).abs() < WALL_WINDOW_S || (f / 1000.0 - wall).abs() < WALL_WINDOW_S)
            {
                *v = Value::from("<wall>");
            }
        }
        _ => {}
    }
}

fn normalized<T: serde::Serialize>(x: &T) -> Value {
    let mut v = serde_json::to_value(x).expect("serialisable");
    normalize(&mut v, wall_s());
    v
}

fn pretty(v: &Value) -> String {
    let mut s = serde_json::to_string_pretty(v).expect("json");
    s.push('\n');
    s
}

fn jsonl(rows: &[Value]) -> String {
    rows.iter()
        .map(|r| serde_json::to_string(r).expect("json") + "\n")
        .collect()
}

pub(super) fn target() -> ChannelRef {
    ChannelRef {
        install: "mock-install".into(),
        channel: "LIVE".into(),
    }
}

/// Frame `k` of the fixed list: the mock at `t = k * STEP_S`, arrived at `BASE_MS + t`.
pub(super) fn fixed_frame(schema: &Schema, k: u64) -> (f64, Frame) {
    let t = k as f64 * STEP_S;
    let raw =
        starorg_telemetry::json::to_json(&mock::frame(schema, t, &mock::MockState::default()));
    let f = Frame {
        seq: 2 * k,
        received_ms: BASE_MS + (t * 1000.0).round() as u64,
        snapshot: Snapshot::from_json(&raw),
        raw,
        qt_floor: None,
        qt_no_data: false,
        guns: Vec::new(),
    };
    (t, f)
}

/// The alert engine reads `t` (plus the microseconds until it is asked) on the next frame.
pub(super) fn pin_alert_clock(host: &TelemetryHost, t: f64) {
    lock(&host.state).alerts.epoch = Instant::now()
        .checked_sub(Duration::from_secs_f64(t))
        .expect("the system has been up longer than the run");
}

/// A session of the mock stream as [`TelemetryHost::start_mock`] opens it, with the Game.log
/// reader's state as `set_gamelog(Some(GameLogSource::Mock), false, false, false)` makes it,
/// but no thread of either: the test hands every event in.
pub(super) fn begin_mock(host: &TelemetryHost, sink: &Sink) -> u64 {
    let mut r = lock(&host.state);
    let t = target();
    let key = TelemetryHost::live_key(&t);
    let session = host.begin(&mut r, Some(t), key, sink, "mock");
    r.source = Some(Source::Mock {
        schema: Arc::new(mock::schema()),
        game: Arc::new(Mutex::new(MockGame::default())),
    });
    r.link = LinkStatus::Connecting;
    r.gamelog = Some(GameLogTask {
        source: GameLogSource::Mock,
        people: false,
        sessions: false,
        missions: None,
        stop: Arc::new(AtomicBool::new(false)),
        shared: Arc::new(Mutex::new(GameLogShared {
            log: GameLog::new(false),
            #[cfg(feature = "sandbox")]
            tap: Arc::default(),
            #[cfg(feature = "sandbox")]
            tap_seen: 0,
            source: "mock",
            found: false,
            behind: false,
            rotations: 0,
            backfill_pending: 0,
            missions_backfill_pending: 0,
        })),
    });
    session
}

/// The synthetic session lines into the reader's log, the last one at `at_ms`.
fn fold_gamelog(host: &TelemetryHost, at_ms: u64) {
    let r = lock(&host.state);
    let g = r.gamelog.as_ref().expect("a Game.log task");
    let mut s = lock(&g.shared);
    for l in gamelog::mock::session_lines(at_ms as i64, false) {
        s.log.fold_line(&l);
    }
    s.log.end_poll(at_ms as i64);
    s.found = true;
}

/// What the reader thread's emit step does with the view at `at_ms` (`run_gamelog`, the block
/// after `due`): the hub gets the view and the new events, the event rules run on them, the
/// hub gets their alerts, the window (and LAN view) the view with them. No relay feed: the
/// synthetic lines never reach it. Returns false when the view did not change.
fn emit_gamelog(host: &TelemetryHost, session: u64, at_ms: u64, seen: &mut (u64, u64)) -> bool {
    let rev = lock(&host.sessions).revision;
    let urev = lock(&host.usage).revision;
    let (version, view) = {
        let r = lock(&host.state);
        let g = r.gamelog.as_ref().expect("a Game.log task");
        let s = lock(&g.shared);
        (s.log.version(), s.view(rev, urev))
    };
    if version == seen.0 {
        return false;
    }
    seen.0 = version;
    let newest = view.events.last().map_or(0, |e| e.seq);
    let fresh: Vec<LogEvent> = if newest < seen.1 {
        Vec::new()
    } else {
        view.events
            .iter()
            .filter(|e| e.seq > seen.1)
            .cloned()
            .collect()
    };
    seen.1 = newest;
    let (alerts, sink) = {
        let mut r = lock(&host.state);
        assert_eq!(r.session, session);
        host.hub.set_gamelog(Some(&view), &fresh);
        let alerts: Vec<Alert> = fresh
            .iter()
            .map(EventInput::from_log)
            .flat_map(|e| r.alerts.event(&e, at_ms as f64 / 1000.0, at_ms).told)
            .collect();
        host.hub.push_alerts(&alerts);
        (alerts, r.sink.clone())
    };
    if sink.is_some() || lan_on(&host.lan_tap) {
        let mut e = TelemetryEvent::gamelog(session, view);
        e.alerts = alerts;
        deliver_event(&host.lan_tap, sink.as_ref(), e);
    }
    true
}

/// A relay feed as the golden lists it (a frame by its sequence number and a hash).
fn relay_row(session: u64, f: &RelayFeed) -> Value {
    match f {
        RelayFeed::Link(up) => json!({"session": session, "feed": "link", "up": up}),
        RelayFeed::Ended => json!({"session": session, "feed": "ended"}),
        RelayFeed::Spawned => json!({"session": session, "feed": "spawned"}),
        RelayFeed::Frame(raw) => json!({
            "session": session,
            "feed": "frame",
            "seq": raw.pointer("/header/seq").cloned().unwrap_or(Value::Null),
            "hash": fnv(&raw.to_string()),
        }),
        RelayFeed::GameLog(signals, s) => json!({
            "session": session,
            "feed": "gamelog",
            "signals": signals,
            "gamelog_session": s,
        }),
    }
}

type Captured<T> = Arc<Mutex<Vec<T>>>;

fn sink_into(out: &Captured<TelemetryEvent>) -> Sink {
    let out = out.clone();
    Arc::new(move |e| lock(&out).push(e))
}

fn relay_into(out: &Captured<Value>) -> RelayTap {
    let out = out.clone();
    Arc::new(move |s, f| lock(&out).push(relay_row(s, &f)))
}

/// One run of the mock stream through `forward()` on a fresh mock backend.
struct Run {
    b: Arc<MockBackend>,
    session: u64,
    events: Vec<TelemetryEvent>,
    relay: Captured<Value>,
    /// The last frame-rule alert the run fired (for the `/events` alert block).
    last_alert: Option<Alert>,
}

fn run_mock(notifications: Notifications) -> Run {
    let b = Arc::new(MockBackend::default());
    b.telemetry_alerts_configure(AlertSettings {
        notifications,
        ..AlertSettings::default()
    })
    .expect("alert settings");
    let host = b.telemetry_host();
    let events: Captured<TelemetryEvent> = Arc::default();
    let relay: Captured<Value> = Arc::default();
    host.set_relay_tap(relay_into(&relay));
    host.set_record(true);
    let sink = sink_into(&events);
    let session = begin_mock(host, &sink);
    // As the mock thread starts: connecting, connected.
    assert!(host.forward(session, LiveEvent::Status(LinkStatus::Connecting)));
    assert!(host.forward(session, LiveEvent::Status(LinkStatus::Connected)));
    // The reader's first view: the synthetic session.
    let mut seen = (0, 0);
    fold_gamelog(host, BASE_MS);
    assert!(emit_gamelog(host, session, BASE_MS, &mut seen));
    let schema = mock::schema();
    let mut last_ms = BASE_MS;
    for k in 1..=FRAMES {
        let (t, f) = fixed_frame(&schema, k);
        last_ms = f.received_ms;
        pin_alert_clock(host, t);
        assert!(host.forward(session, LiveEvent::Frame(Box::new(f))));
    }
    // The reader's next view: the frames' vehicle is its own ship now.
    emit_gamelog(host, session, last_ms, &mut seen);
    let events = std::mem::take(&mut *lock(&events));
    let last_alert = events
        .iter()
        .filter(|e| e.frame.is_some())
        .flat_map(|e| e.alerts.iter())
        .next_back()
        .cloned();
    Run {
        b,
        session,
        events,
        relay,
        last_alert,
    }
}

/// One digest line per event: what tells events apart in full, the rest as hashes.
fn digest(i: usize, e: &TelemetryEvent) -> Value {
    let v = normalized(e);
    let frame = e.frame.as_ref().map(|f| {
        json!({
            "seq": f.seq,
            "received_ms": f.received_ms,
            "hash": fnv(&v["frame"].to_string()),
        })
    });
    json!({
        "i": i,
        "session": v["session"],
        "status": v["status"],
        "frame": frame,
        "replay": v["replay"],
        "alerts": v["alerts"],
        "gamelog": (!v["gamelog"].is_null()).then(|| fnv(&v["gamelog"].to_string())),
        "context": v["context"],
        "hash": fnv(&v.to_string()),
    })
}

/// The events kept whole: the first few, and the first frame that fired an alert.
fn first_events<T>(items: &[T], fired: impl Fn(&T) -> bool) -> Vec<(usize, &T)> {
    let mut out: Vec<(usize, &T)> = items.iter().enumerate().take(FULL_EVENTS).collect();
    if let Some((i, e)) = items.iter().enumerate().find(|(_, e)| fired(e))
        && i >= FULL_EVENTS
    {
        out.push((i, e));
    }
    out
}

// ---- the bridge over a loopback socket -------------------------------------------------

struct Answer {
    head: Vec<String>,
    body: String,
}

fn connect(port: u16) -> TcpStream {
    let c = TcpStream::connect(("127.0.0.1", port)).expect("the bridge listens");
    c.set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    c
}

fn request(port: u16, method: &str, path: &str, body: Option<&str>) -> Answer {
    let mut c = connect(port);
    let extra = body.map_or(String::new(), |b| {
        format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        )
    });
    write!(
        c,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{extra}\r\n{}",
        body.unwrap_or("")
    )
    .expect("request sent");
    let mut raw = Vec::new();
    let _ = c.read_to_end(&mut raw);
    let text = String::from_utf8(raw).expect("utf-8");
    let (head, body) = text.split_once("\r\n\r\n").expect("a full answer");
    Answer {
        head: head.split("\r\n").map(str::to_owned).collect(),
        body: body.to_owned(),
    }
}

/// A JSON body normalised and written again. Key order is the served one (serde_json's
/// `preserve_order` is on in this crate's build); numbers are written as serde_json writes
/// them (a wall-clock float may not read back to its last digit, which is one more reason it
/// is replaced).
fn json_body(body: &str) -> String {
    let mut v: Value = serde_json::from_str(body).expect("a JSON body");
    normalize(&mut v, wall_s());
    serde_json::to_string(&v).expect("json")
}

/// `/api/history` holds one row per pump tick since the server started (one or two by the
/// time it is asked): only its first row is pinned.
fn first_history_row(body: &str) -> String {
    let mut v: Value = serde_json::from_str(body).expect("a JSON body");
    let cut = |a: &mut Value| {
        if let Some(a) = a.as_array_mut() {
            a.truncate(1);
        }
    };
    cut(&mut v["t"]);
    if let Some(series) = v["series"].as_object_mut() {
        series.values_mut().for_each(cut);
    }
    serde_json::to_string(&v).expect("json")
}

/// The answer as a golden file: status line, headers (`Content-Length` replaced: the body
/// is pinned whole), a blank line, the normalised body.
fn answer_text(a: &Answer, body: &str) -> String {
    let mut out = String::new();
    for h in &a.head {
        if h.to_ascii_lowercase().starts_with("content-length:") {
            out.push_str("Content-Length: <len>\n");
        } else {
            out.push_str(h);
            out.push('\n');
        }
    }
    out.push('\n');
    out.push_str(body);
    out.push('\n');
    out
}

/// Opens `/events` and reads event blocks until `done` says the list is complete (or 5 s
/// passed), calling `during` once the first block came. Back-to-back equal blocks are one (a
/// heartbeat repeats the snapshot unchanged).
fn sse(
    port: u16,
    during: impl FnOnce(),
    done: impl Fn(&[String]) -> bool,
) -> (Vec<String>, Vec<String>) {
    let mut c = connect(port);
    write!(
        c,
        "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/event-stream\r\n\r\n"
    )
    .expect("request sent");
    let mut buf = String::new();
    let mut chunk = [0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut during = Some(during);
    loop {
        if let Some((head, rest)) = buf.split_once("\r\n\r\n") {
            let mut blocks: Vec<String> = rest
                .split("\n\n")
                .filter(|b| !b.is_empty())
                .map(str::to_owned)
                .collect();
            if !rest.ends_with("\n\n") {
                blocks.pop();
            }
            blocks.dedup();
            // Only once the snapshot sent on connect is in: it never sees what `during` does.
            if !blocks.is_empty()
                && let Some(f) = during.take()
            {
                f();
            }
            if done(&blocks) || Instant::now() > deadline {
                return (head.split("\r\n").map(str::to_owned).collect(), blocks);
            }
        }
        match c.read(&mut chunk) {
            Ok(0) | Err(_) => panic!("/events closed early"),
            Ok(k) => buf.push_str(std::str::from_utf8(&chunk[..k]).expect("utf-8")),
        }
    }
}

/// An event block with its `data:` normalised.
fn sse_block(block: &str) -> String {
    block
        .lines()
        .map(|l| match l.strip_prefix("data: ") {
            Some(d) => format!("data: {}", json_body(d)),
            None => l.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn data_of(block: &str) -> Value {
    let d: String = block
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .collect();
    serde_json::from_str(&d).expect("json data")
}

/// The bridge routes of B1 over the hub the run left: one golden file per route and case.
fn bridge_goldens(run: &Run) {
    let weak: crate::bridge::BackendRef = Arc::downgrade(&run.b) as _;
    let bridge = run.b.telemetry_host().bridge();
    bridge.attach_backend(weak);
    bridge.sync(Some(0));
    let port = bridge.status().port.expect("listening");
    let gets: [(&str, &str); 16] = [
        ("api-snapshot", "/api/snapshot"),
        ("api-session", "/api/session"),
        ("api-signals", "/api/signals"),
        ("api-history", "/api/history"),
        ("api-actions", "/api/actions"),
        ("api-action-states", "/api/action-states"),
        ("api-control-states", "/api/control-states"),
        ("api-context", "/api/context"),
        ("api-medical", "/api/medical"),
        ("api-ship", "/api/ship"),
        ("api-ships", "/api/ships"),
        ("api-ships-class", "/api/ships?class=MOCK_Gladius"),
        ("api-alerts", "/api/alerts"),
        ("api-alerts-n1", "/api/alerts?n=1"),
        ("api-missions", "/api/missions"),
        ("not-served-api-people", "/api/people"),
    ];
    for (name, path) in gets {
        let a = request(port, "GET", path, None);
        let json = a
            .head
            .iter()
            .any(|h| h.eq_ignore_ascii_case("content-type: application/json"));
        let body = if !json {
            a.body.clone()
        } else if name == "api-history" {
            json_body(&first_history_row(&a.body))
        } else {
            json_body(&a.body)
        };
        check(&format!("bridge-v1/{name}.http"), &answer_text(&a, &body));
    }
    // The key press ladder's first rungs (the mock's `[bridge]` is off by default).
    let posts: [(&str, &str); 3] = [
        ("post-trigger-not-json", "nope"),
        ("post-trigger-bad-name", r#"{"action_name":"Not Valid"}"#),
        (
            "post-trigger-presses-off",
            r#"{"action_name":"v_toggle_lights"}"#,
        ),
    ];
    for (name, body) in posts {
        let a = request(port, "POST", crate::bridge::TRIGGER_PATH, Some(body));
        check(
            &format!("bridge-v1/{name}.http"),
            &answer_text(&a, &json_body(&a.body)),
        );
    }
    // `/events`: the snapshot at once, then for one more alert (the run's last, pushed as
    // `forward()` pushes alerts) the `alert` event before the snapshot that holds it.
    let hub = run.b.telemetry_host().hub();
    let alert = run.last_alert.clone().expect("the run fired a frame alert");
    // The hub event the pushed alert becomes: the snapshot that carries it ends the list.
    let next_event = hub.events().first().map_or(0, |e| e.id) + 1;
    let (head, blocks) = sse(
        port,
        || hub.push_alerts(std::slice::from_ref(&alert)),
        |blocks| {
            blocks.iter().any(|b| b.starts_with("event: alert"))
                && blocks.iter().any(|b| {
                    !b.starts_with("event:")
                        && data_of(b)["events"]
                            .as_array()
                            .and_then(|e| e.first())
                            .is_some_and(|e| e["id"] == next_event && e["type"] == "ALERT")
                })
        },
    );
    assert!(
        blocks.len() >= 3,
        "/events gave the snapshot, the alert and the snapshot after it"
    );
    let mut text = String::new();
    for h in &head {
        text.push_str(h);
        text.push('\n');
    }
    // A slow machine gets the snapshot again with another age, which is not compared.
    let mut blocks: Vec<String> = blocks.iter().map(|b| sse_block(b)).collect();
    blocks.dedup();
    for b in &blocks {
        text.push('\n');
        text.push_str(b);
        text.push('\n');
    }
    check("bridge-v1/events.sse", &text);
    bridge.sync(None);
}

#[test]
fn golden_mock_stream_with_notifications_on() {
    let run = run_mock(Notifications::InApp);
    let host = run.b.telemetry_host();
    assert!(
        run.events.iter().any(|e| !e.alerts.is_empty()),
        "the fixed frames fire alerts"
    );
    // The `TelemetryEvent` stream the window's sink got, in order.
    let rows: Vec<Value> = run
        .events
        .iter()
        .enumerate()
        .map(|(i, e)| digest(i, e))
        .collect();
    check("live-telemetry/mock-events.jsonl", &jsonl(&rows));
    let full: Vec<Value> = first_events(&run.events, |e| e.frame.is_some() && !e.alerts.is_empty())
        .into_iter()
        .map(|(i, e)| json!({"i": i, "event": normalized(e)}))
        .collect();
    check(
        "live-telemetry/mock-events-first.json",
        &pretty(&json!(full)),
    );
    // LAN view's projection of the same events (what a paired device gets, before its frame
    // rate cap).
    let lan: Vec<Value> = run
        .events
        .iter()
        .map(|e| {
            let mut v = crate::lan::project::remote_event(e, false);
            normalize(&mut v, wall_s());
            v
        })
        .collect();
    let lan_rows: Vec<Value> = lan
        .iter()
        .enumerate()
        .map(|(i, v)| json!({"i": i, "hash": fnv(&v.to_string())}))
        .collect();
    check("live-telemetry/mock-lan.jsonl", &jsonl(&lan_rows));
    let lan_full: Vec<Value> = first_events(&lan, |v| {
        !v["frame"].is_null() && v["alerts"].as_array().is_some_and(|a| !a.is_empty())
    })
    .into_iter()
    .map(|(i, v)| json!({"i": i, "event": v}))
    .collect();
    check(
        "live-telemetry/mock-lan-first.json",
        &pretty(&json!(lan_full)),
    );
    // The alert sequence as delivered (window events, in order), and as the hub keeps it.
    let alerts: Vec<Value> = run
        .events
        .iter()
        .enumerate()
        .flat_map(|(i, e)| {
            e.alerts
                .iter()
                .map(move |a| json!({"event": i, "alert": normalized(a)}))
        })
        .collect();
    let hub = host.hub();
    let hub_alerts: Vec<Value> = hub.alerts().iter().map(normalized).collect();
    check(
        "live-telemetry/mock-alerts-on.json",
        &pretty(&json!({
            "delivered": alerts,
            "hub": hub_alerts,
            "hub_alert_last_id": hub.alert_last_id(),
        })),
    );
    // The hub's own counters and lists after the run (not all are served as they are).
    let recording: Vec<Value> = host
        .recordings()
        .iter()
        .filter(|r| {
            r.started_ms
                .is_some_and(|s| (BASE_MS..BASE_MS + 86_400_000).contains(&s))
        })
        .map(normalized)
        .collect();
    check(
        "live-telemetry/mock-hub.json",
        &pretty(&json!({
            "session": run.session,
            "seq": hub.seq(),
            "events": hub.events().iter().map(normalized).collect::<Vec<_>>(),
            "recordings": recording,
        })),
    );
    bridge_goldens(&run);
    // The relay is fed by a live game stream only: a mock run gives it only the session
    // ends (`begin` ends the session before it, `stop` this one).
    host.stop();
    check(
        "live-telemetry/relay-mock.json",
        &pretty(&json!(*lock(&run.relay))),
    );
}

#[test]
fn golden_mock_stream_with_notifications_off() {
    let run = run_mock(Notifications::Off);
    let hub = run.b.telemetry_host().hub();
    let delivered: Vec<Value> = run
        .events
        .iter()
        .flat_map(|e| e.alerts.iter().map(normalized))
        .collect();
    // Without alerts, every event is the one of the run with Notifications on minus its
    // alerts: pinned by the hashes of its digest.
    let rows: Vec<Value> = run
        .events
        .iter()
        .enumerate()
        .map(|(i, e)| digest(i, e)["hash"].clone())
        .collect();
    check(
        "live-telemetry/mock-alerts-off.json",
        &pretty(&json!({
            "delivered": delivered,
            "hub": hub.alerts().iter().map(normalized).collect::<Vec<_>>(),
            "hub_alert_last_id": hub.alert_last_id(),
            "events": run.events.len(),
            "event_hashes": fnv(&json!(rows).to_string()),
        })),
    );
    run.b.telemetry_host().stop();
}

#[test]
fn golden_live_game_relay_feed() {
    let b = Arc::new(MockBackend::default());
    let host = b.telemetry_host();
    let relay: Captured<Value> = Arc::default();
    host.set_relay_tap(relay_into(&relay));
    let events: Captured<TelemetryEvent> = Arc::default();
    let sink = sink_into(&events);
    let session = host.test_live_game(target(), &sink);
    assert!(host.test_forward(&sink, session, LiveEvent::Status(LinkStatus::Connecting)));
    assert!(host.test_forward(&sink, session, LiveEvent::Status(LinkStatus::Connected)));
    let schema = mock::schema();
    for k in 1..=LIVE_FRAMES {
        let (t, f) = fixed_frame(&schema, k);
        pin_alert_clock(host, t);
        assert!(host.test_forward(&sink, session, LiveEvent::Frame(Box::new(f))));
    }
    assert!(host.test_forward(
        &sink,
        session,
        LiveEvent::Status(LinkStatus::GameNotRunning)
    ));
    host.stop();
    // A late event of the stopped session is dropped before any consumer.
    let (_, late) = fixed_frame(&schema, LIVE_FRAMES + 1);
    assert!(!host.test_forward(&sink, session, LiveEvent::Frame(Box::new(late))));
    check(
        "live-telemetry/relay-live.json",
        &pretty(&json!(*lock(&relay))),
    );
}
