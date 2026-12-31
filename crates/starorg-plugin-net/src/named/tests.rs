//! Made-up hosts. Nothing here reaches a network: the name lookup is a stub, and what passes the
//! check goes to a listener on this PC.

use super::*;
use crate::http::tests::{CHALLENGE, VERIFIER, mock_once, tripwire, untouched};
use crate::signin::{SignInStart, SignInTarget};
use crate::target::{CheckError, Refusal};
use starorg_share::Secret;
use std::net::{IpAddr, SocketAddr};
use std::sync::mpsc;

const PUBLIC: &str = "203.0.113.7";

struct Stub(Vec<IpAddr>);

impl Resolve for Stub {
    fn lookup(&self, _host: &str, _port: u16) -> std::io::Result<Vec<IpAddr>> {
        Ok(self.0.clone())
    }
}

fn answers(ips: &[&str]) -> Arc<dyn Resolve> {
    Arc::new(Stub(ips.iter().map(|i| i.parse().unwrap()).collect()))
}

fn service(ips: &[&str], port: u16) -> NamedService {
    let mut s = NamedService::new(answers(ips), Arc::default());
    s.instead = Some(SocketAddr::from(([127, 0, 0, 1], port)));
    s
}

fn grants(entries: &[(&str, Option<&str>)]) -> Vec<NamedHost> {
    entries
        .iter()
        .map(|(host, prefix)| NamedHost {
            host: host.to_string(),
            prefix: prefix.map(str::to_string),
        })
        .collect()
}

fn get(host: &str, path: &str) -> NamedRequest {
    NamedRequest {
        host: host.into(),
        method: Method::Get,
        path: path.into(),
        body_type: None,
        authorization: None,
        body: None,
    }
}

fn post(host: &str, path: &str, body: &str) -> NamedRequest {
    NamedRequest {
        method: Method::Post,
        body_type: Some(BodyType::Json),
        body: Some(body.into()),
        ..get(host, path)
    }
}

const HOST: &str = "api.example.org";

#[test]
fn named_host_table() {
    let ok = ["203.0.113.7", "2606:4700::1111", "2001:db8::1"];
    let refused = [
        // Loopback, private, link-local, shared
        "127.0.0.1",
        "::1",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.10",
        "169.254.10.20",
        "100.64.0.1",
        "198.18.0.1",
        "192.0.0.8",
        "fc00::1",
        "fd12::1",
        "fe80::1",
        "fec0::1",
        // Unspecified, multicast, reserved
        "0.0.0.0",
        "::",
        "224.0.0.1",
        "ff02::1",
        "ff0e::1",
        "240.0.0.1",
        "255.255.255.255",
        "4000::1",
        "e000::1",
        "100::1",
        // Mapped and translated, whatever is inside
        "::ffff:203.0.113.7",
        "::ffff:10.0.0.1",
        "64:ff9b::203.0.113.7",
        "64:ff9b::10.0.0.1",
        "64:ff9b:1::a00:1",
        "::7f00:1",
        "::ffff:0:7f00:1",
        // 6to4 around a public, a private and a loopback address
        "2002:cb00:7107::1",
        "2002:a00:1::1",
        "2002:7f00:1::1",
        // Teredo around a public and a private address
        "2001:0:cb00:7107::34ff:8ef8",
        "2001:0:a00:1::1",
        "2001::1",
    ];
    let target = Target {
        host: HOST,
        port: 443,
        secure: true,
    };
    let check = |ip: &str| check_target(&answers(&[ip]), target, &Policy::NAMED, NAMED_TIMEOUT);
    for ip in ok {
        assert_eq!(check(ip).unwrap().addrs()[0].ip().to_string(), ip);
    }
    for ip in refused {
        let got = check(ip);
        assert!(matches!(got, Err(CheckError::Refused(_))), "{ip}: {got:?}");
        assert_eq!(got.unwrap_err().code(), "address_refused");
    }
    // The relay's own mode still takes what it took.
    let relay = Policy::default();
    for ip in [
        "::ffff:203.0.113.7",
        "64:ff9b::203.0.113.7",
        "2002:cb00:7107::1",
    ] {
        assert!(check_target(&answers(&[ip]), target, &relay, NAMED_TIMEOUT).is_ok());
    }
    // Never without TLS.
    let plain = Target {
        secure: false,
        ..target
    };
    assert_eq!(
        check_target(&answers(&[PUBLIC]), plain, &Policy::NAMED, NAMED_TIMEOUT),
        Err(CheckError::Refused(Refusal::NotPublic))
    );
}

#[test]
fn one_public_one_private_answer_is_refused() {
    for ips in [
        [PUBLIC, "10.0.0.5"],
        ["10.0.0.5", PUBLIC],
        [PUBLIC, "::1"],
        [PUBLIC, "2002:a00:1::1"],
    ] {
        let (port, hit) = tripwire();
        let s = service(&ips, port);
        let t = s
            .begin(get(HOST, "/x"), &grants(&[(HOST, None)]), Instant::now())
            .unwrap();
        assert_eq!(t.send().unwrap_err().code(), "address_refused", "{ips:?}");
        assert!(untouched(&hit));
    }
}

#[test]
fn only_granted_hosts() {
    let g = grants(&[(HOST, None), ("hooks.example.com", Some("/in/abc/"))]);
    for (host, path, ok) in [
        (HOST, "/", true),
        (HOST, "/a/b?c=d&e=f%20g", true),
        ("hooks.example.com", "/in/abc/x", true),
        ("hooks.example.com", "/in/abd/x", false),
        ("hooks.example.com", "/", false),
        ("example.org", "/", false),
        ("x.api.example.org", "/", false),
        ("api.example.org.", "/", false),
        ("API.example.org", "/", false),
        ("api.example.org:8443", "/", false),
        ("user@api.example.org", "/", false),
        ("", "/", false),
    ] {
        assert_eq!(get(host, path).is_allowed(&g), ok, "{host}{path}");
    }
    assert!(!get(HOST, "/").is_allowed(&[]));
    // The rest of the shape.
    assert!(post(HOST, "/", &"x".repeat(MAX_BODY)).is_allowed(&g));
    assert!(!post(HOST, "/", &"x".repeat(MAX_BODY + 1)).is_allowed(&g));
    let mut r = post(HOST, "/", "{}");
    r.method = Method::Get;
    assert!(!r.is_allowed(&g), "a GET has no body");
    r = get(HOST, "/");
    r.body_type = Some(BodyType::Json);
    assert!(!r.is_allowed(&g), "a type without a body");
    for (auth, ok) in [
        ("Bearer made-up", true),
        ("", false),
        ("a\r\nx: y", false),
        ("é", false),
        (&"a".repeat(MAX_AUTHORIZATION), true),
        (&"a".repeat(MAX_AUTHORIZATION + 1), false),
    ] {
        let mut r = get(HOST, "/");
        r.authorization = Some(auth.to_string());
        assert_eq!(r.is_allowed(&g), ok);
    }
    // Refused before anything is looked up or connected.
    let (port, hit) = tripwire();
    let s = service(&[PUBLIC], port);
    assert_eq!(
        s.begin(get("other.example.org", "/"), &g, Instant::now())
            .unwrap_err(),
        PostFailure::Refused
    );
    assert!(untouched(&hit));
}

#[test]
fn path_stays_under_the_prefix() {
    let g = grants(&[(HOST, Some("/in/abc/"))]);
    for ok in [
        "/in/abc/",
        "/in/abc/x/y.z",
        "/in/abc/..x/x..",
        "/in/abc/x?a=1.5&b=..",
        "/in/abc/%20;v=1",
    ] {
        assert!(get(HOST, ok).is_allowed(&g), "{ok}");
    }
    for bad in [
        "",
        "in/abc/",
        "/in/abc",
        "/in/abcd/",
        "/IN/abc/",
        "/in/abc/../x",
        "/in/abc/..",
        "/in/abc/.",
        "/in/abc/./x",
        "/in/abc/..?x",
        "/in/abc/..;/x",
        "/in/abc/x/..;a=b/y",
        "/in/abc//x",
        "//in/abc/",
        "/in/abc/\\..\\x",
        "/in/abc/%2e%2e/x",
        "/in/abc/%2E./x",
        "/in/abc/%2f",
        "/in/abc/%2F",
        "/in/abc/%5c",
        "/in/abc/%5C",
        "/in/abc/%252e%252e/",
        "/in/abc/#x",
        "/in/abc/ x",
        "/in/abc/\r\n",
        "/in/abc/é",
        "/in/abc/\u{0}",
    ] {
        assert!(!get(HOST, bad).is_allowed(&g), "{bad:?}");
    }
    let long = |n: usize| format!("/in/abc/{}", "a".repeat(n - 8));
    assert!(get(HOST, &long(MAX_PATH)).is_allowed(&g));
    assert!(!get(HOST, &long(MAX_PATH + 1)).is_allowed(&g));
}

#[test]
fn a_request_goes_out_as_asked_and_is_counted_whole() {
    for r in [
        NamedRequest {
            authorization: Some("Bearer made-up".into()),
            ..post(HOST, "/in/x?y=1", r#"{"a":1}"#)
        },
        post(HOST, "/", ""),
        NamedRequest {
            body: None,
            body_type: None,
            ..post(HOST, "/p", "")
        },
        get(HOST, "/q?z"),
        NamedRequest {
            authorization: Some("k".into()),
            ..get(HOST, "/")
        },
    ] {
        let (port, seen) = mock_once("404 Not Found", "no");
        let t = service(&[PUBLIC], port)
            .begin(r.clone(), &grants(&[(HOST, None)]), Instant::now())
            .unwrap();
        let counted = t.wire_len();
        let a = t.send().unwrap();
        assert_eq!((a.status, a.body.as_str()), (404, "no"));
        let raw = seen.recv().unwrap();
        assert_eq!(raw.len() as u64, counted, "{raw}");
        let low = raw.to_ascii_lowercase();
        assert!(low.contains(&format!("host: {HOST}\r\n")), "{raw}");
        assert_eq!(low.matches("accept").count(), 1, "{raw}");
        assert!(!low.contains("cookie"));
        assert_eq!(
            raw.split("\r\n\r\n").nth(1),
            Some(r.body.as_deref().unwrap_or(""))
        );
    }
}

#[test]
fn redirect_is_refused() {
    let (other, hit) = tripwire();
    for status in [
        "301 Moved",
        "302 Found",
        "307 Temporary Redirect",
        "308 Permanent Redirect",
    ] {
        let (port, _seen) = mock_once(
            &format!("{status}\r\nLocation: http://127.0.0.1:{other}/x"),
            "",
        );
        let t = service(&[PUBLIC], port)
            .begin(get(HOST, "/x"), &grants(&[(HOST, None)]), Instant::now())
            .unwrap();
        assert_eq!(t.send(), Err(PostFailure::Redirect), "{status}");
    }
    assert!(untouched(&hit));
}

#[test]
fn an_answer_is_at_most_a_mebibyte() {
    for (len, ok) in [(MAX_ANSWER, true), (MAX_ANSWER + 1, false)] {
        let (port, _seen) = mock_once("200 OK", &"x".repeat(len));
        let t = service(&[PUBLIC], port)
            .begin(get(HOST, "/x"), &grants(&[(HOST, None)]), Instant::now())
            .unwrap();
        match t.send() {
            Ok(a) => assert!(ok && a.body.len() == len),
            Err(e) => assert!(!ok && e == PostFailure::TooBig, "{e:?}"),
        }
    }
}

#[test]
fn net_limits() {
    let g = grants(&[(HOST, None)]);
    let t0 = Instant::now();
    let all: Arc<InFlight> = Arc::default();
    let make = || NamedService::new(answers(&[PUBLIC]), all.clone());
    // 4 under way for one plugin.
    let s = make();
    let mut held: Vec<Ticket> = (0..IN_FLIGHT)
        .map(|_| s.begin(get(HOST, "/"), &g, t0).unwrap())
        .collect();
    let over = |s: &NamedService, now| s.begin(get(HOST, "/"), &g, now).err();
    assert_eq!(over(&s, t0), Some(PostFailure::RateLimited));
    held.pop();
    assert_eq!(over(&s, t0), None);
    // 16 for all.
    let others: Vec<NamedService> = (0..5).map(|_| make()).collect();
    let mut n = held.len();
    'fill: for o in &others {
        for _ in 0..IN_FLIGHT {
            match o.begin(get(HOST, "/"), &g, t0) {
                Ok(t) => held.push(t),
                Err(e) => {
                    assert_eq!(e, PostFailure::RateLimited);
                    break 'fill;
                }
            }
            n += 1;
        }
    }
    assert_eq!(n, IN_FLIGHT_ALL);
    held.clear();
    // 30 a minute, whatever becomes of them.
    let s = make();
    for i in 0..REQUESTS_PER_MINUTE {
        let host = if i % 2 == 0 {
            HOST
        } else {
            "other.example.org"
        };
        let _ = s.begin(get(host, "/"), &g, t0);
    }
    assert_eq!(
        over(&s, t0 + Duration::from_secs(59)),
        Some(PostFailure::RateLimited)
    );
    assert_eq!(over(&s, t0 + Duration::from_secs(60)), None);
    assert_eq!(NAMED_TIMEOUT, Duration::from_secs(20));
}

#[test]
fn shared_hosts_are_known_with_everything_below() {
    for host in [
        "discord.com",
        "ptb.discord.com",
        "api.github.com",
        "raw.githubusercontent.com",
        "made-up.s3.eu-west-1.amazonaws.com",
        "storage.googleapis.com",
        "a.b.workers.dev",
        "x.pages.dev",
        "GitHub.com",
        "github.com.",
    ] {
        assert!(is_shared_host(host), "{host}");
    }
    for host in [HOST, "notdiscord.com", "discord.com.example.org", "com", ""] {
        assert!(!is_shared_host(host), "{host}");
    }
}

#[test]
fn nothing_of_a_request_in_debug_text() {
    let mut r = post("host-zq7.example.org", "/zq7", "zq7");
    r.authorization = Some("zq7".into());
    let s = service(&[PUBLIC], 1);
    let g = grants(&[("host-zq7.example.org", None)]);
    let t = s.begin(r.clone(), &g, Instant::now()).unwrap();
    assert!(!format!("{r:?} {s:?} {t:?}").contains("zq7"));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(t.send()));
    let e = rx.recv().unwrap().unwrap_err();
    assert!(!format!("{e:?} {e}").contains("zq7"));
}

/// A sign-in at [`HOST`] that came back with a code, waiting for its exchange.
fn pending(g: &[NamedHost]) -> PendingExchange {
    let at = SignInTarget::named(HOST, "/auth/login", "/cb", g).unwrap();
    SignInStart::new(at, 50000, CHALLENGE)
        .unwrap()
        .into_pending(Secret::new("code~zq7"))
}

fn at(host: &'static str, form: bool) -> ExchangeAt<'static> {
    let path = "/auth/token";
    ExchangeAt { host, path, form }
}

#[test]
fn exchange_body_form_and_json() {
    let g = grants(&[(HOST, None)]);
    for (form, kind, body) in [
        (
            true,
            "application/x-www-form-urlencoded",
            format!("code=code%7Ezq7&verifier={VERIFIER}"),
        ),
        (
            false,
            "application/json",
            format!(r#"{{"code":"code~zq7","verifier":"{VERIFIER}"}}"#),
        ),
    ] {
        let (port, rx) = mock_once("200 OK", r#"{"token":"a.b.c"}"#);
        let t = service(&[PUBLIC], port)
            .begin_exchange(pending(&g), VERIFIER, at(HOST, form), &g, Instant::now())
            .unwrap();
        assert!(!format!("{t:?}").contains("zq7"));
        let wire = t.wire_len();
        let answer = t.send().unwrap();
        assert_eq!(
            (answer.status, answer.body.as_str()),
            (200, r#"{"token":"a.b.c"}"#)
        );
        let sent = rx.recv().unwrap();
        assert!(sent.starts_with("POST /auth/token HTTP/1.1\r\n"), "{sent}");
        let low = sent.to_ascii_lowercase();
        assert!(
            low.contains(&format!("\r\ncontent-type: {kind}\r\n")),
            "{sent}"
        );
        assert!(!low.contains("authorization"), "{sent}");
        assert_eq!(sent.split_once("\r\n\r\n").unwrap().1, body);
        assert_eq!(wire, sent.len() as u64);
    }
}

/// Decided before anything is connected; a sign-in that was refused is gone with it.
#[test]
fn an_exchange_is_only_for_its_own_host_and_verifier() {
    let g = grants(&[(HOST, None), ("other.example.org", None)]);
    let (port, hit) = tripwire();
    let s = service(&[PUBLIC], port);
    let refused = |verifier: &str, to, granted: &[NamedHost]| {
        let e = s.begin_exchange(pending(&g), verifier, to, granted, Instant::now());
        assert_eq!(e.unwrap_err(), PostFailure::Refused);
    };
    refused(&"a".repeat(43), at(HOST, true), &g);
    refused(&VERIFIER[..42], at(HOST, true), &g);
    refused(CHALLENGE, at(HOST, true), &g);
    refused(VERIFIER, at("other.example.org", true), &g);
    // The grant went away, or holds another path.
    refused(VERIFIER, at(HOST, true), &g[1..]);
    refused(VERIFIER, at(HOST, true), &grants(&[(HOST, Some("/in/"))]));
    assert!(untouched(&hit));
    // A name that leads to this PC or the network at home is not connected to.
    for ip in ["127.0.0.1", "192.168.1.10"] {
        let s = service(&[ip], port);
        let t = s.begin_exchange(pending(&g), VERIFIER, at(HOST, true), &g, Instant::now());
        let e = t.unwrap().send().unwrap_err();
        assert!(
            matches!(e, PostFailure::Address(CheckError::Refused(_))),
            "{e:?}"
        );
    }
    assert!(untouched(&hit));
}

#[test]
fn an_exchange_follows_no_redirect_and_caps_the_answer() {
    let g = grants(&[(HOST, None)]);
    let send = |head: &str, body: &str| {
        let (port, _rx) = mock_once(head, body);
        service(&[PUBLIC], port)
            .begin_exchange(pending(&g), VERIFIER, at(HOST, true), &g, Instant::now())
            .unwrap()
            .send()
    };
    let e = send("302 Found\r\nLocation: https://other.example.org/", "");
    assert_eq!(e, Err(PostFailure::Redirect));
    let most = "x".repeat(MAX_HTTP_ANSWER);
    assert!(send("200 OK", &most).is_ok());
    assert_eq!(
        send("200 OK", &format!("{most}x")),
        Err(PostFailure::TooBig)
    );
}
