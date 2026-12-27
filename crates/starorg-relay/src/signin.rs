//! The relay's native-app sign-in (sc-tel-relay README, "Authentication"):
//!
//! 1. [`CallbackListener::bind`] listens on `127.0.0.1:<free port>`;
//! 2. [`LoginStart::new`] makes a random `state` and PKCE verifier and the
//!    `/auth/login?port=&state=&challenge=` URL, which the app opens in the system browser
//!    (not done here);
//! 3. [`CallbackListener::wait`] takes the one `GET /cb?code=&state=` the relay redirects the
//!    browser to, checks `state` in constant time, answers a small fixed page and closes;
//! 4. [`exchange`] trades the one-time code and the verifier for a client token;
//!    [`refresh`] renews it ahead of `exp`.
//!
//! The fallback is a pasted client token ([`ClientToken::parse`]). The HTTP calls are
//! blocking (ureq, the OS TLS stack like the rest of the app): run them off the async
//! runtime.

use crate::addr::RelayAddress;
use crate::secret::{ClientToken, Secret};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// How long the browser has to come back.
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(120);
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REQUEST_HEAD: usize = 8 * 1024;
/// Longest time one request may take to arrive.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Reads wake this often to check `cancel()` and the deadline.
const READ_SLICE: Duration = Duration::from_millis(100);
const MAX_RESPONSE: u64 = 64 * 1024;

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>Star Org Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Signed in to the relay</h1><p>You can close this tab and go back to Star Org Codex.</p>";
const PAGE_BAD: &str = "<!doctype html><meta charset=utf-8><title>Star Org Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Sign-in not completed</h1><p>Nothing was signed in. Start again from the app.</p>";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("cannot listen for the sign-in on 127.0.0.1 ({0})")]
    Listen(String),
    #[error("the sign-in was not finished in time")]
    Timeout,
    #[error("sign-in cancelled")]
    Cancelled,
    /// The browser came back with an error: Discord was not allowed, or the relay does not
    /// let this account in.
    #[error("the sign-in was not allowed in the browser: try again, or ask who runs the relay")]
    Denied,
    #[error("the browser came back from a sign-in this app did not start")]
    StateMismatch,
    #[error("the browser came back without a sign-in code")]
    BadCallback,
    #[error("the sign-in parameters are not valid")]
    InvalidParams,
    #[error("no secure random numbers available")]
    Random,
    #[error("the relay refused the sign-in ({0})")]
    Rejected(String),
    #[error("the relay sign-in has expired: sign in again")]
    LoginRequired,
    #[error("the relay answered HTTP {0}")]
    Http(u16),
    #[error("the relay's answer was not understood")]
    BadResponse,
    #[error("cannot reach the relay ({0})")]
    Network(String),
    #[error("this sign-in or token belongs to another relay address: sign in to this relay")]
    WrongRelay,
}

/// base64url(sha256(verifier)), no padding: 43 characters.
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn b64url_chars(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The relay's rule for `state`: 16 to 128 characters of `A-Za-z0-9_-`.
pub fn valid_state(s: &str) -> bool {
    (16..=128).contains(&s.len()) && b64url_chars(s)
}

pub fn valid_challenge(c: &str) -> bool {
    c.len() == 43 && b64url_chars(c)
}

/// Equality that always walks the whole expected value.
pub(crate) fn ct_eq(given: &[u8], expected: &[u8]) -> bool {
    let mut diff = given.len() ^ expected.len();
    for (i, b) in expected.iter().enumerate() {
        diff |= usize::from(given.get(i).copied().unwrap_or(0) ^ b);
    }
    diff == 0
}

fn random_b64(n: usize) -> Result<String, AuthError> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|_| AuthError::Random)?;
    Ok(URL_SAFE_NO_PAD.encode(&b))
}

/// One sign-in attempt: its secrets and the URL to open in the browser.
pub struct LoginStart {
    /// [`RelayAddress::origin`] of the relay the login URL points at.
    origin: String,
    verifier: Secret,
    state: String,
    challenge: String,
    port: u16,
    url: String,
}

impl fmt::Debug for LoginStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoginStart { .. }")
    }
}

impl LoginStart {
    /// A fresh `state` and verifier (32 random bytes each, 43 characters) for a callback on
    /// `port`.
    pub fn new(relay: &RelayAddress, port: u16) -> Result<Self, AuthError> {
        Self::with(relay, port, Secret::new(random_b64(32)?), random_b64(32)?)
    }

    pub(crate) fn with(
        relay: &RelayAddress,
        port: u16,
        verifier: Secret,
        state: String,
    ) -> Result<Self, AuthError> {
        let challenge = pkce_challenge(verifier.expose_secret());
        if port < 1024 || !valid_state(&state) || !valid_challenge(&challenge) {
            return Err(AuthError::InvalidParams);
        }
        let url = format!(
            "{}/auth/login?port={port}&state={state}&challenge={challenge}",
            relay.auth_base()
        );
        Ok(Self {
            origin: relay.origin().to_string(),
            verifier,
            state,
            challenge,
            port,
            url,
        })
    }

    /// `https://<relay>/auth/login?port=&state=&challenge=`, for the system browser.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn state(&self) -> &str {
        &self.state
    }

    pub fn challenge(&self) -> &str {
        &self.challenge
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The origin of the relay this sign-in was started with; [`exchange`] goes only there.
    pub fn relay_origin(&self) -> &str {
        &self.origin
    }
}

/// The one-shot loopback listener for the browser's return.
pub struct CallbackListener {
    listener: TcpListener,
    port: u16,
}

impl fmt::Debug for CallbackListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CallbackListener {{ port: {} }}", self.port)
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
}

/// Read one request head. Gives up at `deadline` (a whole-request limit, not a per-read one)
/// or as soon as `cancel()` says so, so a client trickling bytes cannot hold the sign-in.
fn read_request(
    stream: &mut TcpStream,
    deadline: Instant,
    cancel: &dyn Fn() -> bool,
) -> Option<Request> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        if buf.len() > MAX_REQUEST_HEAD || cancel() {
            return None;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let _ = stream.set_read_timeout(Some(left.min(READ_SLICE)));
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return None,
        }
    }
    let head = std::str::from_utf8(&buf).ok()?;
    let mut parts = head.lines().next()?.split(' ');
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Some(Request {
        method,
        path: path.to_string(),
        query: query.to_string(),
    })
}

fn respond(stream: &mut TcpStream, status: &str, page: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
         Connection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = stream.flush();
}

impl CallbackListener {
    /// Listen on `127.0.0.1:0` (a free port the OS picks; never another interface).
    pub fn bind() -> Result<Self, AuthError> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|e| AuthError::Listen(e.kind().to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|e| AuthError::Listen(e.kind().to_string()))?
            .port();
        if port < 1024 {
            return Err(AuthError::Listen("no free port above 1023".into()));
        }
        listener
            .set_nonblocking(true)
            .map_err(|e| AuthError::Listen(e.kind().to_string()))?;
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Wait for the browser's return until `timeout` ([`CALLBACK_TIMEOUT`] in the app) or
    /// `cancel()`. Only `GET /cb` with our `state` ends it (with the code, or the relay's
    /// error); any other request (another path, a wrong or missing `state`, from any local
    /// process or a web page probing ports) is answered 404 / 400 and the wait goes on, so it
    /// cannot end a sign-in in progress. Connections that send nothing (browser pre-connects)
    /// are skipped. At the deadline the result is [`AuthError::StateMismatch`] if a request
    /// with a wrong `state` came, otherwise [`AuthError::Timeout`]. The listener is closed on
    /// return.
    pub fn wait(
        self,
        expected_state: &str,
        timeout: Duration,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Secret, AuthError> {
        let deadline = Instant::now() + timeout;
        let mut saw_mismatch = false;
        loop {
            if cancel() {
                return Err(AuthError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(if saw_mismatch {
                    AuthError::StateMismatch
                } else {
                    AuthError::Timeout
                });
            }
            let (mut stream, peer) = match self.listener.accept() {
                Ok(x) => x,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                }
                Err(e) => return Err(AuthError::Listen(e.kind().to_string())),
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let _ = stream.set_nonblocking(false);
            let req_deadline = deadline.min(Instant::now() + REQUEST_TIMEOUT);
            let Some(req) = read_request(&mut stream, req_deadline, cancel) else {
                continue;
            };
            if req.method != "GET" || req.path != "/cb" {
                respond(&mut stream, "404 Not Found", PAGE_BAD);
                continue;
            }
            let (mut code, mut state, mut error) = (None, None, false);
            for (k, v) in url::form_urlencoded::parse(req.query.as_bytes()) {
                match k.as_ref() {
                    "code" if code.is_none() => code = Some(v.into_owned()),
                    "state" if state.is_none() => state = Some(v.into_owned()),
                    "error" => error = true,
                    _ => {}
                }
            }
            let state_ok = state
                .as_deref()
                .is_some_and(|s| ct_eq(s.as_bytes(), expected_state.as_bytes()));
            if !state_ok {
                respond(&mut stream, "400 Bad Request", PAGE_BAD);
                saw_mismatch = true;
                continue;
            }
            if error {
                respond(&mut stream, "200 OK", PAGE_BAD);
                return Err(AuthError::Denied);
            }
            return match code.filter(|c| (1..=256).contains(&c.len())) {
                Some(c) => {
                    respond(&mut stream, "200 OK", PAGE_OK);
                    Ok(Secret::new(c))
                }
                None => {
                    respond(&mut stream, "400 Bad Request", PAGE_BAD);
                    Err(AuthError::BadCallback)
                }
            };
        }
    }
}

/// A token the relay issued, with its times (Unix seconds).
#[derive(Debug, Clone)]
pub struct TokenGrant {
    /// Bound to the issuing relay ([`ClientToken::origin`]).
    pub token: ClientToken,
    pub exp: u64,
    /// Refreshing works until then; after that a new sign-in is needed.
    pub refresh_until: u64,
    /// Discord user id.
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
struct GrantJson {
    token: String,
    #[serde(default)]
    exp: u64,
    #[serde(default)]
    refresh_until: u64,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

fn agent(relay: &RelayAddress) -> ureq::Agent {
    agent_with(relay, HTTP_TIMEOUT)
}

/// [`agent`] with its own time limit (`crate::rooms` asks with a shorter one). Never follows a
/// redirect; an HTTP error status is an answer, not an error.
pub(crate) fn agent_with(relay: &RelayAddress, limit: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(!relay.is_loopback())
        .timeout_global(Some(limit))
        .max_redirects(0)
        .user_agent(concat!("starorg-codex/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .build()
        .into()
}

/// A short, URL- and token-free description of a request error.
pub(crate) fn net_error(e: &ureq::Error) -> AuthError {
    use ureq::Error as E;
    AuthError::Network(
        match e {
            E::Timeout(_) => "timed out",
            E::HostNotFound => "host not found",
            E::ConnectionFailed => "connection failed",
            E::Io(_) => "network error",
            E::Tls(_) | E::NativeTls(_) | E::TlsRequired => "secure connection failed",
            E::RequireHttpsOnly(_) => "https required",
            E::TooManyRedirects | E::RedirectFailed => "unexpected redirect",
            _ => "request failed",
        }
        .into(),
    )
}

fn read_grant(
    mut res: ureq::http::Response<ureq::Body>,
    relay: &RelayAddress,
    unauthorized_is_login: bool,
) -> Result<TokenGrant, AuthError> {
    let status = res.status().as_u16();
    let body = res
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE)
        .read_to_string()
        .map_err(|_| AuthError::BadResponse)?;
    if status == 200 {
        let g: GrantJson = serde_json::from_str(&body).map_err(|_| AuthError::BadResponse)?;
        let token = ClientToken::parse(&g.token)
            .map(|t| ClientToken::issued(t.expose_secret().to_string(), relay))
            .map_err(|_| AuthError::BadResponse)?;
        return Ok(TokenGrant {
            token,
            exp: g.exp,
            refresh_until: g.refresh_until,
            id: g.id,
            name: g.name,
        });
    }
    let code: String = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(str::to_string))
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(32)
        .collect();
    match (status, code.as_str()) {
        (_, "login_required") => Err(AuthError::LoginRequired),
        (401, _) if unauthorized_is_login => Err(AuthError::LoginRequired),
        (400 | 401 | 403, c) if !c.is_empty() => Err(AuthError::Rejected(code)),
        _ => Err(AuthError::Http(status)),
    }
}

/// `POST /auth/exchange {"code","verifier"}`: the one-time code (valid once, for 60 s) for a
/// client token. Blocking. `relay` must be the relay `start` was made for
/// ([`AuthError::WrongRelay`] otherwise, before anything is sent).
pub fn exchange(
    relay: &RelayAddress,
    code: &Secret,
    start: &LoginStart,
) -> Result<TokenGrant, AuthError> {
    if relay.origin() != start.origin {
        return Err(AuthError::WrongRelay);
    }
    let body = serde_json::json!({
        "code": code.expose_secret(),
        "verifier": start.verifier.expose_secret(),
    })
    .to_string();
    let res = agent(relay)
        .post(format!("{}/auth/exchange", relay.auth_base()))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body.as_bytes())
        .map_err(|e| net_error(&e))?;
    read_grant(res, relay, false)
}

/// `POST /auth/refresh` with `Authorization: Bearer <token>`: a fresh client token, or
/// [`AuthError::LoginRequired`] once the relay's login max age has passed. Blocking. The
/// token goes only to the relay it is bound to ([`AuthError::WrongRelay`] otherwise, before
/// anything is sent).
pub fn refresh(relay: &RelayAddress, token: &ClientToken) -> Result<TokenGrant, AuthError> {
    if !token.is_for(relay) {
        return Err(AuthError::WrongRelay);
    }
    let res = agent(relay)
        .post(format!("{}/auth/refresh", relay.auth_base()))
        .header("Authorization", format!("Bearer {}", token.expose_secret()))
        .header("Accept", "application/json")
        .send_empty()
        .map_err(|e| net_error(&e))?;
    read_grant(res, relay, true)
}

/// `GET /healthz`: whether the relay server answers at all. The least the app can ask without
/// joining a room: the request carries no token, no room, no name and no cookie, so the relay
/// learns nothing about the player but that someone at this address asked. It says nothing
/// about a room: the protocol has no way to ask whether one is open short of a `hello`, which
/// joins it (docs/protocol.md). Any HTTP answer below 500 counts as answering (a relay behind a
/// proxy may not route this path); 5xx and network errors do not. Blocking.
pub fn answers(relay: &RelayAddress) -> Result<(), AuthError> {
    let mut res = agent(relay)
        .get(format!("{}/healthz", relay.auth_base()))
        .call()
        .map_err(|e| net_error(&e))?;
    let status = res.status().as_u16();
    // Read (and drop) a little of the body so the connection ends cleanly.
    let _ = res.body_mut().with_config().limit(1024).read_to_string();
    if status >= 500 {
        return Err(AuthError::Http(status));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::tests::fake_token;

    #[test]
    fn answers_asks_healthz_and_sends_nothing_about_the_player() {
        let (port, req) = mock_once("200 OK", "ok");
        answers(&relay(port)).unwrap();
        let req = req.recv().unwrap();
        assert!(req.starts_with("GET /healthz HTTP/1.1"), "{req}");
        let lower = req.to_ascii_lowercase();
        for never in ["authorization", "cookie", "room", "token", "bearer"] {
            assert!(!lower.contains(never), "{never} in {req}");
        }
        // Not routed (404) is still an answer; a server error is not.
        let (port, _) = mock_once("404 Not Found", "");
        assert!(answers(&relay(port)).is_ok());
        let (port, _) = mock_once("503 Service Unavailable", "");
        assert_eq!(answers(&relay(port)).unwrap_err(), AuthError::Http(503));
        // Nothing listening.
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(matches!(
            answers(&relay(free)).unwrap_err(),
            AuthError::Network(_)
        ));
    }
    use std::sync::mpsc;

    fn relay(port: u16) -> RelayAddress {
        RelayAddress::parse_setting(&format!("http://127.0.0.1:{port}")).unwrap()
    }

    #[test]
    fn pkce_rfc7636_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn login_url_and_rules() {
        let r = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let s = LoginStart::new(&r, 49152).unwrap();
        assert!(valid_state(s.state()) && s.state().len() == 43);
        assert!(valid_challenge(s.challenge()));
        assert_eq!(s.challenge(), pkce_challenge(s.verifier.expose_secret()));
        assert_eq!(
            s.url(),
            format!(
                "https://relay.example.org/auth/login?port=49152&state={}&challenge={}",
                s.state(),
                s.challenge()
            )
        );
        assert!(!s.url().contains(s.verifier.expose_secret()));
        assert_eq!(format!("{s:?}"), "LoginStart { .. }");
        let t = LoginStart::new(&r, 49152).unwrap();
        assert_ne!(s.state(), t.state());
        assert_ne!(s.verifier, t.verifier);

        let v = || Secret::new("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(
            LoginStart::with(&r, 1023, v(), "a".repeat(16)).unwrap_err(),
            AuthError::InvalidParams
        );
        assert!(LoginStart::with(&r, 1024, v(), "a".repeat(16)).is_ok());
        for bad in [
            "a".repeat(15),
            "a".repeat(129),
            format!("{}!", "a".repeat(20)),
        ] {
            assert_eq!(
                LoginStart::with(&r, 2000, v(), bad).unwrap_err(),
                AuthError::InvalidParams
            );
        }
        assert!(LoginStart::with(&r, 2000, v(), "aA0_-".repeat(25)).is_ok());
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abd", b"abc"));
        assert!(!ct_eq(b"abcd", b"abc"));
        assert!(!ct_eq(b"ab", b"abc"));
        assert!(!ct_eq(b"", b"abc"));
    }

    const STATE: &str = "expected-state-0123456789";

    fn send(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    fn get(port: u16, target: &str) -> String {
        send(
            port,
            &format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
        )
    }

    fn callback(targets: Vec<String>) -> (Result<Secret, AuthError>, Vec<String>) {
        callback_within(targets, Duration::from_secs(10))
    }

    fn callback_within(
        targets: Vec<String>,
        timeout: Duration,
    ) -> (Result<Secret, AuthError>, Vec<String>) {
        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        assert!(port >= 1024);
        assert!(l.listener.local_addr().unwrap().ip().is_loopback());
        let t = std::thread::spawn(move || {
            // A browser pre-connect that sends nothing is skipped.
            drop(TcpStream::connect(("127.0.0.1", port)).unwrap());
            targets
                .into_iter()
                .map(|x| get(port, &x))
                .collect::<Vec<_>>()
        });
        let r = l.wait(STATE, timeout, &|| false);
        (r, t.join().unwrap())
    }

    #[test]
    fn callback_returns_the_code() {
        let (r, answers) = callback(vec![format!("/cb?code=one-time-code&state={STATE}")]);
        assert_eq!(r.unwrap().expose_secret(), "one-time-code");
        assert!(answers[0].starts_with("HTTP/1.1 200 OK"), "{}", answers[0]);
        assert!(answers[0].contains("Signed in to the relay"));
        assert!(answers[0].contains("Connection: close"));
    }

    #[test]
    fn callback_state_mismatch_is_refused() {
        let short = Duration::from_millis(800);
        let (r, answers) = callback_within(
            vec!["/cb?code=one-time-code&state=someone-elses-state-xx".into()],
            short,
        );
        assert_eq!(r.unwrap_err(), AuthError::StateMismatch);
        assert!(answers[0].starts_with("HTTP/1.1 400"));
        let (r, _) = callback_within(vec!["/cb?code=one-time-code".into()], short);
        assert_eq!(r.unwrap_err(), AuthError::StateMismatch);
        // Same prefix, one character longer.
        let (r, _) = callback_within(vec![format!("/cb?code=x&state={STATE}0")], short);
        assert_eq!(r.unwrap_err(), AuthError::StateMismatch);
    }

    #[test]
    fn stray_requests_do_not_end_the_sign_in() {
        // Another path, a POST, a wrong and a missing state: each answered, none ends the
        // wait; the real callback after them still signs in.
        let (r, answers) = callback(vec![
            "/favicon.ico".into(),
            "/".into(),
            "/cb?code=stolen&state=someone-elses-state-xx".into(),
            "/cb?code=stolen".into(),
            format!("/cb?code=one-time-code&state={STATE}"),
        ]);
        assert_eq!(r.unwrap().expose_secret(), "one-time-code");
        assert!(answers[0].starts_with("HTTP/1.1 404"), "{}", answers[0]);
        assert!(answers[1].starts_with("HTTP/1.1 404"));
        assert!(answers[2].starts_with("HTTP/1.1 400"));
        assert!(answers[3].starts_with("HTTP/1.1 400"));
        assert!(answers[4].starts_with("HTTP/1.1 200 OK"));

        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        let t = std::thread::spawn(move || {
            let post = send(
                port,
                &format!("POST /cb?code=x&state={STATE} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            );
            (post, get(port, &format!("/cb?code=c&state={STATE}")))
        });
        let r = l.wait(STATE, Duration::from_secs(10), &|| false);
        let (post, ok) = t.join().unwrap();
        assert_eq!(r.unwrap().expose_secret(), "c");
        assert!(post.starts_with("HTTP/1.1 404") && ok.starts_with("HTTP/1.1 200"));
        // Closed after the one sign-in.
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    #[test]
    fn a_trickling_client_cannot_hold_the_wait() {
        // One byte, then silence: the wait still ends at its own timeout ...
        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"G").unwrap();
        let t0 = Instant::now();
        let r = l.wait(STATE, Duration::from_millis(400), &|| false);
        assert_eq!(r.unwrap_err(), AuthError::Timeout);
        assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
        drop(s);

        // ... and at cancel().
        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET /cb").unwrap();
        let t0 = Instant::now();
        let cancel_at = t0 + Duration::from_millis(300);
        let r = l.wait(STATE, Duration::from_secs(60), &|| {
            Instant::now() >= cancel_at
        });
        assert_eq!(r.unwrap_err(), AuthError::Cancelled);
        assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
        drop(s);
    }

    #[test]
    fn callback_ends_on_our_state_only() {
        let (r, _) = callback(vec![format!("/cb?state={STATE}")]);
        assert_eq!(r.unwrap_err(), AuthError::BadCallback);
        let (r, _) = callback(vec![format!("/cb?error=access_denied&state={STATE}")]);
        assert_eq!(r.unwrap_err(), AuthError::Denied);
    }

    #[test]
    fn callback_timeout_and_cancel() {
        let l = CallbackListener::bind().unwrap();
        let r = l.wait(STATE, Duration::from_millis(100), &|| false);
        assert_eq!(r.unwrap_err(), AuthError::Timeout);
        let l = CallbackListener::bind().unwrap();
        let r = l.wait(STATE, Duration::from_secs(10), &|| true);
        assert_eq!(r.unwrap_err(), AuthError::Cancelled);
    }

    /// One HTTP exchange with a canned answer; hands back the raw request.
    fn mock_once(status: &str, body: &str) -> (u16, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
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
            s.write_all(answer.as_bytes()).unwrap();
            tx.send(String::from_utf8_lossy(&buf).to_string()).unwrap();
        });
        (port, rx)
    }

    #[test]
    fn exchange_sends_code_and_verifier() {
        let issued = fake_token("client", 2_000_000_000);
        let (port, req) = mock_once(
            "200 OK",
            &format!(
                r#"{{"token":"{issued}","exp":2000000000,"refresh_until":2100000000,"id":"100000000000000001","name":"Test Pilot"}}"#
            ),
        );
        let r = relay(port);
        let start = LoginStart::new(&r, 50000).unwrap();
        assert_eq!(start.relay_origin(), r.origin());
        let g = exchange(&r, &Secret::new("one-time-code"), &start).unwrap();
        assert_eq!(g.token.expose_secret(), issued);
        // The grant is bound to the relay that issued it.
        assert!(g.token.is_for(&r));
        assert!(!g.token.is_for(&relay(port.wrapping_add(1).max(1024))));
        assert_eq!((g.exp, g.refresh_until), (2_000_000_000, 2_100_000_000));
        assert_eq!(g.name, "Test Pilot");
        assert!(!format!("{g:?}").contains(&issued[..30]));
        let req = req.recv().unwrap();
        assert!(req.starts_with("POST /auth/exchange HTTP/1.1"), "{req}");
        let body: serde_json::Value =
            serde_json::from_str(req.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["code"], "one-time-code");
        assert_eq!(body["verifier"], start.verifier.expose_secret());
    }

    #[test]
    fn exchange_errors() {
        let (port, _) = mock_once("401 Unauthorized", r#"{"error":"bad_verifier"}"#);
        let r = relay(port);
        let start = LoginStart::new(&r, 50000).unwrap();
        assert_eq!(
            exchange(&r, &Secret::new("c"), &start).unwrap_err(),
            AuthError::Rejected("bad_verifier".into())
        );
        let (port, _) = mock_once("502 Bad Gateway", "oops");
        let start = LoginStart::new(&relay(port), 50000).unwrap();
        assert_eq!(
            exchange(&relay(port), &Secret::new("c"), &start).unwrap_err(),
            AuthError::Http(502)
        );
        let (port, _) = mock_once("200 OK", r#"{"token":"not-a-token"}"#);
        let start = LoginStart::new(&relay(port), 50000).unwrap();
        assert_eq!(
            exchange(&relay(port), &Secret::new("c"), &start).unwrap_err(),
            AuthError::BadResponse
        );
        // Nothing listening.
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let start = LoginStart::new(&relay(free), 50000).unwrap();
        assert!(matches!(
            exchange(&relay(free), &Secret::new("c"), &start).unwrap_err(),
            AuthError::Network(_)
        ));
    }

    /// A listener that records whether anything connected (it must not).
    fn tripwire() -> (u16, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let hit = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let h = hit.clone();
        std::thread::spawn(move || {
            if l.accept().is_ok() {
                h.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        });
        (port, hit)
    }

    #[test]
    fn credentials_go_only_to_their_relay() {
        let a = RelayAddress::parse_setting("wss://a.example.org").unwrap();
        let (port_b, hit) = tripwire();
        let b = relay(port_b);

        // A sign-in started for A is not exchanged at B.
        let start = LoginStart::new(&a, 50000).unwrap();
        assert_eq!(
            exchange(&b, &Secret::new("one-time-code"), &start).unwrap_err(),
            AuthError::WrongRelay
        );
        // A token of A, or an unbound one, is not refreshed at B.
        let raw = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        assert_eq!(
            refresh(&b, &raw.clone().for_relay(&a)).unwrap_err(),
            AuthError::WrongRelay
        );
        assert_eq!(refresh(&b, &raw).unwrap_err(), AuthError::WrongRelay);
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            !hit.load(std::sync::atomic::Ordering::SeqCst),
            "B was contacted"
        );
    }

    #[test]
    fn refresh_uses_bearer_and_maps_login_required() {
        let new = fake_token("client", 2_000_000_000);
        let (port, req) = mock_once(
            "200 OK",
            &format!(
                r#"{{"token":"{new}","exp":2000000000,"refresh_until":2100000000,"id":"1","name":"n"}}"#
            ),
        );
        let old = ClientToken::parse(&fake_token("client", 1_900_000_000))
            .unwrap()
            .for_relay(&relay(port));
        let g = refresh(&relay(port), &old).unwrap();
        assert_eq!(g.token.expose_secret(), new);
        assert!(g.token.is_for(&relay(port)));
        let req = req.recv().unwrap();
        assert!(req.starts_with("POST /auth/refresh HTTP/1.1"), "{req}");
        assert!(
            req.contains(&format!("authorization: Bearer {}", old.expose_secret()))
                || req.contains(&format!("Authorization: Bearer {}", old.expose_secret()))
        );

        let (port, _) = mock_once("401 Unauthorized", r#"{"error":"login_required"}"#);
        let e = refresh(&relay(port), &old.clone().for_relay(&relay(port))).unwrap_err();
        assert_eq!(e, AuthError::LoginRequired);
        let (port, _) = mock_once("401 Unauthorized", r#"{"error":"bad_token"}"#);
        let e2 = refresh(&relay(port), &old.clone().for_relay(&relay(port))).unwrap_err();
        assert_eq!(e2, AuthError::LoginRequired);
        for e in [e, e2] {
            assert!(!e.to_string().contains(&old.expose_secret()[..30]));
            assert!(!format!("{e:?}").contains(&old.expose_secret()[..30]));
        }
    }

    #[test]
    fn https_only_for_non_loopback() {
        // A non-loopback relay is always https (RelayAddress), and the agent refuses http.
        let r = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        assert!(r.auth_base().starts_with("https://"));
    }
}
