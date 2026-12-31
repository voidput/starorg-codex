//! LAN view over a real loopback socket (`starorg-lan`'s `test-loopback`; a port the system
//! picks), on the mock backend. Synthetic values only: the balance, the name, the device
//! names and every handle below are made up.

use super::*;
use crate::contract::Backend as _;
use crate::contract::lan::LanBackend as _;
use crate::contract::mock::MockBackend;
use pairing::{Via, device};
use starorg_lan::crypto::{b64url, hex, hmac_sha256};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicUsize;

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
        qt_floor: None,
        qt_no_data: false,
        guns: Vec::new(),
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
        self.signed(&format!("/api/c/{name}"), body)
    }

    /// A signed `POST` to any path.
    fn signed(&mut self, path: &str, body: &Value) -> Answer {
        let b = body.to_string();
        let a = self.auth("POST", path, b.as_bytes());
        raw(self.port, "POST", path, Some(&a), b.as_bytes())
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
fn pair_session_events_no_press_unallowed_remove_and_stop() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    assert_eq!(lan.status().devices.len(), 1);
    assert!(lan.status().pairing.is_none(), "the window closed");

    // A served view.
    let a = d.call("telemetry_status", &json!({}));
    assert_eq!(a.status, 200, "{}", a.body);
    assert_eq!(a.json()["endpoint"], json!(""));

    // Game actions: a device paired now has "Allow actions" off, so a press is refused.
    let a = d.call("telemetry_trigger", &json!({"action": "v_lights"}));
    assert_eq!(a.status, 403, "{}", a.body);
    assert_eq!(
        a.json(),
        json!({"error": "actions_off", "reason": "device_off"})
    );
    assert!(!lan.status().devices[0].allow_actions);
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
        check("remote_event", &project::remote_event(e, true).to_string());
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
fn only_the_actions_module_presses_and_the_pump_cannot() {
    // The read-only views never include a press; the action routes are their own list.
    assert!(!project::REMOTE_SERVED.contains(&"telemetry_trigger"));
    assert!(!project::REMOTE_NEVER.contains(&"telemetry_trigger"));
    assert_eq!(
        actions::REMOTE_ACTIONS,
        &["telemetry_actions", "telemetry_trigger"]
    );
    assert!(!project::remote_not_served().contains(&"telemetry_trigger"));
    // Structural: nothing in LAN view's code calls a press but `lan/actions.rs`. The pump
    // holds only encoded events; `serve` matches the served names and has no press arm.
    let pressing = [".trigger(", "telemetry_trigger(", "telemetry_lan_press("];
    let actions = include_str!("actions.rs");
    assert!(
        actions.contains("telemetry_lan_press("),
        "actions.rs presses"
    );
    assert!(
        !actions.contains(".trigger("),
        "only through the shared gate"
    );
    for (file, src) in [
        ("lan.rs", include_str!("../lan.rs")),
        ("lan/project.rs", include_str!("project.rs")),
        ("lan/auth.rs", include_str!("auth.rs")),
        ("lan/pairing.rs", include_str!("pairing.rs")),
        ("lan/devices.rs", include_str!("devices.rs")),
        ("lan/assets.rs", include_str!("assets.rs")),
        ("lan/sounds.rs", include_str!("sounds.rs")),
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
        assert!(!actions::REMOTE_ACTIONS.contains(n), "{n} is both");
    }
    for a in actions::REMOTE_ACTIONS {
        assert!(names.contains(a), "{a} is not a command");
        assert!(
            !project::REMOTE_SERVED.contains(a),
            "{a} is a read-only view too"
        );
    }
    let not = project::remote_not_served();
    assert_eq!(
        not.len() + project::REMOTE_SERVED.len() + actions::REMOTE_ACTIONS.len(),
        names.len()
    );
    // Every served name is answered by serve(); every other name is refused by it.
    let b = MockBackend::default();
    for s in project::REMOTE_SERVED {
        assert!(serve(&b, s, &json!({})).is_ok(), "{s}");
    }
    // `serve` (the read-only path) answers no action: those go through `actions` only.
    for n in not.iter().chain(actions::REMOTE_ACTIONS) {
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
fn pairing_refusals_carry_a_reason_and_bad_proofs_close_the_window() {
    let lan = Lan::new();
    let try_pair = |proof: &str| {
        post(
            lan.port,
            "/api/pair",
            &json!({"nonce": nonce(), "name": "x", "via": "code", "proof": proof}),
        )
    };
    let refused = |reason: &str| json!({"error": "pairing_refused", "reason": reason});
    let closed = try_pair(&"00".repeat(32));
    assert_eq!((closed.status, closed.json()), (403, refused("no_window")));
    let w = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": "abc", "proof": ""}),
    );
    assert_eq!((w.status, w.json()), (403, refused("no_window")));

    lan.host().pair_begin().unwrap();
    for i in 1..=pairing::MAX_BAD_PER_PEER {
        let a = try_pair(&"00".repeat(32));
        // The wrong code that closes the window says so (and is counted like the others).
        let want = if i == pairing::MAX_BAD_PER_PEER {
            "locked"
        } else {
            "bad_code"
        };
        assert_eq!((a.status, a.json()), (403, refused(want)));
    }
    let st = lan.status();
    assert!(st.pairing.is_none(), "closed after too many bad proofs");
    assert_eq!(
        st.pair_ended.as_deref(),
        Some("locked"),
        "the PC's panel says why"
    );
    // Only the try that closed it hears "locked": that address's next wrong try hears the
    // truth (no window is open), which says nothing about the code.
    let a = try_pair(&"00".repeat(32));
    assert_eq!((a.status, a.json()), (403, refused("no_window")));
    // Cancel (the drawer closing) stops showing it.
    lan.host().pair_cancel();
    assert!(lan.status().pair_ended.is_none());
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
    assert_eq!(want(&p, true, PORTS, never), Ok(None), "off by default");
    p.enabled = true;
    assert_eq!(want(&p, false, PORTS, never), Ok(None), "telemetry off");
    p.port = 8767;
    assert_eq!(
        want(&p, true, PORTS, home),
        Ok(Some((IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7)), 8767))),
        "automatic by default"
    );
    assert_eq!(want(&p, true, PORTS, || None), Err(NO_NETWORK.into()));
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
        assert!(want(&p, true, PORTS, never).is_err(), "{bad}");
    }
    p.bind = Some("192.168.1.20".into());
    assert_eq!(
        want(&p, true, PORTS, never),
        Ok(Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)), 8767))),
        "a typed address wins"
    );
    p.port = 8765;
    assert!(want(&p, true, PORTS, never).is_err(), "the game's port");
    p.port = 8768;
    assert!(
        want(&p, true, PORTS, never).is_err(),
        "the stream overlay's port"
    );
}

/// The game's telemetry port, the bridge's and the stream overlay's, as `want` takes them.
const PORTS: (u16, u16, u16) = (8765, 8766, 8768);

#[test]
fn lan_port_problem_refuses_the_other_servers_ports() {
    use crate::contract::lan::lan_port_problem;
    assert!(
        lan_port_problem(80, 64444, 8765, 8768).is_some(),
        "system port"
    );
    assert!(
        lan_port_problem(64444, 64444, 8765, 8768).is_some(),
        "the game's"
    );
    assert!(
        lan_port_problem(8765, 64444, 8765, 8768).is_some(),
        "the bridge's"
    );
    let overlay = lan_port_problem(8768, 64444, 8765, 8768);
    assert_eq!(
        overlay.as_deref(),
        Some("Port 8768 is the stream overlay's port; pick another one.")
    );
    // A configured overlay port, not only the default.
    assert!(lan_port_problem(9000, 64444, 8765, 9000).is_some());
    assert!(lan_port_problem(8768, 64444, 8765, 9000).is_none());
    assert!(
        lan_port_problem(8766, 64444, 8765, 8768).is_none(),
        "LAN view's default"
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
        let p = project::remote_event(e, false);
        // Every field of the type, plus LAN view's own `maker` word (null here: Default).
        let mut want = keys(&full);
        want.push("maker".into());
        want.sort();
        assert_eq!(keys(&p), want);
        assert_eq!(p["maker"], Value::Null);
        for k in ["frame", "gamelog"] {
            if !full[k].is_null() {
                assert_eq!(keys(&p[k]), keys(&full[k]), "{k}");
            }
        }
    }
    b.telemetry_host().stop();
}

#[test]
fn the_quantum_floor_reaches_the_lan_device_as_the_app_has_it() {
    let floor = starorg_telemetry::qtfloor::QtFloor {
        id: "mockplanet".into(),
        body: "Mock Planet".into(),
        floor_m: 3200.0,
        air_m: Some(3200.0),
        min_m: Some(2000.0),
    };
    let frame = starorg_telemetry::frames::Frame {
        seq: 1,
        received_ms: 1_700_000_000_000,
        snapshot: Default::default(),
        raw: json!({}),
        qt_floor: Some(floor),
        qt_no_data: false,
        guns: Vec::new(),
    };
    let e = TelemetryEvent::of(
        3,
        starorg_telemetry::live::LiveEvent::Frame(Box::new(frame)),
    );
    let full = serde_json::to_value(&e).unwrap();
    let p = project::remote_event(&e, false);
    assert_eq!(
        p["frame"]["qt_floor"],
        json!({"body": "Mock Planet", "floor_m": 3200.0, "air_m": 3200.0, "min_m": 2000.0})
    );
    assert_eq!(p["frame"]["qt_floor"], full["frame"]["qt_floor"]);
    assert_eq!(p["frame"]["qt_no_data"], json!(false));
}

#[test]
fn a_device_gets_the_guns_without_the_number_of_the_item() {
    let (mut evs, _) = secret_events();
    let f = evs[0].frame.as_mut().expect("a frame");
    f.raw["weapons"] = json!({"weapons": [
        {"name": "KLWE_LaserRepeater_S2_902136318936", "is_powered": true, "ready_to_fire": false},
        {"name": "KLWE_LaserRepeater_S2"},
        {"name": null},
        {"name": "_12"},
    ]});
    let v = project::remote_event(&evs[0], false);
    assert!(!v.to_string().contains("902136318936"), "{v}");
    let guns = &v["frame"]["raw"]["weapons"]["weapons"];
    assert_eq!(
        guns[0],
        json!({"name": "KLWE_LaserRepeater_S2", "is_powered": true, "ready_to_fire": false})
    );
    assert_eq!(guns[1]["name"], "KLWE_LaserRepeater_S2");
    assert_eq!(guns[2]["name"], Value::Null);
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
    let p = project::remote_event(&evs[0], false);
    let st = &p["frame"]["raw"]["actor"]["state"];
    assert!(st.get("tracked_contract").is_none(), "{st}");
    assert_eq!(
        st["crew_role"],
        json!("ACTOR_CREW_ROLE_PILOT"),
        "the rest stays"
    );
}

#[test]
fn a_contracts_place_stays_on_the_pc() {
    let v = project::missions(json!({
        "active": [{"title": "Haul", "giver": OTHER_HANDLE,
            "steps": [{"text": "Go to Mock Harbor", "kind": null, "state": "now"}],
            "map": {"places": [{"name": "Mock Harbor", "record": "Mock1_Harbor", "system": "Stanton"}], "system": null}}],
        "recent": [],
    }));
    assert_eq!(
        v,
        json!({"active": [{"title": "Haul", "giver": null}], "recent": []})
    );
    assert_eq!(project::missions(Value::Null), Value::Null, "no view");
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
fn pair_wait_needs_the_pairing_key_and_a_busy_window_answers_wrong_code() {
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
    let refused = |reason: &str| json!({"error": "pairing_refused", "reason": reason});
    // A peer without the pairing key: a malformed body or a wrong code, never "busy".
    for (body, reason) in [
        (json!({}), "bad_request"),
        (
            json!({"nonce": nonce(), "name": "Phone", "via": "qr", "proof": "00".repeat(32)}),
            "bad_code",
        ),
    ] {
        let r = post(lan.port, "/api/pair", &body);
        assert_eq!((r.status, r.json()), (403, refused(reason)));
    }
    assert!(
        lan.status().request.is_some(),
        "the waiting device keeps its window"
    );
    lan.host().pair_decide(&request, true).unwrap();
    // The request id alone, as seen on the wire, does not get the answer (nor how the window
    // ended: the decision ended it).
    for body in [
        json!({"request": request}),
        json!({"request": request, "proof": "00".repeat(32)}),
    ] {
        let r = post(lan.port, "/api/pair/wait", &body);
        assert_eq!((r.status, r.json()), (403, refused("no_window")));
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
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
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

/// The QR secret of the open window.
fn window_secret(lan: &Lan) -> String {
    let p = lan.status().pairing.expect("window open");
    p.url.split("#q=").nth(1).unwrap().to_owned()
}

fn pair_body(secret: &str, name: &str) -> Value {
    let key = device::key(Via::Qr, secret);
    let proof = hex(&pairing::proof(&key, nonce(), name));
    json!({"nonce": nonce(), "name": name, "via": "qr", "proof": proof})
}

/// Every refused pairing step writes one Activity line: the reason and the address class,
/// never a code, a secret or the address.
#[test]
fn refused_pairing_steps_write_one_activity_line_without_secrets() {
    let lan = Lan::new();
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let l = lines.clone();
    lan.host().set_activity(Arc::new(move |line: &str, _| {
        l.lock().unwrap().push(line.to_owned())
    }));
    // No window, a wrong code, the old code after "New code".
    let r = post(
        lan.port,
        "/api/pair",
        &pair_body(&b64url(&[7; 16]), "Phone"),
    );
    assert_eq!(r.json()["reason"], "no_window");
    lan.host().pair_begin().unwrap();
    let old = window_secret(&lan);
    let old_code = lan.status().pairing.unwrap().code;
    let r = post(
        lan.port,
        "/api/pair",
        &pair_body(&b64url(&[7; 16]), "Phone"),
    );
    assert_eq!(r.json()["reason"], "bad_code");
    lan.host().pair_renew().unwrap();
    let new = window_secret(&lan);
    assert_ne!(old, new);
    let r = post(lan.port, "/api/pair", &pair_body(&old, "Phone"));
    assert_eq!(
        (r.status, r.json()["reason"].clone()),
        (403, json!("expired")),
        "the replaced code is refused at once, as expired"
    );
    let got = lines.lock().unwrap().clone();
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got[0].contains("no pairing window was open"), "{}", got[0]);
    assert!(got[1].contains("wrong code"), "{}", got[1]);
    assert!(got[2].contains("run out or was replaced"), "{}", got[2]);
    for line in &got {
        assert!(line.contains("loopback address"), "{line}");
        for secret in [&old, &new, &old_code] {
            assert!(!line.contains(secret.as_str()), "{line}");
        }
        assert!(!line.contains("127.0.0.1"), "{line}");
    }
    // The new window still pairs.
    let r = post(lan.port, "/api/pair", &pair_body(&new, "Phone"));
    assert_eq!(r.status, 200, "{}", r.body);
}

/// "New code" while a device waits for Accept or Decline is refused; the window stays.
#[test]
fn a_new_code_waits_until_a_waiting_device_is_answered() {
    let lan = Lan::new();
    lan.host().pair_begin().unwrap();
    let s = window_secret(&lan);
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    assert_eq!(r.status, 200, "{}", r.body);
    let e = lan.host().pair_renew().unwrap_err();
    assert!(e.message.contains("accept or decline"), "{}", e.message);
    assert_eq!(window_secret(&lan), s, "the window is kept");
    let req = lan.status().request.unwrap().request;
    lan.host().pair_decide(&req, false).unwrap();
    // Decided: a new code now opens a fresh window (and so after the window ran out).
    lan.host().pair_renew().unwrap();
    assert_ne!(window_secret(&lan), s);
}

/// Too many failures from one address: `429` with the seconds left, said once in Activity.
#[test]
fn rate_limited_pairing_says_how_long_to_wait() {
    let lan = Lan::new();
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let l = lines.clone();
    lan.host().set_activity(Arc::new(move |line: &str, _| {
        l.lock().unwrap().push(line.to_owned())
    }));
    for _ in 0..auth::FAIL_MAX {
        let r = post(
            lan.port,
            "/api/pair",
            &pair_body(&b64url(&[7; 16]), "Phone"),
        );
        assert_eq!(r.status, 403);
    }
    let r = post(
        lan.port,
        "/api/pair",
        &pair_body(&b64url(&[7; 16]), "Phone"),
    );
    assert_eq!(r.status, 429);
    let v = r.json();
    assert_eq!(v["reason"], "rate_limited");
    let secs = v["retry_after"].as_u64().unwrap();
    assert!((1..=60).contains(&secs), "{v}");
    assert_eq!(r.header("Retry-After"), Some(secs.to_string()));
    let got = lines.lock().unwrap();
    assert_eq!(
        got.iter()
            .filter(|l| l.contains("too many failed tries"))
            .count(),
        1,
        "{got:?}"
    );
}

fn ptu() -> crate::contract::types::ChannelRef {
    crate::contract::types::ChannelRef {
        install: "inst-7f3a".into(),
        channel: "PTU".into(),
    }
}

/// The mock with Live telemetry on (the PTU channel carries the telemetry line) and LAN view
/// listening on loopback by its own settings, as the app runs it: every sync keeps it.
fn lan_with_live_telemetry() -> Lan {
    lan_with_live_telemetry_on(MockBackend::default())
}

/// [`lan_with_live_telemetry`] on a given mock (e.g. one with the stream overlay available).
fn lan_with_live_telemetry_on(mut b: MockBackend) -> Lan {
    use crate::contract::telemetry::{
        TelemetryBackend, TelemetryConfigureRequest, TelemetrySettings,
    };
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    b.telemetry.set_lan(LanHost::loopback_for_tests());
    b.tele().lan = starorg_core::config::LanPrefs {
        enabled: true,
        bind: Some("192.168.1.2".into()),
        port,
    };
    let b = Arc::new(b);
    let weak: BackendRef = Arc::downgrade(&b) as _;
    let lan = b.telemetry.lan().clone();
    lan.attach_backend(weak.clone());
    lan.set_on_hold(Arc::new(move || {
        if let Some(b) = weak.upgrade() {
            let _ = b.telemetry_bridge_sync();
        }
    }));
    lan.set_release_grace(Duration::from_millis(300));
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
    assert_eq!(lan.addr().map(|a| a.port()), Some(port), "listening");
    Lan { b, port }
}

/// LAN view holds the live stream like the telemetry bridge does: it starts when the first
/// paired device opens its event stream (the PC's Live page closed), is kept when the Live
/// page lets go, and stops once the last device left and nothing else wants it.
#[test]
fn a_device_s_stream_starts_and_holds_the_live_stream_until_the_last_one_leaves() {
    use crate::contract::telemetry::TelemetryBackend;
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    assert!(host.target().is_none(), "nothing streams for no one");
    let mut d = lan.pair("Phone");
    assert!(host.target().is_none(), "paired, no stream open yet");
    let (mut c, head) = d.events();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    // Its start over: the sync pass starts it with a sink of its own and lets go after
    // (`runs_detached`), so it ends with no window holding it.
    until(
        "the stream starts for the device, no window holding it",
        || host.runs_detached(&ptu()),
    );
    assert_eq!(host.background(), Some(ptu()));
    // The device gets frames without the PC's Live page.
    let (got, _) = read_until(&mut c, |s| s.contains("\"frame\":{"));
    assert!(got.contains("\"frame\":{"), "frames reach the device");
    let st = d.call("telemetry_status", &json!({}));
    assert!(st.json()["lan_note"].is_null(), "{}", st.body);

    // The Live page opens (takes the stream over, same session) and leaves: kept.
    let session = host.session();
    let (tx, _rx) = std::sync::mpsc::channel();
    let tx = Mutex::new(tx);
    let sink: crate::contract::telemetry::Sink = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    lan.b.telemetry_start(ptu(), sink).unwrap();
    assert!(host.attached());
    assert_eq!(host.session(), session, "not started again");
    let st = lan.b.telemetry_stop().unwrap();
    assert!(st.streaming.is_none(), "the window let go");
    assert_eq!(host.target(), Some(ptu()), "kept for the device");
    assert!(!host.attached());

    // The device leaves: after the grace, the stream stops (nothing else wants it).
    drop(c);
    until("the device's stream is gone", || {
        lan.host().open_streams() == 0
    });
    until("the stream stops once the last device left", || {
        host.target().is_none()
    });
    assert!(host.background().is_none());
}

/// Two channels carry the telemetry line and the game runs on the one that is not first: a
/// device alone (no Live page open) gets the running game's channel.
#[test]
fn a_device_alone_gets_the_channel_whose_game_runs() {
    use crate::contract::telemetry::TelemetryBackend;
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    let ptu_lines = lan.b.tele().lines.values().next().copied().unwrap();
    let other = crate::contract::types::ChannelRef {
        channel: "LIVE".into(),
        ..ptu()
    };
    lan.b.set_game_version(&other, "5.0.0");
    lan.b
        .tele()
        .lines
        .insert(format!("{}/{}", other.install, other.channel), ptu_lines);
    for game in [ptu(), other.clone()] {
        let idle = if game == other { ptu() } else { other.clone() };
        lan.b.set_game_running(&idle, false);
        lan.b.set_game_running(&game, true);
        let st = lan.b.telemetry_status().unwrap();
        assert_eq!(crate::telemetry::set_up_channels(&st.channels).len(), 2);
        assert_eq!(lan.b.telemetry_background_pick(&st), Some(game.clone()));
        let mut d = lan.pair("Phone");
        let (c, _) = d.events();
        until("the running game's channel streams", || {
            host.runs_detached(&game)
        });
        drop(c);
        until("stopped after the device left", || host.target().is_none());
    }
}

/// A device back within the grace keeps the stream: no stop and start.
#[test]
fn a_device_that_reconnects_quickly_keeps_the_stream() {
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    let mut d = lan.pair("Phone");
    let (c, _) = d.events();
    until("started", || host.runs_detached(&ptu()));
    let session = host.session();
    drop(c);
    until("gone", || lan.host().open_streams() == 0);
    let (_c2, _) = d.events();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(host.target(), Some(ptu()));
    assert_eq!(host.session(), session, "the same stream");
}

/// When the PC cannot stream by itself (no channel with the telemetry line), the device's
/// status says so (`lan_note`), and nothing is started; Live telemetry off never starts it
/// (LAN view does not even listen then).
#[test]
fn a_device_hears_why_the_pc_does_not_stream_and_live_telemetry_off_starts_nothing() {
    use crate::contract::telemetry::{TelemetryBackend, TelemetryConfigureRequest};
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    let mut d = lan.pair("Phone");
    lan.b.tele().lines.clear();
    let (_c, _) = d.events();
    until("the note", || {
        lan.host().stream_note() == Some(crate::contract::telemetry::LAN_NOTE_NO_LINE)
    });
    assert!(host.target().is_none());
    let st = d.call("telemetry_status", &json!({}));
    assert_eq!(st.json()["lan_note"], json!("no_line"), "{}", st.body);

    // Live telemetry off: LAN view stops listening, nothing streams.
    let mut s = lan.b.telemetry_status().unwrap().settings;
    s.enabled = false;
    lan.b
        .telemetry_configure(TelemetryConfigureRequest {
            target: Some(ptu()),
            settings: s,
            replace_other: false,
        })
        .unwrap();
    assert!(lan.host().addr().is_none());
    std::thread::sleep(Duration::from_millis(500));
    assert!(host.target().is_none());
}

fn activity_lines(lan: &Lan) -> Arc<Mutex<Vec<(String, bool)>>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let l = lines.clone();
    lan.host().set_activity(Arc::new(move |line: &str, warn| {
        l.lock().unwrap().push((line.to_owned(), warn))
    }));
    lines
}

/// Refusals from peers that hold nothing write a bounded number of Activity lines: one per
/// address class and reason a minute (and the block line), never one per request.
#[test]
fn refused_pairing_steps_cannot_flood_activity() {
    let lan = Lan::new();
    let lines = activity_lines(&lan);
    for _ in 0..auth::FAIL_MAX + 5 {
        post(lan.port, "/api/pair", &json!({}));
    }
    let got = lines.lock().unwrap().clone();
    assert_eq!(
        got.iter()
            .filter(|(l, _)| l.contains("no pairing window was open"))
            .count(),
        1,
        "{got:?}"
    );
    assert_eq!(got.len(), 2, "the refusal and the block: {got:?}");
}

/// A request id seen on the wire, after its window ended, hears "no window" and is counted
/// toward the per-address limit; the device with its wait proof hears how the window ended.
#[test]
fn an_ended_window_s_request_id_alone_hears_no_window_and_is_counted() {
    let lan = Lan::new();
    lan.host().pair_begin().unwrap();
    let s = window_secret(&lan);
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    let request = r.json()["request"].as_str().unwrap().to_owned();
    let wp = hex(&pairing::wait_proof(&device::key(Via::Qr, &s), &request));
    lan.host().pair_decide(&request, true).unwrap();
    let a = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": request, "proof": wp}),
    );
    assert_eq!(a.json()["state"], "accepted");
    // Someone who saw the id: never how the window ended, and counted until blocked.
    let mut last = 0;
    for _ in 0..auth::FAIL_MAX + 1 {
        let a = post(
            lan.port,
            "/api/pair/wait",
            &json!({"request": request, "proof": ""}),
        );
        last = a.status;
        if a.status == 403 {
            assert_eq!(a.json()["reason"], "no_window");
        }
    }
    assert_eq!(last, 429, "counted: the address is blocked");
    // The device (the same loopback address here, so the block is lifted by hand) still gets
    // its answer while it is kept, then hears that its window was used.
    lan.host().core.fails.lock().unwrap().clear();
    let a = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": request, "proof": wp}),
    );
    assert_eq!(a.json()["state"], "accepted", "{}", a.body);
    lan.host().advance_clock(pairing::DECISION_KEPT);
    let a = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": request, "proof": wp}),
    );
    assert_eq!(
        (a.status, a.json()["reason"].clone()),
        (403, json!("expired"))
    );
}

/// The replaced code sent again and again (a stale phone, or a replay of a captured body):
/// its first tries hear "expired", it never closes the new window, and it counts toward the
/// address's request limit, so it cannot be sent without limit.
#[test]
fn a_replaced_code_hears_expired_never_closes_the_new_window_and_is_rate_limited() {
    let lan = Lan::new();
    lan.host().pair_begin().unwrap();
    let old = window_secret(&lan);
    lan.host().pair_renew().unwrap();
    let new = window_secret(&lan);
    for _ in 0..auth::FAIL_MAX {
        let a = post(lan.port, "/api/pair", &pair_body(&old, "Phone"));
        assert_eq!(
            (a.status, a.json()["reason"].clone()),
            (403, json!("expired"))
        );
    }
    let a = post(lan.port, "/api/pair", &pair_body(&old, "Phone"));
    assert_eq!(a.status, 429, "{}", a.body);
    assert_eq!(window_secret(&lan), new, "the new window stays");
    lan.host().core.fails.lock().unwrap().clear();
    let r = post(lan.port, "/api/pair", &pair_body(&new, "Phone"));
    assert_eq!(r.status, 200, "{}", r.body);
}

/// A captured `/api/pair/wait` body (the request id and its wait proof both travel in plain
/// HTTP) replayed after the PC's Accept gets the same answer without taking it from the
/// device, and the answer is useless without the pairing key. The device's first session ends
/// it; replays after that hear "expired" and are rate limited.
#[test]
fn a_replayed_poll_cannot_take_the_answer_from_the_device() {
    let lan = Lan::new();
    lan.host().pair_begin().unwrap();
    let s = window_secret(&lan);
    let key = device::key(Via::Qr, &s);
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    let v = r.json();
    let request = v["request"].as_str().unwrap().to_owned();
    let server_nonce = v["server_nonce"].as_str().unwrap().to_owned();
    let body = json!({"request": request, "proof": hex(&pairing::wait_proof(&key, &request))});
    lan.host().pair_decide(&request, true).unwrap();
    let replay = post(lan.port, "/api/pair/wait", &body).json();
    assert_eq!(replay["state"], "accepted");
    let other = device::key(Via::Qr, &b64url(&[7; 16]));
    let id = replay["device"].as_str().unwrap().to_owned();
    let (wrap, tag) = (
        replay["wrap"].as_str().unwrap(),
        replay["tag"].as_str().unwrap(),
    );
    assert!(
        device::unwrap(&other, nonce(), &server_nonce, &id, wrap, tag).is_none(),
        "without the pairing key the answer opens nothing"
    );
    // The device polls after the replay: it still gets its key.
    let w = post(lan.port, "/api/pair/wait", &body).json();
    assert_eq!(w["state"], "accepted", "{w}");
    let kd = device::unwrap(
        &key,
        nonce(),
        &server_nonce,
        &id,
        w["wrap"].as_str().unwrap(),
        w["tag"].as_str().unwrap(),
    )
    .expect("the device's key");
    // Listed as paired, never connected until its first signed request.
    let listed = |lan: &Lan| {
        lan.status()
            .devices
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
    };
    assert!(listed(&lan).last_seen_ms.is_none());
    let mut d = Dev {
        port: lan.port,
        id: id.clone(),
        kd,
        sid: String::new(),
        ks: [0; 32],
        n: 0,
    };
    d.open();
    assert_eq!(d.call("telemetry_status", &json!({})).status, 200);
    assert!(listed(&lan).last_seen_ms.is_some());
    // Its session opened: the answer is no longer served; replays are counted.
    let mut last = 0;
    for i in 0..=auth::FAIL_MAX {
        let a = post(lan.port, "/api/pair/wait", &body);
        if i == 0 {
            assert_eq!(
                (a.status, a.json()["reason"].clone()),
                (403, json!("expired"))
            );
        }
        last = a.status;
    }
    assert_eq!(last, 429, "replays are rate limited");
}

/// The device polls about once a second while it waits (never counted), gets the PC's answer
/// once and stops: that first serve tells the PC's panel. The same answer served again to the
/// same address (a replayed poll, or a reply lost on the way) tells the panel nothing and
/// counts toward the address's request limit, so replays during the 120 s the answer is kept
/// are rate limited. A lost reply still leaves the device room to poll again and pair.
#[test]
fn a_kept_answer_tells_the_panel_once_and_its_repeats_are_rate_limited() {
    let lan = Lan::new();
    let emitted = Arc::new(AtomicUsize::new(0));
    let e = emitted.clone();
    lan.host().set_emitter(Arc::new(move |_| {
        e.fetch_add(1, Ordering::SeqCst);
    }));
    let accept = |lan: &Lan| {
        lan.host().pair_begin().unwrap();
        let s = window_secret(lan);
        let key = device::key(Via::Qr, &s);
        let v = post(lan.port, "/api/pair", &pair_body(&s, "Phone")).json();
        let request = v["request"].as_str().unwrap().to_owned();
        let server_nonce = v["server_nonce"].as_str().unwrap().to_owned();
        let body = json!({"request": request, "proof": hex(&pairing::wait_proof(&key, &request))});
        // Waiting polls, more than the limit: none counted.
        for _ in 0..auth::FAIL_MAX + 2 {
            let w = post(lan.port, "/api/pair/wait", &body);
            assert_eq!(
                (w.status, w.json()["state"].clone()),
                (200, json!("waiting"))
            );
        }
        lan.host().pair_decide(&request, true).unwrap();
        (key, server_nonce, body)
    };
    // The real device: the answer, then (its reply lost) once more, then its session.
    let (key, server_nonce, body) = accept(&lan);
    let before = emitted.load(Ordering::SeqCst);
    let w = post(lan.port, "/api/pair/wait", &body).json();
    assert_eq!(w["state"], "accepted", "{w}");
    assert_eq!(
        emitted.load(Ordering::SeqCst),
        before + 1,
        "the first serve tells the panel"
    );
    let again = post(lan.port, "/api/pair/wait", &body).json();
    assert_eq!(again, w, "served again, the same answer");
    assert_eq!(
        emitted.load(Ordering::SeqCst),
        before + 1,
        "a repeat tells nothing"
    );
    let id = w["device"].as_str().unwrap().to_owned();
    let kd = device::unwrap(
        &key,
        nonce(),
        &server_nonce,
        &id,
        w["wrap"].as_str().unwrap(),
        w["tag"].as_str().unwrap(),
    )
    .expect("the device's key");
    let mut d = Dev {
        port: lan.port,
        id,
        kd,
        sid: String::new(),
        ks: [0; 32],
        n: 0,
    };
    d.open();
    assert_eq!(d.call("telemetry_status", &json!({})).status, 200);
    // Replays of another kept answer from one address: served while the address has tries
    // left (one already went on the lost reply above), then `429`.
    let (_, _, body) = accept(&lan);
    let before = emitted.load(Ordering::SeqCst);
    assert_eq!(
        post(lan.port, "/api/pair/wait", &body).json()["state"],
        "accepted"
    );
    let mut served = 0;
    let last = loop {
        let a = post(lan.port, "/api/pair/wait", &body);
        if a.status != 200 {
            break a;
        }
        assert_eq!(a.json()["state"], "accepted");
        served += 1;
        assert!(served <= auth::FAIL_MAX, "never rate limited");
    };
    assert_eq!(last.status, 429, "{}", last.body);
    assert_eq!(served, auth::FAIL_MAX - 1, "every repeat counted");
    assert_eq!(emitted.load(Ordering::SeqCst), before + 1, "told once");
}

/// A code that ran out (the clock moved past the window): the request waiting in it and the
/// code itself hear "expired" over HTTP, and the PC's panel says "Code expired".
#[test]
fn a_code_that_ran_out_hears_expired() {
    let lan = Lan::new();
    lan.host().pair_begin().unwrap();
    let s = window_secret(&lan);
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    let request = r.json()["request"].as_str().unwrap().to_owned();
    let wp = hex(&pairing::wait_proof(&device::key(Via::Qr, &s), &request));
    lan.host().advance_clock(pairing::WINDOW);
    let st = lan.status();
    assert!(st.pairing.is_none() && st.request.is_none(), "ran out");
    assert_eq!(st.pair_ended.as_deref(), Some("expired"));
    let w = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": request, "proof": wp}),
    );
    assert_eq!(
        (w.status, w.json()["reason"].clone()),
        (403, json!("expired"))
    );
    let a = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    assert_eq!(
        (a.status, a.json()["reason"].clone()),
        (403, json!("expired"))
    );
}

/// A malformed body, a second device while one waits (`busy`) and a refused poll each write
/// their own Activity line: the step, the reason in words and the address class.
#[test]
fn busy_malformed_and_poll_refusals_write_activity_lines() {
    let lan = Lan::new();
    let lines = activity_lines(&lan);
    lan.host().pair_begin().unwrap();
    let s = window_secret(&lan);
    let r = post(lan.port, "/api/pair", &json!({"nonce": "short"}));
    assert_eq!(
        (r.status, r.json()["reason"].clone()),
        (403, json!("bad_request"))
    );
    assert_eq!(
        post(lan.port, "/api/pair", &pair_body(&s, "Phone")).status,
        200
    );
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Tablet"));
    assert_eq!((r.status, r.json()["reason"].clone()), (409, json!("busy")));
    let r = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": "00ff", "proof": ""}),
    );
    assert_eq!(
        (r.status, r.json()["reason"].clone()),
        (403, json!("no_window"))
    );
    let got = lines.lock().unwrap().clone();
    let want = [
        ("a pairing request", "malformed request", true),
        ("a pairing request", "another device was pairing", false),
        ("a pairing poll", "no pairing window was open", false),
    ];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for ((line, warn), (step, words, w)) in got.iter().zip(want) {
        assert!(line.contains(step), "{line}");
        assert!(line.contains(words), "{line}");
        assert!(line.contains("loopback address"), "{line}");
        assert_eq!(*warn, w, "{line}");
    }
}

/// Refusal lines per address class are capped: past [`REFUSAL_CLASS_LINES`] in
/// [`REFUSAL_CLASS_EVERY`], nothing until one summary line at the next stretch, so a day of
/// tries from one address class writes a few hundred lines at most, not thousands.
#[test]
fn refusal_lines_are_capped_per_address_class_with_one_summary_per_stretch() {
    let mut l = LineLimit::default();
    let t0 = Instant::now();
    let reasons = [
        "no_window",
        "bad_code",
        "bad_request",
        "expired",
        "locked",
        "blocked",
    ];
    let written: u32 = reasons
        .iter()
        .map(|r| u32::from(l.take(t0, ("10.x", r)).line.is_some()))
        .sum();
    assert_eq!(written, REFUSAL_CLASS_LINES);
    // Another class has its own budget.
    assert_eq!(l.take(t0, ("192.168.x", "no_window")).line, Some(0));
    for s in 1..600u64 {
        let t = l.take(
            t0 + Duration::from_secs(s),
            ("10.x", reasons[s as usize % 6]),
        );
        assert_eq!(t, LineTake::default(), "held back at {s} s");
    }
    let t = l.take(t0 + REFUSAL_CLASS_EVERY, ("10.x", "no_window"));
    let held = reasons.len() as u32 - REFUSAL_CLASS_LINES + 599;
    assert_eq!(t.summary, Some(held));
    assert!(t.line.is_some());
    // A day of one try a second, every reason in turn: at most the cap and a summary per
    // stretch.
    let mut l = LineLimit::default();
    let mut total = 0u32;
    for s in 0..24 * 3600u64 {
        let t = l.take(
            t0 + Duration::from_secs(s),
            ("10.x", reasons[s as usize % 6]),
        );
        total += u32::from(t.summary.is_some()) + u32::from(t.line.is_some());
    }
    let stretches = (24 * 3600 / REFUSAL_CLASS_EVERY.as_secs()) as u32;
    assert!(
        total <= stretches * (REFUSAL_CLASS_LINES + 1),
        "{total} lines in a day"
    );
}

/// A peer rotating through the address classes (each with its own per-class budget) is
/// capped in all: at most [`REFUSAL_TOTAL_LINES`] lines per [`REFUSAL_CLASS_EVERY`] across
/// every class, then one summary per stretch, so a day of it cannot flush Activity's 500
/// lines. The warning that a window closed after wrong codes is still always written.
#[test]
fn refusal_lines_from_rotating_address_classes_are_capped_in_all() {
    use std::net::Ipv6Addr;
    // The limit alone: four classes write, the fifth is held and summed up next stretch.
    let mut l = LineLimit::default();
    let t0 = Instant::now();
    let classes = [
        "loopback",
        "10.x",
        "172.16-31.x",
        "192.168.x",
        "non-private",
        "IPv6",
    ];
    for c in &classes[..REFUSAL_TOTAL_LINES as usize] {
        assert_eq!(l.take(t0, (c, "no_window")).line, Some(0), "{c}");
    }
    for c in &classes[REFUSAL_TOTAL_LINES as usize..] {
        assert_eq!(l.take(t0, (c, "no_window")), LineTake::default(), "{c}");
    }
    let t = l.take(t0 + REFUSAL_CLASS_EVERY, ("IPv6", "bad_code"));
    assert_eq!(t.total_summary, Some(6 - REFUSAL_TOTAL_LINES));
    assert_eq!(t.line, Some(0));
    // Through the server's refusals, on its own clock: a day of one try a second, the address
    // class and the reason changing every try.
    let lan = Lan::new();
    let lines = activity_lines(&lan);
    let host = lan.host();
    let peers = [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
        IpAddr::V4(Ipv4Addr::new(172, 16, 0, 5)),
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)),
        IpAddr::V4(Ipv4Addr::new(100, 64, 0, 5)),
        IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
    ];
    let reasons = [
        Refusal::NoWindow,
        Refusal::BadCode,
        Refusal::BadRequest,
        Refusal::Expired,
        Refusal::Locked,
    ];
    let stretch = REFUSAL_CLASS_EVERY.as_secs() as usize;
    for s in 0..24 * 3600usize {
        let _ = host
            .core
            .pairing_refused(peers[s % peers.len()], "request", reasons[s / 7 % 5]);
        host.advance_clock(Duration::from_secs(1));
        if s + 1 == stretch {
            let n = lines.lock().unwrap().len();
            assert!(
                n <= REFUSAL_TOTAL_LINES as usize,
                "{n} lines in the first stretch"
            );
        }
    }
    let day = lines.lock().unwrap().clone();
    let stretches = 24 * 3600 / stretch;
    assert!(
        day.len() <= stretches * (REFUSAL_TOTAL_LINES as usize + 1),
        "{} lines in a day",
        day.len()
    );
    let summary = format!(
        "not listed (at most {REFUSAL_TOTAL_LINES} lines in all every {} minutes)",
        stretch / 60
    );
    assert!(
        day.iter().any(|(l, _)| l.contains(&summary)),
        "the summary across classes"
    );
    // The closing warning is never held back.
    let n = day.len();
    let _ = host
        .core
        .pairing_refused(peers[1], "request", Refusal::LockedNow);
    let after = lines.lock().unwrap().clone();
    assert_eq!(after.len(), n + 1);
    assert!(
        after[n].0.contains("closed after too many wrong codes"),
        "{}",
        after[n].0
    );
}

/// The PC cannot start the stream a device wants (the start fails): the device's status says
/// so (`lan_note` `start_failed`); once it can, the next sync starts it and the note goes.
#[test]
fn a_device_hears_when_the_pc_could_not_start_the_stream() {
    use crate::contract::mock_telemetry::StartHook;
    use crate::contract::telemetry::{LAN_NOTE_START_FAILED, TelemetryBackend};
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    lan.b.tele().start_hook = StartHook(Some(Arc::new(|| Err("synthetic start failure".into()))));
    let mut d = lan.pair("Phone");
    let (_c, _) = d.events();
    until("the note", || {
        lan.host().stream_note() == Some(LAN_NOTE_START_FAILED)
    });
    assert!(host.target().is_none());
    let st = d.call("telemetry_status", &json!({}));
    assert_eq!(st.json()["lan_note"], json!("start_failed"), "{}", st.body);
    lan.b.tele().start_hook = StartHook(None);
    lan.b.telemetry_bridge_sync().unwrap();
    assert_eq!(host.target(), Some(ptu()));
    assert!(lan.host().stream_note().is_none());
}

/// A slow start (here: held until released) in one sync never holds up another: the PC's
/// Settings turning Live telemetry off returns at once, and the running sync makes another
/// pass after its own, so the last change wins (nothing streams, LAN view stops).
#[test]
fn a_slow_start_never_holds_up_another_sync_and_the_last_change_wins() {
    use crate::contract::mock_telemetry::StartHook;
    use crate::contract::telemetry::{TelemetryBackend, TelemetryConfigureRequest};
    use std::sync::mpsc;
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    let (entered_tx, entered) = mpsc::channel::<()>();
    let entered_tx = Mutex::new(entered_tx);
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let r = release.clone();
    lan.b.tele().start_hook = StartHook(Some(Arc::new(move || {
        let _ = entered_tx.lock().unwrap().send(());
        let (m, c) = &*r;
        let mut open = m.lock().unwrap();
        while !*open {
            open = c.wait(open).unwrap();
        }
        Ok(())
    })));
    let mut d = lan.pair("Phone");
    let (_c, _) = d.events();
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the device's sync is starting the stream");
    let b = lan.b.clone();
    let (done_tx, done) = mpsc::channel();
    std::thread::spawn(move || {
        let mut s = b.telemetry_status().unwrap().settings;
        s.enabled = false;
        let r = b.telemetry_configure(TelemetryConfigureRequest {
            target: Some(ptu()),
            settings: s,
            replace_other: false,
        });
        let _ = done_tx.send(r.is_ok());
    });
    let answered = done.recv_timeout(Duration::from_secs(3));
    {
        let (m, c) = &*release;
        *m.lock().unwrap() = true;
        c.notify_all();
    }
    assert_eq!(
        answered,
        Ok(true),
        "Settings did not wait for the slow start"
    );
    // The extra pass stops LAN view before it records that nothing wants the stream: all of
    // it is waited for, not the first sign.
    until("the last change wins", || {
        host.target().is_none()
            && lan.host().addr().is_none()
            && host.background().is_none()
            && lan.host().stream_note().is_none()
    });
}

/// The PC's Live page starts while a sync pass starts the background stream for a device:
/// the pass is held (until let go) inside its slow start (`in_start`) or between its start and
/// its let-go of the stream, and the window starts meanwhile. Afterwards the window holds the
/// stream and gets its frames: the pass never let go of the window's sink, nor started over it.
fn a_window_starting_during_a_background_start(in_start: bool) {
    use crate::contract::mock_telemetry::StartHook;
    use crate::contract::telemetry::{ScreenHolds, Sink, TelemetryEvent, start_for};
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    let (paused_tx, paused) = mpsc::channel::<()>();
    let paused_tx = Mutex::new(paused_tx);
    let go = Arc::new((Mutex::new(false), Condvar::new()));
    let g = go.clone();
    let pause = move || {
        let _ = paused_tx.lock().unwrap().send(());
        let (m, c) = &*g;
        let mut open = m.lock().unwrap();
        while !*open {
            open = c.wait(open).unwrap();
        }
    };
    if in_start {
        // Only the first start (the pass's) is slow.
        let first = AtomicBool::new(true);
        lan.b.tele().start_hook = StartHook(Some(Arc::new(move || {
            if first.swap(false, Ordering::SeqCst) {
                pause();
            }
            Ok(())
        })));
    } else {
        host.on_background_started(pause);
    }
    let mut d = lan.pair("Phone");
    let (_c, _) = d.events();
    paused
        .recv_timeout(Duration::from_secs(5))
        .expect("the device's sync pass is starting the stream");
    let (over_tx, over) = mpsc::channel();
    host.on_sync_release(move || {
        let _ = over_tx.send(());
    });
    let (tx, events) = mpsc::channel::<TelemetryEvent>();
    let tx = Mutex::new(tx);
    let sink: Sink = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    let b = lan.b.clone();
    let returned = Arc::new(AtomicBool::new(false));
    let r = returned.clone();
    let window = std::thread::spawn(move || {
        let st =
            start_for(&*b, &ScreenHolds::default(), "main", ptu(), sink).map(|st| st.streaming);
        r.store(true, Ordering::SeqCst);
        st
    });
    // Time for the window's start to get under way: without the start gate it went through
    // now, inside the pass's start (or between its start and its let-go, where the pass's
    // own-sink let-go alone would still keep the window's events: hence this check).
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !returned.load(Ordering::SeqCst),
        "the window's start waits for the pass's let-go"
    );
    {
        let (m, c) = &*go;
        *m.lock().unwrap() = true;
        c.notify_all();
    }
    over.recv_timeout(Duration::from_secs(5))
        .expect("the sync pass is over");
    let streaming = window.join().unwrap().unwrap();
    assert_eq!(streaming, Some(ptu()));
    assert!(host.attached(), "the window holds the stream");
    // From now on, frames still reach the window.
    while events.try_recv().is_ok() {}
    let t0 = Instant::now();
    loop {
        match events.recv_timeout(Duration::from_millis(100)) {
            Ok(e) if e.frame.is_some() => break,
            _ => assert!(
                t0.elapsed() < Duration::from_secs(5),
                "the window gets no frames"
            ),
        }
    }
    assert_eq!(
        host.background(),
        Some(ptu()),
        "still wanted for the device"
    );
}

#[test]
fn a_window_starting_during_a_slow_background_start_keeps_its_events() {
    a_window_starting_during_a_background_start(true);
}

#[test]
fn a_window_starting_before_the_background_start_lets_go_keeps_its_events() {
    a_window_starting_during_a_background_start(false);
}

/// A window's slow start (a schema or exe scan) holds the start gate: Stop, a Settings save and
/// the bridge's switch each return at once (their sync pass finds the gate held and leaves
/// itself asked for), and once the start is over that pass runs: the bridge listens and takes
/// the stream on when the window lets go.
#[test]
fn stop_and_settings_do_not_wait_for_a_window_s_slow_start() {
    use crate::contract::mock_telemetry::StartHook;
    use crate::contract::telemetry::{
        ScreenHolds, TelemetryBackend, TelemetryBridgeSettings, TelemetryConfigureRequest,
        TelemetrySettings, start_for,
    };
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    host.bridge()
        .attach_backend(Arc::downgrade(&lan.b) as BackendRef);
    let (paused_tx, paused) = mpsc::channel::<()>();
    let paused_tx = Mutex::new(paused_tx);
    let (go_tx, go) = mpsc::channel::<()>();
    let go = Mutex::new(go);
    let first = AtomicBool::new(true);
    lan.b.tele().start_hook = StartHook(Some(Arc::new(move || {
        if first.swap(false, Ordering::SeqCst) {
            let _ = paused_tx.lock().unwrap().send(());
            let _ = go.lock().unwrap().recv();
        }
        Ok(())
    })));
    let b = lan.b.clone();
    let window = std::thread::spawn(move || {
        start_for(
            &*b,
            &ScreenHolds::default(),
            "main",
            ptu(),
            Arc::new(|_| {}),
        )
        .map(|st| st.streaming)
    });
    paused
        .recv_timeout(Duration::from_secs(5))
        .expect("the window's start is under way");
    let bridge_port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let prompt = |what: &str, f: Box<dyn FnOnce(&MockBackend) -> bool + Send>| {
        let b = lan.b.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f(&b));
        });
        let ok = rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap_or_else(|_| panic!("{what} waits for the window's start"));
        assert!(ok, "{what} failed");
    };
    prompt("Stop", Box::new(|b| b.telemetry_stop().is_ok()));
    prompt(
        "a Settings save",
        Box::new(|b| {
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
            .is_ok()
        }),
    );
    prompt(
        "the bridge's switch",
        Box::new(move |b| {
            b.telemetry_bridge_configure(TelemetryBridgeSettings {
                enabled: true,
                port: bridge_port,
            })
            .is_ok()
        }),
    );
    assert_eq!(
        host.bridge().status().port,
        None,
        "not before the start is over"
    );
    go_tx.send(()).unwrap();
    let streaming = window.join().unwrap().unwrap();
    assert_eq!(streaming, Some(ptu()));
    // The pass left for later ran once the window's start let go.
    until("the bridge listens", || {
        host.bridge().status().port == Some(bridge_port)
    });
    assert_eq!(host.background(), Some(ptu()), "wanted for the bridge");
    assert!(host.attached(), "the window still holds the stream");
    assert!(host.start_gate_free());
}

/// Three wrong codes close the window: the third hears `locked`, the PC's panel says so, the
/// real code hears `locked`, Activity warns once and the PC is told at once.
#[test]
fn wrong_codes_lock_the_window_and_both_sides_hear_it() {
    let lan = Lan::new();
    let lines = activity_lines(&lan);
    let emitted = Arc::new(AtomicUsize::new(0));
    let e = emitted.clone();
    lan.host().set_emitter(Arc::new(move |_| {
        e.fetch_add(1, Ordering::SeqCst);
    }));
    lan.host().pair_begin().unwrap();
    let s = window_secret(&lan);
    let before = emitted.load(Ordering::SeqCst);
    let bad = pair_body(&b64url(&[7; 16]), "Phone");
    let answers: Vec<Value> = (0..pairing::MAX_BAD_PER_PEER)
        .map(|_| post(lan.port, "/api/pair", &bad).json()["reason"].clone())
        .collect();
    assert_eq!(
        answers,
        [json!("bad_code"), json!("bad_code"), json!("locked")]
    );
    assert!(
        emitted.load(Ordering::SeqCst) > before,
        "the PC's panel is told"
    );
    assert_eq!(lan.status().pair_ended.as_deref(), Some("locked"));
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    assert_eq!(r.json()["reason"], "locked");
    // The address that closed it, trying again: the truth (no window), nothing more.
    let r = post(lan.port, "/api/pair", &bad);
    assert_eq!(r.json()["reason"], "no_window");
    // New code opens a fresh window and the panel's state goes.
    lan.host().pair_renew().unwrap();
    assert!(lan.status().pair_ended.is_none());
    assert_ne!(window_secret(&lan), s);
    // Wrong codes close that one too, within the minute: its warning is written as well (its
    // own line, never held back with the other "locked" lines).
    for _ in 0..pairing::MAX_BAD_PER_PEER {
        post(lan.port, "/api/pair", &bad);
    }
    assert_eq!(lan.status().pair_ended.as_deref(), Some("locked"));
    let got = lines.lock().unwrap().clone();
    let closed: Vec<_> = got
        .iter()
        .filter(|(l, _)| l.contains("the pairing window is closed after too many wrong codes"))
        .collect();
    assert_eq!(closed.len(), 2, "one per window: {got:?}");
    assert!(closed.iter().all(|(_, warn)| *warn), "warnings");
    assert_eq!(
        got.iter()
            .filter(|(l, _)| l.contains("its window had closed"))
            .count(),
        1,
        "the real code's try: {got:?}"
    );
}

/// "New code" with no window open (it ran out, or none was ever opened) opens one; Decline
/// ends the window at once, and the device still hears "declined" after a new code.
#[test]
fn new_code_after_a_decline_and_the_device_still_hears_it() {
    let lan = Lan::new();
    lan.host().pair_renew().unwrap();
    let s = window_secret(&lan);
    let r = post(lan.port, "/api/pair", &pair_body(&s, "Phone"));
    let request = r.json()["request"].as_str().unwrap().to_owned();
    lan.host().pair_decide(&request, false).unwrap();
    let st = lan.status();
    assert!(st.pairing.is_none(), "no live QR after Decline");
    assert!(st.request.is_none());
    lan.host().pair_renew().unwrap();
    let wp = hex(&pairing::wait_proof(&device::key(Via::Qr, &s), &request));
    let a = post(
        lan.port,
        "/api/pair/wait",
        &json!({"request": request, "proof": wp}),
    );
    assert_eq!(a.json()["state"], "declined", "{}", a.body);
}

/// A stream whose page sends no request for the idle time is dropped (a phone gone without
/// closing the connection no longer holds the stream); one whose page reads the status stays.
#[test]
fn a_stream_whose_page_went_quiet_is_dropped() {
    let lan = Lan::new();
    lan.host().set_stream_idle(Duration::from_millis(600));
    let mut quiet = lan.pair("Quiet");
    let (_c1, _) = quiet.events();
    let mut busy = lan.pair("Busy");
    let (_c2, _) = busy.events();
    until("both streams", || lan.host().open_streams() == 2);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(1500) {
        assert_eq!(busy.call("telemetry_status", &json!({})).status, 200);
        std::thread::sleep(Duration::from_millis(150));
    }
    assert_eq!(lan.host().open_streams(), 1, "the quiet one went");
    assert!(
        lan.status()
            .devices
            .iter()
            .any(|d| d.name == "Busy" && d.connected)
    );
}

/// Leave, come back and leave again inside the grace: the stream is kept until a full grace
/// after the last leave (the first leave's release does nothing).
#[test]
fn a_stale_release_does_not_stop_the_stream_early() {
    let lan = lan_with_live_telemetry();
    lan.host().set_release_grace(Duration::from_millis(1000));
    let host = lan.b.telemetry_host().clone();
    let mut d = lan.pair("Phone");
    let (c, _) = d.events();
    until("started", || host.runs_detached(&ptu()));
    drop(c);
    until("gone", || lan.host().open_streams() == 0);
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_millis(300));
    let (c2, _) = d.events();
    until("back", || lan.host().open_streams() == 1);
    std::thread::sleep(Duration::from_millis(
        600u64.saturating_sub(t0.elapsed().as_millis() as u64),
    ));
    drop(c2);
    until("gone again", || lan.host().open_streams() == 0);
    // Past the first leave's grace, before the second one's.
    std::thread::sleep(Duration::from_millis(
        1250u64.saturating_sub(t0.elapsed().as_millis() as u64),
    ));
    assert_eq!(
        host.target(),
        Some(ptu()),
        "kept: a full grace after the last leave"
    );
    until("released after the second grace", || {
        host.target().is_none()
    });
}

/// A device holding the stream does not open the telemetry bridge's loopback port, and Live
/// telemetry off stops the stream it holds.
#[test]
fn a_device_s_hold_opens_no_bridge_port_and_live_telemetry_off_stops_it() {
    use crate::contract::telemetry::{TelemetryBackend, TelemetryConfigureRequest};
    let lan = lan_with_live_telemetry();
    let host = lan.b.telemetry_host().clone();
    let mut d = lan.pair("Phone");
    let (_c, _) = d.events();
    until("started for the device", || host.runs_detached(&ptu()));
    assert!(host.bridge().status().port.is_none(), "the bridge is off");
    let mut s = lan.b.telemetry_status().unwrap().settings;
    s.enabled = false;
    lan.b
        .telemetry_configure(TelemetryConfigureRequest {
            target: Some(ptu()),
            settings: s,
            replace_other: false,
        })
        .unwrap();
    assert!(host.target().is_none(), "stopped with Live telemetry off");
    // The rest is the sync's, which may be another pass of a sync still holding the gate
    // (Settings never waits for one): done soon after.
    until("LAN view stopped and nothing wanted any more", || {
        host.background().is_none()
            && lan.host().open_streams() == 0
            && lan.host().stream_note().is_none()
    });
    // A late release or hold changes nothing.
    std::thread::sleep(Duration::from_millis(500));
    assert!(host.target().is_none());
}

/// LAN view and the stream overlay hold the background stream together, by one rule (a device's
/// or an OBS page's event stream open): either one keeps it while the other lets go, a screen's
/// Stop with only a device holding keeps it, the overlay alone opens no bridge port, and it
/// stops only once nothing wants it.
#[test]
fn a_device_and_the_overlay_hold_the_stream_together_until_neither_wants_it() {
    use crate::contract::overlay::{OverlayBackend, OverlayConfigureRequest};
    use crate::contract::telemetry::TelemetryBackend;
    let lan = lan_with_live_telemetry_on(MockBackend::default().with_overlay_available(true));
    let host = lan.b.telemetry_host().clone();
    // The overlay on, on a port it really listens on: a free port picked here can be taken by
    // another test's server before the overlay binds it (then that server answers the page),
    // so a refused port is swapped for another one.
    let overlay_on = || -> u16 {
        for _ in 0..10 {
            let port = std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let st = lan
                .b
                .overlay_configure(OverlayConfigureRequest {
                    enabled: true,
                    port,
                })
                .unwrap();
            if st.state == crate::contract::overlay::OverlayState::Listening {
                return port;
            }
        }
        panic!("the overlay found no free port");
    };
    let overlay_off = |port: u16| {
        lan.b
            .overlay_configure(OverlayConfigureRequest {
                enabled: false,
                port,
            })
            .unwrap();
    };
    // An OBS page of the overlay: its event stream open.
    let obs_page = |port: u16| {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            s,
            "GET /o/ship-bar/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        )
        .unwrap();
        let mut buf = [0u8; 256];
        let k = s.read(&mut buf).unwrap();
        let head = String::from_utf8_lossy(&buf[..k]).into_owned();
        assert!(
            head.starts_with("HTTP/1.1 200"),
            "the overlay's stream: {head}"
        );
        until("the page is counted", || lan.b.telemetry_overlay_wants());
        s
    };
    let mut d = lan.pair("Phone");
    let (c, _) = d.events();
    until("started for the device", || host.runs_detached(&ptu()));
    let session = host.session();

    // (1) The overlay on with a page, then off, while the device holds: the stream stays.
    let port = overlay_on();
    assert!(
        !lan.b.telemetry_overlay_wants(),
        "the switch alone wants nothing"
    );
    let page = obs_page(port);
    overlay_off(port);
    drop(page);
    assert!(!lan.b.telemetry_overlay_wants());
    assert_eq!(host.target(), Some(ptu()), "kept for the device");
    assert_eq!(host.session(), session, "not started again");

    // (3) The Live page takes it over and Stops with only the device's hold: kept.
    let sink: crate::contract::telemetry::Sink = Arc::new(|_| {});
    lan.b.telemetry_start(ptu(), sink).unwrap();
    assert!(host.attached());
    lan.b.telemetry_stop().unwrap();
    assert!(!host.attached());
    assert_eq!(host.target(), Some(ptu()), "kept for the device after Stop");
    assert_eq!(host.background(), Some(ptu()));
    assert_eq!(host.session(), session);

    // (2) The overlay on again with a page, the last device leaves (past the grace): kept for
    // the overlay's page, and still no bridge port.
    let port = overlay_on();
    let _page = obs_page(port);
    drop(c);
    until("the device's stream is gone", || {
        lan.host().open_streams() == 0
    });
    std::thread::sleep(Duration::from_millis(900));
    assert!(!lan.host().wants_stream());
    assert_eq!(host.target(), Some(ptu()), "kept for the overlay");
    assert_eq!(host.session(), session, "the same stream");
    assert!(host.bridge().status().port.is_none(), "the bridge is off");

    // (4) The overlay off too: nothing wants it, the stream stops.
    overlay_off(port);
    assert!(host.target().is_none(), "stopped once nothing wants it");
    assert!(host.background().is_none());
}

// ---- game actions (stage 5) ---------------------------------------------------------------

impl Lan {
    /// "Allow game actions" in the app as given (Live telemetry on).
    fn game_actions(&self, on: bool) {
        let mut t = self.b.tele();
        t.settings.enabled = true;
        t.settings.triggers = on;
    }

    /// The synthetic stream runs and is connected.
    fn run_game(&self) {
        let host = self.b.telemetry_host().clone();
        host.start_mock(
            crate::contract::types::ChannelRef {
                install: "inst-test".into(),
                channel: "PTU".into(),
            },
            Arc::new(|_| {}),
        );
        until("the stream connects", || host.game_running());
    }

    /// "Allow actions" for the device, as the PC's switch sets it.
    fn allow(&self, d: &Dev, on: bool) {
        self.b
            .lan_device_update(crate::contract::lan::LanDeviceUpdate {
                id: d.id.clone(),
                name: None,
                allow_actions: Some(on),
                screens: None,
            })
            .unwrap();
    }

    /// The Activity lines LAN view's actions wrote, oldest first.
    fn press_lines(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .b
            .activity(1_000)
            .unwrap()
            .into_iter()
            .map(|e| e.message)
            .filter(|m| m.contains(" pressed "))
            .collect();
        v.reverse();
        v
    }
}

fn reason(a: &Answer) -> (u16, Value) {
    (a.status, a.json()["reason"].clone())
}

#[test]
fn a_press_needs_the_device_switch_game_actions_and_a_running_game() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    let press = json!({"action": "v_lights"});
    let me = |d: &mut Dev| d.signed("/api/me", &json!({}));

    // Device off (as paired): refused whatever else is on; no list either.
    lan.game_actions(true);
    lan.run_game();
    assert_eq!(
        reason(&d.call("telemetry_trigger", &press)),
        (403, json!("device_off"))
    );
    assert_eq!(
        reason(&d.call("telemetry_actions", &json!({}))),
        (403, json!("device_off"))
    );
    let mut said = me(&mut d).json();
    assert!(said["now_ms"].take().is_u64(), "the PC's clock");
    assert_eq!(
        said,
        json!({"name": "Test tablet", "actions": "device_off", "now_ms": null})
    );

    // Device on, "Allow game actions" off.
    lan.allow(&d, true);
    d.open();
    lan.game_actions(false);
    assert_eq!(
        reason(&d.call("telemetry_trigger", &press)),
        (403, json!("game_actions_off"))
    );
    assert_eq!(me(&mut d).json()["actions"], json!("game_actions_off"));

    // Both on, the stream stopped.
    lan.game_actions(true);
    lan.b.telemetry_host().stop();
    assert_eq!(
        reason(&d.call("telemetry_trigger", &press)),
        (403, json!("not_running"))
    );
    assert_eq!(me(&mut d).json()["actions"], json!("not_running"));

    // All three: the list (names and categories only) and one press reach the game. (The
    // refused presses above count toward the device's 4 a second: a new second first.)
    lan.run_game();
    std::thread::sleep(actions::RATE_WINDOW);
    assert_eq!(me(&mut d).json()["actions"], json!("ready"));
    let l = d.call("telemetry_actions", &json!({}));
    assert_eq!(l.status, 200, "{}", l.body);
    let list = l.json();
    let names: Vec<&str> = list["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["action_name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"v_lights"), "{names:?}");
    for a in list["actions"].as_array().unwrap() {
        let mut keys: Vec<&String> = a.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["action_name", "category"]);
    }
    // The dangerous actions are not in a device's list: they are named as kept on the PC.
    for n in &names {
        assert!(
            !starorg_telemetry::trigger::is_dangerous(n),
            "{n} is served"
        );
    }
    let pc_only = list["pc_only"].as_array().unwrap();
    assert!(pc_only.contains(&json!("v_self_destruct")), "{pc_only:?}");
    let a = d.call("telemetry_trigger", &press);
    assert_eq!(a.status, 200, "{}", a.body);
    assert_eq!(a.json()["outcome"]["status"], json!("OK"), "{}", a.body);

    // A dangerous action is never pressed from a device, and a device's confirmation is not
    // even part of a press.
    let a = d.call("telemetry_trigger", &json!({"action": "v_self_destruct"}));
    assert_eq!(
        (a.status, a.json()),
        (403, json!({"error": "pc_only"})),
        "{}",
        a.body
    );

    // A hold, a repeat, a confirmation or anything else in the body is refused before any of
    // it.
    for bad in [
        json!({"action": "v_lights", "hold_ms": 500}),
        json!({"action": "v_lights", "repeat": 5}),
        json!({"action": "v_self_destruct", "confirmed": true}),
        json!({"req": {"action": "v_lights"}}),
    ] {
        assert_eq!(d.call("telemetry_trigger", &bad).status, 400, "{bad}");
    }
}

#[test]
fn a_replayed_press_is_refused() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    lan.game_actions(true);
    lan.run_game();
    lan.allow(&d, true);
    d.open();
    let path = "/api/c/telemetry_trigger";
    let body = json!({"action": "v_lights"}).to_string();
    let a = d.auth("POST", path, body.as_bytes());
    let first = raw(lan.port, "POST", path, Some(&a), body.as_bytes());
    assert_eq!(first.status, 200, "{}", first.body);
    let again = raw(lan.port, "POST", path, Some(&a), body.as_bytes());
    assert_eq!(
        (again.status, again.json()),
        (401, json!({"error": "unauthorized"}))
    );
    // One Activity line: the press that went through, not the replay.
    assert_eq!(lan.press_lines().len(), 1, "{:?}", lan.press_lines());
}

#[test]
fn a_device_gets_four_presses_a_second() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    lan.game_actions(true);
    lan.run_game();
    lan.allow(&d, true);
    d.open();
    let mut codes = Vec::new();
    for _ in 0..(actions::PRESSES_PER_SECOND + 2) {
        codes.push(
            d.call("telemetry_trigger", &json!({"action": "v_lights"}))
                .status,
        );
    }
    // The first four reach the gate (its own debounce answers the repeats); the rest wait.
    assert_eq!(&codes[..actions::PRESSES_PER_SECOND], &[200; 4]);
    assert_eq!(&codes[actions::PRESSES_PER_SECOND..], &[429, 429]);
    // The press that reached the game is written; of the refusals that followed (the gate's
    // debounce, then the rate) only the first, the rest are counted for one summary line.
    let lines = lan.press_lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], "LAN view: Test tablet pressed v_lights: OK");
    assert!(lines[1].contains(": refused ("), "{lines:?}");
    std::thread::sleep(actions::RATE_WINDOW);
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        200,
        "a second later"
    );
}

#[test]
fn turning_actions_off_or_removing_the_device_drops_it_at_once() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    lan.game_actions(true);
    lan.run_game();
    lan.allow(&d, true);
    d.open();
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        200
    );
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);

    // Off on the PC: the open session and its stream end; a fresh session opens (the view
    // goes on) but its press is refused as device_off.
    lan.allow(&d, false);
    assert_eq!(lan.host().open_streams(), 0);
    let (_, ended) = read_until(&mut c, |_| false);
    assert!(ended, "the stream closed");
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        401,
        "the old session is gone"
    );
    d.open();
    assert_eq!(
        reason(&d.call("telemetry_trigger", &json!({"action": "v_lights"}))),
        (403, json!("device_off"))
    );

    // On again, then removed: the next press is refused.
    lan.allow(&d, true);
    d.open();
    lan.host().device_remove(&d.id).unwrap();
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        401
    );
}

#[test]
fn turning_actions_off_fails_closed_when_the_device_list_cannot_be_saved() {
    let lan = Lan::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lan-devices.json");
    lan.host().set_store(
        Some(path.clone()),
        Arc::new(crate::tokens::MemoryStore::default()),
    );
    let mut d = lan.pair("Test tablet");
    lan.game_actions(true);
    lan.run_game();
    lan.allow(&d, true);
    d.open();
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        200
    );
    // The file cannot be written any more (a folder in its place).
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let off = lan
        .b
        .lan_device_update(crate::contract::lan::LanDeviceUpdate {
            id: d.id.clone(),
            name: None,
            allow_actions: Some(false),
            screens: None,
        });
    assert!(off.is_err(), "the failed save is reported");
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        401,
        "the device's session ended anyway"
    );
    d.open();
    assert_eq!(
        reason(&d.call("telemetry_trigger", &json!({"action": "v_lights"}))),
        (403, json!("device_off")),
        "the revoke is in effect in memory"
    );
}

#[test]
fn removing_a_device_ends_its_sessions_even_when_the_device_list_cannot_be_saved() {
    let lan = Lan::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lan-devices.json");
    lan.host().set_store(
        Some(path.clone()),
        Arc::new(crate::tokens::MemoryStore::default()),
    );
    let mut d = lan.pair("Test tablet");
    d.open();
    let now = lan.host().core.now();
    assert!(lan.host().core.sessions.lock().unwrap().alive(now, &d.sid));
    // The file cannot be written any more (a folder in its place).
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let lines = Arc::new(Mutex::new(Vec::<(String, bool)>::new()));
    let l2 = lines.clone();
    lan.host().set_activity(Arc::new(move |line: &str, warn| {
        l2.lock().unwrap().push((line.to_owned(), warn));
    }));
    let err = lan.host().device_remove(&d.id).unwrap_err();
    assert_eq!(
        err.message,
        crate::lan::REMOVE_UNSAVED,
        "the failed save is reported"
    );
    assert!(
        lines
            .lock()
            .unwrap()
            .iter()
            .any(|(l, warn)| *warn && l.starts_with("LAN view: removed Test tablet for now;")),
        "{:?}",
        lines.lock().unwrap()
    );
    let now = lan.host().core.now();
    assert!(
        !lan.host().core.sessions.lock().unwrap().alive(now, &d.sid),
        "its session (and so its streams) ended anyway"
    );
    assert_eq!(
        d.call("telemetry_status", &json!({})).status,
        401,
        "the device is gone"
    );
    // The file can be written again: the next write of the list saves the removal too.
    std::fs::remove_dir(&path).unwrap();
    let other = lan.pair("Second tablet");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(
        saved.contains(&other.id) && !saved.contains(&d.id),
        "{saved}"
    );
    assert!(!lock(&lan.host().core.devices).unsaved());
}

#[test]
fn press_activity_names_the_device_and_action_and_no_secret() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    lan.game_actions(true);
    lan.run_game();
    lan.allow(&d, true);
    d.open();
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        200
    );
    lan.game_actions(false);
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        403
    );
    let lines = lan.press_lines();
    assert_eq!(
        lines,
        [
            "LAN view: Test tablet pressed v_lights: OK",
            "LAN view: Test tablet pressed v_lights: refused (game actions are off on the PC)",
        ]
    );
    // Nothing secret anywhere in Activity: no key, session, counter MAC, device id or address.
    let all: Vec<String> = lan
        .b
        .activity(1_000)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .collect();
    assert!(
        all.iter()
            .any(|l| l == "LAN view: actions allowed from Test tablet")
    );
    for l in &all {
        for s in [
            hex(&d.kd),
            hex(&d.ks),
            d.sid.clone(),
            d.id.clone(),
            "127.0.0.1".into(),
        ] {
            assert!(!l.contains(&s), "{l}");
        }
    }
}

#[test]
fn a_flood_of_refused_presses_writes_one_line_and_a_summary() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    lan.game_actions(true);
    lan.run_game();
    // Actions off for the device (view only): a script sends presses anyway.
    for _ in 0..20 {
        let a = d.call("telemetry_trigger", &json!({"action": "v_lights"}));
        assert!(matches!(a.status, 403 | 429), "{}", a.body);
    }
    assert_eq!(
        lan.press_lines(),
        ["LAN view: Test tablet pressed v_lights: refused (actions are off for this device)"]
    );
    // Removed on the PC: what was counted comes out as one summary line at once.
    lan.host().device_remove(&d.id).unwrap();
    let summaries: Vec<String> = lan
        .b
        .activity(1_000)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .filter(|m| m.contains("more presses refused"))
        .collect();
    assert_eq!(
        summaries,
        [actions::refused_summary("Test tablet", 19)],
        "{summaries:?}"
    );
}

#[test]
fn a_device_never_reaches_the_pc_s_lan_commands() {
    let lan = Lan::new();
    let mut d = lan.pair("Test tablet");
    for n in crate::contract::lan::LAN_COMMAND_NAMES {
        assert!(project::REMOTE_NEVER.contains(n), "{n} is not named never");
    }
    // Its own switch, signed correctly: no route, nothing changed.
    let a = d.call(
        "lan_device_update",
        &json!({"req": {"id": d.id, "allow_actions": true}}),
    );
    assert_eq!(a.status, 404, "{}", a.body);
    for (name, body) in [
        ("lan_device_remove", json!({"req": {"id": d.id}})),
        (
            "lan_device_screen",
            json!({"req": {"id": d.id, "screen": PHONE_SCREEN}}),
        ),
        ("lan_devices_clear", json!({})),
        ("lan_pair_begin", json!({})),
        ("lan_configure", json!({})),
    ] {
        assert_eq!(d.call(name, &body).status, 404, "{name}");
    }
    let devs = lan.status().devices;
    assert_eq!(devs.len(), 1);
    assert!(!devs[0].allow_actions, "the switch is only set on the PC");
    assert_eq!(
        reason(&d.call("telemetry_trigger", &json!({"action": "v_lights"}))),
        (403, json!("device_off"))
    );
}

/// Ship maker theme (docs/plans/specs/maker-theme.md): the class table is the window's
/// (`app/tests/fixtures/maker-classes.json` is read by both), and the event's `maker` word is
/// null while the setting is Default, the ship's maker with Auto, `none` with no ship.
#[test]
fn maker_word_follows_the_setting_and_the_ship_class_table_matches_the_window() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/maker-classes.json");
    let fx: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    for case in fx["cases"].as_array().unwrap() {
        let class = case[0].as_str().unwrap();
        assert_eq!(project::maker_of_class(class), case[1].as_str(), "{class}");
    }

    use starorg_telemetry::context::{ContextView, Mode};
    let ev = |ctx: Option<(Mode, &str)>| {
        let mut e = secret_events().0[0].clone();
        e.context = ctx.map(|(mode, ship)| ContextView {
            mode,
            vehicle_type: None,
            ship: Some(ship.into()),
            master: None,
            since: None,
        });
        e
    };
    let word = |e: &TelemetryEvent, auto: bool| project::remote_event(e, auto)["maker"].clone();
    // The secret frame's snapshot has no ship: the context names it.
    let drake = ev(Some((Mode::Pilot, "DRAK_Cutlass_Black")));
    assert_eq!(word(&drake, false), Value::Null);
    assert_eq!(word(&drake, true), json!("drake"));
    let foot = ev(Some((Mode::Onfoot, "DRAK_Cutlass_Black")));
    assert_eq!(word(&foot, true), json!("none"));
    let crusader = ev(Some((Mode::Crew, "CRUS_Starlifter_C2")));
    assert_eq!(word(&crusader, true), json!("other"));
    let nothing = ev(None);
    assert_eq!(word(&nothing, true), json!("none"));
    assert_eq!(word(&nothing, false), Value::Null);
}

#[test]
fn the_backend_tells_lan_view_when_the_ship_maker_setting_changes() {
    use crate::contract::Backend;
    use crate::contract::types::MakerAccent;
    let b = MockBackend::default();
    let ev = &secret_events().0[0];
    let mut s = b.get_settings().unwrap();
    assert_eq!(s.appearance.maker_accent, MakerAccent::Default);
    s.appearance.maker_accent = MakerAccent::Auto;
    b.save_settings(s.clone()).unwrap();
    assert!(b.telemetry_host().lan().maker_auto());
    assert_ne!(project::remote_event(ev, true)["maker"], Value::Null);
    s.appearance.maker_accent = MakerAccent::Default;
    b.save_settings(s).unwrap();
    assert!(!b.telemetry_host().lan().maker_auto());
}

// ---- Screens on a device (lan/screens.rs) --------------------------------------------------

/// A made-up path in a field no design has.
const FAKE_PATH: &str = "C:/Users/Fake_Pilot_Zq9/secret";
/// A made-up log watch name.
const FAKE_WATCH: &str = "Watch for Qx7";

impl Lan {
    fn screens(&self, d: &Dev, on: bool) {
        self.b
            .lan_device_update(crate::contract::lan::LanDeviceUpdate {
                id: d.id.clone(),
                name: None,
                allow_actions: None,
                screens: Some(on),
            })
            .unwrap();
    }

    /// A device that asks to pair; its request, not answered yet.
    fn ask_to_pair(&self, name: &str) -> String {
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
        a.json()["request"].as_str().unwrap().to_owned()
    }

    /// The layouts file with one design, one panel and one look it uses, and one of each it
    /// does not.
    fn save_layouts(&self) {
        use crate::contract::cockpit::{CockpitBackend as _, CockpitDoc, CockpitLayoutsSave};
        let panel = |label: &str| {
            json!({
                "format": "starorg-codex-panel", "version": 1, "name": label, "file": FAKE_PATH,
                "size": {"default": [8, 6], "min": [4, 3], "max": [24, 12]},
                "elements": [
                    {"kind": "readout", "at": [0, 0, 12, 6], "signal": "ship.speed", "label": "Speed", "raw": {"path": FAKE_PATH}},
                    {"kind": "readout", "at": [0, 6, 12, 6], "signal": "game.log.watch1.count", "label": FAKE_WATCH},
                    {"kind": "button", "at": [12, 0, 12, 6], "action": "v_lights", "label": "Lights"},
                    {"kind": "lamp", "at": [12, 6, 12, 6], "signal": "control.gear", "map": {"DOWN": "Down"}},
                    {"kind": "later", "at": [0, 12, 12, 6], "source": FAKE_PATH}
                ]
            })
        };
        let look = json!({"format": "starorg-codex-look", "version": 1, "name": "L", "colour": {"bg": "#000000", "x": FAKE_PATH}, "from": FAKE_PATH});
        let doc: CockpitDoc = serde_json::from_value(json!({
            "v": 1, "rev": 0,
            "panels": {"panel-a": panel("Used"), "panel-b": panel("Not used")},
            "looks": {"look-a": look, "look-b": look},
            "layouts": [
                {"kind": "design", "id": "mine", "name": "My\u{202e} screen", "made_for": "touch", "origin": FAKE_PATH,
                 "hints": {"shape": "tall", "look": "look-a"},
                 "pack_items": {"x": {"pack": "Some pack", "name": FAKE_PATH}},
                 "pages": [{"id": "p1", "name": "Main",
                            "panels": [{"id": "a", "panel": "panel-a"}, {"id": "b", "panel": "builtin-speed"}, {"id": "c", "panel": "../x"}],
                            "forms": {"tall": [{"p": "a", "x": 0, "y": 0, "w": 24, "h": 6}]}}]},
                {"kind": "later", "id": "other", "path": FAKE_PATH}
            ],
            "overlays": {"panel-1": {"name": "Stream", "panel": "panel-b", "look": "hud", "w": 400, "h": 300}}
        }))
        .unwrap();
        self.b
            .cockpit_layouts_save(CockpitLayoutsSave { doc, base_rev: 0 })
            .unwrap();
    }
}

#[test]
fn screens_answer_only_a_paired_device_whose_switch_is_on() {
    let lan = Lan::new();
    lan.save_layouts();
    // No signature: nothing, whatever the switch.
    for p in ["cockpit_signals", "cockpit_screens"] {
        assert_eq!(
            post(lan.port, &format!("/api/c/{p}"), &json!({})).status,
            401
        );
    }
    let mut d = lan.pair("Test phone");
    let mut other = lan.pair("Test tablet");
    // Off as paired: refused, and the page is not told of a tab.
    let views = |d: &mut Dev| {
        lock(&lan.host().core.reads).clear();
        [
            d.call("cockpit_signals", &json!({"ids": ["ship.speed"]})),
            d.call("cockpit_screens", &json!({})),
            d.call("cockpit_screens", &json!({"id": "mine"})),
        ]
    };
    for a in views(&mut d) {
        assert_eq!(
            (a.status, a.body.as_str()),
            (403, "{\"error\":\"screens_off\"}")
        );
    }
    assert!(d.signed("/api/me", &json!({})).json()["screens"].is_null());
    // On for this device only.
    lan.screens(&d, true);
    for a in views(&mut d) {
        assert_eq!(a.status, 200, "{}", a.body);
    }
    assert_eq!(
        d.signed("/api/me", &json!({})).json()["screens"],
        json!(true)
    );
    for a in views(&mut other) {
        assert_eq!(a.status, 403);
    }
    // Off again: the next request is refused, in the same session.
    lan.screens(&d, false);
    for a in views(&mut d) {
        assert_eq!(a.status, 403);
    }
    // Nothing a device sends reaches the switch or the file.
    for n in [
        "telemetry_signals",
        "lan_device_update",
        "lan_device_screen",
        "cockpit_layouts_get",
        "cockpit_layouts_save",
        "packs_documents",
    ] {
        assert_eq!(
            d.call(n, &json!({"req": {"id": d.id, "screens": true}}))
                .status,
            404,
            "{n}"
        );
    }
}

#[test]
fn a_device_s_signals_are_named_ones_and_hold_no_identity_crimestat_place_or_watch() {
    let b = crate::contract::signals::tests::seeded_bus();
    let all = crate::contract::signals::view(&b, None, 5);
    let every: Vec<&str> = starorg_signals::SignalId::all()
        .map(|i| i.as_str())
        .collect();
    let v = screens::signals(&all, &json!({"ids": every})).unwrap();
    let got: Vec<&String> = v["values"].as_object().unwrap().keys().collect();
    let held: Vec<&str> = every
        .iter()
        .copied()
        .filter(|id| !got.iter().any(|g| g == id))
        .collect();
    for id in &held {
        assert!(
            starorg_signals::SignalId::of(id).unwrap().def().class
                == starorg_signals::Class::Identity
                || id.starts_with("game.log.watch")
                || id.contains("crime")
                // Counts every alert that fires, a CrimeStat one too.
                || *id == "alert.fired"
                || id.starts_with("game.log.jurisdiction_changed")
                // Its text names a jurisdiction change.
                || *id == "game.log.last_event"
                || *id == "game.log.place",
            "{id} is held back: is that meant?"
        );
    }
    for id in [
        "identity.balance",
        "identity.handle",
        "identity.location",
        "identity.shard",
        "identity.ship_name",
        "game.crime_stat",
        "alert.crimestat_raised",
        "alert.crimestat_high",
        "game.log.place",
        "game.log.jurisdiction_changed.since",
        "game.log.last_event",
        "game.log.watch1",
        "game.log.watch8.active",
    ] {
        assert!(held.contains(&id), "{id}");
    }
    // A signal added to the catalogue: decide in lan/screens.rs whether a device may have it,
    // then count it here.
    assert_eq!((every.len(), held.len()), (SIGNALS_ALL, SIGNALS_HELD));

    // Only what was asked for, and the link; hostile and unknown ids are left out.
    let v = screens::signals(
        &all,
        &json!({"ids": ["ship.speed", "identity.balance", "pc.place", "pc.qt.floor", "pc.shard", "pc.region", "../../x", "", "game.*", "SHIP.SPEED"]}),
    )
    .unwrap();
    assert_eq!(
        v["values"].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["game.link", "ship.speed"]
    );
    // The bus's number moves with the values that are held back.
    assert!(v.get("seq").is_none());
    // Every signal there is can be asked for, and a full list fits the route's body.
    assert!(every.len() <= screens::MAX_IDS);
    let longest = every.iter().max_by_key(|id| id.len()).unwrap();
    let full = json!({"ids": vec![longest; screens::MAX_IDS]}).to_string();
    assert!(full.len() <= BODY_MAX, "{}", full.len());
    let many: Vec<&str> = vec!["ship.speed"; screens::MAX_IDS + 1];
    for bad in [
        json!({"ids": "ship.speed"}),
        json!({"ids": [1]}),
        json!({"ids": {"a": 1}}),
        json!({"ids": many}),
    ] {
        assert_eq!(screens::signals(&all, &bad), Err("bad_body"), "{bad}");
    }
}

/// The catalogue's signals, and those a device does not get (34 of them are `nav.*`, which needs
/// Navigation's own switch). The 23 `timers.*` it gets.
const SIGNALS_ALL: usize = 362;
const SIGNALS_HELD: usize = 83;

/// The player's position: only with Navigation's switch for devices, and only what was asked for.
#[test]
fn a_device_gets_the_way_only_when_navigation_says_so() {
    use crate::contract::signals::{OwnScreens, tests::seeded_bus, view};
    let bus = seeded_bus();
    let ask = json!({"ids": ["nav.turn", "nav.dest", "identity.location"]});
    let got = |position: bool| {
        let own = OwnScreens {
            alerts: &bus,
            replay: false,
            position,
        };
        let v = screens::signals(&view(&bus, Some(own), 5), &ask).unwrap();
        v["values"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(got(false), ["game.link"]);
    assert_eq!(got(true), ["game.link", "nav.dest", "nav.turn"]);
}

/// What a device gets of one made-up game; `hidden`: the same game with things in it that a device
/// may not learn of (a CrimeStat and its alerts, a jurisdiction change, log watches that matched,
/// another place, handle and balance).
fn served_of(hidden: bool) -> Value {
    use starorg_signals::{Bus, Family, SignalId, Source};
    use starorg_telemetry::alerts::{self, Alert, Rule};
    use starorg_telemetry::gamelog::marks::{LogNow, LogPlace, Mark, Marks};
    use starorg_telemetry::gamelog::watch::WatchNow;
    use starorg_telemetry::publish::{AlertInput, FrameInput, LogSignals, frame_batch};
    let now: i64 = 1_795_000_000_000;
    let bus = Bus::new();
    let p = bus.publisher("test", &Family::ALL).unwrap();
    let e = p.begin(Source::Mock, now as u64);

    let schema = starorg_telemetry::mock::schema();
    let msg = starorg_telemetry::mock::frame(&schema, 3.0, &Default::default());
    let mut raw = starorg_telemetry::json::to_json(&msg);
    raw["actor"]["state"]["crime_stat"] = json!(if hidden { 4 } else { 0 });
    if hidden {
        raw["actor"]["state"]["handle"] = json!("Other_Synthetic");
        raw["actor"]["state"]["balance"] = json!(5);
    }
    let snapshot = starorg_telemetry::frames::Snapshot::from_json(&raw);
    let frame = starorg_telemetry::frames::Frame {
        seq: 1,
        received_ms: now as u64,
        snapshot,
        raw,
        qt_floor: None,
        qt_no_data: false,
        guns: Vec::new(),
    };
    let ctx =
        starorg_telemetry::context::context_of(Some(&frame.raw), true, &Default::default()).ctx;
    let context = crate::contract::telemetry::TelemetryContext {
        mode: ctx.mode,
        vehicle_type: ctx.vehicle_type,
        ship: ctx.ship,
        master: ctx.master,
        since: None,
    };
    // Every rule that reads the CrimeStat, found by what it reads: a new one is here by itself.
    let rules = alerts::defaults();
    let reads_crime = |r: &&Rule| format!("{:?}", r.trigger).contains("crime_stat");
    assert!(rules.iter().filter(reads_crime).count() >= 2);
    let shown = rules
        .iter()
        .filter(|r| r.id == "boost_low" || (hidden && reads_crime(r)));
    let holding: Vec<String> = shown.clone().map(|r| r.id.clone()).collect();
    let fired: Vec<Alert> = shown
        .map(|r| Alert {
            rule: r.id.clone(),
            severity: r.severity,
            text: String::new(),
            speech: None,
            sound: None,
            value: None,
            at_ms: now as u64,
            test: false,
            plan: None,
            pc_sound: false,
            stream_plan: None,
            sound_only: false,
            local_only: false,
        })
        .collect();
    let batch = frame_batch(
        starorg_telemetry::controls::embedded(),
        FrameInput {
            frame: &frame,
            context: &context,
            alerts: Some(AlertInput {
                rules: &rules,
                holding: &holding,
                fired: &fired,
            }),
            log_armistice: None,
            jump: None,
            recharge: &[],
        },
    );
    p.publish(e, Source::Mock, now as u64, batch);

    let mut marks = Marks::default();
    marks.hit(Mark::Spawned, Some(now - 9_000));
    let mut log = LogNow {
        place: Some(if hidden {
            LogPlace::Arena
        } else {
            LogPlace::Game
        }),
        joined_ms: Some(now - 60_000),
        ships_nearby: 2,
        ..LogNow::default()
    };
    if hidden {
        marks.hit(Mark::JurisdictionChanged, Some(now - 1_000));
        let mut own = Marks::default();
        own.hit(Mark::Spawned, Some(now - 500));
        log.watches = [Some(WatchNow {
            hits: own.get(Mark::Spawned),
            active_s: 30,
        }); 8];
    }
    log.marks = marks;
    let (batch, _) = LogSignals::default().step(&log, Some(&Marks::default()), false, now);
    p.publish(e, Source::Mock, now as u64, batch.unwrap());

    let all = crate::contract::signals::view(&bus, None, 5);
    let told = |id: &str| all.values[id].clone();
    // The hidden things did reach the bus: the equality below says something.
    assert_eq!(told("game.crime_stat"), json!(if hidden { 4 } else { 0 }));
    assert_eq!(
        told("game.log.last_event"),
        json!(if hidden {
            "Jurisdiction changed (1)"
        } else {
            "Spawned (1)"
        })
    );
    assert_eq!(told("alert.fired")["count"] != json!(1), hidden);
    assert_eq!(told("alert.active.count") != json!(1), hidden);
    assert_eq!(told("game.log.watch1.count") == json!(1), hidden);
    let every: Vec<&str> = SignalId::all().map(|i| i.as_str()).collect();
    screens::signals(&all, &json!({ "ids": every })).unwrap()
}

/// A signal worked out from held-back ones (a summary, a count, a "since", a text) differs between
/// the two games, and fails here if a device may have it.
#[test]
fn nothing_a_device_gets_is_worked_out_from_what_is_held_back() {
    let (a, b) = (served_of(false), served_of(true));
    let (x, y) = (
        a["values"].as_object().unwrap(),
        b["values"].as_object().unwrap(),
    );
    assert!(x.len() > 200);
    for (id, v) in x {
        assert_eq!(v, &y[id], "{id} tells of something held back");
    }
    assert_eq!(a, b);
}

#[test]
fn the_alert_summaries_do_not_tell_of_a_crimestat_alert() {
    let on = json!({"active": true, "value": null});
    let mut values = std::collections::BTreeMap::new();
    values.insert("alert.crimestat_high".to_owned(), on.clone());
    values.insert("alert.boost_low".to_owned(), on);
    values.insert("alert.active.count".to_owned(), json!(2));
    values.insert(
        "alert.active.severity".to_owned(),
        json!({"key": "critical", "on": null, "pending": false, "caution": false}),
    );
    let all = crate::contract::signals::TelemetrySignals {
        version: 1,
        seq: 1,
        at_ms: 1,
        values,
        plugin_values: None,
        pc_values: None,
        server_values: None,
    };
    let v = screens::signals(
        &all,
        &json!({"ids": ["alert.active.count", "alert.active.severity", "alert.crimestat_high"]}),
    )
    .unwrap();
    assert_eq!(v["values"]["alert.active.count"], json!(1));
    assert_eq!(v["values"]["alert.active.severity"]["key"], json!("warn"));
    assert!(v["values"]["alert.crimestat_high"].is_null());
}

#[test]
fn page_groups_and_tabs_reach_a_device_with_their_panels() {
    let panel = |name: &str| json!({"format": "starorg-codex-panel", "version": 1, "name": name, "size": {"default": [4, 4]}, "elements": []});
    let mut pages = vec![
        json!({"id": "a", "name": "A", "shared": true, "panels": [{"id": "p1", "panel": "one", "tabs": ["builtin-speed", "two"]}], "forms": {}}),
        json!({"id": "b", "name": "B", "parent": "a", "evil": 1, "panels": [], "forms": {}}),
    ];
    for i in 2..24 {
        pages.push(json!({"id": format!("q{i}"), "name": "Q", "panels": [], "forms": {}}));
    }
    pages[23]["panels"] = json!([{"id": "p1", "panel": "three"}]);
    let doc: crate::contract::cockpit::CockpitDoc = serde_json::from_value(json!({
        "v": 1, "rev": 1,
        "panels": {"one": panel("One"), "two": panel("Two"), "three": panel("Three"), "four": panel("Four")},
        "layouts": [{"kind": "design", "id": "mine", "name": "Mine", "hints": {"shape": "wide", "look": "hud"}, "pages": pages}]
    }))
    .unwrap();
    let v = screens::one(&doc, "mine").unwrap();
    assert_eq!(
        v["panels"].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["one", "three", "two"]
    );
    let p = &v["design"]["pages"];
    assert_eq!(p[0]["shared"], json!(true));
    assert_eq!(p[0]["panels"][0]["tabs"], json!(["builtin-speed", "two"]));
    assert_eq!(p[1]["parent"], json!("a"));
    assert!(p[1].get("evil").is_none());
    assert_eq!(screens::list(&doc)["screens"][0]["pages"], json!(24));
}

#[test]
fn a_screen_travels_with_what_it_uses_and_nothing_else_of_the_file() {
    let lan = Lan::new();
    lan.save_layouts();
    let mut d = lan.pair("Test phone");
    lan.screens(&d, true);
    let fresh = || lock(&lan.host().core.reads).clear();
    let l = d.call("cockpit_screens", &json!({}));
    assert_eq!(
        l.json(),
        json!({"screens": [{"id": "mine", "name": "My screen", "shape": "tall", "made_for": "touch", "shapes": ["tall"], "pages": 1}]})
    );
    let a = d.call("cockpit_screens", &json!({"id": "mine"}));
    let v = a.json();
    assert_eq!(
        v["panels"].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["panel-a"]
    );
    assert_eq!(
        v["looks"].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["look-a"]
    );
    assert_eq!(
        v["panels"]["panel-a"]["elements"][2]["action"],
        json!("v_lights")
    );
    assert_eq!(
        v["panels"]["panel-a"]["elements"][3]["map"],
        json!({"DOWN": "Down"})
    );
    assert_eq!(v["design"]["pages"][0]["forms"]["tall"][0]["w"], json!(24));
    for body in [&l.body, &a.body] {
        for bad in [
            "Fake_Pilot",
            "secret",
            FAKE_WATCH,
            "Not used",
            "Some pack",
            "Stream",
            "overlays",
            "pack_items",
        ] {
            assert!(!body.contains(bad), "{bad} in {body}");
        }
    }
    // Ids: exact ones of the list only.
    for (id, status) in [
        (json!("other"), 404),
        (json!("panel-a"), 404),
        (json!("Mine"), 404),
        (json!("../mine"), 400),
        (json!("mine\u{0}"), 400),
        (json!(""), 400),
        (json!("m".repeat(65)), 400),
        (json!(1), 400),
        (json!({"id": "mine"}), 400),
        (json!(["mine"]), 400),
    ] {
        fresh();
        assert_eq!(
            d.call("cockpit_screens", &json!({"id": id})).status,
            status,
            "{id}"
        );
    }
    fresh();
    assert_eq!(d.call("cockpit_screens", &json!([])).status, 400);
}

/// The header row goes with the screen, its switches as words only: a device never learns a state.
#[test]
fn a_device_gets_the_header_row_set_for_it_and_no_switch_state() {
    use crate::contract::cockpit::CockpitDoc;
    let doc = |headers: Value| -> CockpitDoc {
        serde_json::from_value(json!({
            "v": 1, "rev": 0,
            "panels": {"head": {
                "format": "starorg-codex-panel", "version": 1, "name": "Header",
                "size": {"default": [24, 1]}, "path": FAKE_PATH,
                "elements": [{"kind": "app_switch", "at": [0, 0, 6, 24], "switch": "relay", "address": FAKE_PATH}]
            }},
            "layouts": [{"kind": "design", "id": "mine", "name": "M", "pages": []}],
            "headers": headers
        }))
        .unwrap()
    };
    let d = doc(json!({"default": "head"}));
    let v = screens::one(&d, "mine").unwrap();
    assert_eq!(v["header"], "head");
    assert_eq!(v["panels"]["head"]["elements"][0]["switch"], "relay");
    assert!(!v.to_string().contains(FAKE_PATH), "{v}");
    assert_eq!(screens::header(&d)["panel"], v["panels"]["head"]);
    for (headers, id) in [
        (
            json!({"default": "builtin-header"}),
            json!("builtin-header"),
        ),
        (json!({"default": "gone"}), json!("gone")),
        (
            json!({"default": "head", "by_window": {"device": null}}),
            json!(null),
        ),
        (
            json!({"default": "head", "by_window": {"display": null}}),
            json!("head"),
        ),
        (json!({"by_window": {"device": "head"}}), json!("head")),
        (json!({"default": "../x"}), json!(null)),
        (json!({"default": 4}), json!(null)),
        (json!({}), json!(null)),
    ] {
        assert_eq!(
            screens::header(&doc(headers.clone()))["header"],
            id,
            "{headers}"
        );
    }
    let lan = Lan::new();
    lan.save_layouts();
    let mut d = lan.pair("Test phone");
    assert_eq!(
        d.call("cockpit_screens", &json!({"header": true})).status,
        403
    );
    lan.screens(&d, true);
    assert_eq!(
        d.call("cockpit_screens", &json!({"header": true})).json(),
        json!({"header": null, "panel": null})
    );
    // Neither the states nor the switch has a route.
    for c in crate::contract::app_switches::APP_SWITCH_COMMAND_NAMES {
        let r = d.call(c, &json!({"req": {"id": "telemetry", "on": true}}));
        assert_eq!(r.status, 404, "{c}");
    }
}

#[test]
fn a_design_built_to_be_deep_or_long_ends_and_a_missing_file_is_an_empty_list() {
    use crate::contract::cockpit::CockpitDoc;
    let mut deep = json!({"kind": "text", "text": "x"});
    for _ in 0..200 {
        deep = json!({"elements": [deep]});
    }
    let mut doc = CockpitDoc::empty();
    assert_eq!(screens::list(&doc), json!({"screens": []}));
    let wide: Vec<Value> = (0..200_000).map(|i| json!(i)).collect();
    doc.panels.insert("deep".into(), deep);
    doc.panels.insert("wide".into(), json!({"elements": wide}));
    doc.layouts.push(json!({"kind": "design", "id": "d", "pages": [{"panels": [{"id": "1", "panel": "deep"}, {"id": "2", "panel": "wide"}]}]}));
    let v = screens::one(&doc, "d").unwrap().to_string();
    assert!(v.len() < 1_000_000, "{}", v.len());
}

#[test]
fn a_press_from_a_screen_passes_the_same_gate() {
    let lan = Lan::new();
    lan.save_layouts();
    let mut d = lan.pair("Test phone");
    lan.screens(&d, true);
    lan.game_actions(true);
    lan.run_game();
    // Screens on, actions off: the design names v_lights and it is refused all the same.
    assert_eq!(
        reason(&d.call("telemetry_trigger", &json!({"action": "v_lights"}))),
        (403, json!("device_off"))
    );
    // A press names an action and nothing else: no design, page or element is taken.
    lan.allow(&d, true);
    std::thread::sleep(actions::RATE_WINDOW);
    for bad in [
        json!({"screen": "mine", "element": 2}),
        json!({"action": "v_lights", "screen": "mine"}),
    ] {
        assert_eq!(d.call("telemetry_trigger", &bad).status, 400, "{bad}");
    }
    assert_eq!(
        d.call("telemetry_trigger", &json!({"action": "v_lights"}))
            .status,
        200
    );
}

#[test]
fn a_device_file_from_before_screens_reads_as_off_and_the_pairing_question_can_turn_it_on() {
    let old = r#"{"id":"0011223344556677","name":"Old","added_ms":1,"last_seen_ms":null,"allow_actions":true,"paired_by":"qr"}"#;
    assert!(
        !serde_json::from_str::<devices::Device>(old)
            .unwrap()
            .screens
    );
    let mut v = devices::Devices::new(None, Arc::new(crate::tokens::MemoryStore::default()));
    let d = v.add("New", "qr", 1).unwrap();
    assert!(!d.screens);
    assert_eq!(v.set_screens(&d.id, true), Ok(true));
    assert!(v.get(&d.id).unwrap().screens);
    assert_eq!(v.set_screens("ffffffffffffffff", true), Ok(false));
    // The question's answer travels with Accept; a window that does not send it means off.
    let r: crate::contract::lan::LanDecideRequest =
        serde_json::from_value(json!({"request": "x", "accept": true})).unwrap();
    assert!(!r.screens);
}

/// A part that shows a relay's teammates travels as its place alone.
#[test]
fn a_teammates_part_reaches_no_device() {
    let v = screens::rebuild(
        &json!({"elements": [
            {"kind": "party", "at": [0, 0, 6, 6], "label": "CANARY", "max": 12, "size": "full", "hide_me": true, "hide_empty": true},
            {"kind": "stack", "at": [6, 0, 6, 6], "else": [
                {"kind": "help", "at": [0, 0, 6, 6], "label": "CANARY"}]},
            {"kind": "fleet", "at": [0, 6, 6, 6], "text": "CANARY"},
            {"kind": "target", "at": [6, 6, 6, 6], "label": "CANARY"}]}),
        0,
        &mut 1000,
        false,
    )
    .unwrap();
    assert!(!v.to_string().contains("CANARY"), "{v}");
    assert_eq!(
        v["elements"][0],
        json!({"kind": "party", "at": [0, 0, 6, 6]})
    );
    assert_eq!(
        v["elements"][1]["else"][0],
        json!({"kind": "help", "at": [0, 0, 6, 6]})
    );
}

/// A panel's seats reach a device with its activities: a pilot's panel stays the pilot's there.
#[test]
fn a_panels_seats_reach_a_device() {
    let needs = json!({"context": ["ship"], "seat": ["pilot", "gunner"], "empty": "Pilot only"});
    let v = screens::rebuild(&json!({ "needs": needs }), 0, &mut 1000, false).unwrap();
    assert_eq!(v["needs"], needs);
}

/// An indicator's press reaches a device whole, on the element and on a lamp of a grid; the press
/// itself still goes through the device's own gate.
#[test]
fn an_indicators_press_reaches_a_device() {
    let press = json!({"tap": "v_lights", "hold": "v_starmap", "enabled": {"when": {"signal": "game.running", "is": true}, "reason": "Not now"}});
    let e = json!([
        {"kind": "gauge", "signal": "ship.hull", "press": press},
        {"kind": "lamps", "items": [{"signal": "control.gear", "press": press}]},
    ]);
    let v = screens::rebuild(&json!({ "elements": e }), 0, &mut 1000, false).unwrap();
    assert_eq!(v["elements"], e);
}

/// Every ring of a wheel menu reaches a device whole; a slice lit by a log watch keeps its press and
/// loses its words, however deep it lies.
#[test]
fn a_wheel_menus_rings_reach_a_device() {
    let e = json!([{"kind": "wheel_menu", "label": "Menu", "drag": true, "items": [
        {"label": "Main", "page": "Main", "icon": "rocket"}, {"label": "Pages", "go": "pages"},
        {"label": "Ship", "items": [{"label": "More", "items": [
            {"label": "Lights", "action": "v_lights", "when": {"signal": "control.lights", "is": "ON"}}]}]},
    ]}]);
    let v = screens::rebuild(&json!({ "elements": e }), 0, &mut 1000, false).unwrap();
    assert_eq!(v["elements"], e);
    let watch = json!({"items": [{"label": "Ship", "items": [
        {"label": "CANARY", "action": "v_lights", "when": {"signal": "game.log.watch1", "is": "x"}}]}]});
    let v = screens::rebuild(&watch, 0, &mut 1000, false).unwrap();
    assert!(!v.to_string().contains("CANARY"), "{v}");
    assert_eq!(v["items"][0]["items"][0]["action"], "v_lights");
}

/// panel.ts's element fields are all in the rebuild's list: a field added there and not here would
/// silently be missing on a device.
#[test]
fn every_panel_field_is_known_to_the_rebuild() {
    let ts = include_str!("../../../src/lib/designer/panel.ts").replace("\r\n", "\n");
    let mut n = 0;
    for block in ts.split("\nexport interface ").skip(1) {
        let name = block.split([' ', '<']).next().unwrap();
        if [
            "PanelIssue",
            "NewerItem",
            "ButtonEntry",
            "ParseOpts",
            "PlaceholderEl",
        ]
        .contains(&name)
        {
            continue;
        }
        let body = &block[..block.find("\n}").unwrap_or(0)];
        for l in body.lines().skip(1) {
            let l = l.trim();
            let Some((k, _)) = l.split_once(':') else {
                continue;
            };
            let k = k.trim_end_matches('?');
            if k.is_empty() || !k.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                continue;
            }
            n += 1;
            assert!(
                screens::known_field(k),
                "{name}.{k} is not in lan/screens.rs FIELDS"
            );
        }
    }
    assert!(n > 100, "{n} fields read");
}

/// L1 of the review: a watch's words stay on the PC however its signal is written, and wherever
/// the watch is read: the element, an item, a rule, the case of a stack around it.
#[test]
fn the_words_around_a_log_watch_stay_on_the_pc() {
    use crate::contract::cockpit::CockpitDoc;
    let w = FAKE_WATCH;
    let mut elements = vec![];
    for id in [
        "game.log.watch1.count",
        " game.log.watch1.count",
        "game.log.watch1.count\u{200b}",
        "game.\u{200b}log.watch1.count",
        "\u{feff}game.log.watch8",
    ] {
        elements.push(
            json!({"kind": "timer", "signal": id, "label": w, "done_text": w, "map": {"true": w}}),
        );
        elements.push(json!({"kind": "lamps", "items": [{"signal": id, "label": w}]}));
        elements.push(
            json!({"kind": "progress", "signal": "ship.speed", "goal_signal": id, "label": w}),
        );
        elements.push(
            json!({"kind": "text", "text": w, "show": {"all": [{"signal": id, "above": 0}]}}),
        );
        elements.push(json!({"kind": "banner", "items": [{"when": {"any": [{"signal": id, "is": true}]}, "text": w, "note": w}]}));
        elements.push(json!({"kind": "button", "action": "v_lights", "label": w, "states": [{"when": {"signal": id, "is": true}, "label": w}]}));
        elements.push(json!({"kind": "button", "action": "v_lights", "label": w, "enabled": {"when": {"signal": id, "is": true}, "reason": w}}));
        elements.push(json!({"kind": "lamp", "signal": "ship.speed", "label": w, "press": {"tap": "v_lights", "enabled": {"when": {"signal": id, "is": true}, "reason": w}}}));
        elements.push(json!({"kind": "stack", "label": w, "text": w,
            "cases": [{"when": {"signal": id, "is": true}, "elements": [{"kind": "text", "text": w}]}],
            "else": [{"kind": "readout", "signal": "ship.speed", "label": w}]}));
    }
    elements.push(json!({"kind": "readout", "signal": "ship.speed", "label": "Speed", "icon": "gauge", "style": "row"}));
    elements.push(json!({"kind": "readout", "signal": "ship.hull", "label": "Hull", "icon": "../x", "style": "a b", "tone": "url(x)"}));
    let n = elements.len();
    let mut doc = CockpitDoc::empty();
    doc.panels.insert("p".into(), json!({"elements": elements}));
    doc.layouts.push(json!({"kind": "design", "id": "d", "made_for": "<b>", "pages": [{"panels": [{"id": "1", "panel": "p"}]}]}));
    let v = screens::one(&doc, "d").unwrap();
    assert!(!v.to_string().contains("Qx7"), "{v}");
    let e = &v["panels"]["p"]["elements"];
    assert_eq!(e.as_array().unwrap().len(), n);
    assert_eq!(
        e[n - 2],
        json!({"kind": "readout", "signal": "ship.speed", "label": "Speed", "icon": "gauge", "style": "row"})
    );
    // Words that are none of the page's are left out.
    assert_eq!(
        e[n - 1],
        json!({"kind": "readout", "signal": "ship.hull", "label": "Hull"})
    );
    assert!(v["design"]["made_for"].is_null());
    assert!(screens::list(&doc)["screens"][0]["made_for"].is_null());
    // No more than a file may hold, even of a document that was never checked.
    doc.layouts = (0..100)
        .map(|i| json!({"kind": "design", "id": format!("d{i}"), "pages": []}))
        .collect();
    assert_eq!(
        screens::list(&doc)["screens"].as_array().unwrap().len(),
        crate::contract::cockpit::MAX_LAYOUTS
    );
}

#[test]
fn the_screens_routes_have_a_rate_per_device() {
    let t = std::time::Instant::now();
    let mut r = screens::Rate::default();
    for _ in 0..10 {
        assert!(r.admit("a", "s", 10, t));
    }
    assert!(!r.admit("a", "s", 10, t));
    assert!(r.admit("b", "s", 10, t) && r.admit("a", "other", 2, t));
    assert!(r.admit("a", "s", 10, t + screens::RATE_WINDOW));

    let lan = Lan::new();
    lan.save_layouts();
    let mut d = lan.pair("Test phone");
    lan.screens(&d, true);
    // Room for each window a device may have open.
    assert_eq!(screens::SCREENS_PER_SECOND, 2 * STREAMS_PER_DEVICE);
    assert_eq!(screens::SIGNALS_PER_SECOND, 10 * STREAMS_PER_DEVICE);
    let codes: Vec<u16> = (0..14)
        .map(|_| d.call("cockpit_screens", &json!({})).status)
        .collect();
    assert_eq!(codes[..4], [200; 4]);
    assert!(codes.contains(&429), "{codes:?}");
    // The other route has its own count, and a slower device goes on.
    assert_eq!(d.call("cockpit_signals", &json!({})).status, 200);
    std::thread::sleep(screens::RATE_WINDOW);
    assert_eq!(d.call("cockpit_screens", &json!({})).status, 200);
}

/// L4 of the review: a switch turned off whose save failed is off at once and written later.
#[test]
fn a_switch_off_that_was_not_saved_is_tried_again() {
    for actions in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lan-devices.json");
        let mut v = devices::Devices::new(
            Some(path.clone()),
            Arc::new(crate::tokens::MemoryStore::default()),
        );
        let id = v.add("Phone", "qr", 1).unwrap().id;
        v.update(&id, None, Some(true)).unwrap();
        v.set_screens(&id, true).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let off = if actions {
            v.update(&id, None, Some(false))
        } else {
            v.set_screens(&id, false)
        };
        assert!(off.is_err());
        let on = |d: &devices::Device| if actions { d.allow_actions } else { d.screens };
        assert!(!on(&v.get(&id).unwrap()), "off in memory");
        assert!(v.unsaved());
        std::fs::remove_dir(&path).unwrap();
        // Any next request writes it.
        v.seen(&id, 1);
        assert!(!v.unsaved());
        let mut again =
            devices::Devices::new(Some(path), Arc::new(crate::tokens::MemoryStore::default()));
        assert!(!on(&again.get(&id).unwrap()), "and after a restart");
    }
}

#[test]
fn activity_says_that_a_device_was_paired_with_screens() {
    let lan = Lan::new();
    for (screens, line) in [
        (true, "LAN view: paired Phone (screens on)"),
        (false, "LAN view: paired Phone"),
    ] {
        let request = lan.ask_to_pair("Phone");
        lan.b
            .lan_pair_decide(crate::contract::lan::LanDecideRequest {
                request,
                accept: true,
                screens,
            })
            .unwrap();
        let a = lan.b.activity(1_000).unwrap();
        assert!(a.iter().any(|e| e.message == line), "{line}");
    }
}

// ---- the cockpit screen the PC sets for a device --------------------------------------------

const PHONE_SCREEN: &str = "builtin-design-dashboard-phone";

impl Lan {
    fn set_screen(&self, d: &Dev, screen: Option<&str>) -> Result<LanStatus, AppError> {
        self.b
            .lan_device_screen(crate::contract::lan::LanDeviceScreen {
                id: d.id.clone(),
                screen: screen.map(str::to_owned),
            })
    }
}

fn my_screen(d: &mut Dev) -> Value {
    d.signed("/api/me", &json!({})).json()["screen"].clone()
}

#[test]
fn a_device_hears_the_screen_the_pc_set_for_it_and_no_other_device_does() {
    let lan = Lan::new();
    lan.save_layouts();
    let (mut d, mut other) = (lan.pair("Test phone"), lan.pair("Test tablet"));
    lan.screens(&d, true);
    lan.screens(&other, true);
    let nudged = |s: &str| s.contains("event: me\ndata: {}\n\n");
    let (mut stream, _) = d.events();
    let (mut other_stream, _) = other.events();
    assert!(my_screen(&mut d).is_null(), "the device chooses");

    // Connected: its stream says at once that something changed, and `/api/me` what.
    let s = lan.set_screen(&d, Some(PHONE_SCREEN)).unwrap();
    let of = |s: &LanStatus, d: &Dev| {
        let x = s.devices.iter().find(|x| x.id == d.id).unwrap();
        x.screen.clone()
    };
    assert_eq!(of(&s, &d).as_deref(), Some(PHONE_SCREEN));
    assert_eq!(of(&s, &other), None);
    let (got, _) = read_until(&mut stream, nudged);
    assert!(nudged(&got), "{got}");
    assert!(!got.contains(PHONE_SCREEN), "the stream says nothing of it");
    assert_eq!(my_screen(&mut d), json!({"id": PHONE_SCREEN, "rev": 1}));

    // The same one again is a new one to open; so is one of the user's own.
    lan.set_screen(&d, Some(PHONE_SCREEN)).unwrap();
    assert_eq!(my_screen(&mut d), json!({"id": PHONE_SCREEN, "rev": 2}));
    lan.set_screen(&d, Some("mine")).unwrap();
    assert_eq!(my_screen(&mut d), json!({"id": "mine", "rev": 3}));

    // The other device heard nothing, on its stream or when it asks.
    let quiet = read_for(&mut other_stream, Duration::from_millis(1500));
    assert!(!nudged(&quiet), "{quiet}");
    let a = other.signed("/api/me", &json!({}));
    assert!(
        !a.body.contains("mine") && !a.body.contains("\"screen\""),
        "{}",
        a.body
    );

    // Away while the PC sets one: it is there in a new session.
    drop(stream);
    lan.set_screen(&d, Some(PHONE_SCREEN)).unwrap();
    d.open();
    assert_eq!(my_screen(&mut d), json!({"id": PHONE_SCREEN, "rev": 4}));

    // Screens off: not told, and none can be set; on again: the same setting, nothing new.
    lan.screens(&d, false);
    assert!(my_screen(&mut d).is_null());
    let e = lan.set_screen(&d, Some("mine")).unwrap_err();
    assert_eq!(e.message, SCREENS_ARE_OFF);
    lan.screens(&d, true);
    assert_eq!(my_screen(&mut d), json!({"id": PHONE_SCREEN, "rev": 4}));

    // The device chooses again.
    lan.set_screen(&d, None).unwrap();
    assert!(my_screen(&mut d).is_null());
    let lines: Vec<String> = lan
        .b
        .activity(1_000)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .collect();
    for l in [
        "LAN view: cockpit screen set for Test phone",
        "LAN view: Test phone chooses its cockpit screen",
    ] {
        assert!(lines.iter().any(|x| x == l), "{l}: {lines:?}");
    }
}

#[test]
fn only_a_screen_a_device_can_open_is_set() {
    let lan = Lan::new();
    lan.save_layouts();
    let d = lan.pair("Test phone");
    lan.screens(&d, true);
    // Not there, a layout that is no design, a pack's screen, no id at all.
    for id in ["gone", "other", "pack-sample-mfd-night-desk", "../x", ""] {
        let e = lan.set_screen(&d, Some(id)).unwrap_err();
        assert_eq!(e.message, SCREEN_NOT_OFFERED, "{id}");
    }
    assert_eq!(lan.status().devices[0].screen, None);
    let nobody = crate::contract::lan::LanDeviceScreen {
        id: "ffffffffffffffff".into(),
        screen: Some(PHONE_SCREEN.into()),
    };
    assert_eq!(
        lan.b.lan_device_screen(nobody).unwrap_err().code,
        ErrorCode::NotFound
    );
    // Every ready-made screen's id has the prefix the PC knows them by.
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../src/lib/designer/builtins/designs"
    );
    let mut n = 0;
    for f in std::fs::read_dir(dir).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        // The screen's own id, not a page kept apart above it (`const x = page({ id: ... })`).
        let design = text.split_once("builtinDesign({").map_or("", |(_, d)| d);
        for l in design.lines().filter_map(|l| l.strip_prefix("  id: '")) {
            assert!(l.starts_with(screens::READY_MADE), "{l}");
            n += 1;
        }
    }
    assert!(n >= 10, "{n} ready-made screens found");
}

#[test]
fn a_set_screen_is_kept_old_files_read_fine_and_junk_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lan-devices.json");
    let store = || Arc::new(crate::tokens::MemoryStore::default());
    let open = || devices::Devices::new(Some(path.clone()), store());
    let dev = |id: &str, rest: &str| {
        format!(
            r#"{{"id":"{id}","name":"D","added_ms":1,"last_seen_ms":null,"allow_actions":false,"paired_by":"qr"{rest}}}"#
        )
    };
    let ids: Vec<String> = (0..7).map(|i| format!("{i:016x}")).collect();
    let list = [
        dev(&ids[0], ""),
        dev(&ids[1], r#","screens":true,"screen":"mine","screen_rev":7"#),
        dev(&ids[2], r#","screen":"../x","screen_rev":-1"#),
        dev(&ids[3], r#","screen":5,"screen_rev":"x""#),
        dev(&ids[4], r#","screen":{"a":[1]},"screen_rev":null"#),
        dev(&ids[5], r#","screen":null,"screen_rev":99999999999"#),
        dev(&ids[6], r#","screen":"mine","screen_rev":4294967295"#),
    ];
    std::fs::write(
        &path,
        format!(r#"{{"version":1,"devices":[{}]}}"#, list.join(",")),
    )
    .unwrap();
    let mut v = open();
    let got: Vec<(Option<String>, u32)> = v
        .list()
        .into_iter()
        .map(|d| (d.screen, d.screen_rev))
        .collect();
    let mine = || Some("mine".to_owned());
    assert_eq!(
        got,
        [
            (None, 0),
            (mine(), 7),
            (None, 0),
            (None, 0),
            (None, 0),
            (None, 0),
            (mine(), u32::MAX)
        ],
        "no device is lost over a bad value"
    );
    // Each setting has a new number, the same screen and "the device chooses" too.
    let mut rev = |id: &str, s: Option<String>| v.set_screen(id, s).unwrap().unwrap().screen_rev;
    assert_eq!(rev(&ids[1], mine()), 8);
    assert_eq!(rev(&ids[1], None), 9);
    assert_eq!(rev(&ids[1], mine()), 10);
    assert_eq!(
        rev(&ids[6], mine()),
        1,
        "a new number past the last one too"
    );
    assert_eq!(v.set_screen("ffffffffffffffff", None), Ok(None));
    // After a restart it is all there.
    let d = open().get(&ids[1]).unwrap();
    assert_eq!((d.screen, d.screen_rev), (mine(), 10));
    // Not saved: as it was.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(v.set_screen(&ids[1], None).is_err());
    let d = v.get(&ids[1]).unwrap();
    assert_eq!((d.screen, d.screen_rev), (mine(), 10));
}

/// A sound of the mock's library, chosen for critical alerts when `chosen`.
fn own_sound(lan: &Lan, chosen: bool) -> String {
    use starorg_core::telemetry::Notifications;
    use starorg_core::telemetry::sounds::SoundChoice;
    let id = lan
        .b
        .telemetry_sound_import()
        .unwrap()
        .files
        .pop()
        .unwrap()
        .id;
    let mut t = lan.b.tele();
    t.alerts.notifications = Notifications::InApp;
    if chosen {
        t.alerts.sounds.critical = SoundChoice::File { file: id.clone() };
    }
    id
}

/// A signed request whose answer is bytes: the status, the head and the body.
fn fetch_sound(d: &mut Dev, id: &str) -> (u16, String, Vec<u8>) {
    let body = json!({"id": id}).to_string();
    let auth = d.auth("POST", sounds::SOUND_ROUTE, body.as_bytes());
    let mut c = connect(d.port);
    write!(
        c,
        "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\nOrigin: http://127.0.0.1:{p}\r\nContent-Type: application/json\r\nAuthorization: {auth}\r\nContent-Length: {}\r\n\r\n{body}",
        sounds::SOUND_ROUTE,
        body.len(),
        p = d.port
    )
    .unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let at = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a head");
    let bytes = out.split_off(at + 4);
    let head = String::from_utf8(out).unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head, bytes)
}

#[test]
fn an_own_sound_goes_to_a_paired_device_only_and_only_while_it_is_chosen() {
    let lan = Lan::new();
    let chosen = own_sound(&lan, true);
    let other = own_sound(&lan, false);
    assert_ne!(chosen, other);
    let lines = activity_lines(&lan);
    let mut d = lan.pair("Sound phone");
    lock(&lines).clear();

    // The file as the library has it, its type, and nothing kept by the browser.
    let (status, head, bytes) = fetch_sound(&mut d, &chosen);
    assert_eq!(status, 200, "{head}");
    let want = lan.b.tele().sounds[0].1.clone();
    assert_eq!(bytes, want);
    let head = head.to_ascii_lowercase();
    assert!(head.contains("content-type: audio/wav"), "{head}");
    assert!(head.contains("cache-control: no-store"), "{head}");
    assert!(head.contains("x-content-type-options: nosniff"), "{head}");
    // No name, id or path in the head.
    for bad in ["mock beep", chosen.as_str(), "/synthetic", "disposition"] {
        assert!(!head.contains(bad), "{bad}: {head}");
    }

    // In the library but not chosen, and not there at all: the same answer.
    let mut answers = Vec::new();
    for id in [other.as_str(), "0123456789abcdef"] {
        let (status, _, body) = fetch_sound(&mut d, id);
        assert_eq!(status, 404, "{id}");
        answers.push(body);
    }
    assert_eq!(answers[0], answers[1]);
    std::thread::sleep(screens::RATE_WINDOW);
    // Never a path, a name or a pack's sound.
    for id in ["../library", "Mock beep 1", "pack:some-pack:hull_half"] {
        assert_eq!(fetch_sound(&mut d, id).0, 400, "{id}");
    }
    // The id is taken from the signed body only: no such path, and no GET.
    let p = format!("{}/{chosen}", sounds::SOUND_ROUTE);
    assert_eq!(raw(lan.port, "GET", &p, None, b"").status, 404);
    assert_eq!(
        raw(lan.port, "GET", sounds::SOUND_ROUTE, None, b"").status,
        405
    );

    // Notifications off, then another choice: refused at once.
    std::thread::sleep(screens::RATE_WINDOW);
    let set = |n| lan.b.tele().alerts.notifications = n;
    set(starorg_core::telemetry::Notifications::Off);
    assert_eq!(fetch_sound(&mut d, &chosen).0, 404);
    set(starorg_core::telemetry::Notifications::InAppSound);
    assert_eq!(fetch_sound(&mut d, &chosen).0, 200);
    lan.b.tele().alerts.sounds.critical = starorg_core::telemetry::sounds::SoundChoice::Silent;
    assert_eq!(fetch_sound(&mut d, &chosen).0, 404);
    assert!(lock(&lines).is_empty(), "Activity says nothing of sounds");
}

#[test]
fn an_unsigned_a_forged_and_a_removed_device_get_no_sound() {
    let lan = Lan::new();
    let id = own_sound(&lan, true);
    let body = json!({"id": id}).to_string();
    assert_eq!(
        raw(lan.port, "POST", sounds::SOUND_ROUTE, None, body.as_bytes()).status,
        401
    );
    let mut d = lan.pair("Gone phone");
    // Signed for another sound, and the same request twice.
    let auth = d.auth(
        "POST",
        sounds::SOUND_ROUTE,
        b"{\"id\":\"0123456789abcdef\"}",
    );
    let send = |auth: &str| {
        raw(
            lan.port,
            "POST",
            sounds::SOUND_ROUTE,
            Some(auth),
            body.as_bytes(),
        )
        .status
    };
    assert_eq!(send(&auth), 401);
    // A device that is still paired keeps its access when another one is removed.
    let mut kept = lan.pair("Kept phone");
    assert_eq!(fetch_sound(&mut d, &id).0, 200);
    lan.host().device_remove(&d.id).unwrap();
    assert_eq!(fetch_sound(&mut d, &id).0, 401, "removed: refused at once");
    assert_eq!(
        post(lan.port, "/api/session", &d.open_body()).status,
        401,
        "and it opens no new session"
    );
    assert_eq!(fetch_sound(&mut kept, &id).0, 200);
}

#[test]
fn sounds_have_a_rate_per_device() {
    let lan = Lan::new();
    let id = own_sound(&lan, true);
    let (mut a, mut b) = (lan.pair("Phone A"), lan.pair("Phone B"));
    let codes: Vec<u16> = (0..sounds::SOUNDS_PER_SECOND * 3)
        .map(|_| fetch_sound(&mut a, &id).0)
        .collect();
    assert_eq!(codes[..2], [200, 200]);
    assert!(codes.contains(&429), "{codes:?}");
    assert_eq!(fetch_sound(&mut b, &id).0, 200, "the other has its own");
}

/// The page tells old alerts by the PC's clock: when an alert was sent, and the time in `me`.
#[test]
fn an_alert_says_when_it_was_sent_and_me_says_the_time() {
    let lan = Lan::new();
    let mut d = lan.pair("Clock phone");
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);
    let t0 = now_ms();
    let mut e = plain_frame(1);
    e.alerts = vec![starorg_telemetry::alerts::event_sound(
        "qt_route",
        "Quantum route set",
        5,
        false,
    )];
    let tap = lan.host().tap();
    tap.offer(&e);
    let (got, _) = read_until(&mut c, |b| b.contains("event:qt_route"));
    let rest: Value = got
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|v| v["alerts"].as_array().is_some_and(|a| !a.is_empty()))
        .expect("the alert");
    let me = d.signed("/api/me", &json!({})).json()["now_ms"]
        .as_u64()
        .unwrap();
    let sent = rest["sent_ms"].as_u64().unwrap();
    assert!(t0 <= sent && sent <= me, "{t0} {sent} {me}");
    // A device that comes back gets what holds now, never the alerts again.
    drop(c);
    until("the stream gone", || lan.host().open_streams() == 0);
    let (mut c, _) = d.events();
    until("the stream counted", || lan.host().open_streams() == 1);
    tap.offer(&plain_frame(2));
    let (got, _) = read_until(&mut c, |b| b.contains("heart_rate"));
    assert!(got.contains("heart_rate") && !got.contains("event:qt_route"));
}
