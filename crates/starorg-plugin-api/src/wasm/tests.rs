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
    assert_eq!(secret_set("pass", TOKEN), Err(WasmError::UnknownType));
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
    let clear = r#"{"t":"timer_clear","slot":1}"#.to_string();
    assert_eq!(
        parse_answer(&answer(&vec![clear.clone(); 32]))
            .unwrap()
            .len(),
        32
    );
    assert_eq!(
        parse_answer(&answer(&vec![clear; 33])),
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
    // Each reason of its own state.
    for r in StatusReason::ALL {
        let state = serde_json::to_value(r.state()).unwrap();
        let mut v = json!({"t": "status", "state": state, "reason": r});
        if r == StatusReason::SignInFailed {
            v["sign_in_error"] = json!("rejected");
        }
        if r.state() == StatusState::Unreachable {
            v["retry_in_s"] = json!(4);
        }
        assert!(st(v).is_ok(), "{r:?}");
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
        st(json!({"t": "status", "state": "refused", "reason": "server_says", "text": "hi"})),
        Err(WasmError::UnknownField)
    );
    assert_eq!(
        st(json!({"t": "status", "state": "refused", "reason": "the server is down"})),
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

/// What plugins built for 2.3.0 send: read, and written with the words of now.
#[test]
fn the_first_names_of_two_reasons_still_count() {
    for (old, state, new) in [
        ("relay_says", "refused", "server_says"),
        ("relay_busy", "unreachable", "server_busy"),
    ] {
        let mut v = json!({"t": "status", "state": state, "reason": old});
        if state == "unreachable" {
            v["retry_in_s"] = json!(4);
        }
        let got = one(&v.to_string()).unwrap();
        assert_eq!(serde_json::to_value(&got).unwrap()[0]["reason"], new);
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
    let a = one(&format!(
        r#"{{"t":"store_set","key":"a","value":"{secret}"}}"#
    ))
    .unwrap();
    assert!(!format!("{a:?}").contains(secret));
    let a = secret_set("token", TOKEN).unwrap();
    assert!(!format!("{a:?}").contains("Y2xhaW1z"));
}

#[test]
fn debug_prints_no_player_data_or_server_text() {
    let planted = [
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
            ev(start(|h| {
                h["secrets"] = json!({"token": TOKEN});
                h["grants"] = json!([planted[1]]);
            }))
            .unwrap()
        ),
        format!(
            "{:?}",
            one(&json!({"t": "status", "state": "connected", "member": planted[0]}).to_string())
                .unwrap()
        ),
        format!(
            "{:?}",
            one(
                &json!({"t": "net_request", "id": 1, "host": planted[2], "method": "POST",
                "path": planted[3], "authorization": planted[4], "body": planted[5]})
                .to_string()
            )
            .unwrap()
        ),
        format!(
            "{:?}",
            one(&json!({"t": "store_set", "key": planted[6], "value": planted[5]}).to_string())
                .unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "store_value", "id": 1, "key": planted[6], "value": planted[5]}))
                .unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "store_keys", "id": 1, "keys": [planted[6]]})).unwrap()
        ),
        format!(
            "{:?}",
            ev(json!({"t": "log_events", "seq": 1, "dropped": 0,
                "items": [{"kind": "zone", "data": {"class": planted[8]}}]}))
            .unwrap()
        ),
        format!(
            "{:?}",
            ev_body(
                json!({"t": "log_lines", "level": "raw", "seq": 1, "lines": 1, "dropped": 0,
                    "cut": 0, "held_back": 0}),
                planted[7].as_bytes()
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
        "t": "start",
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
    let lines = json!({"t": "log_lines", "level": "raw", "seq": 1, "lines": 1, "dropped": 0,
        "cut": 0, "held_back": 0});
    for h in [http, lines] {
        assert_eq!(
            ev_body(h.clone(), b"ok \xff\xfe"),
            Err(WasmError::BodyNotUtf8),
            "{h}"
        );
    }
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
    let cases: [(Edit, &str); 6] = [
        (|h| h["random"] = json!(RANDOM[..63]), "random"),
        (|h| h["random"] = json!(RANDOM.to_uppercase()), "random"),
        (|h| h["app_version"] = json!(""), "app_version"),
        (
            |h| h["app_version"] = json!("1".repeat(MAX_APP_VERSION + 1)),
            "app_version",
        ),
        (|h| h["app_version"] = json!("2.3.0 beta"), "app_version"),
        (
            |h| h["secrets"]["token"] = json!("aGVhZGVy.Y2xhaW1z"),
            "secrets.token",
        ),
    ];
    for (edit, field) in cases {
        let h = start(edit);
        assert_eq!(ev(h.clone()), Err(WasmError::Invalid(field)), "{h}");
    }
    assert_eq!(
        ev(start(|h| h["secrets"]["pass"] = json!("made-up"))),
        Err(WasmError::UnknownField)
    );
}

/// A plugin without a kept sign-in gets no `secrets`.
#[test]
fn start_without_secrets() {
    let bare = |grants: serde_json::Value| {
        ev(start(|h| {
            let h = h.as_object_mut().unwrap();
            h.remove("secrets");
            h.insert("grants".into(), grants);
        }))
    };
    let e = bare(json!(["log:events", "net:hooks.example.com/in/abc/"])).unwrap();
    let EventKind::Start {
        secrets, grants, ..
    } = &e.kind
    else {
        panic!("a start");
    };
    assert!(secrets.is_none());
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
        json!(["data", "data"]),
        json!(["log: events"]),
        json!(["log:\u{e9}"]),
    ] {
        assert_eq!(bare(bad), Err(WasmError::Invalid("grants")));
    }
    for bad in [
        json!("data"),
        json!(["data", null]),
        json!([["data"]]),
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
        r#"[["sign_in_open"]]"#,
        r#"[["timer_set",3,50]]"#,
        r#"[["status","connected",null,null,"Pilot One"]]"#,
        r#"[1]"#,
        r#"["sign_in_open"]"#,
    ] {
        assert_eq!(
            parse_answer(bad.as_bytes()),
            Err(WasmError::WrongType),
            "{bad}"
        );
    }
    assert_eq!(
        Action::parse(br#"["timer_set",3,50]"#),
        Err(WasmError::WrongType)
    );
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
    ] {
        assert_eq!(one(&bad.to_string()), Err(WasmError::WrongType), "{bad}");
    }
    assert_eq!(
        ev(json!({"t": "store_value", "id": 1, "key": "a", "value": null})),
        Err(WasmError::WrongType)
    );
}

#[test]
fn a_key_given_twice_refuses_the_message() {
    for bad in [
        r#"[{"t":"timer_clear","t":"sign_in_open"}]"#,
        r#"[{"t":"status","state":"off","state":"connected"}]"#,
        r#"[{"t":"sql","id":1,"sql":"SELECT 1","id":2}]"#,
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
            br#"{"v":1,"t":"game","t":"timer","now_ms":1,"mono_ms":1}"#,
            b""
        ),
        Err(WasmError::DuplicateKey)
    );
}

#[test]
fn event_fields_are_objects_with_named_fields() {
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
        json!([{"t": "status", "state": "refused", "reason": "token_expired"}]),
        json!([{"t": "status", "state": "needs_sign_in", "reason": "sign_in_failed",
            "sign_in_error": "denied"}]),
        json!([{"t": "sign_in_open", "challenge": "short"}]),
        json!([["timer_clear", 1]]),
    ];
    for v in refused {
        let text = v.to_string();
        assert!(
            serde_json::from_str::<Vec<Action>>(&text).is_err(),
            "{}",
            &text[..text.len().min(120)]
        );
    }
    assert!(serde_json::from_str::<Vec<Action>>(r#"[{"t":"timer_clear","slot":1}]"#).is_ok());
    assert!(serde_json::from_str::<Action>(r#"{"t":"timer_clear","slot":1,"slot":2}"#).is_err());
    assert!(
        serde_json::from_str::<StatusAction>(r#"{"state":"refused","reason":"token_expired"}"#)
            .is_err()
    );
    assert!(serde_json::from_str::<StatusAction>(r#"["refused","server_says"]"#).is_err());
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
fn hidden_format_characters() {
    for c in [
        '\u{AD}',
        '\u{61C}',
        '\u{180E}',
        '\u{200B}',
        '\u{200F}',
        '\u{2028}',
        '\u{202E}',
        '\u{2060}',
        '\u{2069}',
        '\u{FEFF}',
        '\u{E0001}',
        '\u{E007F}',
    ] {
        assert!(is_hidden_format(c), "U+{:04X}", c as u32);
    }
    for c in ['a', ' ', 'é', 'メ', '\u{2010}', '\u{2027}', '\u{1F680}'] {
        assert!(!is_hidden_format(c), "U+{:04X}", c as u32);
    }
}

#[test]
fn head_json_refuses_what_parse_would() {
    let at = |kind| Event {
        now_ms: 1,
        mono_ms: 1,
        kind,
    };
    let ok = at(EventKind::Timer { slot: 1 });
    assert!(Event::parse(ok.head_json().unwrap().as_bytes(), b"").is_ok());
    let bad = [
        at(EventKind::Timer { slot: 8 }),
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
