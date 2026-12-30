//! The two POSTs a plugin may ask for (spec section 4, `http_post`; section 9, "POST"):
//! `exchange` and `refresh`, a closed enum ([`Post`]). The plugin names neither a path, a
//! header nor a body: the host posts to `/auth/exchange` with the code it kept and the
//! plugin's verifier (whose S256 must equal the challenge of this sign-in), or to
//! `/auth/refresh` with the stored token in the header and no body. 20 s, a 64 KiB answer, no
//! redirect, at most 6 a minute. The token goes only to the origin it is stored under.
//!
//! The agent ([`agent_for`]) is built per request on the addresses [`crate::check_target`]
//! gave back; it never looks the name up again, never follows a redirect and never uses a
//! proxy from the environment (a proxy would connect to an address nobody checked).

use crate::signin::{PendingExchange, ct_eq, pkce_challenge, valid_verifier};
use crate::target::{CheckError, Checked, Policy, Resolve, check_target};
use crate::{Window, lock};
use starorg_share::{ClientToken, RelayAddress};
use std::fmt;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// A POST gives up after this long.
pub const POST_TIMEOUT: Duration = Duration::from_secs(20);
/// The largest answer to a POST, in bytes.
pub const MAX_HTTP_ANSWER: usize = 64 * 1024;
/// At most this many POSTs a minute (section 7, (p)).
pub const POSTS_PER_MINUTE: usize = 6;

/// The checked addresses, and nothing else, for ureq.
#[derive(Debug)]
struct Fixed(Vec<SocketAddr>);

impl Resolver for Fixed {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut out = self.empty();
        for a in self.0.iter().take(crate::target::MAX_ADDRS) {
            out.push(*a);
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

/// A blocking agent that connects only to `checked`, with `relay`'s host name for TLS and the
/// `Host` header (they come from the URL). Never follows a redirect, uses no proxy; an HTTP
/// error status is an answer, not an error.
pub(crate) fn agent_for(relay: &RelayAddress, checked: &Checked, limit: Duration) -> ureq::Agent {
    agent(!relay.is_loopback(), checked, limit)
}

/// [`agent_for`] without a relay. `https_only`: a plain URL is refused.
pub(crate) fn agent(https_only: bool, checked: &Checked, limit: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(https_only)
        .timeout_global(Some(limit))
        .max_redirects(0)
        .proxy(None)
        .user_agent(concat!("starorg-codex/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .build();
    ureq::Agent::with_parts(
        config,
        DefaultConnector::new(),
        Fixed(checked.addrs().to_vec()),
    )
}

/// The request a plugin may have the host send. Nothing else can be expressed.
pub enum Post<'a> {
    /// `POST /auth/exchange {"code","verifier"}`: only for the sign-in that waits for it
    /// (taken by value: once), with a verifier of 43 to 128 characters of `A-Za-z0-9-._~` whose
    /// S256 equals that sign-in's challenge.
    Exchange {
        sign_in: PendingExchange,
        verifier: &'a str,
    },
    /// `POST /auth/refresh` with `Authorization: Bearer <token>`, no body. `stored_under` is
    /// the origin the host stored the token under; it must be this relay's.
    Refresh {
        token: &'a ClientToken,
        stored_under: &'a str,
    },
}

impl fmt::Debug for Post<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Exchange { .. } => "Post::Exchange { .. }",
            Self::Refresh { .. } => "Post::Refresh { .. }",
        })
    }
}

impl Post<'_> {
    /// The fixed path of the route.
    pub fn path(&self) -> &'static str {
        match self {
            Self::Exchange { .. } => "/auth/exchange",
            Self::Refresh { .. } => "/auth/refresh",
        }
    }
}

/// The relay's answer: any status but a redirect. The body is the plugin's to read (it holds
/// the token after a sign-in), so `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpAnswer {
    pub status: u16,
    /// At most [`MAX_HTTP_ANSWER`] bytes; bytes that are not UTF-8 are replaced.
    pub body: String,
}

impl fmt::Debug for HttpAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HttpAnswer {{ status: {}, body: {} bytes }}",
            self.status,
            self.body.len()
        )
    }
}

/// Why no answer came: the `http_failed` classes of section 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PostFailure {
    /// Not sent: no sign-in waits, the verifier is not this sign-in's, or the token is not
    /// stored under this relay.
    #[error("not sent")]
    Refused,
    #[error("the relay could not be reached")]
    Network,
    #[error("the relay did not answer in time")]
    Timeout,
    #[error("the secure connection failed")]
    Tls,
    #[error("the answer is too big")]
    TooBig,
    #[error("the relay answered with a redirect, not followed")]
    Redirect,
    #[error("too many requests a minute")]
    RateLimited,
    #[error(transparent)]
    Address(CheckError),
}

impl PostFailure {
    /// The `http_failed` class of section 4.
    pub fn code(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Network => "network",
            Self::Timeout => "timeout",
            Self::Tls => "tls",
            Self::TooBig => "too_big",
            Self::Redirect => "redirect",
            Self::RateLimited => "rate_limited",
            Self::Address(e) => e.code(),
        }
    }
}

/// A ureq error as a class; nothing of the URL or a token.
pub(crate) fn failure(e: &ureq::Error) -> PostFailure {
    use ureq::Error as E;
    match e {
        E::Timeout(_) => PostFailure::Timeout,
        E::Tls(_) | E::NativeTls(_) | E::TlsRequired => PostFailure::Tls,
        E::BodyExceedsLimit(_) => PostFailure::TooBig,
        E::TooManyRedirects | E::RedirectFailed => PostFailure::Redirect,
        _ => PostFailure::Network,
    }
}

/// The POST service of one plugin slot: its own rate window.
pub struct PostService {
    resolver: Arc<dyn Resolve>,
    rate: Mutex<Window>,
}

impl fmt::Debug for PostService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PostService { .. }")
    }
}

impl PostService {
    pub fn new(resolver: Arc<dyn Resolve>) -> Self {
        Self {
            resolver,
            rate: Mutex::new(Window::new(POSTS_PER_MINUTE, Duration::from_secs(60))),
        }
    }

    /// Send `post` to `relay` (the saved address) after the address check with `policy`.
    /// Blocking: run it off the async runtime.
    pub fn post(
        &self,
        relay: &RelayAddress,
        post: Post<'_>,
        policy: &Policy,
    ) -> Result<HttpAnswer, PostFailure> {
        lock(&self.rate)
            .take(Instant::now())
            .map_err(|_| PostFailure::RateLimited)?;
        let path = post.path();
        // What goes out, decided before anything is connected.
        let (body, bearer) = match post {
            Post::Exchange { sign_in, verifier } => {
                if sign_in.origin != relay.origin()
                    || !valid_verifier(verifier)
                    || !ct_eq(
                        pkce_challenge(verifier).as_bytes(),
                        sign_in.challenge.as_bytes(),
                    )
                {
                    return Err(PostFailure::Refused);
                }
                let body = serde_json::json!({
                    "code": sign_in.code.expose_secret(),
                    "verifier": verifier,
                })
                .to_string();
                (Some(body), None)
            }
            Post::Refresh {
                token,
                stored_under,
            } => {
                if stored_under != relay.origin() || !token.is_for(relay) {
                    return Err(PostFailure::Refused);
                }
                (None, Some(format!("Bearer {}", token.expose_secret())))
            }
        };
        let checked = check_target(&self.resolver, relay, policy, POST_TIMEOUT)
            .map_err(PostFailure::Address)?;
        let req = agent_for(relay, &checked, POST_TIMEOUT)
            .post(format!("{}{path}", relay.auth_base()))
            .header("Accept", "application/json");
        let res = match (body, bearer) {
            (Some(body), _) => req
                .header("Content-Type", "application/json")
                .send(body.as_bytes()),
            (None, Some(bearer)) => req.header("Authorization", bearer).send_empty(),
            (None, None) => req.send_empty(),
        };
        let mut res = res.map_err(|e| failure(&e))?;
        let status = res.status().as_u16();
        if (300..400).contains(&status) {
            return Err(PostFailure::Redirect);
        }
        let bytes = res
            .body_mut()
            .with_config()
            .limit(MAX_HTTP_ANSWER as u64)
            .read_to_vec()
            .map_err(|e| failure(&e))?;
        let body = String::from_utf8_lossy(&bytes).into_owned();
        if body.len() > MAX_HTTP_ANSWER {
            return Err(PostFailure::TooBig);
        }
        Ok(HttpAnswer { status, body })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::signin::SignInStart;
    use crate::target::Confirmed;
    use starorg_share::Secret;
    use starorg_share::secret::tests::fake_token;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    pub(crate) const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    pub(crate) const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    pub(crate) fn relay(port: u16) -> RelayAddress {
        RelayAddress::parse_setting(&format!("http://127.0.0.1:{port}")).unwrap()
    }

    pub(crate) fn loopback() -> Policy {
        Policy {
            confirmed: Confirmed {
                private: false,
                loopback: true,
            },
            ..Policy::default()
        }
    }

    pub(crate) fn system() -> Arc<dyn Resolve> {
        Arc::new(crate::SystemResolver)
    }

    fn pending(r: &RelayAddress) -> PendingExchange {
        SignInStart::new(r, 50000, CHALLENGE)
            .unwrap()
            .into_pending(Secret::new("one-time-code"))
    }

    /// One HTTP exchange with a canned answer (`head`: status line plus any headers); hands
    /// back the raw request.
    pub(crate) fn mock_once(head: &str, body: &str) -> (u16, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        let answer = format!(
            "HTTP/1.1 {head}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        std::thread::spawn(move || {
            let Ok((mut s, _)) = l.accept() else { return };
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if rest.len() >= len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let _ = s.write_all(answer.as_bytes());
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
        });
        (port, rx)
    }

    /// A listener that records whether anything connected (it must not).
    pub(crate) fn tripwire() -> (u16, Arc<AtomicBool>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let hit = Arc::new(AtomicBool::new(false));
        let h = hit.clone();
        std::thread::spawn(move || {
            if l.accept().is_ok() {
                h.store(true, Ordering::SeqCst);
            }
        });
        (port, hit)
    }

    pub(crate) fn untouched(hit: &AtomicBool) -> bool {
        std::thread::sleep(Duration::from_millis(100));
        !hit.load(Ordering::SeqCst)
    }

    #[test]
    fn exchange_sends_code_and_verifier() {
        let issued = fake_token("client", 2_000_000_000);
        let answer = format!(r#"{{"token":"{issued}","exp":2000000000}}"#);
        let (port, req) = mock_once("200 OK", &answer);
        let r = relay(port);
        let svc = PostService::new(system());
        let a = svc
            .post(
                &r,
                Post::Exchange {
                    sign_in: pending(&r),
                    verifier: VERIFIER,
                },
                &loopback(),
            )
            .unwrap();
        assert_eq!(a.status, 200);
        assert_eq!(a.body, answer);
        assert!(!format!("{a:?}").contains(&issued[..30]));
        let req = req.recv().unwrap();
        assert!(req.starts_with("POST /auth/exchange HTTP/1.1"), "{req}");
        let body: serde_json::Value =
            serde_json::from_str(req.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["code"], "one-time-code");
        assert_eq!(body["verifier"], VERIFIER);
        assert_eq!(body.as_object().unwrap().len(), 2);
        assert!(!req.to_ascii_lowercase().contains("authorization"));
    }

    #[test]
    fn exchange_answers_and_errors() {
        // An error status is an answer for the plugin to read.
        let (port, _) = mock_once("401 Unauthorized", r#"{"error":"bad_verifier"}"#);
        let r = relay(port);
        let a = PostService::new(system())
            .post(
                &r,
                Post::Exchange {
                    sign_in: pending(&r),
                    verifier: VERIFIER,
                },
                &loopback(),
            )
            .unwrap();
        assert_eq!(
            (a.status, a.body.as_str()),
            (401, r#"{"error":"bad_verifier"}"#)
        );
        let (port, _) = mock_once("502 Bad Gateway", "oops");
        let r = relay(port);
        let a = PostService::new(system())
            .post(
                &r,
                Post::Exchange {
                    sign_in: pending(&r),
                    verifier: VERIFIER,
                },
                &loopback(),
            )
            .unwrap();
        assert_eq!(a.status, 502);
        // Too big.
        let (port, _) = mock_once("200 OK", &"x".repeat(MAX_HTTP_ANSWER + 1));
        let r = relay(port);
        assert_eq!(
            PostService::new(system()).post(
                &r,
                Post::Exchange {
                    sign_in: pending(&r),
                    verifier: VERIFIER,
                },
                &loopback(),
            ),
            Err(PostFailure::TooBig)
        );
        // Nothing listening.
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let r = relay(free);
        assert_eq!(
            PostService::new(system()).post(
                &r,
                Post::Exchange {
                    sign_in: pending(&r),
                    verifier: VERIFIER,
                },
                &loopback(),
            ),
            Err(PostFailure::Network)
        );
    }

    #[test]
    fn refresh_uses_bearer_and_no_body() {
        let new = fake_token("client", 2_000_000_000);
        let (port, req) = mock_once("200 OK", &format!(r#"{{"token":"{new}"}}"#));
        let r = relay(port);
        let old = ClientToken::parse(&fake_token("client", 1_900_000_000))
            .unwrap()
            .for_relay(&r);
        let a = PostService::new(system())
            .post(
                &r,
                Post::Refresh {
                    token: &old,
                    stored_under: r.origin(),
                },
                &loopback(),
            )
            .unwrap();
        assert!(a.body.contains(&new));
        let req = req.recv().unwrap();
        assert!(req.starts_with("POST /auth/refresh HTTP/1.1"), "{req}");
        assert!(req.to_ascii_lowercase().contains(
            &format!("authorization: bearer {}", old.expose_secret()).to_ascii_lowercase()
        ));
        assert_eq!(req.split("\r\n\r\n").nth(1), Some(""));
        // 401 with login_required is the plugin's to read.
        let (port, _) = mock_once("401 Unauthorized", r#"{"error":"login_required"}"#);
        let r = relay(port);
        let a = PostService::new(system())
            .post(
                &r,
                Post::Refresh {
                    token: &old.clone().for_relay(&r),
                    stored_under: r.origin(),
                },
                &loopback(),
            )
            .unwrap();
        assert_eq!(a.status, 401);
    }

    /// Spec section 16, `http_route_is_closed` (the network half): the routes are a closed
    /// enum with fixed paths; a wrong verifier, an exchange at another relay, a refresh of a
    /// token stored under another origin or bound to another relay: no request at all.
    #[test]
    fn http_route_is_closed() {
        let (port, hit) = tripwire();
        let r = relay(port);
        let svc = PostService::new(system());
        for v in [
            // Another verifier of the right shape.
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXX".to_string(),
            "short".into(),
            format!("{VERIFIER}&x=1"),
            "a".repeat(129),
        ] {
            assert_eq!(
                svc.post(
                    &r,
                    Post::Exchange {
                        sign_in: pending(&r),
                        verifier: &v,
                    },
                    &loopback(),
                ),
                Err(PostFailure::Refused),
                "{v}"
            );
        }
        assert!(untouched(&hit), "a request went out");
        let p = Post::Exchange {
            sign_in: pending(&r),
            verifier: VERIFIER,
        };
        assert_eq!(p.path(), "/auth/exchange");
        assert_eq!(format!("{p:?}"), "Post::Exchange { .. }");
        let t = ClientToken::parse(&fake_token("client", 1)).unwrap();
        assert_eq!(
            Post::Refresh {
                token: &t,
                stored_under: ""
            }
            .path(),
            "/auth/refresh"
        );
    }

    /// The token and the code go to no other relay ("the token goes to no other relay").
    #[test]
    fn credentials_go_only_to_their_relay() {
        let a = RelayAddress::parse_setting("wss://a.example.org").unwrap();
        let (port_b, hit) = tripwire();
        let b = relay(port_b);
        let svc = PostService::new(system());
        // A sign-in started for A is not exchanged at B.
        assert_eq!(
            svc.post(
                &b,
                Post::Exchange {
                    sign_in: pending(&a),
                    verifier: VERIFIER,
                },
                &loopback(),
            ),
            Err(PostFailure::Refused)
        );
        let raw = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        // A token of A, an unbound one, and one bound to B but stored under A: not sent.
        for (t, stored) in [
            (raw.clone().for_relay(&a), b.origin()),
            (raw.clone(), b.origin()),
            (raw.clone().for_relay(&b), a.origin()),
        ] {
            assert_eq!(
                svc.post(
                    &b,
                    Post::Refresh {
                        token: &t,
                        stored_under: stored,
                    },
                    &loopback(),
                ),
                Err(PostFailure::Refused)
            );
        }
        assert!(untouched(&hit), "B was contacted");
    }

    #[test]
    fn a_redirect_is_never_followed() {
        let (port_t, hit) = tripwire();
        let (port, _) = mock_once(
            &format!("302 Found\r\nLocation: http://127.0.0.1:{port_t}/auth/refresh"),
            "",
        );
        let r = relay(port);
        let t = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&r);
        assert_eq!(
            PostService::new(system()).post(
                &r,
                Post::Refresh {
                    token: &t,
                    stored_under: r.origin(),
                },
                &loopback(),
            ),
            Err(PostFailure::Redirect)
        );
        assert!(untouched(&hit), "the redirect was followed");
    }

    #[test]
    fn https_only_for_non_loopback() {
        // A non-loopback relay is always https (RelayAddress), and the agent refuses http.
        let r = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        assert!(r.auth_base().starts_with("https://"));
    }

    #[test]
    fn six_posts_a_minute() {
        let (port, hit) = tripwire();
        let r = relay(port);
        let svc = PostService::new(system());
        let t = ClientToken::parse(&fake_token("client", 1)).unwrap();
        // Refused ones count too: the budget is for asking.
        for _ in 0..POSTS_PER_MINUTE {
            assert_eq!(
                svc.post(
                    &r,
                    Post::Refresh {
                        token: &t,
                        stored_under: r.origin(),
                    },
                    &loopback(),
                ),
                Err(PostFailure::Refused)
            );
        }
        assert_eq!(
            svc.post(
                &r,
                Post::Refresh {
                    token: &t,
                    stored_under: r.origin(),
                },
                &loopback(),
            ),
            Err(PostFailure::RateLimited)
        );
        assert!(untouched(&hit));
    }

    #[test]
    fn unconfirmed_and_own_ports_send_nothing() {
        let (port, hit) = tripwire();
        let r = relay(port);
        let t = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&r);
        let svc = PostService::new(system());
        let refresh = || Post::Refresh {
            token: &t,
            stored_under: r.origin(),
        };
        assert_eq!(
            svc.post(&r, refresh(), &Policy::default())
                .unwrap_err()
                .code(),
            "address_not_confirmed"
        );
        let own = Policy {
            own_ports: vec![port],
            ..loopback()
        };
        assert_eq!(
            svc.post(&r, refresh(), &own).unwrap_err().code(),
            "address_refused"
        );
        assert!(untouched(&hit));
    }
}
