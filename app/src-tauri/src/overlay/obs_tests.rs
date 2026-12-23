//! "Add to OBS" against a fake obs-websocket 5 server on 127.0.0.1 (no real OBS, nothing off
//! this PC). Each test scripts what the fake says and checks what the app sent.

use super::*;
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread::JoinHandle;

/// A made-up password for these tests only (no real OBS has it).
pub(crate) const PW: &str = "fake-test-password-1";
const SALT: &str = "c2FsdC1mb3ItdGVzdHM=";
const CHALLENGE: &str = "Y2hhbGxlbmdlLWZvci10ZXN0cw==";

pub(crate) type Ws = WebSocket<TcpStream>;

fn spec(audio: bool) -> SourceSpec {
    SourceSpec {
        url: "http://127.0.0.1:8768/o/alerts".into(),
        width: 480,
        height: 240,
        audio,
    }
}

fn pw() -> ObsPassword {
    ObsPassword::new(PW).unwrap()
}

/// A fake OBS on 127.0.0.1 running `script` for one connection; returns its address and what
/// the script reports.
pub(crate) fn fake<T: Send + 'static>(
    script: impl FnOnce(Ws) -> T + Send + 'static,
) -> (SocketAddr, JoinHandle<T>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let h = std::thread::spawn(move || {
        let (s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        script(tungstenite::accept(s).unwrap())
    });
    (addr, h)
}

pub(crate) fn recv(ws: &mut Ws) -> Value {
    loop {
        match ws.read().unwrap() {
            Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
            Message::Close(_) => panic!("closed"),
            _ => {}
        }
    }
}

pub(crate) fn say(ws: &mut Ws, v: Value) {
    ws.send(Message::text(v.to_string())).unwrap();
}

pub(crate) fn hello(ws: &mut Ws, auth: bool) {
    let mut d = json!({"obsWebSocketVersion": "5.5.0", "rpcVersion": 1});
    if auth {
        d["authentication"] = json!({"challenge": CHALLENGE, "salt": SALT});
    }
    say(ws, json!({"op": 0, "d": d}));
}

/// Read Identify, answer Identified; returns the Identify data.
pub(crate) fn identified(ws: &mut Ws) -> Value {
    let m = recv(ws);
    assert_eq!(m["op"], 1, "{m}");
    say(ws, json!({"op": 2, "d": {"negotiatedRpcVersion": 1}}));
    m["d"].clone()
}

/// Read one request (op 6) and answer it; returns the request.
pub(crate) fn answer(
    ws: &mut Ws,
    kind: &str,
    ok: bool,
    code: u64,
    comment: &str,
    data: Value,
) -> Value {
    let m = recv(ws);
    assert_eq!(m["op"], 6, "{m}");
    assert_eq!(m["d"]["requestType"], kind, "{m}");
    let mut status = json!({"result": ok, "code": code});
    if !comment.is_empty() {
        status["comment"] = json!(comment);
    }
    let mut d =
        json!({"requestType": kind, "requestId": m["d"]["requestId"], "requestStatus": status});
    if ok {
        d["responseData"] = data;
    }
    say(ws, json!({"op": 7, "d": d}));
    m["d"]["requestData"].clone()
}

pub(crate) fn scene(ws: &mut Ws) {
    answer(
        ws,
        "GetCurrentProgramScene",
        true,
        100,
        "",
        json!({"sceneName": "Flying", "currentProgramSceneName": "Flying"}),
    );
}

/// The challenge/salt scheme worked out here on its own, not through `auth_string`.
pub(crate) fn expected_auth() -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{PW}{SALT}").as_bytes()));
    STANDARD.encode(Sha256::digest(format!("{secret}{CHALLENGE}").as_bytes()))
}

#[test]
fn creates_the_browser_source_in_the_program_scene_with_auth() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, true);
        let id = identified(&mut ws);
        scene(&mut ws);
        let create = answer(
            &mut ws,
            "CreateInput",
            true,
            100,
            "",
            json!({"inputUuid": "u", "sceneItemId": 1}),
        );
        (id, create)
    });
    assert_eq!(
        add_source(addr, Some(&pw()), &spec(true)),
        Ok(Added::Created {
            scene: "Flying".into()
        })
    );
    let (id, create) = h.join().unwrap();
    assert_eq!(id["rpcVersion"], 1);
    assert_eq!(id["authentication"], expected_auth());
    assert!(
        !id.to_string().contains(PW),
        "the password itself never goes"
    );
    assert_eq!(create["sceneName"], "Flying");
    assert_eq!(create["inputName"], SOURCE_NAME);
    assert_eq!(create["inputKind"], "browser_source");
    assert_eq!(
        create["inputSettings"],
        json!({"url": "http://127.0.0.1:8768/o/alerts", "width": 480, "height": 240, "reroute_audio": true})
    );
}

#[test]
fn no_password_asked_sends_no_authentication() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        let id = identified(&mut ws);
        scene(&mut ws);
        let create = answer(&mut ws, "CreateInput", true, 100, "", json!({}));
        (id, create)
    });
    assert!(matches!(
        add_source(addr, None, &spec(false)),
        Ok(Added::Created { .. })
    ));
    let (id, create) = h.join().unwrap();
    assert!(id.get("authentication").is_none(), "{id}");
    assert_eq!(create["inputSettings"]["reroute_audio"], false);
}

#[test]
fn an_existing_browser_source_is_updated_not_duplicated() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        answer(
            &mut ws,
            "CreateInput",
            false,
            601,
            "An input already exists by that input name.",
            json!({}),
        );
        let get = answer(
            &mut ws,
            "GetInputSettings",
            true,
            100,
            "",
            json!({"inputKind": "browser_source", "inputSettings": {}}),
        );
        let set = answer(&mut ws, "SetInputSettings", true, 100, "", json!({}));
        (get, set)
    });
    assert_eq!(add_source(addr, None, &spec(true)), Ok(Added::Updated));
    let (get, set) = h.join().unwrap();
    assert_eq!(get["inputName"], SOURCE_NAME);
    assert_eq!(set["inputName"], SOURCE_NAME);
    assert_eq!(set["overlay"], true);
    assert_eq!(
        set["inputSettings"]["url"],
        "http://127.0.0.1:8768/o/alerts"
    );
    assert_eq!(set["inputSettings"]["reroute_audio"], true);
}

#[test]
fn a_source_of_that_name_of_another_kind_is_left_alone() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        answer(&mut ws, "CreateInput", false, 601, "", json!({}));
        answer(
            &mut ws,
            "GetInputSettings",
            true,
            100,
            "",
            json!({"inputKind": "image_source"}),
        );
        // Nothing more: the app must not send SetInputSettings.
        let mut more = Vec::new();
        while let Ok(m) = ws.read() {
            if let Message::Text(t) = m {
                more.push(t.to_string());
            }
        }
        more
    });
    assert_eq!(
        add_source(addr, None, &spec(false)),
        Err(ObsError::NameTaken)
    );
    let more = h.join().unwrap();
    assert!(
        more.iter().all(|m| !m.contains("SetInputSettings")),
        "{more:?}"
    );
}

#[test]
fn wrong_password_is_said_plainly() {
    let (addr, _h) = fake(|mut ws| {
        hello(&mut ws, true);
        let _ = recv(&mut ws);
        let _ = ws.close(Some(CloseFrame {
            code: 4009.into(),
            reason: "Authentication failed.".into(),
        }));
        let _ = ws.flush();
        while ws.read().is_ok() {}
    });
    let e = add_source(
        addr,
        Some(&ObsPassword::new("not-it").unwrap()),
        &spec(false),
    )
    .unwrap_err();
    assert_eq!(e, ObsError::WrongPassword);
    assert!(e.to_string().contains("Show Connect Info"), "{e}");
}

#[test]
fn a_password_needed_and_not_given_sends_no_identify() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, true);
        let mut got = Vec::new();
        while let Ok(m) = ws.read() {
            if let Message::Text(t) = m {
                got.push(t.to_string());
            }
        }
        got
    });
    assert_eq!(
        add_source(addr, None, &spec(false)),
        Err(ObsError::PasswordNeeded)
    );
    assert!(h.join().unwrap().is_empty());
}

#[test]
fn obs_not_running_or_server_off_says_where_to_turn_it_on() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let e = add_source(SocketAddr::from(([127, 0, 0, 1], port)), None, &spec(false)).unwrap_err();
    assert_eq!(e, ObsError::NotRunning(port));
    let t = e.to_string();
    assert!(
        t.contains("Tools > WebSocket Server Settings") && t.contains(&port.to_string()),
        "{t}"
    );
}

#[test]
fn only_loopback_is_ever_contacted() {
    for a in [
        "192.0.2.10:4455",
        "10.0.0.2:4455",
        "[2001:db8::1]:4455",
        "0.0.0.0:4455",
    ] {
        let addr: SocketAddr = a.parse().unwrap();
        let t = Instant::now();
        assert_eq!(
            add_source(addr, Some(&pw()), &spec(false)),
            Err(ObsError::NotLoopback),
            "{a}"
        );
        assert!(
            t.elapsed() < Duration::from_millis(200),
            "no connection tried for {a}"
        );
    }
}

#[test]
fn an_old_obs_is_named_as_too_old() {
    // obs-websocket 4 says nothing first.
    let (addr, _h) = fake(|mut ws| while ws.read().is_ok() {});
    assert_eq!(add_source(addr, None, &spec(false)), Err(ObsError::TooOld));
    // A Hello with an RPC version below 1.
    let (addr, _h) = fake(|mut ws| {
        say(&mut ws, json!({"op": 0, "d": {"rpcVersion": 0}}));
        while ws.read().is_ok() {}
    });
    assert_eq!(add_source(addr, None, &spec(false)), Err(ObsError::TooOld));
    // A server without CreateInput (UnknownRequestType).
    let (addr, _h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        answer(&mut ws, "CreateInput", false, 204, "", json!({}));
        while ws.read().is_ok() {}
    });
    assert_eq!(add_source(addr, None, &spec(false)), Err(ObsError::TooOld));
}

#[test]
fn a_refusal_carries_obs_reason_and_something_else_on_the_port_is_named() {
    let (addr, _h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        answer(
            &mut ws,
            "CreateInput",
            false,
            600,
            "No source was found by the name of `Flying`.",
            json!({}),
        );
        while ws.read().is_ok() {}
    });
    let e = add_source(addr, None, &spec(false)).unwrap_err();
    assert!(
        matches!(&e, ObsError::Refused(w) if w.starts_with("CreateInput: No source")),
        "{e:?}"
    );
    // A plain web server, not a WebSocket one.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = std::io::Read::read(&mut s, &mut buf);
        let _ = std::io::Write::write_all(&mut s, b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let _ = tx.send(());
    });
    assert_eq!(
        add_source(addr, None, &spec(false)),
        Err(ObsError::NotObs(addr.port()))
    );
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
}

#[test]
fn the_password_is_never_printed() {
    let p = pw();
    assert_eq!(format!("{p:?}"), "ObsPassword(..)");
    assert!(ObsPassword::new("").is_none());
    for e in [
        ObsError::NotLoopback,
        ObsError::NotRunning(4455),
        ObsError::PasswordNeeded,
        ObsError::WrongPassword,
        ObsError::TooOld,
        ObsError::NameTaken,
        ObsError::Timeout,
        ObsError::Dropped,
        ObsError::Refused("CreateInput: code 600".into()),
        ObsError::NotObs(4455),
    ] {
        let t = format!("{e} {e:?}");
        assert!(!t.contains(PW), "{t}");
        // Plain wording: no em dash in what the card shows.
        assert!(!t.contains('\u{2014}'), "{t}");
    }
    // The module never formats the password into anything but the hash input.
    let src = include_str!("obs.rs");
    assert_eq!(
        src.matches("password.0").count(),
        1,
        "only auth_string reads it"
    );
}
