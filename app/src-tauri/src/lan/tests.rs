//! LAN view over a real loopback socket (`starorg-lan`'s `test-loopback`; a port the system
//! picks), on the mock backend. Synthetic values only: the balance, the name, the device
//! names and every handle below are made up.

use super::*;
use crate::contract::mock::MockBackend;
use pairing::{Via, device};
use starorg_lan::crypto::{b64url, hex, hmac_sha256};
use std::io::{Read, Write};
use std::net::TcpStream;

const FAKE_BALANCE: &str = "987650001";
const FAKE_NAME: &str = "Fake_Pilot_Zq9";
/// Another (made-up) player, the giver of a contract they made.
const OTHER_HANDLE: &str = "Other_Handle_Qx7";

/// A fresh device nonce from the OS random source (22 base64url characters): the tests only
/// need "some nonce", never a fixed one.
pub(super) fn random_nonce() -> String {
    b64url(&starorg_lan::crypto::random_bytes::<16>().expect("the OS random source"))
}

/// A fresh 32-byte key from the OS random source.
pub(super) fn random_key() -> [u8; 32] {
    starorg_lan::crypto::random_bytes::<32>().expect("the OS random source")
}

/// One random nonce for the whole test run, for tests that send the same nonce twice.
pub(super) fn nonce() -> &'static str {
    static N: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    N.get_or_init(random_nonce)
}

/// One random device key for the whole test run.
pub(super) fn key() -> &'static [u8; 32] {
    static K: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    K.get_or_init(random_key)
}

fn secret_frame() -> Value {
    json!({
        "game": {"state": "GAME_STATE_IN_GAME"},
        "actor": {
            "state": {
                "uec_balance": FAKE_BALANCE,
                "player_name": FAKE_NAME,
                "crew_role": "ACTOR_CREW_ROLE_PILOT",
                "tracked_contract": {
                    "contract_id": "c-0001",
                    "details": {"title": "Escort for a friend", "giver": OTHER_HANDLE},
                },
            },
            "vitals": {"heart_rate": 71.5}
        },
    })
}

/// A frame event carrying the fake balance and name, and a Game.log view with People.
fn secret_events() -> (Vec<TelemetryEvent>, Vec<String>) {
    let frame = starorg_telemetry::frames::Frame {
        seq: 1,
        received_ms: 1_700_000_000_000,
        snapshot: Default::default(),
        raw: secret_frame(),
    };
    let ev = TelemetryEvent::of(
        3,
        starorg_telemetry::live::LiveEvent::Frame(Box::new(frame)),
    );
    let mut log = starorg_telemetry::gamelog::GameLog::new(true);
    for l in starorg_telemetry::gamelog::mock::session_lines(1_000_000, true) {
        log.fold_line(&l);
    }
    let view = log.view("mock", true, 0);
    let people = view.people.as_ref().expect("the fixture lists people");
    let mut handles: Vec<String> = people.people.iter().map(|p| p.name.clone()).collect();
    handles.extend(people.self_name.clone());
    assert!(!handles.is_empty());
    (vec![ev, TelemetryEvent::gamelog(3, view)], handles)
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
    }
}

fn connect(port: u16) -> TcpStream {
    let c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c
}

fn raw(port: u16, method: &str, path: &str, auth: Option<&str>, body: &[u8]) -> Answer {
    let mut c = connect(port);
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    if method == "POST" {
        head.push_str(&format!(
            "Origin: http://127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    if let Some(a) = auth {
        head.push_str(&format!("Authorization: {a}\r\n"));
    }
    head.push_str("\r\n");
    c.write_all(head.as_bytes()).unwrap();
    c.write_all(body).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let text = String::from_utf8(out).unwrap();
    let (h, b) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = h
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Answer {
        status,
        head: h.to_owned(),
        body: b.to_owned(),
    }
}

fn post(port: u16, path: &str, body: &Value) -> Answer {
    raw(port, "POST", path, None, body.to_string().as_bytes())
}

/// The mock backend with an available LAN host on loopback.
struct Lan {
    b: Arc<MockBackend>,
    port: u16,
}

impl Lan {
    fn new() -> Self {
        let mut b = MockBackend::default();
        b.telemetry.set_lan(LanHost::loopback_for_tests());
        let b = Arc::new(b);
        let weak: BackendRef = Arc::downgrade(&b) as _;
        let lan = b.telemetry.lan().clone();
        lan.attach_backend(weak);
        let changes = lan.sync(Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2)), 0)));
        assert!(
            matches!(changes[..], [LanChange::Started { .. }]),
            "{changes:?}"
        );
        let port = lan.addr().expect("listening").port();
        Self { b, port }
    }

    fn host(&self) -> LanHost {
        self.b.telemetry.lan().clone()
    }

    fn status(&self) -> LanStatus {
        self.host().status(
            LanSettings {
                enabled: true,
                bind: Some("192.168.1.2".into()),
                port: self.port,
            },
            true,
        )
    }

    /// Pair a device by the QR route (the PC accepts) and open a session.
    fn pair(&self, name: &str) -> Dev {
        self.host().pair_begin().unwrap();
        let p = self.status().pairing.expect("window open");
        let secret = p.url.split("#q=").nth(1).unwrap().to_owned();
        let key = device::key(Via::Qr, &secret);
        let proof = hex(&pairing::proof(&key, nonce(), name));
        let a = post(
            self.port,
            "/api/pair",
            &json!({"nonce": nonce(), "name": name, "via": "qr", "proof": proof}),
        );
        assert_eq!(a.status, 200, "{}", a.body);
        let v = a.json();
        let request = v["request"].as_str().unwrap().to_owned();
        let server_nonce = v["server_nonce"].as_str().unwrap().to_owned();
        let pending = self.status().request.expect("the PC sees the request");
        assert_eq!(pending.name, name);
        assert_eq!(
            pending.check,
            pairing::check_number(&key, nonce(), &server_nonce),
            "both sides show the same check number"
        );
        let wp = hex(&pairing::wait_proof(&key, &request));
        let wait = post(
            self.port,
            "/api/pair/wait",
            &json!({"request": request, "proof": wp}),
        );
        assert_eq!(wait.json()["state"], json!("waiting"));
        assert_eq!(
            self.host().pair_decide(&request, true).unwrap().as_deref(),
            Some(name)
        );
        let w = post(
            self.port,
            "/api/pair/wait",
            &json!({"request": request, "proof": wp}),
        )
        .json();
        assert_eq!(w["state"], json!("accepted"));
        let id = w["device"].as_str().unwrap().to_owned();
        let kd = device::unwrap(
            &key,
            nonce(),
            &server_nonce,
            &id,
            w["wrap"].as_str().unwrap(),
            w["tag"].as_str().unwrap(),
        )
        .expect("the tag checks out");
        let mut d = Dev {
            port: self.port,
            id,
            kd,
            sid: String::new(),
            ks: [0; 32],
            n: 0,
        };
        d.open();
        d
    }
}

impl Drop for Lan {
    fn drop(&mut self) {
        self.b.telemetry.lan().sync(None);
    }
}

/// A paired device's side.
struct Dev {
    port: u16,
    id: String,
    kd: [u8; 32],
    sid: String,
    ks: [u8; 32],
    n: u64,
}

impl Dev {
    /// A fresh challenge and the signed open body for it.
    fn open_body(&self) -> Value {
        let c = post(self.port, "/api/session/challenge", &json!({}));
        assert_eq!(c.status, 200, "{}", c.body);
        let challenge = c.json()["challenge"].as_str().unwrap().to_owned();
        let nonce = random_nonce();
        let mac = hex(&auth::open_mac(&self.kd, &nonce, &challenge));
        json!({"device": self.id, "nonce": nonce, "challenge": challenge, "mac": mac})
    }

    fn open(&mut self) {
        let body = self.open_body();
        let nonce = body["nonce"].as_str().unwrap().to_owned();
        let a = post(self.port, "/api/session", &body);
        assert_eq!(a.status, 200, "{}", a.body);
        let v = a.json();
        self.sid = v["sid"].as_str().unwrap().to_owned();
        self.ks = auth::session_key(&self.kd, &nonce, v["server_nonce"].as_str().unwrap());
        self.n = 0;
    }

    fn auth(&mut self, method: &str, path: &str, body: &[u8]) -> String {
        self.n += 1;
        let c = auth::canonical(method, path, &self.sid, self.n, body);
        format!(
            "CodexLan sid={},n={},mac={}",
            self.sid,
            self.n,
            hex(&hmac_sha256(&self.ks, c.as_bytes()))
        )
    }

    fn call(&mut self, name: &str, body: &Value) -> Answer {
        let path = format!("/api/c/{name}");
        let b = body.to_string();
        let a = self.auth("POST", &path, b.as_bytes());
        raw(self.port, "POST", &path, Some(&a), b.as_bytes())
    }

    /// Opens the event stream: the connection and the head.
    fn events(&mut self) -> (TcpStream, String) {
        let a = self.auth("GET", "/api/events", b"");
        let mut c = connect(self.port);
        write!(
            c,
            "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAccept: text/event-stream\r\nAuthorization: {a}\r\n\r\n",
            self.port
        )
        .unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(c.read(&mut byte).unwrap(), 1, "stream head");
            head.push(byte[0]);
        }
        (c, String::from_utf8(head).unwrap())
    }
}

/// Reads from a stream until `f` holds for what came, the stream ends or 5 s pass.
fn read_until(c: &mut TcpStream, f: impl Fn(&str) -> bool) -> (String, bool) {
    let mut buf = String::new();
    let mut chunk = [0u8; 65536];
    let t0 = Instant::now();
    while !f(&buf) && t0.elapsed() < Duration::from_secs(5) {
        match c.read(&mut chunk) {
            Ok(0) | Err(_) => return (buf, true),
            Ok(k) => buf.push_str(&String::from_utf8_lossy(&chunk[..k])),
        }
    }
    (buf, false)
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t0 = Instant::now();
    while !f() {
        assert!(t0.elapsed() < Duration::from_secs(5), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn pair_session_events_trigger_not_served_remove_and_stop() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    assert_eq!(lan.status().devices.len(), 1);
    assert!(lan.status().pairing.is_none(), "the window closed");

    // A served view.
    let a = d.call("telemetry_status", &json!({}));
    assert_eq!(a.status, 200, "{}", a.body);
    assert_eq!(a.json()["endpoint"], json!(""));

    // Game actions are not served in this version: no route at all.
    let a = d.call("telemetry_trigger", &json!({"req": {"action": "x"}}));
    assert_eq!(a.status, 404);
    // Neither is anything else outside the served list.
    for name in [
        "telemetry_start",
        "telemetry_configure",
        "get_settings",
        "lan_status",
    ] {
        assert_eq!(d.call(name, &json!({})).status, 404, "{name}");
    }

    // Events: the projected stream.
    let (mut c, head) = d.events();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    until("the stream counted", || lan.host().open_streams() == 1);
    let (evs, _) = secret_events();
    let tap = lan.host().tap();
    tap.offer(&evs[0]);
    let (got, _) = read_until(&mut c, |b| b.contains("heart_rate"));
    assert!(got.contains("event: telemetry"), "{got}");
    assert!(!got.contains(FAKE_BALANCE) && !got.contains(FAKE_NAME));

    // Remove the device on the PC: its requests get 401 and its stream ends.
    assert_eq!(
        lan.host().device_remove(&d.id).unwrap().as_deref(),
        Some("Test tablet")
    );
    let a = d.call("telemetry_status", &json!({}));
    assert_eq!(a.status, 401);
    assert_eq!(a.json(), json!({"error": "unauthorized"}));
    let (_, ended) = read_until(&mut c, |_| false);
    assert!(ended, "the stream closed");
    assert_eq!(lan.host().open_streams(), 0);

    // Stop frees the port.
    let port = lan.port;
    let changes = lan.host().sync(None);
    assert!(matches!(changes[..], [LanChange::Stopped { .. }]));
    assert!(lan.host().addr().is_none());
    std::net::TcpListener::bind(("127.0.0.1", port)).expect("the port is free");
}

#[test]
fn canary_no_secret_in_any_served_byte() {
    let lan = Lan::new();
    let mut d = lan.pair("Canary phone");
    let (evs, handles) = secret_events();
    let mut forbidden: Vec<String> = vec![
        FAKE_BALANCE.into(),
        FAKE_NAME.into(),
        OTHER_HANDLE.into(),
        "uec_balance".into(),
        "player_name".into(),
        "tracked_contract\":{\"contract_id".into(),
    ];
    forbidden.extend(handles);
    let check = |what: &str, text: &str| {
        for f in &forbidden {
            assert!(!text.contains(f.as_str()), "{what} carries {f:?}");
        }
    };

    // The projections themselves.
    for e in &evs {
        check("remote_event", &project::remote_event(e).to_string());
    }
    let st = lan.b.telemetry_status().unwrap();
    let s = project::remote_status(&st).to_string();
    check("remote_status", &s);
    for c in &st.channels {
        if !c.user_cfg.is_empty() {
            assert!(!s.contains(&c.user_cfg), "a USER.cfg path");
        }
    }
    if !st.endpoint.is_empty() {
        assert!(!s.contains(&st.endpoint), "the endpoint");
    }

    // Every served command over the socket.
    for name in project::REMOTE_SERVED {
        let a = d.call(name, &json!({}));
        assert_eq!(a.status, 200, "{name}: {}", a.body);
        check(name, &a.body);
        assert!(!a.body.contains("\"path\":\""), "{name} names a path");
        assert!(!a.body.contains("\"giver\":\""), "{name} names a giver");
    }

    // The stream, with the frame and the Game.log view.
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);
    let tap = lan.host().tap();
    for e in &evs {
        tap.offer(e);
    }
    let (got, _) = read_until(&mut c, |b| b.matches("event: telemetry").count() >= 2);
    assert!(got.matches("event: telemetry").count() >= 2, "{got}");
    check("/api/events", &got);
    assert!(got.contains("\"people\":null"));
}

#[test]
fn the_pump_cannot_press_and_trigger_is_never_served() {
    assert!(project::REMOTE_NEVER.contains(&"telemetry_trigger"));
    assert!(!project::REMOTE_SERVED.contains(&"telemetry_trigger"));
    assert!(project::remote_not_served().contains(&"telemetry_trigger"));
    // Structural: nothing in the LAN view's code calls a press. The pump holds only encoded
    // events; `serve` matches the served names and has no press arm.
    let pressing = [".trigger(", "telemetry_trigger(", "press("];
    for (file, src) in [
        ("lan.rs", include_str!("../lan.rs")),
        ("lan/project.rs", include_str!("project.rs")),
        ("lan/auth.rs", include_str!("auth.rs")),
        ("lan/pairing.rs", include_str!("pairing.rs")),
        ("lan/devices.rs", include_str!("devices.rs")),
        ("lan/assets.rs", include_str!("assets.rs")),
    ] {
        for bad in pressing {
            assert!(!src.contains(bad), "{file} calls {bad}");
        }
    }
    // A Windows checkout has CRLF line ends.
    let lan = include_str!("../lan.rs").replace("\r\n", "\n");
    let pump = lan
        .split("\nfn pump(")
        .nth(1)
        .and_then(|s| s.split("\n}\n").next())
        .expect("the pump");
    assert!(!pump.contains("backend"), "the pump reaches the backend");
}

#[test]
fn served_and_not_served_cover_every_command() {
    let names = crate::contract::COMMAND_NAMES;
    for s in project::REMOTE_SERVED {
        assert!(names.contains(s), "{s} is not a command");
    }
    for n in project::REMOTE_NEVER {
        assert!(names.contains(n), "{n} is not a command");
        assert!(!project::REMOTE_SERVED.contains(n), "{n} is both");
    }
    let not = project::remote_not_served();
    assert_eq!(not.len() + project::REMOTE_SERVED.len(), names.len());
    // Every served name is answered by serve(); every other name is refused by it.
    let b = MockBackend::default();
    for s in project::REMOTE_SERVED {
        assert!(serve(&b, s, &json!({})).is_ok(), "{s}");
    }
    for n in not {
        assert_eq!(serve(&b, n, &json!({})), Err("not_served"), "{n}");
    }
}

#[test]
fn unsigned_replayed_and_forged_requests_are_401_and_failures_block() {
    let lan = Lan::new();
    let mut d = lan.pair("Test phone");
    let body = b"{}";
    let path = "/api/c/telemetry_status";
    assert_eq!(raw(lan.port, "POST", path, None, body).status, 401);
    let a = d.auth("POST", path, body);
    assert_eq!(raw(lan.port, "POST", path, Some(&a), body).status, 200);
    assert_eq!(
        raw(lan.port, "POST", path, Some(&a), body).status,
        401,
        "the same request again"
    );
    let a = d.auth("POST", path, b"{\"x\":1}");
    assert_eq!(
        raw(lan.port, "POST", path, Some(&a), body).status,
        401,
        "signed for another body"
    );
    let mut forged = d.open_body();
    forged["mac"] = json!("00".repeat(32));
    let bad = post(lan.port, "/api/session", &forged);
    assert_eq!(bad.status, 401);
    let mut blocked = false;
    for _ in 0..auth::FAIL_MAX {
        let a = raw(lan.port, "POST", path, None, body);
        if a.status == 429 {
            blocked = true;
            assert_eq!(a.header("Retry-After").as_deref(), Some("60"));
            break;
        }
        assert_eq!(a.status, 401);
    }
    assert!(blocked, "10 failures in a minute block the address");
    let a = d.auth("POST", path, body);
    assert_eq!(raw(lan.port, "POST", path, Some(&a), body).status, 429);
}

#[test]
fn pairing_closed_is_a_constant_403_and_bad_proofs_close_the_window() {
    let lan = Lan::new();
    let try_pair = |proof: &str| {
        post(
            lan.port,
            "/api/pair",
            &json!({"nonce": nonce(), "name": "x", "via": "code", "proof": proof}),
        )
    };
    let refused = json!({"error": "pairing_refused"});
    let closed = try_pair(&"00".repeat(32));
    assert_eq!((closed.status, closed.json()), (403, refused.clone()));
    let w = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": "abc", "proof": ""}),
    );
    assert_eq!((w.status, w.json()), (403, refused.clone()));

    lan.host().pair_begin().unwrap();
    for _ in 0..pairing::MAX_BAD_PER_PEER {
        let a = try_pair(&"00".repeat(32));
        assert_eq!((a.status, a.json()), (403, refused.clone()));
    }
    assert!(
        lan.status().pairing.is_none(),
        "closed after too many bad proofs"
    );
}

#[test]
fn every_answer_has_the_security_headers_and_no_cors() {
    let lan = Lan::new();
    for a in [
        raw(lan.port, "GET", "/", None, b""),
        raw(lan.port, "GET", "/nope", None, b""),
        raw(lan.port, "POST", "/api/c/telemetry_status", None, b"{}"),
        post(lan.port, "/api/pair", &json!({})),
    ] {
        for (k, v) in starorg_lan::SECURITY_HEADERS {
            assert_eq!(a.header(k).as_deref(), Some(v), "{k} on {}", a.head);
        }
        assert!(a.header("Access-Control-Allow-Origin").is_none());
    }
}

#[test]
fn not_available_never_listens() {
    let h = LanHost::with_availability(false);
    let c = h.sync(Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2)), 0)));
    assert!(c.is_empty());
    assert!(h.addr().is_none());
    assert!(h.pair_begin().is_err());
    assert!(h.device_remove("0011223344556677").is_err());
}

#[test]
fn want_follows_the_switches_and_refuses_bad_addresses() {
    let home = || Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7)));
    let never = || -> Option<IpAddr> { panic!("no lookup for a typed address or while off") };
    let mut p = starorg_core::config::LanPrefs::default();
    assert_eq!(
        want(&p, true, 8765, 8766, never),
        Ok(None),
        "off by default"
    );
    p.enabled = true;
    assert_eq!(
        want(&p, false, 8765, 8766, never),
        Ok(None),
        "telemetry off"
    );
    p.port = 8767;
    assert_eq!(
        want(&p, true, 8765, 8766, home),
        Ok(Some((IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7)), 8767))),
        "automatic by default"
    );
    assert_eq!(want(&p, true, 8765, 8766, || None), Err(NO_NETWORK.into()));
    for bad in [
        "0.0.0.0",
        "127.0.0.1",
        "8.8.8.8",
        "169.254.1.1",
        "100.64.0.1",
        "::1",
        "x",
    ] {
        p.bind = Some(bad.into());
        assert!(want(&p, true, 8765, 8766, never).is_err(), "{bad}");
    }
    p.bind = Some("192.168.1.20".into());
    assert_eq!(
        want(&p, true, 8765, 8766, never),
        Ok(Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)), 8767))),
        "a typed address wins"
    );
    p.port = 8765;
    assert!(
        want(&p, true, 8765, 8766, never).is_err(),
        "the game's port"
    );
}

#[test]
fn the_automatic_address_is_a_private_one_or_none() {
    let v4 = |a, b, c, d| Some(IpAddr::V4(Ipv4Addr::new(a, b, c, d)));
    for ok in [
        v4(10, 1, 2, 3),
        v4(172, 16, 0, 9),
        v4(172, 31, 255, 1),
        v4(192, 168, 1, 20),
    ] {
        assert_eq!(automatic_address(ok), Ok(ok.unwrap()), "{ok:?}");
    }
    for none in [None, v4(0, 0, 0, 0), v4(127, 0, 0, 1)] {
        assert_eq!(automatic_address(none), Err(NO_NETWORK.into()), "{none:?}");
    }
    for vpn in [
        v4(100, 64, 0, 1),
        v4(169, 254, 1, 1),
        v4(8, 8, 8, 8),
        v4(172, 32, 0, 1),
        Some(IpAddr::V6(std::net::Ipv6Addr::new(
            0xfd00, 0, 0, 0, 0, 0, 0, 1,
        ))),
    ] {
        assert_eq!(automatic_address(vpn), Err(NOT_PRIVATE.into()), "{vpn:?}");
    }
    // The message names no address (it reaches Activity).
    assert!(!NOT_PRIVATE.chars().any(|c| c.is_ascii_digit()));
}

#[test]
fn the_default_route_lookup_sends_nothing_and_answers_an_ipv4_address_or_none() {
    // No packet: UDP connect only picks a route. Offline machines answer None.
    if let Some(ip) = default_route_ipv4() {
        assert!(ip.is_ipv4(), "{ip}");
    }
}

#[test]
fn activity_lines_name_the_port_only() {
    let lan = Lan::new();
    for l in [
        LanChange::Started { port: lan.port }.activity_line(),
        LanChange::Stopped { port: lan.port }.activity_line(),
    ] {
        assert!(l.starts_with("LAN view: "));
        assert!(!l.contains("127.0.0.1") && !l.contains("192.168."), "{l}");
    }
}

/// The projections keep every field of the types the pages read (with safe values), so the
/// paired page parses them as it parses the window's own.
#[test]
fn projections_keep_the_shape_of_the_types() {
    fn keys(v: &Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }
    let b = MockBackend::default();
    let first = b.telemetry_status().unwrap().channels[0].clone();
    b.telemetry_host().start_mock(
        crate::contract::types::ChannelRef {
            install: first.install.clone(),
            channel: first.channel.clone(),
        },
        Arc::new(|_| {}),
    );
    let st = b.telemetry_status().unwrap();
    assert!(st.streaming.is_some());
    let full = serde_json::to_value(&st).unwrap();
    let p = project::remote_status(&st);
    assert_eq!(keys(&p), keys(&full));
    assert_eq!(keys(&p["settings"]), keys(&full["settings"]));
    if let (Some(a), Some(f)) = (p["channels"].get(0), full["channels"].get(0)) {
        assert_eq!(keys(a), keys(f));
        assert_eq!(keys(&a["telemetry_line"]), keys(&f["telemetry_line"]));
    }
    if !full["streaming"].is_null() {
        assert_eq!(keys(&p["streaming"]), keys(&full["streaming"]));
        // The opaque install id still names the channel the stream reads.
        let ch = p["channels"].as_array().unwrap();
        assert!(ch.iter().any(|c| c["install"] == p["streaming"]["install"]
            && c["channel"] == p["streaming"]["channel"]));
        assert!(!p.to_string().contains(&format!("\"{}\"", first.install)));
    }
    let (evs, _) = secret_events();
    for e in &evs {
        let full = serde_json::to_value(e).unwrap();
        let p = project::remote_event(e);
        assert_eq!(keys(&p), keys(&full));
        for k in ["frame", "gamelog"] {
            if !full[k].is_null() {
                assert_eq!(keys(&p[k]), keys(&full[k]), "{k}");
            }
        }
    }
    b.telemetry_host().stop();
}

#[test]
fn givers_are_emptied_at_any_depth_and_the_tracked_contract_never_leaves_the_frame() {
    let v = project::scrub(json!({
        "active": [{"title": "Haul", "giver": OTHER_HANDLE, "rows": [{"giver": OTHER_HANDLE}]}],
        "tracked_contract": {"giver": null},
    }));
    assert!(!v.to_string().contains(OTHER_HANDLE), "{v}");
    assert_eq!(v["active"][0]["giver"], Value::Null);
    let (evs, _) = secret_events();
    let p = project::remote_event(&evs[0]);
    let st = &p["frame"]["raw"]["actor"]["state"];
    assert!(st.get("tracked_contract").is_none(), "{st}");
    assert_eq!(
        st["crew_role"],
        json!("ACTOR_CREW_ROLE_PILOT"),
        "the rest stays"
    );
}

/// Sends a request with extra header lines (each ending in `\r\n`).
fn raw_with(port: u16, method: &str, path: &str, extra: &str) -> Answer {
    let mut c = connect(port);
    write!(
        c,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{extra}Content-Length: 0\r\n\r\n"
    )
    .unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let text = String::from_utf8(out).unwrap();
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Answer {
        status,
        head: text.clone(),
        body: String::new(),
    }
}

#[test]
fn a_captured_session_open_cannot_be_sent_again_nor_end_the_device_s_session() {
    let lan = Lan::new();
    let mut d = lan.pair("Victim phone");
    // The device opens a session; someone on the network keeps the body.
    let captured = d.open_body();
    let a = post(lan.port, "/api/session", &captured);
    assert_eq!(a.status, 200, "{}", a.body);
    let nonce = captured["nonce"].as_str().unwrap();
    d.sid = a.json()["sid"].as_str().unwrap().to_owned();
    d.ks = auth::session_key(&d.kd, nonce, a.json()["server_nonce"].as_str().unwrap());
    d.n = 0;
    // Sent again, no session comes of it: not a 200, and not the 401 that would tell the page
    // its key is gone.
    for _ in 0..3 {
        let r = post(lan.port, "/api/session", &captured);
        assert_eq!(
            (r.status, r.json()),
            (409, json!({"error": "challenge_stale"}))
        );
    }
    assert_eq!(d.call("telemetry_status", &json!({})).status, 200);

    // With the device's stream open, many replays end nothing.
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);
    for _ in 0..40 {
        assert_eq!(post(lan.port, "/api/session", &captured).status, 409);
    }
    assert_eq!(d.call("telemetry_status", &json!({})).status, 200);
    assert_eq!(lan.host().open_streams(), 1);
    // The device's own new sessions never end the streaming one either.
    let streaming = (d.sid.clone(), d.ks, d.n);
    for _ in 0..auth::PER_DEVICE + 2 {
        let mut other = Dev {
            port: d.port,
            id: d.id.clone(),
            kd: d.kd,
            sid: String::new(),
            ks: [0; 32],
            n: 0,
        };
        other.open();
    }
    (d.sid, d.ks, d.n) = streaming;
    assert_eq!(d.call("telemetry_status", &json!({})).status, 200);
    let tap = lan.host().tap();
    tap.offer(&secret_events().0[0]);
    let (got, ended) = read_until(&mut c, |b| b.contains("heart_rate"));
    assert!(!ended && got.contains("heart_rate"), "the stream lives on");
    // A challenge is 16 random bytes, base64url (its other rules: `auth.rs` unit tests).
    let ch = post(lan.port, "/api/session/challenge", &json!({})).json();
    assert!(ch["challenge"].as_str().is_some_and(|c| c.len() == 22));
}

#[test]
fn refused_cross_site_requests_never_lock_a_paired_device_out() {
    let lan = Lan::new();
    let mut d = lan.pair("Test phone");
    for _ in 0..auth::FAIL_MAX + 5 {
        let a = raw_with(lan.port, "GET", "/", "Sec-Fetch-Site: cross-site\r\n");
        assert_eq!(a.status, 403, "{}", a.head);
        let a = raw_with(
            lan.port,
            "POST",
            "/api/c/telemetry_status",
            "Origin: http://example.invalid\r\nContent-Type: application/json\r\n",
        );
        assert_eq!(a.status, 403, "{}", a.head);
        let a = raw_with(
            lan.port,
            "POST",
            "/api/c/telemetry_status",
            &format!(
                "Origin: http://127.0.0.1:{}\r\nContent-Type: text/plain\r\n",
                lan.port
            ),
        );
        assert_eq!(a.status, 415, "{}", a.head);
    }
    assert_eq!(d.call("telemetry_status", &json!({})).status, 200);
}

#[test]
fn pair_wait_needs_the_pairing_key_and_a_busy_window_answers_the_constant_403() {
    let lan = Lan::new();
    lan.host().pair_begin().unwrap();
    let p = lan.status().pairing.expect("window open");
    let secret = p.url.split("#q=").nth(1).unwrap().to_owned();
    let key = device::key(Via::Qr, &secret);
    let proof = hex(&pairing::proof(&key, nonce(), "Phone"));
    let a = post(
        lan.port,
        "/api/pair",
        &json!({"nonce": nonce(), "name": "Phone", "via": "qr", "proof": proof}),
    );
    assert_eq!(a.status, 200, "{}", a.body);
    let request = a.json()["request"].as_str().unwrap().to_owned();
    let refused = json!({"error": "pairing_refused"});
    // A peer without the pairing key: the constant 403, never "busy".
    for body in [
        json!({}),
        json!({"nonce": nonce(), "name": "Phone", "via": "qr", "proof": "00".repeat(32)}),
    ] {
        let r = post(lan.port, "/api/pair", &body);
        assert_eq!((r.status, r.json()), (403, refused.clone()));
    }
    assert!(
        lan.status().request.is_some(),
        "the waiting device keeps its window"
    );
    lan.host().pair_decide(&request, true).unwrap();
    // The request id alone, as seen on the wire, does not get the answer.
    for body in [
        json!({"request": request}),
        json!({"request": request, "proof": "00".repeat(32)}),
    ] {
        let r = post(lan.port, "/api/pair/wait", &body);
        assert_eq!((r.status, r.json()), (403, refused.clone()));
    }
    let wp = hex(&pairing::wait_proof(&key, &request));
    let w = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": request, "proof": wp}),
    );
    assert_eq!(w.json()["state"], json!("accepted"));
}

/// Everything a stream sends in `d` (or until it ends).
fn read_for(c: &mut TcpStream, d: Duration) -> String {
    let mut buf = String::new();
    let mut chunk = [0u8; 65536];
    let t0 = Instant::now();
    while let Some(left) = d.checked_sub(t0.elapsed()) {
        c.set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .unwrap();
        match c.read(&mut chunk) {
            Ok(0) => break,
            Ok(k) => buf.push_str(&String::from_utf8_lossy(&chunk[..k])),
            Err(_) => {}
        }
    }
    buf
}

/// A frame event with a heart rate (no secret).
fn plain_frame(seq: u64) -> TelemetryEvent {
    let raw = json!({"actor": {"vitals": {"heart_rate": 70 + seq}}});
    TelemetryEvent::of(
        3,
        starorg_telemetry::live::LiveEvent::Frame(Box::new(starorg_telemetry::frames::Frame {
            seq,
            received_ms: 1_700_000_000_000 + seq,
            snapshot: Default::default(),
            raw,
        })),
    )
}

#[test]
fn events_reach_a_device_through_the_telemetry_host_and_nothing_is_built_without_a_stream() {
    let lan = Lan::new();
    let mut d = lan.pair("Host phone");
    let host = &lan.b.telemetry;
    let sink: crate::telemetry::Sink = Arc::new(|_| {});
    let target = crate::contract::types::ChannelRef {
        install: "inst".into(),
        channel: "LIVE".into(),
    };
    let s = host.test_live_game(target, &sink);
    // No stream open: the tap wants nothing.
    assert!(!lan.host().tap().wants());
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);
    assert!(lan.host().tap().wants());
    // A frame through the host's own delivery (the stream task's path), not the tap.
    let f = plain_frame(7).frame.unwrap();
    assert!(host.test_forward(&sink, s, starorg_telemetry::live::LiveEvent::Frame(f)));
    let (got, _) = read_until(&mut c, |b| b.contains("heart_rate"));
    assert!(got.contains("\"heart_rate\":77"), "{got}");
}

#[test]
fn frames_reach_a_device_at_most_five_a_second_replayed_ones_too() {
    let lan = Lan::new();
    let mut d = lan.pair("Rate phone");
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);
    let tap = lan.host().tap();
    let replay = |seq: u64| {
        let mut e = plain_frame(seq);
        e.replay = Some(crate::contract::telemetry::TelemetryReplayState {
            name: "synthetic.jsonl".into(),
            start_ms: 0,
            position_ms: seq * 25,
            duration_ms: 60_000,
            playing: true,
            speed: 4.0,
            ended: false,
        });
        e
    };
    for (what, make) in [
        ("live", &plain_frame as &dyn Fn(u64) -> TelemetryEvent),
        ("replayed", &replay),
    ] {
        let _ = read_for(&mut c, Duration::from_millis(300));
        let t0 = Instant::now();
        for seq in 1..=50 {
            tap.offer(&make(seq));
            std::thread::sleep(Duration::from_millis(20));
        }
        let got = read_for(&mut c, Duration::from_millis(300));
        let secs = t0.elapsed().as_secs_f64();
        let n = got.matches("event: telemetry").count();
        // One every 200 ms, and one more for the edges.
        let most = (secs / FRAME_INTERVAL.as_secs_f64()).ceil() as usize + 1;
        assert!(n >= 1 && n <= most, "{what}: {n} frames in {secs:.2} s");
        assert!(
            got.contains("\"heart_rate\":120"),
            "{what}: the last one wins"
        );
    }
}

#[test]
fn a_frame_s_alerts_and_link_arrive_whole_and_its_frame_goes_through_the_cap() {
    let ev = json!({
        "session": 3, "status": {"state": "connected"},
        "frame": {"seq": 1}, "replay": {"position_ms": 5},
        "alerts": [{"rule": "g_load"}], "gamelog": null, "context": {"mode": "pilot"},
    });
    let (frame, rest) = split_frame(ev);
    let (frame, rest) = (frame.unwrap(), rest.unwrap());
    assert_eq!(frame["frame"], json!({"seq": 1}));
    assert_eq!(frame["replay"], json!({"position_ms": 5}));
    assert_eq!(
        (&frame["status"], &frame["alerts"]),
        (&Value::Null, &json!([]))
    );
    assert_eq!(rest["alerts"], json!([{"rule": "g_load"}]));
    assert_eq!(rest["status"], json!({"state": "connected"}));
    assert!(rest["frame"].is_null() && rest["replay"].is_null());
    // A frame alone, or with a replay position only: one part, the capped one.
    let (f, r) = split_frame(
        json!({"frame": {"seq": 2}, "replay": {"position_ms": 9}, "alerts": [], "status": null, "gamelog": null}),
    );
    assert!(f.is_some() && r.is_none());
    // No frame: everything in order.
    let (f, r) = split_frame(json!({"frame": null, "status": {"state": "connecting"}}));
    assert!(f.is_none() && r.is_some());
}

#[test]
fn a_port_in_use_is_shown_as_such() {
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    let h = LanHost::loopback_for_tests();
    let changes = h.sync(Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2)), port)));
    assert!(
        matches!(changes[..], [LanChange::Failed { .. }]),
        "{changes:?}"
    );
    let s = h.status(
        LanSettings {
            enabled: true,
            bind: Some("192.168.1.2".into()),
            port,
        },
        true,
    );
    assert_eq!(s.state, LanState::PortInUse, "{s:?}");
    drop(held);
}

#[test]
fn passphrase_link_states_reach_a_device_with_source_names_only() {
    use starorg_telemetry::live::LinkStatus;
    let refused = LinkStatus::PassphraseRefused {
        tried: vec!["USER.cfg".into(), "typed".into()],
    };
    assert_eq!(
        project::remote_link(&refused),
        json!({"state": "passphrase_refused", "tried": ["USER.cfg", "typed"]})
    );
    // The same shape as the window gets.
    assert_eq!(
        project::remote_link(&refused),
        serde_json::to_value(&refused).unwrap()
    );
    assert_eq!(
        project::remote_link(&LinkStatus::NoPassphraseYet),
        json!({"state": "no_passphrase_yet"})
    );
}

/// The pairing QR code (stage 4): only while a window is open, the code of that window's URL,
/// a new one for each new window, gone once the window closes, is used or the server stops;
/// its secret is never in Activity or a debug dump.
#[test]
fn the_pairing_qr_follows_the_window() {
    use crate::contract::Backend;
    use crate::contract::lan::LanBackend;
    let lan = Lan::new();
    assert!(lan.host().pair_qr().is_none(), "no window, no code");
    assert!(lan.b.lan_pair_qr().unwrap().is_none());

    lan.b.lan_pair_begin().unwrap();
    let p = lan.status().pairing.expect("window open");
    let q = lan
        .b
        .lan_pair_qr()
        .unwrap()
        .expect("a code for the open window");
    assert_eq!(
        q.svg,
        qr::svg(&p.url).unwrap(),
        "the window's URL, nothing else"
    );
    assert!(q.expires_ms.abs_diff(p.expires_ms) < 1_000);
    let secret = p.url.split("#q=").nth(1).unwrap().to_owned();
    assert!(!q.svg.contains(&secret) && !q.svg.contains("#q="));
    let dump = format!("{q:?}");
    assert!(!dump.contains("svg") && !dump.contains(&secret), "{dump}");

    // Cancelled: gone. A new window: a new secret, a new code.
    lan.b.lan_pair_cancel().unwrap();
    assert!(lan.b.lan_pair_qr().unwrap().is_none());
    lan.b.lan_pair_begin().unwrap();
    let p2 = lan.status().pairing.expect("window open");
    let q2 = lan.b.lan_pair_qr().unwrap().unwrap();
    assert_ne!(p2.url, p.url);
    assert_ne!(q2.svg, q.svg);
    assert_eq!(q2.svg, qr::svg(&p2.url).unwrap());
    let secret2 = p2.url.split("#q=").nth(1).unwrap().to_owned();

    // The server stops: no window, no code.
    lan.host().sync(None);
    assert!(lan.host().pair_qr().is_none());

    // Neither window's secret reached Activity.
    for e in lan.b.activity(1_000).unwrap() {
        for s in [&secret, &secret2] {
            assert!(!e.message.contains(s.as_str()), "{}", e.message);
        }
        assert!(!e.message.contains("#q="), "{}", e.message);
    }
}

/// A window used by a device closes, and its code with it.
#[test]
fn a_used_window_has_no_qr() {
    let lan = Lan::new();
    let _d = lan.pair("QR phone");
    assert!(lan.status().pairing.is_none());
    assert!(lan.host().pair_qr().is_none());
}
