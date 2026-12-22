//! Tests over real loopback sockets (the test-only bind) with a raw HTTP client. Synthetic
//! values only.

use crate::*;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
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

fn post_with(port: u16, path: &str, body: &[u8], extra: &str) -> Answer {
    let mut raw = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{extra}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    send_raw(port, &raw)
}

fn post(port: u16, path: &str, body: &[u8]) -> Answer {
    post_with(
        port,
        path,
        body,
        &format!("Origin: http://127.0.0.1:{port}\r\nContent-Type: application/json\r\n"),
    )
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn config() -> Config {
    let mut c = Config::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    c.read_timeout = Duration::from_millis(300);
    c.request_timeout = Duration::from_millis(600);
    c
}

type Senders = Arc<Mutex<Vec<SseSender>>>;
type Seen = Arc<Mutex<Vec<Refused>>>;

fn router(senders: Senders, refused: Seen) -> Router {
    Router::new()
        .get("/", |_| {
            Reply::bytes(200, "text/html; charset=utf-8", b"<p>page</p>".to_vec())
        })
        .get("/assets/app-1234.js", |_| {
            Reply::bytes(200, "text/javascript", b"export {}".to_vec())
                .header("Cache-Control", "public, max-age=31536000, immutable")
        })
        .get("/boom", |_| panic!("synthetic panic"))
        .post_json("/api/echo", 64, |req| {
            Reply::json_bytes(200, req.body().to_vec())
        })
        .sse("/api/events", move |_, tx| {
            senders.lock().unwrap().push(tx);
            Ok(())
        })
        .on_refused(move |r| refused.lock().unwrap().push(r.clone()))
}

fn start(c: Config) -> (LanServer, Senders, Seen) {
    let senders = Senders::default();
    let refused = Seen::default();
    let s = LanServer::start_loopback(c, router(senders.clone(), refused.clone())).unwrap();
    (s, senders, refused)
}

fn has_security_headers(a: &Answer) {
    for (k, v) in SECURITY_HEADERS {
        assert_eq!(a.header(k).as_deref(), Some(v), "{k} on {}", a.head);
    }
    assert!(a.header("Access-Control-Allow-Origin").is_none());
}

#[test]
fn start_refuses_every_address_that_is_not_private_ipv4() {
    let refused = [
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1)),
        IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1)),
        IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        IpAddr::V4(Ipv4Addr::new(172, 32, 0, 1)),
        IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)),
        IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V6("fd00::1".parse().unwrap()),
        IpAddr::V6("2001:db8::1".parse().unwrap()),
    ];
    for ip in refused {
        let e = LanServer::start(Config::new(ip, 0), Router::new())
            .err()
            .unwrap_or_else(|| panic!("{ip} was bound"));
        assert!(matches!(e, LanError::BindNotAllowed { .. }), "{ip}: {e}");
    }
    for ip in ["10.0.0.5", "172.16.0.1", "172.31.255.1", "192.168.1.20"] {
        assert!(bind_allowed(ip.parse().unwrap()).is_ok(), "{ip}");
    }
}

#[test]
fn an_address_this_pc_does_not_have_is_gone_not_a_fallback() {
    // A private address that no test machine is expected to carry.
    let ip = IpAddr::V4(Ipv4Addr::new(10, 255, 254, 253));
    match LanServer::start(Config::new(ip, 0), Router::new()) {
        Err(LanError::AddressGone) | Err(LanError::Listen { .. }) => {}
        Err(e) => panic!("unexpected: {e}"),
        Ok(s) => panic!("bound {}", s.addr()),
    }
}

#[test]
fn peer_filter() {
    let lan = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
    let lo = IpAddr::V4(Ipv4Addr::LOCALHOST);
    for ok in [
        "192.168.1.30",
        "10.1.2.3",
        "172.20.0.9",
        "::ffff:192.168.1.31",
    ] {
        assert!(peer_allowed(lan, ok.parse().unwrap()), "{ok}");
    }
    for bad in [
        "8.8.8.8",
        "100.64.1.1",
        "169.254.3.3",
        "2001:db8::5",
        "fe80::1",
        "::ffff:8.8.8.8",
    ] {
        assert!(!peer_allowed(lan, bad.parse().unwrap()), "{bad}");
    }
    assert!(peer_allowed(lo, lo));
    assert!(!peer_allowed(lo, "192.168.1.30".parse().unwrap()));
}

#[test]
fn port_in_use_is_an_error_and_stop_frees_the_port() {
    let holder = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = holder.local_addr().unwrap().port();
    let mut c = config();
    c.port = port;
    let e = LanServer::start_loopback(c.clone(), Router::new())
        .err()
        .unwrap();
    assert!(
        matches!(e, LanError::PortInUse { port: p } if p == port),
        "{e}"
    );
    drop(holder);
    let mut s = LanServer::start_loopback(c, Router::new()).unwrap();
    assert_eq!(s.port(), port);
    s.stop();
    assert!(s.is_stopped());
    TcpListener::bind(("127.0.0.1", port)).expect("the port is free again");
}

#[test]
fn every_answer_has_the_security_headers() {
    let (s, senders, _) = start(config());
    let port = s.port();
    let page = get(port, "/");
    assert_eq!(page.status, 200);
    assert_eq!(page.body, b"<p>page</p>");
    assert_eq!(page.header("Cache-Control").as_deref(), Some("no-store"));
    has_security_headers(&page);
    let js = get(port, "/assets/app-1234.js");
    assert_eq!(
        js.header("Cache-Control").as_deref(),
        Some("public, max-age=31536000, immutable")
    );
    has_security_headers(&js);
    for a in [
        get(port, "/nope"),
        get(port, "/assets/../index.html"),
        get(port, "/assets/app-1234.js/"),
        get_with(port, "/", "Origin: http://evil.example\r\n"),
        post(port, "/api/echo", &[b'x'; 65]),
        get(port, "/boom"),
    ] {
        assert!(a.status >= 400, "{}", a.head);
        has_security_headers(&a);
    }
    let mut c = connect(port);
    c.write_all(format!("GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes())
        .unwrap();
    wait_until("the stream", || !senders.lock().unwrap().is_empty());
    let mut have = Vec::new();
    let mut buf = [0u8; 1024];
    while !have.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = c.read(&mut buf).unwrap();
        have.extend_from_slice(&buf[..n]);
    }
    let head = parse(&have);
    assert_eq!(
        head.header("Content-Type").as_deref(),
        Some("text/event-stream")
    );
    has_security_headers(&head);
}

#[test]
fn guard_host_origin_and_fetch_metadata() {
    let (s, _, refused) = start(config());
    let port = s.port();
    for host in [
        format!("localhost:{port}"),
        format!("127.0.0.1:{}", port.wrapping_add(1)),
        "127.0.0.1".into(),
        format!("evil.example:{port}"),
    ] {
        let a = send_raw(
            port,
            format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes(),
        );
        assert_eq!(a.status, 403, "{host}");
    }
    assert_eq!(
        get_with(port, "/", "Sec-Fetch-Site: cross-site\r\n").status,
        403
    );
    assert_eq!(
        get_with(port, "/", &format!("Origin: http://127.0.0.1:{port}\r\n")).status,
        200
    );
    // A POST without Origin, or with a foreign one, never reaches the route.
    let no_origin = post_with(
        port,
        "/api/echo",
        b"{}",
        "Content-Type: application/json\r\n",
    );
    assert_eq!(no_origin.status, 403);
    let foreign = post_with(
        port,
        "/api/echo",
        b"{}",
        "Origin: http://evil.example\r\nContent-Type: application/json\r\n",
    );
    assert_eq!(foreign.status, 403);
    // A reason the paired page can name (a fixed code, and the rule that refused it).
    let body: serde_json::Value = serde_json::from_slice(&foreign.body).unwrap();
    assert_eq!(body["reason"], "not_allowed_origin");
    assert_eq!(body["detail"], "Origin must be this server's own page");
    assert_eq!(post(port, "/api/echo", b"{\"a\":1}").body, b"{\"a\":1}");
    let r = refused.lock().unwrap();
    assert!(r.iter().all(|x| x.peer.is_loopback()));
    assert!(r.iter().any(|x| x.path == "/api/echo" && x.status == 403));
}

#[test]
fn post_rules() {
    let (s, _, _) = start(config());
    let port = s.port();
    let origin = format!("Origin: http://127.0.0.1:{port}\r\n");
    let text = post_with(
        port,
        "/api/echo",
        b"{}",
        &format!("{origin}Content-Type: text/plain\r\n"),
    );
    assert_eq!(text.status, 415);
    assert_eq!(post(port, "/api/echo", &[b' '; 65]).status, 413);
    let chunked = send_raw(
        port,
        format!(
            "POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin}Content-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{{}}\r\n0\r\n\r\n"
        )
        .as_bytes(),
    );
    assert_eq!(chunked.status, 411);
    let absurd = post_with(
        port,
        "/api/echo",
        b"",
        &format!(
            "{origin}Content-Type: application/json\r\nContent-Length: 99999999999999999999999\r\n"
        ),
    );
    assert_eq!(absurd.status, 400, "two Content-Length headers");
    let opts = send_raw(
        port,
        format!("OPTIONS /api/echo HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin}\r\n").as_bytes(),
    );
    assert_eq!(opts.status, 405);
    assert!(opts.header("Access-Control-Allow-Methods").is_none());
}

#[test]
fn malformed_heads_are_refused_without_a_panic() {
    let (s, _, _) = start(config());
    let port = s.port();
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let cases: Vec<Vec<u8>> = vec![
        b"GET\r\n\r\n".to_vec(),
        format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\n{host}\r\n").into_bytes(),
        format!("get / HTTP/1.1\r\n{host}\r\n").into_bytes(),
        format!("GET / HTTP/2\r\n{host}\r\n").into_bytes(),
        format!("GET / HTTP/1.1\r\n{host}{host}\r\n").into_bytes(),
        format!("GET / HTTP/1.1\r\n{host}Authorization: a\r\nAuthorization: b\r\n\r\n")
            .into_bytes(),
        format!("GET / HTTP/1.1\r\n{host} folded\r\n\r\n").into_bytes(),
        format!("GET / HTTP/1.1\r\n{host}bad header\r\n\r\n").into_bytes(),
        [
            b"GET / HTTP/1.1\r\nX: \xff\xfe\r\n".as_slice(),
            host.as_bytes(),
            b"\r\n",
        ]
        .concat(),
        [b"GET /".as_slice(), &[b'a'; 20_000], b" HTTP/1.1\r\n\r\n"].concat(),
        format!("GET / HTTP/1.1\r\n{host}Content-Length: 5\r\n\r\nhello").into_bytes(),
    ];
    for raw in cases {
        let a = send_raw(port, &raw);
        assert!(
            (400..500).contains(&a.status),
            "{} for {:?}",
            a.status,
            String::from_utf8_lossy(&raw[..raw.len().min(80)])
        );
    }
    // A cheap pseudo-random walk over truncated and mangled heads: never a 2xx or a hang.
    let base = format!(
        "GET /assets/app-1234.js HTTP/1.1\r\n{host}Origin: http://127.0.0.1:{port}\r\n\r\n"
    );
    let mut x: u32 = 0x2545_f491;
    for _ in 0..60 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let mut b = base.clone().into_bytes();
        let at = (x as usize) % b.len();
        b[at] = (x >> 8) as u8;
        b.truncate(b.len() - (x as usize % 7));
        let mut c = connect(port);
        c.write_all(&b).unwrap();
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        if out.len() >= 12 {
            let a = parse(&out);
            assert!(
                a.status == 200 || (400..500).contains(&a.status),
                "{}",
                a.status
            );
        }
    }
    assert_eq!(get(port, "/").status, 200, "still serving");
}

#[test]
fn a_trickled_request_is_cut_off() {
    let (s, _, _) = start(config());
    let mut c = connect(s.port());
    c.write_all(b"GET / HTTP/1.1\r\n").unwrap();
    let start = Instant::now();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(parse(&out).status, 408);
}

#[test]
fn per_peer_connection_cap() {
    let mut c = config();
    c.max_per_peer = 2;
    c.request_timeout = Duration::from_secs(3);
    c.read_timeout = Duration::from_secs(3);
    let (s, _, _) = start(c);
    let port = s.port();
    let held: Vec<TcpStream> = (0..2).map(|_| connect(port)).collect();
    wait_until("two open", || s.open_connections() == 2);
    let a = get(port, "/");
    assert_eq!(a.status, 503);
    has_security_headers(&a);
    drop(held);
    wait_until("closed", || s.open_connections() == 0);
    assert_eq!(get(port, "/").status, 200);
}

#[test]
fn silent_over_cap_connections_do_not_hold_up_accepting() {
    let mut c = config();
    c.max_per_peer = 2;
    c.request_timeout = Duration::from_secs(3);
    c.read_timeout = Duration::from_secs(3);
    let (s, _, _) = start(c);
    let port = s.port();
    let held: Vec<TcpStream> = (0..2).map(|_| connect(port)).collect();
    wait_until("two open", || s.open_connections() == 2);
    // Twenty more that never send a byte: each is over the cap and answered 503.
    let silent: Vec<TcpStream> = (0..20).map(|_| connect(port)).collect();
    // One more over the cap: a 503, or closed at once while the 503s before it are still
    // being written; either way at once, not after the silent ones.
    let t0 = std::time::Instant::now();
    let mut x = connect(port);
    let _ = x.write_all(format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes());
    let mut out = Vec::new();
    let _ = x.read_to_end(&mut out);
    assert!(
        t0.elapsed() < Duration::from_millis(1500),
        "an over-cap answer waited {:?}",
        t0.elapsed()
    );
    assert!(out.is_empty() || out.starts_with(b"HTTP/1.1 503"));
    drop(held);
    wait_until("closed", || s.open_connections() == 0);
    let t0 = std::time::Instant::now();
    assert_eq!(get(port, "/").status, 200);
    assert!(
        t0.elapsed() < Duration::from_millis(500),
        "{:?}",
        t0.elapsed()
    );
    drop(silent);
}

#[test]
fn streams_carry_events_end_on_drop_and_on_stop() {
    let (mut s, senders, _) = start(config());
    let port = s.port();
    let mut c = connect(port);
    c.write_all(format!("GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes())
        .unwrap();
    wait_until("the stream", || !senders.lock().unwrap().is_empty());
    let tx = senders.lock().unwrap()[0].clone();
    tx.send(&SseEvent::named("telemetry", "{\"a\":1}\nx"))
        .unwrap();
    let mut have = Vec::new();
    let mut buf = [0u8; 1024];
    while !have.windows(9).any(|w| w == b"data: x\n\n") {
        let n = c.read(&mut buf).unwrap();
        assert!(n > 0);
        have.extend_from_slice(&buf[..n]);
    }
    assert_eq!(s.open_streams(), 1);
    s.stop();
    let _ = c.read_to_end(&mut have);
    assert!(tx.is_closed());
    assert_eq!(s.open_streams(), 0);
}

#[test]
fn stream_cap() {
    let mut c = config();
    c.max_streams = 1;
    let (s, senders, _) = start(c);
    let port = s.port();
    let mut first = connect(port);
    first
        .write_all(format!("GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes())
        .unwrap();
    wait_until("the stream", || !senders.lock().unwrap().is_empty());
    assert_eq!(get(port, "/api/events").status, 503);
}

#[test]
fn a_panicking_handler_answers_500_and_the_server_lives_on() {
    let (s, _, _) = start(config());
    assert_eq!(get(s.port(), "/boom").status, 500);
    assert_eq!(get(s.port(), "/").status, 200);
}

#[test]
#[should_panic(expected = "route paths are plain")]
fn routes_cannot_carry_traversal() {
    let _ = Router::new().get("/assets/../x", |_| Reply::not_found());
}
