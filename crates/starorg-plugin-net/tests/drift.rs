//! The host services' caps, grammars and failure codes against the plugin interface's
//! (`starorg_plugin_api::wasm`, a dev-dependency only): a change on either side fails here.

use starorg_plugin_api::wasm;
use starorg_plugin_net::signin::{self, CODE_MAX, SignInError};
use starorg_plugin_net::{CheckError, NamedHost, PostFailure, Refusal, SignInTarget, http, named};

#[test]
fn caps_match_the_interface() {
    assert_eq!(http::MAX_HTTP_ANSWER, wasm::MAX_HTTP_ANSWER);
    assert_eq!(CODE_MAX, wasm::CODE_MAX);
    assert_eq!(signin::CHALLENGE_LEN, wasm::CHALLENGE_LEN);
    assert_eq!(signin::VERIFIER_MIN, wasm::VERIFIER_MIN);
    assert_eq!(signin::VERIFIER_MAX, wasm::VERIFIER_MAX);
    assert_eq!(named::MAX_ANSWER, wasm::MAX_NET_ANSWER);
    assert_eq!(named::MAX_PATH, wasm::MAX_NET_PATH);
    assert_eq!(named::MAX_AUTHORIZATION, wasm::MAX_NET_AUTHORIZATION);
    assert_eq!(named::MAX_BODY, wasm::MAX_NET_BODY);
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
        PostFailure::Address(CheckError::Refused(Refusal::NotPublic)),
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

/// An address a user enters is a host a manifest could name, and never the stand-in for it.
#[test]
fn an_entered_address_is_a_net_host() {
    use starorg_plugin_api::manifest::{USER_SERVER_HOST, net_entry};
    use starorg_plugin_net::ServerAddress;
    let long = format!("{}.org", "a".repeat(63));
    for host in [
        "api.example.org",
        "a-1.example.org",
        "xn--a.example.org",
        &long,
    ] {
        assert!(ServerAddress::parse(host).is_ok(), "{host}");
    }
    let longer = format!("{}.org", "a".repeat(64));
    for host in [
        "192.0.2.7",
        "127.1",
        "localhost",
        "a.localhost",
        "a..org",
        "a.org.",
        "-a.org",
        "a_b.org",
        "*.a.org",
        "a.org:8443",
        USER_SERVER_HOST,
        &longer,
    ] {
        assert!(net_entry(host).is_none(), "{host}");
        assert!(ServerAddress::parse(host).is_err(), "{host}");
    }
}

/// What a manifest's `[sign_in]` table takes, a sign-in can be started with.
#[test]
fn the_sign_in_table_fits_the_host() {
    use starorg_plugin_api::manifest::{DEFAULT_CALLBACK, MAX_CALLBACK, Manifest};
    assert_eq!(signin::CALLBACK_MAX, MAX_CALLBACK);
    let parse = |login: &str, callback: &str| {
        Manifest::parse(&format!(
            "[plugin]\nid = \"com.example.demo\"\nname = \"Demo\"\ndescription = \"Made up.\"\n\
             version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n\
             net = [\"api.example.org\"]\nsign_in = true\n[sign_in]\nhost = \"api.example.org\"\n\
             login = {login:?}\ntoken = \"/t\"\ncallback = {callback:?}\ntoken_body = \"form\"\n"
        ))
    };
    let granted = [NamedHost {
        host: "api.example.org".into(),
        prefix: None,
    }];
    let named = |login: &str, callback: &str| {
        SignInTarget::named("api.example.org", login, callback, &granted)
    };
    let long = format!("/{}", "a".repeat(63));
    for path in ["/", "/a", "/a/b/", "/a.b", "/a~b!$&'()*+,=:@", "/cb", &long] {
        assert!(
            parse(path, path).is_ok() && named(path, path).is_some(),
            "{path}"
        );
    }
    for path in ["", "a", "/a b", "/a?b", "/a#b", "/é"] {
        assert!(
            parse(path, "/cb").is_err() && named(path, "/cb").is_none(),
            "{path}"
        );
        assert!(
            parse("/a", path).is_err() && named("/a", path).is_none(),
            "{path}"
        );
    }
    for login in ["//a", "/../a", "/a/..", "/%2e%2e/a", "/a\\b", "/..;x"] {
        assert!(
            parse(login, "/cb").is_err() && named(login, "/cb").is_none(),
            "{login}"
        );
    }
    assert!(named("/a", DEFAULT_CALLBACK).is_some());
}
