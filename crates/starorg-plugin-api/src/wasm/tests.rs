//! Inline cases for the grammars and caps of section 4 and 7. The golden and bad fixtures are
//! in `tests/wasm_fixtures.rs`. Every value here is made up.

use serde_json::json;

use super::*;

const TOKEN: &str = "aGVhZGVy.Y2xhaW1z.c2lnbmF0dXJl";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

fn answer(items: &[String]) -> Vec<u8> {
    format!("[{}]", items.join(",")).into_bytes()
}

fn one(json: &str) -> Result<Vec<Action>, WasmError> {
    parse_answer(answer(&[json.to_string()]).as_slice())
}

fn sign_in_open(challenge: &str) -> Result<Vec<Action>, WasmError> {
    one(&serde_json::json!({"t": "sign_in_open", "challenge": challenge}).to_string())
}

fn exchange(verifier: &str) -> Result<Vec<Action>, WasmError> {
    one(
        &serde_json::json!({"t": "http_post", "id": 1, "route": "exchange", "verifier": verifier})
            .to_string(),
    )
}

fn secret_set(name: &str, value: &str) -> Result<Vec<Action>, WasmError> {
    one(&serde_json::json!({"t": "secret_set", "name": name, "value": value}).to_string())
}

#[test]
fn challenge_is_exactly_43_base64url_characters() {
    assert_eq!(CHALLENGE.len(), 43);
    assert!(sign_in_open(CHALLENGE).is_ok());
    let bad = [
        CHALLENGE[..42].to_string(),
        format!("{CHALLENGE}A"),
        format!("{}&", &CHALLENGE[..42]),
        format!("{}%", &CHALLENGE[..42]),
        format!("{}\n", &CHALLENGE[..42]),
        format!("{}=", &CHALLENGE[..42]),
        format!("{}+", &CHALLENGE[..42]),
        format!("{}/", &CHALLENGE[..42]),
    ];
    for c in bad {
        assert_eq!(
            sign_in_open(&c),
            Err(WasmError::Invalid("challenge")),
            "{c:?}"
        );
    }
}

#[test]
fn verifier_is_43_to_128_unreserved_characters() {
    let ok43 = "a".repeat(43);
    let ok128 = "Az09-._~".repeat(16);
    assert!(exchange(&ok43).is_ok());
    assert!(exchange(&ok128).is_ok());
    for v in [
        "a".repeat(42),
        "a".repeat(129),
        format!("{}+", "a".repeat(42)),
        format!("{}/", "a".repeat(42)),
        format!("{} ", "a".repeat(42)),
        format!("{}%", "a".repeat(42)),
        format!("{}\n", "a".repeat(42)),
        format!("{}é", "a".repeat(42)),
    ] {
        assert_eq!(exchange(&v), Err(WasmError::Invalid("verifier")), "{v:?}");
    }
    // `exchange` needs one, `refresh` takes none.
    assert_eq!(
        one(r#"{"t":"http_post","id":1,"route":"exchange"}"#),
        Err(WasmError::MissingField)
    );
    assert_eq!(
        one(&format!(
            r#"{{"t":"http_post","id":1,"route":"refresh","verifier":"{ok43}"}}"#
        )),
        Err(WasmError::Invalid("verifier"))
    );
    assert_eq!(
        one(r#"{"t":"http_post","id":1,"route":"login"}"#),
        Err(WasmError::UnknownType)
    );
}

#[test]
fn code_is_1_to_512_unreserved_characters() {
    assert!(valid_code("a"));
    assert!(valid_code("Az09-._~"));
    assert!(valid_code(&"c".repeat(512)));
    for c in [
        String::new(),
        "c".repeat(513),
        "abc&state=x".into(),
        "abc%20".into(),
        "abc\n".into(),
        "abc def".into(),
        "abc+".into(),
        "abc/".into(),
    ] {
        assert!(!valid_code(&c), "{c:?}");
    }
}

#[test]
fn secret_is_only_the_token_in_its_shape() {
    assert!(secret_set("token", TOKEN).is_ok());
    assert_eq!(secret_set("door", TOKEN), Err(WasmError::UnknownType));
    assert_eq!(secret_set("Token", TOKEN), Err(WasmError::UnknownType));
    assert_eq!(
        one(r#"{"t":"secret_delete","name":"pass"}"#),
        Err(WasmError::UnknownType)
    );
    let long = format!(
        "{}.{}.{}",
        "a".repeat(2000),
        "b".repeat(2000),
        "c".repeat(95)
    );
    assert_eq!(long.len(), 4097);
    let fits = format!(
        "{}.{}.{}",
        "a".repeat(2000),
        "b".repeat(2000),
        "c".repeat(94)
    );
    assert!(secret_set("token", &fits).is_ok());
    for t in [
        "aGVhZGVy.Y2xhaW1z".to_string(),
        "aGVhZGVy.Y2xhaW1z.c2ln.bmF0".into(),
        "aGVhZGVy..c2lnbmF0dXJl".into(),
        "aGVhZGVy.Y2xh aW1z.c2lnbmF0dXJl".into(),
        "aGVhZGVy.Y2xhaW1z.c2lnbmF0dXJl=".into(),
        "aGVhZGVy.Y2xhaW1z.c2lnbmF0dXJl\n".into(),
        String::new(),
        long,
    ] {
        assert_eq!(
            secret_set("token", &t),
            Err(WasmError::Invalid("value")),
            "{}",
            t.len()
        );
    }
}

#[test]
fn answer_caps() {
    let close = r#"{"t":"ws_close"}"#.to_string();
    assert_eq!(
        parse_answer(&answer(&vec![close.clone(); 32]))
            .unwrap()
            .len(),
        32
    );
    assert_eq!(
        parse_answer(&answer(&vec![close; 33])),
        Err(WasmError::TooManyActions)
    );
    // 256 KiB is the whole answer, whatever it holds.
    let pad = " ".repeat(MAX_ANSWER);
    assert_eq!(
        parse_answer(format!("[{pad}]").as_bytes()),
        Err(WasmError::TooLarge("answer"))
    );
    assert!(parse_answer(format!("[{}]", &pad[..MAX_ANSWER - 2]).as_bytes()).is_ok());
    assert_eq!(parse_answer(b"[]"), Ok(vec![]));
    assert_eq!(parse_answer(b"{}"), Err(WasmError::Malformed));
    assert_eq!(parse_answer(b"[1"), Err(WasmError::Malformed));
}

#[test]
fn ws_send_is_at_most_64_kib() {
    let send =
        |n: usize| one(&serde_json::json!({"t": "ws_send", "text": "x".repeat(n)}).to_string());
    assert!(send(MAX_WS_SEND).is_ok());
    assert_eq!(send(MAX_WS_SEND + 1), Err(WasmError::TooLarge("text")));
}

#[test]
fn timers_have_8_slots_from_50_ms_to_15_min() {
    let set = |slot: u64, ms: u64| {
        one(&serde_json::json!({"t": "timer_set", "slot": slot, "after_ms": ms}).to_string())
    };
    assert!(set(0, 50).is_ok());
    assert!(set(7, 900_000).is_ok());
    assert_eq!(set(8, 50), Err(WasmError::Invalid("slot")));
    assert_eq!(set(0, 49), Err(WasmError::Invalid("after_ms")));
    assert_eq!(set(0, 900_001), Err(WasmError::Invalid("after_ms")));
    assert_eq!(set(256, 50), Err(WasmError::WrongType));
    assert_eq!(
        one(r#"{"t":"timer_clear","slot":8}"#),
        Err(WasmError::Invalid("slot"))
    );
}

#[test]
fn status_rules() {
    let st = |v: serde_json::Value| one(&v.to_string());
    for s in ["off", "connecting", "waiting", "replaced"] {
        assert!(st(json!({"t": "status", "state": s})).is_ok(), "{s}");
    }
    assert!(st(json!({"t": "status", "state": "connected", "member": "Pilot One"})).is_ok());
    // Each reason of its own state; the host-only ones never.
    for r in StatusReason::ALL {
        let state = serde_json::to_value(r.state()).unwrap();
        let mut v = json!({"t": "status", "state": state, "reason": r});
        if r == StatusReason::SignInFailed {
            v["sign_in_error"] = json!("rejected");
        }
        if r.state() == StatusState::Unreachable {
            v["retry_in_s"] = json!(4);
        }
        let got = st(v);
        if r.is_host_only() {
            assert_eq!(got, Err(WasmError::HostOnly("reason")), "{r:?}");
        } else {
            assert!(got.is_ok(), "{r:?}");
        }
    }
    assert_eq!(
        st(json!({"t": "status", "state": "refused", "reason": "token_expired"})),
        Err(WasmError::Invalid("reason"))
    );
    assert_eq!(
        st(json!({"t": "status", "state": "off", "reason": "closed"})),
        Err(WasmError::Invalid("reason"))
    );
    assert_eq!(
        st(json!({"t": "status", "state": "refused"})),
        Err(WasmError::MissingField)
    );
    // Free text: as an unknown field, as a reason, as a state.
    assert_eq!(
        st(json!({"t": "status", "state": "refused", "reason": "relay_says", "text": "hi"})),
        Err(WasmError::UnknownField)
    );
    assert_eq!(
        st(json!({"t": "status", "state": "refused", "reason": "the relay is down"})),
        Err(WasmError::UnknownType)
    );
    assert_eq!(
        st(json!({"t": "status", "state": "on fire"})),
        Err(WasmError::UnknownType)
    );
    // Sign-in errors: the plugin's own only, and only with sign_in_failed.
    for e in SignInError::ALL {
        let got = st(
            json!({"t": "status", "state": "needs_sign_in", "reason": "sign_in_failed",
            "sign_in_error": e}),
        );
        if e.is_host_only() {
            assert_eq!(got, Err(WasmError::HostOnly("sign_in_error")), "{e:?}");
        } else {
            assert!(got.is_ok(), "{e:?}");
        }
    }
    assert_eq!(
        st(json!({"t": "status", "state": "needs_sign_in", "reason": "sign_in_failed"})),
        Err(WasmError::MissingField)
    );
    assert_eq!(
        st(
            json!({"t": "status", "state": "needs_sign_in", "reason": "token_expired",
            "sign_in_error": "rejected"})
        ),
        Err(WasmError::Invalid("sign_in_error"))
    );
    // Member only when connected, by the label rule; retry only when unreachable, 1 to 30.
    assert_eq!(
        st(json!({"t": "status", "state": "waiting", "member": "Pilot One"})),
        Err(WasmError::Invalid("member"))
    );
    for m in ["", " Pilot", "Pilot\u{7}", &"m".repeat(33)] {
        assert_eq!(
            st(json!({"t": "status", "state": "connected", "member": m})),
            Err(WasmError::Invalid("member")),
            "{m:?}"
        );
    }
    for (s, ok) in [(0, false), (1, true), (30, true), (31, false)] {
        let got = st(
            json!({"t": "status", "state": "unreachable", "reason": "closed",
            "retry_in_s": s}),
        );
        assert_eq!(got.is_ok(), ok, "{s}");
    }
    assert_eq!(
        st(json!({"t": "status", "state": "unreachable", "reason": "closed"})),
        Err(WasmError::MissingField)
    );
    assert_eq!(
        st(json!({"t": "status", "state": "off", "retry_in_s": 3})),
        Err(WasmError::Invalid("retry_in_s"))
    );
}

#[test]
fn team_is_at_most_32_kib() {
    let member = serde_json::json!({
        "name": "Pilot", "me": false, "host": false, "row": "ship", "lead": false,
        "shared": {"ship": true, "pilot": true, "flight": true, "location": true},
        "place": "p".repeat(60),
    });
    let team = |n: usize| {
        serde_json::json!({
            "t": "team", "link": "live", "count": n, "fleet": [], "squads": [],
            "pulses": {"downs": 0, "deads": 0, "helps": 0},
            "members": vec![member.clone(); n],
        })
        .to_string()
    };
    assert!(one(&team(12)).is_ok());
    assert_eq!(one(&team(400)), Err(WasmError::TooLarge("team")));
}

#[test]
fn room_id_grammar() {
    assert!(valid_room_id("0123456789abcdef0123456789abcdef"));
    for id in [
        "0123456789abcdef0123456789abcde",
        "0123456789abcdef0123456789abcdef0",
        "0123456789ABCDEF0123456789abcdef",
        "0123456789abcdef0123456789abcdeg",
        "0123456789abcdef0123456789abcde\n",
    ] {
        assert!(!valid_room_id(id), "{id:?}");
    }
}

#[test]
fn errors_and_debug_print_no_value() {
    let secret = "s3cr3t-made-up";
    let e = one(&format!(
        r#"{{"t":"timer_set","slot":"{secret}","after_ms":50}}"#
    ))
    .unwrap_err();
    assert_eq!(e, WasmError::WrongType);
    assert!(!e.to_string().contains(secret));
    let a = one(&format!(r#"{{"t":"ws_send","text":"{secret}"}}"#)).unwrap();
    assert!(!format!("{a:?}").contains(secret));
    let a = secret_set("token", TOKEN).unwrap();
    assert!(!format!("{a:?}").contains("Y2xhaW1z"));
}

#[test]
fn debug_prints_no_player_data_or_relay_text() {
    let planted = [
        "Secret Place",
        "Secret System",
        "My Room",
        "Real Name",
        "fedcba9876543210fedcba9876543210",
        "made-up-pass",
        "the relay says this",
        "Pilot Planted",
        "net:hooks.example.com/in/planted/",
        "planted.example.org",
        "/in/planted/secret",
        "Bearer planted-value",
        "planted body",
        "planted.key",
        "planted log line",
        "planted_class",
    ];
    let debug = [
        format!(
            "{:?}",
            ev(
                json!({"t": "help", "on": true, "place": planted[0], "system": planted[1],
                "left_s": 30})
            )
            .unwrap()
        ),
        format!(
            "{:?}",
            ev(start(|h| {
                h["settings"] = json!({"room": planted[2], "name": planted[3],
                    "room_id": planted[4]});
                h["secrets"] = json!({"token": TOKEN, "pass": planted[5]});
                h["grants"] = json!([planted[8]]);
            }))
            .unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "ws_closed", "code": 1008, "reason": planted[6]})).unwrap()
        ),
        format!(
            "{:?}",
            one(&json!({"t": "status", "state": "connected", "member": planted[7]}).to_string())
                .unwrap()
        ),
        format!(
            "{:?}",
            one(
                &json!({"t": "net_request", "id": 1, "host": planted[9], "method": "POST",
                "path": planted[10], "authorization": planted[11], "body": planted[12]})
                .to_string()
            )
            .unwrap()
        ),
        format!(
            "{:?}",
            one(&json!({"t": "store_set", "key": planted[13], "value": planted[12]}).to_string())
                .unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "store_value", "id": 1, "key": planted[13], "value": planted[12]}))
                .unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "store_keys", "id": 1, "keys": [planted[13]]})).unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "log_events", "seq": 1, "dropped": 0,
                "items": [{"kind": "zone", "data": {"class": planted[15]}}]}))
            .unwrap()
        ),
        format!(
            "{:?}",
            ev_body(
                json!({"t": "log_lines", "level": "raw", "seq": 1, "lines": 1, "dropped": 0,
                    "cut": 0, "held_back": 0}),
                planted[14].as_bytes()
            )
            .unwrap()
        ),
    ];
    for d in &debug {
        for p in planted {
            assert!(!d.contains(p), "{p:?} in {d}");
        }
        assert!(!d.contains("Y2xhaW1z"), "{d}");
    }
}

#[test]
fn every_closed_list_round_trips() {
    fn names<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
        all: &[T],
    ) {
        for v in all {
            let j = serde_json::to_value(v).unwrap();
            assert!(
                j.as_str()
                    .is_some_and(|s| s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            );
            assert_eq!(&serde_json::from_value::<T>(j).unwrap(), v);
        }
    }
    names(&StopReason::ALL);
    names(&HttpFailClass::ALL);
    names(&SignInError::ALL);
    names(&StatusState::ALL);
    names(&StatusReason::ALL);
    names(&LogLevel::ALL);
    names(&StoreFailClass::ALL);
    let wire = |v: serde_json::Value| v.as_str().map(str::to_string).unwrap();
    assert_eq!(
        HttpMethod::ALL.map(|m| wire(serde_json::to_value(m).unwrap())),
        ["GET", "POST"]
    );
    assert_eq!(
        ContentType::ALL.map(|c| wire(serde_json::to_value(c).unwrap())),
        ["application/json", "text/plain"]
    );
    // Reason and state agree on which states carry one.
    for r in StatusReason::ALL {
        assert!(r.state().takes_reason());
    }
    for s in StatusState::ALL {
        assert_eq!(
            s.takes_reason(),
            StatusReason::ALL.iter().any(|r| r.state() == s)
        );
    }
    assert_eq!(
        StatusReason::ALL
            .iter()
            .filter(|r| r.is_host_only())
            .count(),
        3
    );
}

// ---------------------------------------------------------------------------------------
// Events: one case per rule of `EventKind::validate` and `take_body`
// ---------------------------------------------------------------------------------------

const RANDOM: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// A head with the clocks added.
fn head(mut fields: serde_json::Value) -> Vec<u8> {
    fields["v"] = json!(1);
    fields["now_ms"] = json!(1_767_225_600_000_u64);
    fields["mono_ms"] = json!(42_000);
    fields.to_string().into_bytes()
}

fn ev(fields: serde_json::Value) -> Result<Event, WasmError> {
    Event::parse(&head(fields), b"")
}

fn ev_body(fields: serde_json::Value, body: &[u8]) -> Result<Event, WasmError> {
    Event::parse(&head(fields), body)
}

/// A good `start`, changed by `edit`.
fn start(edit: impl FnOnce(&mut serde_json::Value)) -> serde_json::Value {
    let mut h = json!({
        "t": "start", "mode": "publish", "settings": {"room": "Test Wing"},
        "secrets": {}, "random": RANDOM, "app_version": "2.3.0", "api": "1",
    });
    edit(&mut h);
    h
}

#[test]
fn event_body_caps_and_utf8() {
    let http = json!({"t": "http", "id": 1, "status": 200});
    assert!(ev_body(http.clone(), &vec![b'x'; MAX_NET_ANSWER]).is_ok());
    assert_eq!(
        ev_body(http.clone(), &vec![b'x'; MAX_NET_ANSWER + 1]),
        Err(WasmError::TooLarge("body"))
    );
    let lines = json!({"t": "log_lines", "level": "raw", "seq": 1, "lines": 256, "dropped": 0,
        "cut": 0, "held_back": 0});
    assert!(ev_body(lines.clone(), &vec![b'x'; MAX_LOG_BODY]).is_ok());
    assert_eq!(
        ev_body(lines, &vec![b'x'; MAX_LOG_BODY + 1]),
        Err(WasmError::TooLarge("body"))
    );
    let text = json!({"t": "ws_text"});
    assert!(ev_body(text.clone(), &vec![b'x'; MAX_INBOUND_ROOM]).is_ok());
    assert_eq!(
        ev_body(text.clone(), &vec![b'x'; MAX_INBOUND_ROOM + 1]),
        Err(WasmError::TooLarge("body"))
    );
    for h in [http, text, json!({"t": "frame"})] {
        assert_eq!(
            ev_body(h.clone(), b"ok \xff\xfe"),
            Err(WasmError::BodyNotUtf8),
            "{h}"
        );
    }
}

#[test]
fn help_event_rules() {
    let help = |place: &str, system: &str, left: u32| {
        ev(json!({"t": "help", "on": true, "place": place, "system": system, "left_s": left}))
    };
    let p64 = "p".repeat(MAX_PLACE);
    let p65 = "p".repeat(MAX_PLACE + 1);
    assert!(help(&p64, &p64, HELP_LEFT_MAX_S).is_ok());
    assert!(ev(json!({"t": "help", "on": false, "left_s": 0})).is_ok());
    assert_eq!(help("a", "b", 301), Err(WasmError::Invalid("left_s")));
    assert_eq!(help(&p65, "b", 1), Err(WasmError::Invalid("place")));
    assert_eq!(help("a\n", "b", 1), Err(WasmError::Invalid("place")));
    assert_eq!(help("a", &p65, 1), Err(WasmError::Invalid("system")));
    assert_eq!(help("a", "b\u{7}", 1), Err(WasmError::Invalid("system")));
    // 64 characters, not bytes.
    assert!(help(&"é".repeat(MAX_PLACE), "b", 1).is_ok());
}

#[test]
fn timer_event_slot() {
    assert!(ev(json!({"t": "timer", "slot": 7})).is_ok());
    assert_eq!(
        ev(json!({"t": "timer", "slot": 8})),
        Err(WasmError::Invalid("slot"))
    );
}

#[test]
fn ws_closed_rules() {
    let closed = |code: Option<u32>, reason: &str| {
        let mut h = json!({"t": "ws_closed", "reason": reason});
        if let Some(c) = code {
            h["code"] = json!(c);
        }
        ev(h)
    };
    assert!(closed(None, "").is_ok());
    assert!(closed(Some(1000), "ok").is_ok());
    assert!(closed(Some(4999), &"r".repeat(MAX_CLOSE_REASON)).is_ok());
    assert_eq!(closed(Some(999), ""), Err(WasmError::Invalid("code")));
    assert_eq!(closed(Some(5000), ""), Err(WasmError::Invalid("code")));
    assert_eq!(
        closed(Some(1000), &"r".repeat(MAX_CLOSE_REASON + 1)),
        Err(WasmError::Invalid("reason"))
    );
    assert_eq!(
        closed(Some(1000), "a\u{1b}[2J"),
        Err(WasmError::Invalid("reason"))
    );
}

#[test]
fn http_event_status_range() {
    for (s, ok) in [(99, false), (100, true), (599, true), (600, false)] {
        let got = ev(json!({"t": "http", "id": 1, "status": s}));
        if ok {
            assert!(got.is_ok(), "{s}");
        } else {
            assert_eq!(got, Err(WasmError::Invalid("status")), "{s}");
        }
    }
}

#[test]
fn start_event_rules() {
    assert!(ev(start(|_| {})).is_ok());
    type Edit = fn(&mut serde_json::Value);
    let cases: [(Edit, &str); 13] = [
        (|h| h["random"] = json!(RANDOM[..63]), "random"),
        (|h| h["random"] = json!(RANDOM.to_uppercase()), "random"),
        (|h| h["app_version"] = json!(""), "app_version"),
        (
            |h| h["app_version"] = json!("1".repeat(MAX_APP_VERSION + 1)),
            "app_version",
        ),
        (|h| h["app_version"] = json!("2.3.0 beta"), "app_version"),
        (|h| h["settings"]["room"] = json!(""), "settings.room"),
        (
            |h| h["settings"]["room"] = json!("r".repeat(MAX_LABEL + 1)),
            "settings.room",
        ),
        (|h| h["settings"]["name"] = json!(" Pilot"), "settings.name"),
        (
            |h| h["settings"]["name"] = json!("Pi\nlot"),
            "settings.name",
        ),
        (|h| h["secrets"]["pass"] = json!(""), "secrets.pass"),
        (
            |h| h["secrets"]["pass"] = json!("p".repeat(MAX_PASSWORD + 1)),
            "secrets.pass",
        ),
        (
            |h| h["secrets"]["invite"] = json!("FEDCBA9876543210FEDCBA9876543210"),
            "secrets.invite",
        ),
        (
            |h| h["secrets"]["invite"] = json!("fedcba98"),
            "secrets.invite",
        ),
    ];
    for (edit, field) in cases {
        let h = start(edit);
        assert_eq!(ev(h.clone()), Err(WasmError::Invalid(field)), "{h}");
    }
    assert!(
        ev(start(
            |h| h["secrets"]["pass"] = json!("p".repeat(MAX_PASSWORD))
        ))
        .is_ok()
    );
}

/// A plugin without the relay's capabilities gets no `mode`, `settings` or `secrets`.
#[test]
fn start_without_the_relay_profile() {
    let bare = |grants: serde_json::Value| {
        ev(start(|h| {
            let h = h.as_object_mut().unwrap();
            for k in ["mode", "settings", "secrets"] {
                h.remove(k);
            }
            h.insert("grants".into(), grants);
        }))
    };
    let e = bare(json!(["log:events", "net:hooks.example.com/in/abc/"])).unwrap();
    let EventKind::Start {
        mode,
        settings,
        secrets,
        grants,
        ..
    } = &e.kind
    else {
        panic!("a start");
    };
    assert!(mode.is_none() && settings.is_none() && secrets.is_none());
    assert_eq!(grants.len(), 2);
    let longest = "g".repeat(MAX_GRANT);
    let most: Vec<String> = (0..MAX_GRANTS).map(|i| format!("g{i}")).collect();
    assert!(bare(json!([longest])).is_ok());
    assert!(bare(json!(most)).is_ok());
    let mut more = most.clone();
    more.push("one".into());
    for bad in [
        json!([""]),
        json!(["g".repeat(MAX_GRANT + 1)]),
        json!(more),
        json!(["team", "team"]),
        json!(["log: events"]),
        json!(["log:\u{e9}"]),
    ] {
        assert_eq!(bare(bad), Err(WasmError::Invalid("grants")));
    }
    for bad in [
        json!("team"),
        json!(["team", null]),
        json!([["team"]]),
        json!([1]),
    ] {
        assert_eq!(bare(bad.clone()), Err(WasmError::WrongType), "{bad}");
    }
    // The list is `start`'s only.
    assert!(ev(json!({"t": "timer", "slot": 1, "grants": []})).is_err());
}

#[test]
fn sign_in_event_rules() {
    assert!(ev(json!({"t": "sign_in", "random": RANDOM})).is_ok());
    assert_eq!(
        ev(json!({"t": "sign_in", "random": "00ff"})),
        Err(WasmError::Invalid("random"))
    );
    assert!(ev(json!({"t": "sign_in_result", "result": "done"})).is_ok());
    assert!(ev(json!({"t": "sign_in_result", "result": "failed", "error": "denied"})).is_ok());
    assert_eq!(
        ev(json!({"t": "sign_in_result", "result": "done", "error": "denied"})),
        Err(WasmError::Invalid("error"))
    );
    assert_eq!(
        ev(json!({"t": "sign_in_result", "result": "failed"})),
        Err(WasmError::MissingField)
    );
    assert_eq!(
        ev(json!({"t": "sign_in_result", "result": "failed", "error": "rejected"})),
        Err(WasmError::Invalid("error"))
    );
}

// ---------------------------------------------------------------------------------------
// The wire shape: objects with named fields, no doubled key, no null
// ---------------------------------------------------------------------------------------

#[test]
fn actions_are_objects_with_named_fields() {
    for bad in [
        r#"[["ws_close"]]"#,
        r#"[["timer_set",3,50]]"#,
        r#"[["status","connected",null,null,"Pilot One"]]"#,
        r#"[1]"#,
        r#"["ws_close"]"#,
    ] {
        assert_eq!(
            parse_answer(bad.as_bytes()),
            Err(WasmError::WrongType),
            "{bad}"
        );
    }
    assert_eq!(Action::parse(br#"["ws_close"]"#), Err(WasmError::WrongType));
    assert_eq!(
        Action::parse(br#"["timer_set",3,50]"#),
        Err(WasmError::WrongType)
    );
    let team = |edit: fn(&mut serde_json::Value)| {
        let mut t = json!({
            "t": "team", "link": "live", "count": 1, "fleet": [0], "squads": [
                {"id": "sq.a", "name": "Alpha", "type": "flight"}],
            "pulses": {"downs": 0, "deads": 0, "helps": 0},
            "target": {"id": "t1", "age_s": 1},
            "members": [{
                "name": "Pilot", "me": true, "host": false, "row": "ship", "lead": false,
                "shared": {"ship": true, "pilot": true, "flight": true, "location": true},
                "help": {"age_s": 1, "left_s": 2},
            }],
        });
        edit(&mut t);
        one(&t.to_string())
    };
    assert!(team(|_| {}).is_ok());
    let bad: [fn(&mut serde_json::Value); 8] = [
        |t| t["pulses"] = json!([1, 2, 3]),
        |t| t["members"][0]["shared"] = json!([true, true, true, true]),
        |t| t["members"][0]["help"] = json!([1, 2]),
        |t| t["target"] = json!(["t1", null, null, 1]),
        |t| t["squads"][0] = json!(["sq.a", "Alpha", "flight"]),
        |t| t["members"][0] = json!(["Pilot", true]),
        |t| t["fleet"] = json!([[0]]),
        |t| t["members"] = json!([null]),
    ];
    for (i, edit) in bad.into_iter().enumerate() {
        assert_eq!(team(edit), Err(WasmError::WrongType), "case {i}");
    }
}

#[test]
fn net_request_caps() {
    let post = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut a = json!({"t": "net_request", "id": 1, "host": "api.example.org",
            "method": "POST", "path": "/", "body": ""});
        edit(&mut a);
        one(&a.to_string()).map(|_| ())
    };
    assert_eq!(post(&|_| ()), Ok(()));
    let path = |n: usize| format!("/{}", "p".repeat(n - 1));
    assert_eq!(post(&|a| a["path"] = json!(path(MAX_NET_PATH))), Ok(()));
    assert_eq!(
        post(&|a| a["path"] = json!(path(MAX_NET_PATH + 1))),
        Err(WasmError::Invalid("path"))
    );
    assert_eq!(
        post(&|a| a["body"] = json!("x".repeat(MAX_NET_BODY))),
        Ok(())
    );
    assert_eq!(
        post(&|a| a["body"] = json!("x".repeat(MAX_NET_BODY + 1))),
        Err(WasmError::TooLarge("body"))
    );
    assert_eq!(
        post(&|a| a["authorization"] = json!("a".repeat(MAX_NET_AUTHORIZATION))),
        Ok(())
    );
    for bad in [
        String::new(),
        "a".repeat(MAX_NET_AUTHORIZATION + 1),
        "é".into(),
    ] {
        assert_eq!(
            post(&|a| a["authorization"] = json!(bad)),
            Err(WasmError::Invalid("authorization"))
        );
    }
}

#[test]
fn log_events_hold_at_most_64_items_of_kind_time_and_data() {
    let items = |n: usize| {
        let item = json!({"kind": "zone", "t_ms": 1, "data": {"classes": ["A", "B"]}});
        ev(json!({"t": "log_events", "seq": 1, "dropped": 0, "items": vec![item; n]})).map(|_| ())
    };
    assert_eq!(items(MAX_LOG_ITEMS), Ok(()));
    assert_eq!(items(MAX_LOG_ITEMS + 1), Err(WasmError::Invalid("items")));
    for (item, e) in [
        (json!(["zone"]), WasmError::WrongType),
        (json!({"kind": "zone", "t_ms": null}), WasmError::WrongType),
        (json!({"kind": ["zone"]}), WasmError::WrongType),
        (json!({}), WasmError::MissingField),
    ] {
        let got = ev(json!({"t": "log_events", "seq": 1, "dropped": 0, "items": [item]}));
        assert_eq!(got.unwrap_err(), e);
    }
}

#[test]
fn null_is_not_an_absent_field() {
    for bad in [
        json!({"t": "status", "state": "off", "member": null}),
        json!({"t": "status", "state": "off", "reason": null}),
        json!({"t": "http_post", "id": 1, "route": "refresh", "verifier": null}),
        json!({"t": "team", "link": "off", "me": null, "count": 0, "members": [], "fleet": [],
            "squads": [], "pulses": {"downs": 0, "deads": 0, "helps": 0}}),
    ] {
        assert_eq!(one(&bad.to_string()), Err(WasmError::WrongType), "{bad}");
    }
    assert_eq!(
        ev(json!({"t": "help", "on": true, "place": null, "left_s": 1})),
        Err(WasmError::WrongType)
    );
    assert_eq!(
        ev(json!({"t": "signals", "data": null})),
        Err(WasmError::WrongType)
    );
    // The filtered data itself is the host's JSON, arrays and nulls and all.
    assert!(ev(json!({"t": "signals", "data": {"a": [1, null, [2]]}})).is_ok());
}

#[test]
fn a_key_given_twice_refuses_the_message() {
    for bad in [
        r#"[{"t":"ws_close","t":"ws_open"}]"#,
        r#"[{"t":"status","state":"off","state":"connected"}]"#,
        r#"[{"t":"team","link":"off","count":0,"members":[],"fleet":[],"squads":[],"pulses":{"downs":0,"deads":0,"deads":1,"helps":0}}]"#,
    ] {
        assert_eq!(
            parse_answer(bad.as_bytes()),
            Err(WasmError::DuplicateKey),
            "{bad}"
        );
        let item = &bad[1..bad.len() - 1];
        assert_eq!(
            Action::parse(item.as_bytes()),
            Err(WasmError::DuplicateKey),
            "{item}"
        );
    }
    assert_eq!(
        Event::parse(
            br#"{"v":1,"t":"timer","now_ms":1,"mono_ms":1,"slot":1,"slot":2}"#,
            b""
        ),
        Err(WasmError::DuplicateKey)
    );
    assert_eq!(
        Event::parse(
            br#"{"v":1,"t":"ws_open","t":"timer","now_ms":1,"mono_ms":1}"#,
            b""
        ),
        Err(WasmError::DuplicateKey)
    );
}

#[test]
fn event_fields_are_objects_with_named_fields() {
    assert_eq!(
        ev(start(|h| h["settings"] = json!(["Test Wing"]))),
        Err(WasmError::WrongType)
    );
    assert_eq!(
        ev(start(|h| h["secrets"] = json!([TOKEN]))),
        Err(WasmError::WrongType)
    );
    assert_eq!(
        Event::parse(b"[1,\"timer\"]", b""),
        Err(WasmError::Malformed)
    );
}

#[test]
fn serde_deserialize_runs_every_rule() {
    // The public `Deserialize` is no way around the checks.
    let refused = [
        json!([{"t": "status", "state": "refused", "reason": "other_room"}]),
        json!([{"t": "status", "state": "refused", "reason": "origin_not_allowed"}]),
        json!([{"t": "status", "state": "needs_sign_in", "reason": "token_other_relay"}]),
        json!([{"t": "status", "state": "needs_sign_in", "reason": "sign_in_failed",
            "sign_in_error": "denied"}]),
        json!([{"t": "ws_send", "text": "x".repeat(MAX_WS_SEND + 1)}]),
        json!([{"t": "sign_in_open", "challenge": "short"}]),
        json!([["ws_close"]]),
    ];
    for v in refused {
        let text = v.to_string();
        assert!(
            serde_json::from_str::<Vec<Action>>(&text).is_err(),
            "{}",
            &text[..text.len().min(120)]
        );
    }
    assert!(serde_json::from_str::<Vec<Action>>(r#"[{"t":"ws_close"}]"#).is_ok());
    assert!(serde_json::from_str::<Action>(r#"{"t":"ws_close","t":"ws_open"}"#).is_err());
    assert!(
        serde_json::from_str::<StatusAction>(r#"{"state":"refused","reason":"other_room"}"#)
            .is_err()
    );
    assert!(serde_json::from_str::<StatusAction>(r#"["refused","relay_says"]"#).is_err());
    assert!(serde_json::from_str::<StatusAction>(r#"{"state":"waiting"}"#).is_ok());
    // The error text names no value.
    let e = serde_json::from_str::<StatusAction>(r#"{"state":"s3cr3t-made-up"}"#).unwrap_err();
    assert!(!e.to_string().contains("s3cr3t"), "{e}");
}

#[test]
fn member_takes_the_display_label_rule() {
    let st = |m: &str| one(&json!({"t": "status", "state": "connected", "member": m}).to_string());
    assert!(st("Pilot One").is_ok());
    assert!(st("Pilote é").is_ok());
    for m in [
        "Pilot\u{202E}One",
        "Pilot\u{200B}One",
        "\u{FEFF}Pilot",
        "Pilot\u{2066}One",
        "Pilot\u{E0041}",
    ] {
        assert_eq!(st(m), Err(WasmError::Invalid("member")), "{m:?}");
    }
}

#[test]
fn hidden_format_is_starorg_share_s() {
    for c in (0..=0x10FFFF_u32).filter_map(char::from_u32) {
        assert_eq!(
            is_hidden_format(c),
            starorg_share::is_hidden_format(c),
            "U+{:04X}",
            c as u32
        );
    }
    for s in [
        "Pilot One",
        " Pilot",
        "Pilot\u{202E}",
        "",
        "Pilot\u{7}",
        "é",
    ] {
        assert_eq!(
            valid_display_label(s),
            starorg_share::display_label(s).as_deref() == Some(s),
            "{s:?}"
        );
    }
}

#[test]
fn head_json_refuses_what_parse_would() {
    let at = |kind| Event {
        now_ms: 1,
        mono_ms: 1,
        kind,
    };
    let ok = at(EventKind::WsClosed {
        code: Some(1000),
        reason: Opaque("bye".into()),
    });
    assert!(Event::parse(ok.head_json().unwrap().as_bytes(), b"").is_ok());
    let bad = [
        at(EventKind::WsClosed {
            code: Some(1000),
            reason: Opaque("r".repeat(MAX_CLOSE_REASON + 1)),
        }),
        at(EventKind::Help {
            on: true,
            place: Some(Opaque("p".repeat(MAX_PLACE + 1))),
            system: None,
            left_s: 1,
        }),
        at(EventKind::Help {
            on: true,
            place: None,
            system: None,
            left_s: HELP_LEFT_MAX_S + 1,
        }),
        at(EventKind::SignInResult {
            result: SignInOutcome::Failed,
            error: Some(SignInError::Rejected),
        }),
        at(EventKind::Http {
            id: 1,
            status: 200,
            body: Opaque("x".repeat(MAX_NET_ANSWER + 1)),
        }),
    ];
    for e in bad {
        let t = e.type_name();
        assert!(e.validate().is_err(), "{t}");
        assert!(e.head_json().is_err(), "{t}");
    }
}
