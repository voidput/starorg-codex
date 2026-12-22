//! Tests over real loopback sockets with a raw HTTP client. Synthetic values only.

use crate::*;
use serde_json::json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Answer {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

fn parse(raw: &[u8]) -> Answer {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a full response head");
    let head = String::from_utf8(raw[..split].to_vec()).unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    Answer {
        status,
        head,
        body: raw[split + 4..].to_vec(),
    }
}

fn connect(port: u16) -> TcpStream {
    let c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c
}

/// Sends raw bytes and reads the answer until the server closes.
fn send_raw(port: u16, raw: &[u8]) -> Answer {
    let mut c = connect(port);
    c.write_all(raw).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    parse(&out)
}

fn get_with(port: u16, path: &str, extra: &str) -> Answer {
    send_raw(
        port,
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{extra}\r\n").as_bytes(),
    )
}

fn get(port: u16, path: &str) -> Answer {
    get_with(port, path, "")
}

fn post(port: u16, path: &str, body: &[u8]) -> Answer {
    let mut raw = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    send_raw(port, &raw)
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn config() -> Config {
    let mut c = Config::new(0);
    c.read_timeout = Duration::from_millis(500);
    c.write_timeout = Duration::from_secs(2);
    c
}

type Senders = Arc<Mutex<Vec<SseSender>>>;

fn router(senders: Senders) -> Router {
    Router::new()
        .get_json(
            "/api/snapshot",
            |_| json!({"status": "streaming", "hz": 10}),
        )
        .get_json_etag(
            "/api/actions",
            |_| json!({"actions": ["v_example_a"], "n": 1}),
        )
        .get("/api/boom", |_| panic!("synthetic handler failure"))
        .get("/", |_| {
            Reply::html(200, "<!doctype html><title>t</title><p>synthetic</p>")
        })
        .get("/api/query", |req| {
            Reply::text(200, &req.query_param("client").unwrap_or_default())
        })
        .post("/api/echo", 64, |req| {
            Reply::json_bytes(200, req.body().to_vec())
        })
        .sse("/events", move |req, tx| {
            if req.query_param("refuse").is_some() {
                return Err(Reply::text(409, "refused"));
            }
            tx.send(&SseEvent::data("{\"hello\":1}")).unwrap();
            senders.lock().unwrap().push(tx);
            Ok(())
        })
}

fn start(c: Config) -> (BridgeServer, Senders) {
    let senders: Senders = Arc::default();
    let s = BridgeServer::start(c, router(senders.clone())).unwrap();
    (s, senders)
}

/// Opens a stream and returns the socket plus the response head.
fn open_stream(port: u16, path: &str) -> (TcpStream, Answer, Vec<u8>) {
    let mut c = connect(port);
    write!(
        c,
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nAccept: text/event-stream\r\n\r\n"
    )
    .unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 1024];
    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = c.read(&mut buf).unwrap();
        assert!(n > 0, "stream closed before its head");
        got.extend_from_slice(&buf[..n]);
    }
    let a = parse(&got);
    let rest = a.body.clone();
    (c, a, rest)
}

/// Reads from a stream until `needle` shows up (in `have` plus what arrives).
fn read_until(c: &mut TcpStream, have: &mut Vec<u8>, needle: &[u8]) {
    let mut buf = [0u8; 1024];
    while !have.windows(needle.len()).any(|w| w == needle) {
        let n = c.read(&mut buf).unwrap();
        assert!(
            n > 0,
            "stream ended before {:?}",
            String::from_utf8_lossy(needle)
        );
        have.extend_from_slice(&buf[..n]);
    }
}

/// Reads until the server closes; true when it did within the read timeout.
fn ends(c: &mut TcpStream) -> bool {
    let mut buf = [0u8; 1024];
    loop {
        match c.read(&mut buf) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(e) => {
                return matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                );
            }
        }
    }
}

#[test]
fn binds_loopback_only() {
    let (s, _) = start(config());
    assert_eq!(s.addr().ip().to_string(), "127.0.0.1");
    assert_ne!(s.port(), 0);
}

#[test]
fn port_in_use_is_an_error_and_no_other_port_is_tried() {
    let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let mut c = config();
    c.port = port;
    let err = BridgeServer::start(c, Router::new())
        .err()
        .expect("must fail");
    assert!(matches!(err, BridgeError::PortInUse { port: p } if p == port));
    let msg = err.to_string();
    assert!(
        msg.contains(&port.to_string()) && msg.contains("in use"),
        "{msg}"
    );
}

#[test]
fn stop_frees_the_port() {
    let (mut s, _) = start(config());
    let port = s.port();
    s.stop();
    assert!(s.is_stopped());
    let mut c = config();
    c.port = port;
    let again = BridgeServer::start(c, Router::new()).unwrap();
    assert_eq!(again.port(), port);
}

#[test]
fn own_host_names_are_served() {
    let (s, _) = start(config());
    let port = s.port();
    let a = get(port, "/api/snapshot");
    assert_eq!(a.status, 200);
    assert_eq!(
        a.header("content-type").as_deref(),
        Some("application/json")
    );
    assert_eq!(a.header("connection").as_deref(), Some("close"));
    assert_eq!(a.json()["status"], "streaming");
    let raw = format!("GET /api/snapshot HTTP/1.1\r\nHost: LOCALHOST:{port}\r\n\r\n");
    assert_eq!(send_raw(port, raw.as_bytes()).status, 200);
    let origin = format!("Origin: http://localhost:{port}\r\n");
    assert_eq!(get_with(port, "/api/snapshot", &origin).status, 200);
    let origin = format!("Origin: http://127.0.0.1:{port}\r\n");
    assert_eq!(get_with(port, "/api/snapshot", &origin).status, 200);
}

#[test]
fn guard_refuses_rebinding_hosts_and_foreign_origins() {
    let (s, _) = start(config());
    let port = s.port();
    let other = port.wrapping_add(1);
    for host in [
        format!("rebind.example:{port}"),
        format!("localhost.rebind.example:{port}"),
        format!("127.0.0.1:{other}"),
        "127.0.0.1".to_string(),
        "localhost".to_string(),
        format!("[::1]:{port}"),
        format!("0.0.0.0:{port}"),
        String::new(),
    ] {
        let raw = format!("GET /api/snapshot HTTP/1.1\r\nHost: {host}\r\n\r\n");
        let a = send_raw(port, raw.as_bytes());
        assert_eq!(a.status, 403, "Host {host:?}");
        assert_eq!(a.json()["status"], "FORBIDDEN");
    }
    // No Host at all.
    let a = send_raw(port, b"GET /api/snapshot HTTP/1.1\r\n\r\n");
    assert_eq!(a.status, 403);
    for origin in [
        "http://rebind.example".to_string(),
        format!("http://rebind.example:{port}"),
        format!("https://localhost:{port}"),
        format!("http://localhost:{other}"),
        "http://localhost".to_string(),
        "null".to_string(),
        format!("http://localhost:{port}/"),
    ] {
        let a = get_with(port, "/api/snapshot", &format!("Origin: {origin}\r\n"));
        assert_eq!(a.status, 403, "Origin {origin:?}");
    }
    // The guard also covers event streams and unknown paths.
    let raw = format!("GET /events HTTP/1.1\r\nHost: rebind.example:{port}\r\n\r\n");
    assert_eq!(send_raw(port, raw.as_bytes()).status, 403);
    let raw = format!("GET /nothing HTTP/1.1\r\nHost: rebind.example:{port}\r\n\r\n");
    assert_eq!(send_raw(port, raw.as_bytes()).status, 403);
}

#[test]
fn guard_refuses_cross_site_fetches_without_an_origin() {
    let (s, _) = start(config());
    let port = s.port();
    // What a cross-site <img> or <script> load sends: no Origin, Sec-Fetch-Site cross-site.
    for site in ["cross-site", "same-site", "Cross-Site", "anything"] {
        let a = get_with(port, "/api/actions", &format!("Sec-Fetch-Site: {site}\r\n"));
        assert_eq!(a.status, 403, "{site}");
        assert_eq!(a.json()["status"], "FORBIDDEN");
    }
    // The address typed in the browser bar, or a page served by this same origin.
    for site in ["none", "same-origin", "SAME-ORIGIN"] {
        let a = get_with(port, "/api/actions", &format!("Sec-Fetch-Site: {site}\r\n"));
        assert_eq!(a.status, 200, "{site}");
    }
    // The two clients send none.
    assert_eq!(get(port, "/api/actions").status, 200);
    // Sent twice: refused like a repeated Host.
    let a = get_with(
        port,
        "/api/actions",
        "Sec-Fetch-Site: none\r\nSec-Fetch-Site: cross-site\r\n",
    );
    assert_eq!(a.status, 400);
}

#[test]
fn any_transfer_encoding_is_refused() {
    let (s, _) = start(config());
    let port = s.port();
    for te in [
        "Transfer-Encoding: identity\r\n",
        "Transfer-Encoding: identity\r\nTransfer-Encoding: chunked\r\n",
        "Transfer-Encoding: gzip, chunked\r\n",
    ] {
        let raw = format!(
            "POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{te}Content-Length: 2\r\n\r\n{{}}"
        );
        assert_eq!(send_raw(port, raw.as_bytes()).status, 411, "{te:?}");
        let raw = format!("GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{te}\r\n");
        assert_eq!(send_raw(port, raw.as_bytes()).status, 411, "GET {te:?}");
    }
}

#[test]
fn a_trickled_request_is_cut_off_at_the_deadline() {
    let mut c = config();
    c.read_timeout = Duration::from_secs(2);
    c.request_timeout = Duration::from_millis(800);
    let (s, _) = start(c);
    let port = s.port();
    let mut conn = connect(port);
    let started = Instant::now();
    // One byte every 100 ms: each read is well inside the per-read timeout.
    let raw = format!("GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Slow: ");
    let mut cut = false;
    for b in raw.bytes().chain(std::iter::repeat(b'x')) {
        if conn.write_all(&[b]).is_err() || started.elapsed() > Duration::from_secs(4) {
            cut = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        if s.open_connections() == 0 {
            cut = true;
            break;
        }
    }
    assert!(cut);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    let mut out = Vec::new();
    let _ = conn.read_to_end(&mut out);
    if !out.is_empty() {
        assert_eq!(parse(&out).status, 408);
    }
    wait_until("the slot is freed", || s.open_connections() == 0);
}

#[test]
fn malformed_requests_are_refused() {
    let (s, _) = start(config());
    let port = s.port();
    let cases: Vec<(String, u16)> = vec![
        // Absolute form could name another host than the guarded Host header.
        (
            format!(
                "GET http://rebind.example/api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
            ),
            400,
        ),
        (
            format!(
                "GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nHost: rebind.example:{port}\r\n\r\n"
            ),
            400,
        ),
        (
            format!("GET /api/snapshot HTTP/2.0\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
            400,
        ),
        (
            format!("GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n folded\r\n\r\n"),
            400,
        ),
        (
            format!("GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nno colon\r\n\r\n"),
            400,
        ),
    ];
    for (raw, want) in cases {
        assert_eq!(send_raw(port, raw.as_bytes()).status, want, "{raw:?}");
    }
}

#[test]
fn not_found_and_wrong_method() {
    let (s, _) = start(config());
    let port = s.port();
    let a = get(port, "/api/session/private");
    assert_eq!(a.status, 404);
    assert_eq!(a.json(), json!({"detail": "Not Found"}));
    assert_eq!(get(port, "/api/snapshot/").status, 404);
    let a = post(port, "/api/snapshot", b"{}");
    assert_eq!(a.status, 405);
    assert_eq!(a.header("allow").as_deref(), Some("GET"));
    let a = get(port, "/api/echo");
    assert_eq!(a.status, 405);
    assert_eq!(a.header("allow").as_deref(), Some("POST"));
}

#[test]
fn head_cap() {
    let (s, _) = start(config());
    let port = s.port();
    let big = "x".repeat(20 << 10);
    let a = get_with(port, "/api/snapshot", &format!("X-Filler: {big}\r\n"));
    assert_eq!(a.status, 431);
}

#[test]
fn post_body_caps() {
    let (s, _) = start(config());
    let port = s.port();
    let a = post(port, "/api/echo", br#"{"action_name":"v_example_a"}"#);
    assert_eq!(a.status, 200);
    assert_eq!(a.json()["action_name"], "v_example_a");
    // Over the route's cap: refused before the handler, and the client still gets the answer.
    let a = post(port, "/api/echo", &[b'x'; 4096]);
    assert_eq!(a.status, 413);
    let raw = format!(
        "POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{{}}\r\n0\r\n\r\n"
    );
    assert_eq!(send_raw(port, raw.as_bytes()).status, 411);
    let raw = format!("POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    assert_eq!(send_raw(port, raw.as_bytes()).status, 411);
    let raw =
        format!("POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: -1\r\n\r\n");
    assert_eq!(send_raw(port, raw.as_bytes()).status, 400);
    let raw = format!(
        "POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 99999999999999999999999\r\n\r\n"
    );
    assert_eq!(send_raw(port, raw.as_bytes()).status, 413);
    // A GET with a body is refused.
    let raw = format!(
        "GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    assert_eq!(send_raw(port, raw.as_bytes()).status, 400);
}

#[test]
fn post_json_ladder_and_refusal_reports() {
    let seen: Arc<Mutex<Vec<Refused>>> = Arc::default();
    let s2 = seen.clone();
    let r = Router::new()
        .post_json("/api/press", 64, |req| {
            Reply::json_bytes(200, req.body().to_vec())
        })
        .on_refused(move |r| s2.lock().unwrap().push(r.clone()));
    let s = BridgeServer::start(config(), r).unwrap();
    let port = s.port();
    let send = |ctype: &str, body: &[u8], host: &str| {
        let mut raw = format!(
            "POST /api/press HTTP/1.1\r\nHost: {host}\r\n{ctype}Content-Length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        raw.extend_from_slice(body);
        send_raw(port, &raw)
    };
    let own = format!("127.0.0.1:{port}");
    let ok = send(
        "Content-Type: application/json; charset=utf-8\r\n",
        b"{}",
        &own,
    );
    assert_eq!(ok.status, 200);
    // Wrong or missing media type: 415 before the size is looked at.
    for ct in ["Content-Type: text/plain\r\n", ""] {
        let a = send(ct, &[b'x'; 4096], &own);
        assert_eq!(a.status, 415, "{ct:?}");
        assert_eq!(a.json()["status"], "UNSUPPORTED_MEDIA_TYPE");
    }
    let a = send("Content-Type: application/json\r\n", &[b'x'; 4096], &own);
    assert_eq!(a.status, 413);
    assert_eq!(a.json()["status"], "PAYLOAD_TOO_LARGE");
    let a = send(
        "Content-Type: application/json\r\n",
        b"{}",
        "rebind.example:80",
    );
    assert_eq!(a.status, 403);
    assert_eq!(a.json()["status"], "FORBIDDEN");
    // An unknown path is not a refusal of this route.
    assert_eq!(get(port, "/api/other").status, 404);
    let got: Vec<(String, String, u16)> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|r| (r.method.clone(), r.path.clone(), r.status))
        .collect();
    let want = |st| ("POST".to_owned(), "/api/press".to_owned(), st);
    assert_eq!(got, [want(415), want(415), want(413), want(403)]);
}

#[test]
fn a_stalled_request_times_out() {
    let (s, _) = start(config());
    let port = s.port();
    let started = Instant::now();
    let mut c = connect(port);
    c.write_all(b"GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:")
        .unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    assert_eq!(parse(&out).status, 408);
    assert!(started.elapsed() < Duration::from_secs(4));
    wait_until("the slot is freed", || s.open_connections() == 0);
}

#[test]
fn connection_cap() {
    let mut c = config();
    c.max_connections = 2;
    c.read_timeout = Duration::from_secs(3);
    let (s, _) = start(c);
    let port = s.port();
    // Two idle connections hold both slots.
    let _a = connect(port);
    let _b = connect(port);
    wait_until("two open connections", || s.open_connections() == 2);
    let a = get(port, "/api/snapshot");
    assert_eq!(a.status, 503);
    assert_eq!(a.header("retry-after").as_deref(), Some("1"));
    drop((_a, _b));
    wait_until("slots freed", || s.open_connections() == 0);
    assert_eq!(get(port, "/api/snapshot").status, 200);
}

#[test]
fn a_panicking_handler_answers_500_and_the_server_lives_on() {
    let (s, _) = start(config());
    let port = s.port();
    assert_eq!(get(port, "/api/boom").status, 500);
    assert_eq!(get(port, "/api/snapshot").status, 200);
    wait_until("slots freed", || s.open_connections() == 0);
}

#[test]
fn query_params_are_decoded() {
    let (s, _) = start(config());
    let port = s.port();
    let a = get(port, "/api/query?x=1&client=tab%2D1+a");
    assert_eq!(String::from_utf8(a.body).unwrap(), "tab-1 a");
    let a = get(port, "/api/query?client=%zz");
    assert_eq!(a.body, b"");
}

#[test]
fn etag_and_304() {
    let (s, _) = start(config());
    let port = s.port();
    let a = get(port, "/api/actions");
    assert_eq!(a.status, 200);
    let tag = a.header("etag").unwrap();
    assert_eq!(tag, etag_of(&json!({"n": 1, "actions": ["v_example_a"]})));
    assert_eq!(a.header("cache-control").as_deref(), Some("no-cache"));
    for inm in [
        tag.clone(),
        format!("W/{tag}"),
        format!("\"other\", {tag}"),
        "*".to_string(),
    ] {
        let b = get_with(port, "/api/actions", &format!("If-None-Match: {inm}\r\n"));
        assert_eq!(b.status, 304, "{inm}");
        assert!(b.body.is_empty());
        assert_eq!(b.header("etag").as_deref(), Some(tag.as_str()));
        assert_eq!(b.header("content-length"), None);
    }
    let c = get_with(port, "/api/actions", "If-None-Match: \"0123\"\r\n");
    assert_eq!(c.status, 200);
}

#[test]
fn etag_is_canonical() {
    let a = json!({"b": [true, null, 1.5, "x\u{e9}\""], "a": {"d": 1, "c": 2}});
    assert_eq!(
        String::from_utf8(canonical_json(&a)).unwrap(),
        r#"{"a":{"c":2,"d":1},"b":[true,null,1.5,"xé\""]}"#
    );
    let tag = etag_of(&a);
    assert_eq!(tag.len(), 34);
    assert!(tag.starts_with('"') && tag.ends_with('"'));
    assert!(tag[1..33].bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(tag, etag_of(&json!({"a": 1})));
    assert!(!etag_matches(None, &tag));
    assert!(!etag_matches(Some(""), &tag));
}

#[test]
fn sse_events_are_encoded() {
    assert_eq!(SseEvent::data("{}").as_bytes(), b"data: {}\n\n");
    assert_eq!(
        SseEvent::data("a\r\nb\rc").as_bytes(),
        b"data: a\ndata: b\ndata: c\n\n"
    );
    assert_eq!(
        SseEvent::named("al\r\nert", "x").as_bytes(),
        b"event: alert\ndata: x\n\n"
    );
    assert_eq!(SseEvent::comment("hb").as_bytes(), b": hb\n\n");
}

#[test]
fn stream_is_text_event_stream_and_carries_pushed_events() {
    let (s, senders) = start(config());
    let port = s.port();
    let (mut c, head, mut got) = open_stream(port, "/events");
    assert_eq!(head.status, 200);
    assert_eq!(
        head.header("content-type").as_deref(),
        Some("text/event-stream")
    );
    assert_eq!(head.header("content-length"), None);
    read_until(&mut c, &mut got, b"data: {\"hello\":1}\n\n");
    assert_eq!(s.open_streams(), 1);
    let gauge = s.streams();
    assert_eq!(gauge.get(), 1);
    let tx = senders.lock().unwrap()[0].clone();
    assert!(!tx.is_closed());
    tx.send(&SseEvent::named("alert", "{\"kind\":\"toast\"}"))
        .unwrap();
    read_until(
        &mut c,
        &mut got,
        b"event: alert\ndata: {\"kind\":\"toast\"}\n\n",
    );
}

#[test]
fn stream_ends_when_the_app_drops_the_sender() {
    let (s, senders) = start(config());
    let port = s.port();
    let (mut c, _, mut got) = open_stream(port, "/events");
    read_until(&mut c, &mut got, b"\n\n");
    let tx = senders.lock().unwrap().pop().unwrap();
    // Queued events still go out before the close.
    tx.send(&SseEvent::data("last")).unwrap();
    drop(tx);
    read_until(&mut c, &mut got, b"data: last\n\n");
    assert!(ends(&mut c));
    wait_until("no open streams", || s.open_streams() == 0);
}

#[test]
fn stream_ends_when_the_server_stops() {
    let (mut s, senders) = start(config());
    let port = s.port();
    let (mut c, _, mut got) = open_stream(port, "/events");
    read_until(&mut c, &mut got, b"\n\n");
    let gauge = s.streams();
    s.stop();
    assert!(ends(&mut c));
    assert_eq!(gauge.get(), 0);
    let tx = senders.lock().unwrap().pop().unwrap();
    assert!(tx.is_closed());
    assert_eq!(tx.send(&SseEvent::data("x")), Err(SseClosed));
}

#[test]
fn the_app_sees_a_client_disconnect() {
    let (s, senders) = start(config());
    let port = s.port();
    let (mut c, _, mut got) = open_stream(port, "/events");
    read_until(&mut c, &mut got, b"\n\n");
    let tx = senders.lock().unwrap().pop().unwrap();
    drop(c);
    wait_until("the stream is closed", || tx.is_closed());
    wait_until("no open streams", || s.open_streams() == 0);
    assert_eq!(tx.send(&SseEvent::data("x")), Err(SseClosed));
}

#[test]
fn stream_cap_and_refusal() {
    let mut c = config();
    c.max_streams = 1;
    let (s, senders) = start(c);
    let port = s.port();
    let (mut first, _, mut got) = open_stream(port, "/events");
    read_until(&mut first, &mut got, b"\n\n");
    let a = get(port, "/events");
    assert_eq!(a.status, 503);
    assert_eq!(s.open_streams(), 1);
    drop(first);
    drop(senders.lock().unwrap().drain(..));
    wait_until("no open streams", || s.open_streams() == 0);
    let a = get(port, "/events?refuse=1");
    assert_eq!(a.status, 409);
    assert_eq!(s.open_streams(), 0);
}

#[test]
fn html_reply_is_locked_down() {
    let r = Reply::html(200, "<p>x</p>");
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.get_header("content-type"),
        Some("text/html; charset=utf-8")
    );
    let csp = r.get_header("content-security-policy").unwrap();
    assert!(csp.starts_with("default-src 'none'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    assert_eq!(r.get_header("x-frame-options"), Some("DENY"));
    assert_eq!(r.get_header("referrer-policy"), Some("no-referrer"));
    assert_eq!(
        r.get_header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    let wire = String::from_utf8(r.encode()).unwrap();
    assert!(wire.contains("X-Content-Type-Options: nosniff\r\n"));
    assert!(wire.contains("Cache-Control: no-store\r\n"));
    assert!(wire.ends_with("<p>x</p>"));
}

#[test]
fn html_page_is_served_and_still_guarded() {
    let (s, _) = start(config());
    let port = s.port();
    let a = get(port, "/");
    assert_eq!(a.status, 200);
    assert_eq!(
        a.header("content-type").as_deref(),
        Some("text/html; charset=utf-8")
    );
    assert!(a.header("content-security-policy").is_some());
    assert_eq!(
        a.header("x-content-type-options").as_deref(),
        Some("nosniff")
    );
    // The address typed in a browser bar passes; another site's link or a rebinding name does not.
    assert_eq!(get_with(port, "/", "Sec-Fetch-Site: none\r\n").status, 200);
    assert_eq!(
        get_with(port, "/", "Sec-Fetch-Site: cross-site\r\n").status,
        403
    );
    let raw = format!("GET / HTTP/1.1\r\nHost: rebind.example:{port}\r\n\r\n");
    assert_eq!(send_raw(port, raw.as_bytes()).status, 403);
    let a = get_with(port, "/", "Origin: http://rebind.example\r\n");
    assert_eq!(a.status, 403);
}

#[test]
fn routes_lists_every_route_with_its_method() {
    let r = router(Arc::default());
    let routes = r.routes();
    assert!(routes.contains(&("GET", "/api/snapshot".to_string())));
    assert!(routes.contains(&("POST", "/api/echo".to_string())));
    assert!(routes.contains(&("GET", "/events".to_string())));
    assert!(routes.contains(&("GET", "/".to_string())));
}

// Per-server headers, the stream head's cache policy, empty-HTML refusals, `retry:` and the
// peer check (the stream overlay's server; docs/plans/specs/obs-overlay.md, crate changes).

const DEFAULT_STREAM_HEAD: &[u8] = b"HTTP/1.1 200 OK\r\n\
Content-Type: text/event-stream\r\n\
Cache-Control: no-cache\r\n\
Connection: close\r\n\
X-Accel-Buffering: no\r\n\
X-Content-Type-Options: nosniff\r\n\r\n";

fn overlay_like() -> Config {
    let mut c = config();
    c.default_headers = vec![
        ("Content-Security-Policy", "default-src 'none'".to_owned()),
        ("Referrer-Policy", "no-referrer".to_owned()),
        ("Cross-Origin-Resource-Policy", "same-origin".to_owned()),
    ];
    c.stream_cache_control = "no-store";
    c.error_body = ErrorBody::EmptyHtml;
    c
}

fn raw_get(port: u16, path: &str) -> Vec<u8> {
    let mut c = connect(port);
    write!(c, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    while !out.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = c.read(&mut buf).unwrap();
        assert!(n > 0);
        out.extend_from_slice(&buf[..n]);
    }
    out
}

#[test]
fn empty_default_headers_keep_the_bridge_bytes() {
    let d = Config::new(0);
    assert!(d.default_headers.is_empty());
    assert_eq!(d.stream_cache_control, "no-cache");
    assert_eq!(d.error_body, ErrorBody::Default);
    let (s, _senders) = start(config());
    let got = raw_get(s.port(), "/events");
    assert!(
        got.starts_with(DEFAULT_STREAM_HEAD),
        "{}",
        String::from_utf8_lossy(&got)
    );
    let a = get(s.port(), "/nope");
    assert_eq!(a.json(), json!({"detail": "Not Found"}));
    assert_eq!(a.header("content-security-policy"), None);
    let a = get_with(s.port(), "/api/snapshot", "Origin: http://evil.example\r\n");
    assert_eq!(a.json()["status"], "FORBIDDEN");
}

#[test]
fn default_headers_reach_every_answer() {
    let mut c = overlay_like();
    c.max_streams = 1;
    let (s, senders) = start(c);
    let port = s.port();
    let check = |a: &Answer, what: &str| {
        for h in [
            "content-security-policy",
            "referrer-policy",
            "cross-origin-resource-policy",
            "x-content-type-options",
        ] {
            assert!(a.header(h).is_some(), "{what}: no {h}\n{}", a.head);
        }
    };
    check(&get(port, "/api/snapshot"), "route");
    check(&get(port, "/nope"), "404");
    check(&post(port, "/api/snapshot", b"{}"), "405");
    check(
        &get_with(port, "/api/snapshot", "Origin: http://evil.example\r\n"),
        "403",
    );
    let (mut first, head, mut got) = open_stream(port, "/events");
    check(&head, "stream");
    assert_eq!(head.header("cache-control").as_deref(), Some("no-store"));
    read_until(&mut first, &mut got, b"\n\n");
    check(&get(port, "/events"), "503");
    drop(first);
    drop(senders.lock().unwrap().drain(..));
    // A header a route sets itself is not doubled.
    let a = get(port, "/");
    assert_eq!(
        a.head.matches("Content-Security-Policy").count(),
        1,
        "{}",
        a.head
    );
}

#[test]
fn empty_html_error_body_hides_refusal_text() {
    let (s, _senders) = start(overlay_like());
    let port = s.port();
    for a in [
        get(port, "/nope"),
        post(port, "/api/snapshot", b"{}"),
        get_with(port, "/api/snapshot", "Origin: http://evil.example\r\n"),
        get_with(port, "/api/snapshot", "Sec-Fetch-Site: cross-site\r\n"),
        get(port, "/api/boom"),
    ] {
        assert_eq!(a.body, EMPTY_HTML.as_bytes(), "{}", a.head);
        assert_eq!(
            a.header("content-type").as_deref(),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(a.header("access-control-allow-origin"), None);
    }
    assert_eq!(
        post(port, "/api/snapshot", b"{}")
            .header("allow")
            .as_deref(),
        Some("GET")
    );
    // A route's own answer is left as it is.
    assert_eq!(get(port, "/api/snapshot").json()["hz"], 10);
}

#[test]
fn sse_retry_line() {
    assert_eq!(SseEvent::retry(2000).as_bytes(), b"retry: 2000\n\n");
}

#[test]
fn peer_check_serves_loopback_only() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    assert!(peer_allowed(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    assert!(peer_allowed(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))));
    assert!(peer_allowed(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    assert!(!peer_allowed(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))));
    assert!(!peer_allowed(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))));
    assert!(!peer_allowed(IpAddr::V6("fe80::1".parse().unwrap())));
}
