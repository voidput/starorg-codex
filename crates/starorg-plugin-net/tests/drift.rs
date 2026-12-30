//! The host services' caps, grammars and failure codes against the plugin interface's
//! (`starorg_plugin_api::wasm`, a dev-dependency only): a change on either side fails here.

use starorg_plugin_api::wasm;
use starorg_plugin_net::signin::{self, CODE_MAX, SignInError};
use starorg_plugin_net::{CheckError, Confirmed, PostFailure, Refusal, http, named, ws};

#[test]
fn caps_match_the_interface() {
    assert_eq!(ws::MAX_WS_SEND, wasm::MAX_WS_SEND);
    assert_eq!(ws::MAX_VIEW_HELLO, wasm::MAX_VIEW_HELLO);
    assert_eq!(ws::MAX_INBOUND, wasm::MAX_INBOUND);
    assert_eq!(ws::MAX_INBOUND_ROOM, wasm::MAX_INBOUND_ROOM);
    assert_eq!(ws::BACKOFF_MAX.as_secs(), u64::from(wasm::RETRY_MAX_S));
    assert_eq!(http::MAX_HTTP_ANSWER, wasm::MAX_HTTP_ANSWER);
    assert_eq!(CODE_MAX, wasm::CODE_MAX);
    assert_eq!(signin::CHALLENGE_LEN, wasm::CHALLENGE_LEN);
    assert_eq!(signin::VERIFIER_MIN, wasm::VERIFIER_MIN);
    assert_eq!(signin::VERIFIER_MAX, wasm::VERIFIER_MAX);
    assert_eq!(named::MAX_ANSWER, wasm::MAX_NET_ANSWER);
    assert_eq!(named::MAX_PATH, wasm::MAX_NET_PATH);
    assert_eq!(named::MAX_AUTHORIZATION, wasm::MAX_NET_AUTHORIZATION);
    assert_eq!(named::MAX_BODY, wasm::MAX_NET_BODY);
    // The cleaned close text fits `ws_closed.reason`.
    assert!(ws::close_text(Some(1008), &"é".repeat(400)).chars().count() <= wasm::MAX_CLOSE_REASON);
}

#[test]
fn grammars_match_the_interface() {
    let mut samples: Vec<String> = vec![
        String::new(),
        "a".into(),
        "a".repeat(42),
        "a".repeat(43),
        "a".repeat(44),
        "a".repeat(128),
        "a".repeat(129),
        "a".repeat(512),
        "a".repeat(513),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM".into(),
        "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into(),
    ];
    for c in ['&', '%', '\n', '.', '~', '_', '-', '+', '/', '=', ' ', 'é'] {
        samples.push(format!("{}{c}", "a".repeat(42)));
        samples.push(format!("{}{c}", "a".repeat(60)));
    }
    for s in &samples {
        assert_eq!(
            signin::valid_challenge(s),
            wasm::valid_challenge(s),
            "{s:?}"
        );
        assert_eq!(signin::valid_verifier(s), wasm::valid_verifier(s), "{s:?}");
        assert_eq!(signin::valid_code(s), wasm::valid_code(s), "{s:?}");
    }
}

#[test]
fn failure_codes_are_the_interfaces() {
    let fails = [
        PostFailure::Refused,
        PostFailure::Network,
        PostFailure::Timeout,
        PostFailure::Tls,
        PostFailure::TooBig,
        PostFailure::Redirect,
        PostFailure::RateLimited,
        PostFailure::Address(CheckError::Lookup),
        PostFailure::Address(CheckError::NotConfirmed(Confirmed::PUBLIC_ONLY)),
        PostFailure::Address(CheckError::Refused(Refusal::OwnPort)),
    ];
    let mut seen = std::collections::HashSet::new();
    for f in fails {
        let class: wasm::HttpFailClass =
            serde_json::from_value(serde_json::Value::String(f.code().into()))
                .unwrap_or_else(|_| panic!("{f:?}"));
        seen.insert(class);
    }
    // Every class of the interface can come from the host.
    assert_eq!(seen.len(), wasm::HttpFailClass::ALL.len());

    for e in [
        SignInError::Listen("x".into()),
        SignInError::Timeout,
        SignInError::Cancelled,
        SignInError::Denied,
        SignInError::StateMismatch,
        SignInError::BadCallback,
        SignInError::Random,
        SignInError::InvalidParams,
    ] {
        let code: wasm::SignInError =
            serde_json::from_value(serde_json::Value::String(e.code().into()))
                .unwrap_or_else(|_| panic!("{e:?}"));
        assert!(code.is_host_only(), "{e:?}");
    }
}
