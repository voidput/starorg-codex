//! Inline cases for the grammars and caps of section 4 and 7. The golden and bad fixtures are
//! in `tests/wasm_fixtures.rs`. Every value here is made up.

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
    use serde_json::json;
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
