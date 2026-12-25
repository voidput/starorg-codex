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
    overlay("alerts", "Alert pop-ups", audio)
}

fn overlay(id: &str, display: &str, audio: bool) -> SourceSpec {
    SourceSpec {
        id: id.into(),
        name: source_name(id, display),
        url: format!("http://127.0.0.1:8768/o/{id}"),
        width: 480,
        height: 240,
        audio,
    }
}

/// What OBS did (the password flag is checked where it matters).
fn add(
    addr: SocketAddr,
    password: Option<&ObsPassword>,
    spec: &SourceSpec,
) -> Result<Added, ObsError> {
    add_source(addr, password, spec).map(|d| d.added)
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
    let m = PENDING
        .with(|p| p.borrow_mut().take())
        .unwrap_or_else(|| recv(ws));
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

/// Answer `GetInputList` with these browser sources (`(name, url)`), then each
/// `GetInputSettings` the app asks for; returns the names it asked about.
pub(crate) fn sources(ws: &mut Ws, have: &[(&str, &str)]) -> Vec<String> {
    let list: Vec<Value> = have
        .iter()
        .map(|(n, _)| json!({"inputName": n, "inputKind": "browser_source", "unversionedInputKind": "browser_source"}))
        .collect();
    let req = answer(ws, "GetInputList", true, 100, "", json!({"inputs": list}));
    assert_eq!(req["inputKind"], "browser_source");
    let mut asked = Vec::new();
    loop {
        let m = recv(ws);
        let kind = m["d"]["requestType"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        if kind != "GetInputSettings" {
            // Not a lookup: hand it back to the test by answering nothing here.
            PENDING.with(|p| *p.borrow_mut() = Some(m));
            return asked;
        }
        let name = m["d"]["requestData"]["inputName"]
            .as_str()
            .unwrap()
            .to_owned();
        let url = have
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, u)| *u)
            .unwrap();
        reply(
            ws,
            &m,
            true,
            100,
            json!({"inputKind": "browser_source", "inputSettings": {"url": url}}),
        );
        asked.push(name);
    }
}

thread_local! {
    /// A request [`sources`] read past the lookups; [`answer`] takes it first.
    static PENDING: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}

fn reply(ws: &mut Ws, m: &Value, ok: bool, code: u64, data: Value) {
    let kind = &m["d"]["requestType"];
    let mut d = json!({"requestType": kind, "requestId": m["d"]["requestId"], "requestStatus": {"result": ok, "code": code}});
    if ok {
        d["responseData"] = data;
    }
    say(ws, json!({"op": 7, "d": d}));
}

/// No browser source in OBS yet.
pub(crate) fn no_sources(ws: &mut Ws) {
    answer(ws, "GetInputList", true, 100, "", json!({"inputs": []}));
}

/// Everything the app sends until it closes (text frames).
fn rest(ws: &mut Ws) -> Vec<String> {
    let mut more = Vec::new();
    while let Ok(m) = ws.read() {
        if let Message::Text(t) = m {
            more.push(t.to_string());
        }
    }
    more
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
        no_sources(&mut ws);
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
        add(addr, Some(&pw()), &spec(true)),
        Ok(Added::Created {
            scene: "Flying".into(),
            name: "StarOrg Codex: Alert pop-ups".into(),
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
    assert_eq!(create["inputName"], "StarOrg Codex: Alert pop-ups");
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
        no_sources(&mut ws);
        let create = answer(&mut ws, "CreateInput", true, 100, "", json!({}));
        (id, create)
    });
    let done = add_source(addr, None, &spec(false)).unwrap();
    assert!(matches!(done.added, Added::Created { .. }));
    assert!(!done.password_checked, "no password asked, none checked");
    let (id, create) = h.join().unwrap();
    assert!(id.get("authentication").is_none(), "{id}");
    assert_eq!(create["inputSettings"]["reroute_audio"], false);
}

#[test]
fn adding_the_same_overlay_again_updates_its_own_source_only() {
    // Another overlay's source, this one's (with options in its URL), and one the user made by
    // hand: the app's own is found first, so the other is never read.
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        let asked = sources(
            &mut ws,
            &[
                (
                    "StarOrg Codex: Ship status bar",
                    "http://127.0.0.1:8768/o/ship-bar",
                ),
                ("My browser page", "http://127.0.0.1:8768/o/alerts"),
                (
                    "StarOrg Codex: Alert pop-ups",
                    "http://127.0.0.1:8768/o/alerts?scale=150",
                ),
            ],
        );
        let set = answer(&mut ws, "SetInputSettings", true, 100, "", json!({}));
        let item = answer(
            &mut ws,
            "GetSceneItemId",
            true,
            100,
            "",
            json!({"sceneItemId": 3}),
        );
        assert_eq!(
            item,
            json!({"sceneName": "Flying", "sourceName": "StarOrg Codex: Alert pop-ups"})
        );
        (asked, set, rest(&mut ws))
    });
    assert_eq!(
        add(addr, None, &spec(true)),
        Ok(Added::Updated {
            name: "StarOrg Codex: Alert pop-ups".into(),
            added_to: None,
        })
    );
    let (asked, set, more) = h.join().unwrap();
    assert_eq!(
        asked,
        [
            "StarOrg Codex: Ship status bar",
            "StarOrg Codex: Alert pop-ups"
        ]
    );
    assert_eq!(set["inputName"], "StarOrg Codex: Alert pop-ups");
    assert_eq!(set["overlay"], true);
    assert_eq!(
        set["inputSettings"]["url"],
        "http://127.0.0.1:8768/o/alerts"
    );
    assert_eq!(set["inputSettings"]["reroute_audio"], true);
    assert!(
        more.iter()
            .all(|m| !m.contains("CreateInput") && !m.contains("CreateSceneItem")),
        "{more:?}"
    );
}

#[test]
fn a_source_made_by_hand_is_updated_not_duplicated() {
    // No name of the app's shows this overlay: the others are read, and the one at its address
    // is updated under its own name. A private link in between is compared and nothing more.
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        let asked = sources(
            &mut ws,
            &[
                ("Tips", "https://alerts.example/box?token=private"),
                ("Codex alerts", "http://localhost:8768/o/alerts?bg=none"),
                (
                    "StarOrg Codex: Ship status bar",
                    "http://127.0.0.1:8768/o/ship-bar",
                ),
            ],
        );
        let set = answer(&mut ws, "SetInputSettings", true, 100, "", json!({}));
        answer(
            &mut ws,
            "GetSceneItemId",
            true,
            100,
            "",
            json!({"sceneItemId": 3}),
        );
        (asked, set, rest(&mut ws))
    });
    assert_eq!(
        add(addr, None, &spec(true)),
        Ok(Added::Updated {
            name: "Codex alerts".into(),
            added_to: None,
        })
    );
    let (asked, set, more) = h.join().unwrap();
    assert_eq!(
        asked,
        ["StarOrg Codex: Ship status bar", "Tips", "Codex alerts"]
    );
    assert_eq!(set["inputName"], "Codex alerts");
    assert_eq!(
        set["inputSettings"]["url"],
        "http://127.0.0.1:8768/o/alerts"
    );
    assert!(more.is_empty(), "{more:?}");
}

#[test]
fn a_source_gone_since_the_list_is_passed_over() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        let list = json!({"inputs": [{"inputName": "Old page", "inputKind": "browser_source"}]});
        answer(&mut ws, "GetInputList", true, 100, "", list);
        answer(
            &mut ws,
            "GetInputSettings",
            false,
            600,
            "No source was found.",
            json!({}),
        );
        answer(&mut ws, "CreateInput", true, 100, "", json!({}));
    });
    assert!(matches!(
        add(addr, None, &spec(false)),
        Ok(Added::Created { .. })
    ));
    h.join().unwrap();
}

#[test]
fn adding_overlay_b_never_changes_overlay_a_source() {
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        sources(
            &mut ws,
            &[(
                "StarOrg Codex: Alert pop-ups",
                "http://127.0.0.1:8768/o/alerts",
            )],
        );
        let create = answer(&mut ws, "CreateInput", true, 100, "", json!({}));
        (create, rest(&mut ws))
    });
    assert_eq!(
        add(addr, None, &overlay("ship-bar", "Ship status bar", false)),
        Ok(Added::Created {
            scene: "Flying".into(),
            name: "StarOrg Codex: Ship status bar".into(),
        })
    );
    let (create, more) = h.join().unwrap();
    assert_eq!(create["inputName"], "StarOrg Codex: Ship status bar");
    assert_eq!(
        create["inputSettings"]["url"],
        "http://127.0.0.1:8768/o/ship-bar"
    );
    assert!(
        more.iter().all(|m| !m.contains("SetInputSettings")),
        "{more:?}"
    );
}

#[test]
fn a_renamed_overlay_or_source_is_found_by_its_address() {
    // The first build's single source name, and an old overlay name: found by the URL (on
    // localhost and another port), updated under the name it has in OBS, nothing created.
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        sources(
            &mut ws,
            &[
                ("StarOrg Codex overlay", "http://127.0.0.1:8768/o/ship-bar"),
                ("StarOrg Codex: Old name", "http://localhost:8770/o/my-1"),
            ],
        );
        let set = answer(&mut ws, "SetInputSettings", true, 100, "", json!({}));
        // Not in the scene shown now: put there too.
        answer(
            &mut ws,
            "GetSceneItemId",
            false,
            600,
            "No scene items were found.",
            json!({}),
        );
        let item = answer(
            &mut ws,
            "CreateSceneItem",
            true,
            100,
            "",
            json!({"sceneItemId": 4}),
        );
        (set, item, rest(&mut ws))
    });
    assert_eq!(
        add(addr, None, &overlay("my-1", "New name", false)),
        Ok(Added::Updated {
            name: "StarOrg Codex: Old name".into(),
            added_to: Some("Flying".into()),
        })
    );
    let (set, item, more) = h.join().unwrap();
    assert_eq!(
        item,
        json!({"sceneName": "Flying", "sourceName": "StarOrg Codex: Old name", "sceneItemEnabled": true})
    );
    assert_eq!(set["inputName"], "StarOrg Codex: Old name");
    assert_eq!(set["inputSettings"]["url"], "http://127.0.0.1:8768/o/my-1");
    assert!(more.iter().all(|m| !m.contains("CreateInput")), "{more:?}");
}

#[test]
fn a_name_held_by_another_source_is_left_alone() {
    // Two overlays with the same name: the second gets its id in the name.
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        no_sources(&mut ws);
        answer(&mut ws, "CreateInput", false, 601, "", json!({}));
        let create = answer(&mut ws, "CreateInput", true, 100, "", json!({}));
        (create, rest(&mut ws))
    });
    assert_eq!(
        add(addr, None, &spec(false)),
        Ok(Added::Created {
            scene: "Flying".into(),
            name: "StarOrg Codex: Alert pop-ups (alerts)".into(),
        })
    );
    let (create, more) = h.join().unwrap();
    assert_eq!(create["inputName"], "StarOrg Codex: Alert pop-ups (alerts)");
    assert!(more.is_empty(), "{more:?}");
    // Both names held (another kind of source, say): nothing is changed, the card says so.
    let (addr, h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        no_sources(&mut ws);
        answer(&mut ws, "CreateInput", false, 601, "", json!({}));
        // A scene of that name: not an input.
        answer(&mut ws, "CreateInput", false, 602, "", json!({}));
        rest(&mut ws)
    });
    let e = add_source(addr, None, &spec(false)).unwrap_err();
    assert_eq!(
        e,
        ObsError::NameTaken("StarOrg Codex: Alert pop-ups".into())
    );
    assert!(e.to_string().contains("Rename that source in OBS"), "{e}");
    let more = h.join().unwrap();
    assert!(
        more.iter().all(|m| !m.contains("SetInputSettings")),
        "{more:?}"
    );
}

#[test]
fn source_names_are_clean_and_short() {
    assert_eq!(
        source_name("alerts", "Alert pop-ups"),
        "StarOrg Codex: Alert pop-ups"
    );
    assert_eq!(
        source_name("my-1", "  My\tsetup\n\u{7}  two  "),
        "StarOrg Codex: My setup two"
    );
    assert_eq!(source_name("my-2", " \u{0} "), "StarOrg Codex: my-2");
    let long = source_name("my-3", &"x".repeat(300));
    assert_eq!(long.chars().count(), "StarOrg Codex: ".len() + 64);
    assert!(shows_overlay("http://127.0.0.1:8768/o/alerts", "alerts"));
    // A panel overlay source has its own path; neither stands in for the other.
    assert!(shows_overlay("http://127.0.0.1:8768/p/panel-2", "panel-2"));
    assert!(!shows_overlay("http://127.0.0.1:8768/o/panel-2", "panel-2"));
    assert!(!shows_overlay("http://127.0.0.1:8768/p/alerts", "alerts"));
    assert!(shows_overlay("http://localhost:1/o/alerts?w=1#x", "alerts"));
    for (u, id) in [
        ("http://127.0.0.1:8768/o/alerts2", "alerts"),
        ("http://127.0.0.1:8768/o/alerts/x", "alerts"),
        ("http://evil.example:8768/o/alerts", "alerts"),
        ("http://127.0.0.1:8768/x/o/alerts", "alerts"),
        ("https://127.0.0.1:8768/o/alerts", "alerts"),
        ("http://127.0.0.1:/o/alerts", "alerts"),
        ("http://127.0.0.1@evil:80/o/alerts", "alerts"),
    ] {
        assert!(!shows_overlay(u, id), "{u}");
    }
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
    // obs-websocket 4 says nothing first: not called old outright (a silent server may not
    // be OBS at all), the message names both.
    let (addr, _h) = fake(|mut ws| while ws.read().is_ok() {});
    let e = add_source(addr, None, &spec(false)).unwrap_err();
    assert_eq!(e, ObsError::NoHello(addr.port()));
    assert!(e.to_string().contains("OBS 27 and older"), "{e}");
    // A Hello with an RPC version below 1.
    let (addr, _h) = fake(|mut ws| {
        say(&mut ws, json!({"op": 0, "d": {"rpcVersion": 0}}));
        while ws.read().is_ok() {}
    });
    assert_eq!(add_source(addr, None, &spec(false)), Err(ObsError::TooOld));
    // A server without GetInputList (UnknownRequestType).
    let (addr, _h) = fake(|mut ws| {
        hello(&mut ws, false);
        identified(&mut ws);
        scene(&mut ws);
        answer(&mut ws, "GetInputList", false, 204, "", json!({}));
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
        no_sources(&mut ws);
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
    // Every way a call with the password can end: what comes back (Display and Debug) never
    // holds it.
    type Script = fn(Ws);
    let scripts: [Script; 6] = [
        // Taken.
        |mut ws| {
            hello(&mut ws, true);
            identified(&mut ws);
            scene(&mut ws);
            no_sources(&mut ws);
            answer(&mut ws, "CreateInput", true, 100, "", json!({}));
            while ws.read().is_ok() {}
        },
        // Wrong password.
        |mut ws| {
            hello(&mut ws, true);
            let _ = recv(&mut ws);
            let _ = ws.close(Some(CloseFrame {
                code: 4009.into(),
                reason: "Authentication failed.".into(),
            }));
            let _ = ws.flush();
            while ws.read().is_ok() {}
        },
        // OBS refuses, echoing what it was sent (a hostile listener could).
        |mut ws| {
            hello(&mut ws, true);
            let id = identified(&mut ws);
            answer(
                &mut ws,
                "GetCurrentProgramScene",
                false,
                600,
                &id.to_string(),
                json!({}),
            );
            while ws.read().is_ok() {}
        },
        // Both names held.
        |mut ws| {
            hello(&mut ws, true);
            identified(&mut ws);
            scene(&mut ws);
            no_sources(&mut ws);
            answer(&mut ws, "CreateInput", false, 601, "", json!({}));
            answer(&mut ws, "CreateInput", false, 601, "", json!({}));
            while ws.read().is_ok() {}
        },
        // Not JSON.
        |mut ws| {
            say_raw(&mut ws, "hello there");
            while ws.read().is_ok() {}
        },
        // Silent.
        |mut ws| while ws.read().is_ok() {},
    ];
    for script in scripts {
        let (addr, _h) = fake(script);
        let r = add_source(addr, Some(&p), &spec(true));
        let t = match &r {
            Ok(d) => format!("{d:?}"),
            Err(e) => format!("{e} {e:?}"),
        };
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

fn say_raw(ws: &mut Ws, t: &str) {
    ws.send(Message::text(t.to_owned())).unwrap();
}

#[test]
fn only_a_password_obs_asked_for_and_took_counts_as_checked() {
    let taken = |auth: bool| {
        let (addr, _h) = fake(move |mut ws| {
            hello(&mut ws, auth);
            identified(&mut ws);
            scene(&mut ws);
            no_sources(&mut ws);
            answer(&mut ws, "CreateInput", true, 100, "", json!({}));
            while ws.read().is_ok() {}
        });
        add_source(addr, Some(&pw()), &spec(false))
            .unwrap()
            .password_checked
    };
    assert!(taken(true));
    assert!(
        !taken(false),
        "OBS without a password never checked the typed one"
    );
}

#[test]
fn text_that_is_not_json_is_not_called_an_old_obs() {
    let (addr, _h) = fake(|mut ws| {
        say_raw(&mut ws, "<html>not obs</html>");
        while ws.read().is_ok() {}
    });
    assert_eq!(
        add_source(addr, None, &spec(false)),
        Err(ObsError::NotObs(addr.port()))
    );
}

#[test]
fn a_listener_that_keeps_pinging_cannot_hold_the_call() {
    let (addr, _h) = fake(|mut ws| {
        // Hello, then pings and unknown messages, each well within one answer's wait.
        hello(&mut ws, false);
        let _ = recv(&mut ws);
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(8) {
            if ws.send(Message::Ping(vec![1].into())).is_err()
                || ws.send(Message::text(r#"{"op":5,"d":{}}"#)).is_err()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    let t = Instant::now();
    assert_eq!(add_source(addr, None, &spec(false)), Err(ObsError::Timeout));
    assert!(
        t.elapsed() < SESSION_DEADLINE + Duration::from_secs(1),
        "{:?}",
        t.elapsed()
    );
}

#[test]
fn a_listener_that_drips_its_handshake_cannot_hold_the_call() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = std::io::Read::read(&mut s, &mut buf);
        let _ = std::io::Write::write_all(&mut s, b"HTTP/1.1 101 Switching Protocols\r\n");
        for i in 0..40 {
            std::thread::sleep(Duration::from_millis(200));
            if std::io::Write::write_all(&mut s, format!("X-Slow-{i}: 1\r\n").as_bytes()).is_err() {
                break;
            }
        }
    });
    let t = Instant::now();
    assert_eq!(add_source(addr, None, &spec(false)), Err(ObsError::Timeout));
    assert!(
        t.elapsed() < SESSION_DEADLINE + Duration::from_secs(1),
        "{:?}",
        t.elapsed()
    );
}
