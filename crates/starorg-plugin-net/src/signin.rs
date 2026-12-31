//! The host's half of a sign-in (spec section 9, "Sign-in"; copied from
//! `starorg-relay/src/signin.rs` and reshaped), at a relay or, for a plugin that names its host,
//! where its manifest says ([`SignInTarget`], spec 22.15.8):
//!
//! 1. [`CallbackListener::bind`] listens on `127.0.0.1:<free port>`;
//! 2. [`SignInStart::new`] takes the plugin's PKCE challenge (exactly 43 base64url characters,
//!    checked here), makes a random `state` and builds `<login>?port=&state=&challenge=`
//!    for the app to open in the system browser (not done here);
//! 3. [`CallbackListener::wait_for`] takes the one `GET <callback>?code=&state=`, checks `state` in
//!    constant time, checks the code's grammar (1 to 512 characters of `A-Za-z0-9-._~`), answers
//!    a fixed page and closes;
//! 4. [`SignInStart::into_pending`] keeps the code for the one exchange
//!    ([`crate::http::Post::Exchange`], [`crate::NamedService::begin_exchange`]). The plugin never sees the code or the state.

use crate::named::{NamedHost, is_granted};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use starorg_share::{RelayAddress, Secret};
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// How long the browser has to come back.
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(120);
/// A PKCE challenge: exactly this many base64url characters.
pub const CHALLENGE_LEN: usize = 43;
/// A PKCE verifier: 43 to 128 characters of `A-Za-z0-9-._~`.
pub const VERIFIER_MIN: usize = 43;
pub const VERIFIER_MAX: usize = 128;
/// The callback's code: 1 to this many characters of `A-Za-z0-9-._~` (section 4, (p)).
pub const CODE_MAX: usize = 512;
/// The longest path of a callback, with its `/`.
pub const CALLBACK_MAX: usize = 64;
const MAX_REQUEST_HEAD: usize = 8 * 1024;
/// Longest time one request may take to arrive.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Reads wake this often to check `cancel()` and the deadline.
const READ_SLICE: Duration = Duration::from_millis(100);

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>Star Org Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Signed in to the relay</h1><p>You can close this tab and go back to Star Org Codex.</p>";
const PAGE_OK_NAMED: &str = "<!doctype html><meta charset=utf-8><title>Star Org Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Sign-in received</h1><p>You can close this tab and go back to Star Org Codex.</p>";
const PAGE_BAD: &str = "<!doctype html><meta charset=utf-8><title>Star Org Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Sign-in not completed</h1><p>Nothing was signed in. Start again from the app.</p>";

/// The browser half of a sign-in that failed: the host's codes of section 4's sign-in error
/// list (`AuthError` in `starorg-relay`). The exchange and renewal half is the plugin's.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignInError {
    #[error("cannot listen for the sign-in on 127.0.0.1 ({0})")]
    Listen(String),
    #[error("the sign-in was not finished in time")]
    Timeout,
    #[error("sign-in cancelled")]
    Cancelled,
    /// The browser came back with an error.
    #[error("the sign-in was not allowed in the browser: try again, or ask who runs the relay")]
    Denied,
    #[error("the browser came back from a sign-in this app did not start")]
    StateMismatch,
    /// Without a code, or with one outside its grammar.
    #[error("the browser came back without a valid sign-in code")]
    BadCallback,
    #[error("no secure random numbers available")]
    Random,
    /// A challenge outside its grammar, or a port below 1024: no URL, no browser.
    #[error("the sign-in parameters are not valid")]
    InvalidParams,
}

impl SignInError {
    /// The code of section 4's sign-in error list.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Listen(_) => "listen",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Denied => "denied",
            Self::StateMismatch => "state_mismatch",
            Self::BadCallback => "bad_callback",
            Self::Random => "random",
            Self::InvalidParams => "invalid_params",
        }
    }
}

fn b64url_chars(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// RFC 7636 "unreserved": `A-Za-z0-9-._~`.
fn unreserved(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// base64url(sha256(verifier)), no padding: 43 characters.
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The relay's rule for `state`: 16 to 128 characters of `A-Za-z0-9_-`.
pub fn valid_state(s: &str) -> bool {
    (16..=128).contains(&s.len()) && b64url_chars(s)
}

/// A PKCE challenge: exactly 43 base64url characters.
pub fn valid_challenge(c: &str) -> bool {
    c.len() == CHALLENGE_LEN && b64url_chars(c)
}

/// A PKCE verifier: 43 to 128 characters of `A-Za-z0-9-._~`.
pub fn valid_verifier(v: &str) -> bool {
    (VERIFIER_MIN..=VERIFIER_MAX).contains(&v.len()) && unreserved(v)
}

/// The callback's code: 1 to 512 characters of `A-Za-z0-9-._~`.
pub fn valid_code(c: &str) -> bool {
    (1..=CODE_MAX).contains(&c.len()) && unreserved(c)
}

/// Equality that always walks the whole expected value.
pub(crate) fn ct_eq(given: &[u8], expected: &[u8]) -> bool {
    let mut diff = given.len() ^ expected.len();
    for (i, b) in expected.iter().enumerate() {
        diff |= usize::from(given.get(i).copied().unwrap_or(0) ^ b);
    }
    diff == 0
}

fn random_b64(n: usize) -> Result<String, SignInError> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|_| SignInError::Random)?;
    Ok(URL_SAFE_NO_PAD.encode(&b))
}

/// Where the relay's browser sign-in comes back to.
const RELAY_CALLBACK: &str = "/cb";

/// Where a sign-in goes, and how the browser comes back.
#[derive(Clone, PartialEq, Eq)]
pub struct SignInTarget {
    /// The exchange goes only here.
    origin: String,
    /// The page to open, without a query.
    login: String,
    /// The path on this PC.
    callback: String,
    page: &'static str,
}

impl fmt::Debug for SignInTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignInTarget { .. }")
    }
}

/// The relay's own fixed paths.
impl From<&RelayAddress> for SignInTarget {
    fn from(relay: &RelayAddress) -> Self {
        Self {
            origin: relay.origin().to_string(),
            login: format!("{}/auth/login", relay.auth_base()),
            callback: RELAY_CALLBACK.into(),
            page: PAGE_OK,
        }
    }
}

impl SignInTarget {
    /// HTTPS on a named host: only one of `granted`, under its path. `None`: it is not.
    pub fn named(host: &str, login: &str, callback: &str, granted: &[NamedHost]) -> Option<Self> {
        let ok = is_granted(granted, host, login)
            && !login.contains('?')
            && callback.starts_with('/')
            && callback.len() <= CALLBACK_MAX
            && callback
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#'));
        ok.then(|| Self {
            origin: named_origin(host),
            login: format!("{}{login}", named_origin(host)),
            callback: callback.into(),
            page: PAGE_OK_NAMED,
        })
    }
}

/// What a sign-in at a named host is bound to.
pub(crate) fn named_origin(host: &str) -> String {
    format!("https://{host}")
}

/// One sign-in: the host's `state`, the plugin's challenge and the URL for the browser.
pub struct SignInStart {
    /// [`RelayAddress::origin`] of the relay the URL points at.
    origin: String,
    state: String,
    challenge: String,
    port: u16,
    url: String,
    callback: String,
    page: &'static str,
}

impl fmt::Debug for SignInStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignInStart { .. }")
    }
}

impl SignInStart {
    /// A fresh `state` (32 random bytes, 43 characters) for the plugin's `challenge` and a
    /// callback on `port`. A challenge outside its grammar is refused: no URL is built.
    pub fn new(
        target: impl Into<SignInTarget>,
        port: u16,
        challenge: &str,
    ) -> Result<Self, SignInError> {
        Self::with(target, port, challenge, random_b64(32)?)
    }

    pub(crate) fn with(
        target: impl Into<SignInTarget>,
        port: u16,
        challenge: &str,
        state: String,
    ) -> Result<Self, SignInError> {
        if port < 1024 || !valid_state(&state) || !valid_challenge(challenge) {
            return Err(SignInError::InvalidParams);
        }
        let SignInTarget {
            origin,
            login,
            callback,
            page,
        } = target.into();
        let url = format!("{login}?port={port}&state={state}&challenge={challenge}");
        Ok(Self {
            origin,
            callback,
            page,
            state,
            challenge: challenge.to_string(),
            port,
            url,
        })
    }

    /// `<login>?port=&state=&challenge=`, for the system browser.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// For [`CallbackListener::wait`].
    pub fn state(&self) -> &str {
        &self.state
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The origin this sign-in was started with; the exchange goes only there.
    pub fn relay_origin(&self) -> &str {
        &self.origin
    }

    /// The code the browser brought back, kept for the one exchange.
    pub fn into_pending(self, code: Secret) -> PendingExchange {
        PendingExchange {
            origin: self.origin,
            challenge: self.challenge,
            code,
        }
    }
}

/// A sign-in that waits for its one exchange. Taken by value by
/// [`crate::http::PostService::post`] and [`crate::NamedService::begin_exchange`], so a second exchange cannot be asked for.
pub struct PendingExchange {
    pub(crate) origin: String,
    pub(crate) challenge: String,
    pub(crate) code: Secret,
}

impl fmt::Debug for PendingExchange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PendingExchange { .. }")
    }
}

impl PendingExchange {
    /// The code, if this sign-in is `origin`'s and `verifier` is the one its challenge was made
    /// of. Either way the sign-in is used up.
    pub(crate) fn open(self, origin: &str, verifier: &str) -> Option<Secret> {
        let ok = self.origin == origin
            && valid_verifier(verifier)
            && ct_eq(
                pkce_challenge(verifier).as_bytes(),
                self.challenge.as_bytes(),
            );
        ok.then_some(self.code)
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
            Ok(n) => buf.extend_from_slice(chunk.get(..n)?),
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
    pub fn bind() -> Result<Self, SignInError> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|e| SignInError::Listen(e.kind().to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|e| SignInError::Listen(e.kind().to_string()))?
            .port();
        if port < 1024 {
            return Err(SignInError::Listen("no free port above 1023".into()));
        }
        listener
            .set_nonblocking(true)
            .map_err(|e| SignInError::Listen(e.kind().to_string()))?;
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Wait for the browser's return until `timeout` ([`CALLBACK_TIMEOUT`] in the app) or
    /// `cancel()`. Only `GET` of the callback's path (the relay's `/cb`) with our `state` ends it (with the code, or the relay's
    /// error); any other request (another path, a wrong or missing `state`, from any local
    /// process or a web page probing ports) is answered 404 / 400 and the wait goes on, so it
    /// cannot end a sign-in in progress. Connections that send nothing (browser pre-connects)
    /// are skipped. At the deadline the result is [`SignInError::StateMismatch`] if a request
    /// with a wrong `state` came, otherwise [`SignInError::Timeout`]. A code outside its
    /// grammar ends it with [`SignInError::BadCallback`]. The listener is closed on return.
    pub fn wait(
        self,
        expected_state: &str,
        timeout: Duration,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Secret, SignInError> {
        self.wait_at(RELAY_CALLBACK, PAGE_OK, expected_state, timeout, cancel)
    }

    /// [`Self::wait`] for the state and the path of `start`.
    pub fn wait_for(
        self,
        start: &SignInStart,
        timeout: Duration,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Secret, SignInError> {
        self.wait_at(&start.callback, start.page, &start.state, timeout, cancel)
    }

    fn wait_at(
        self,
        callback: &str,
        page: &str,
        expected_state: &str,
        timeout: Duration,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Secret, SignInError> {
        let deadline = Instant::now() + timeout;
        let mut saw_mismatch = false;
        loop {
            if cancel() {
                return Err(SignInError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(if saw_mismatch {
                    SignInError::StateMismatch
                } else {
                    SignInError::Timeout
                });
            }
            let (mut stream, peer) = match self.listener.accept() {
                Ok(x) => x,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                }
                Err(e) => return Err(SignInError::Listen(e.kind().to_string())),
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let _ = stream.set_nonblocking(false);
            let req_deadline = deadline.min(Instant::now() + REQUEST_TIMEOUT);
            let Some(req) = read_request(&mut stream, req_deadline, cancel) else {
                continue;
            };
            if req.method != "GET" || req.path != callback {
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
                return Err(SignInError::Denied);
            }
            return match code.filter(|c| valid_code(c)) {
                Some(c) => {
                    respond(&mut stream, "200 OK", page);
                    Ok(Secret::new(c))
                }
                None => {
                    respond(&mut stream, "400 Bad Request", PAGE_BAD);
                    Err(SignInError::BadCallback)
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    #[test]
    fn pkce_rfc7636_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            CHALLENGE
        );
    }

    #[test]
    fn login_url_and_rules() {
        let r = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let s = SignInStart::new(&r, 49152, CHALLENGE).unwrap();
        assert!(valid_state(s.state()) && s.state().len() == 43);
        assert_eq!(
            s.url(),
            format!(
                "https://relay.example.org/auth/login?port=49152&state={}&challenge={CHALLENGE}",
                s.state()
            )
        );
        assert_eq!(format!("{s:?}"), "SignInStart { .. }");
        assert_eq!(s.relay_origin(), "https://relay.example.org");
        let t = SignInStart::new(&r, 49152, CHALLENGE).unwrap();
        assert_ne!(s.state(), t.state());

        assert_eq!(
            SignInStart::with(&r, 1023, CHALLENGE, "a".repeat(16)).unwrap_err(),
            SignInError::InvalidParams
        );
        assert!(SignInStart::with(&r, 1024, CHALLENGE, "a".repeat(16)).is_ok());
        for bad in [
            "a".repeat(15),
            "a".repeat(129),
            format!("{}!", "a".repeat(20)),
        ] {
            assert_eq!(
                SignInStart::with(&r, 2000, CHALLENGE, bad).unwrap_err(),
                SignInError::InvalidParams
            );
        }
        assert!(SignInStart::with(&r, 2000, CHALLENGE, "aA0_-".repeat(25)).is_ok());
        let p = s.into_pending(Secret::new("one-time-code"));
        assert_eq!(format!("{p:?}"), "PendingExchange { .. }");
    }

    /// Spec section 16, `challenge_and_code_grammar` (the host's half): a challenge of 42 or
    /// 44 characters, or with `&`, `%`, `=` or a line break, builds no URL (so no browser
    /// opens); a code outside its grammar ends the callback with `bad_callback`.
    #[test]
    fn challenge_and_code_grammar() {
        let r = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let mut bad = vec![
            CHALLENGE[..42].to_string(),
            format!("{CHALLENGE}A"),
            String::new(),
        ];
        for c in ['&', '%', '\n', '\r', '=', '+', '/', '.', '~', ' ', '#', '?'] {
            bad.push(format!("{}{c}", &CHALLENGE[..42]));
        }
        bad.push(format!("{}é", &CHALLENGE[..41]));
        for c in &bad {
            assert_eq!(
                SignInStart::new(&r, 49152, c).unwrap_err(),
                SignInError::InvalidParams,
                "{c:?}"
            );
        }
        assert!(valid_challenge(CHALLENGE));

        assert!(valid_code("a") && valid_code(&"Az09-._~".repeat(64)));
        for c in [
            String::new(),
            "a".repeat(513),
            "a&b".into(),
            "a%26b".into(),
            "a b".into(),
            "a\nb".into(),
            "a+b".into(),
            "a/b".into(),
            "é".into(),
        ] {
            assert!(!valid_code(&c), "{c:?}");
        }
        // Through the listener: a decoded code with `&` or a line break, or one too long.
        for code in ["a%26b", "a%0Ab", &"a".repeat(513)] {
            let (r, answers) = callback(vec![format!("/cb?code={code}&state={STATE}")]);
            assert_eq!(r.unwrap_err(), SignInError::BadCallback, "{code}");
            assert!(answers[0].starts_with("HTTP/1.1 400"));
        }
        let (r, _) = callback(vec![format!(
            "/cb?code={}&state={STATE}",
            "Az09-._~".repeat(64)
        )]);
        assert_eq!(r.unwrap().expose_secret().len(), 512);
    }

    #[test]
    fn verifier_grammar() {
        assert!(valid_verifier(&"a".repeat(43)) && valid_verifier(&"~".repeat(128)));
        for v in [
            "a".repeat(42),
            "a".repeat(129),
            format!("{}&", "a".repeat(43)),
        ] {
            assert!(!valid_verifier(&v));
        }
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

    fn callback(targets: Vec<String>) -> (Result<Secret, SignInError>, Vec<String>) {
        callback_within(targets, Duration::from_secs(10))
    }

    fn callback_within(
        targets: Vec<String>,
        timeout: Duration,
    ) -> (Result<Secret, SignInError>, Vec<String>) {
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
        assert_eq!(r.unwrap_err(), SignInError::StateMismatch);
        assert!(answers[0].starts_with("HTTP/1.1 400"));
        let (r, _) = callback_within(vec!["/cb?code=one-time-code".into()], short);
        assert_eq!(r.unwrap_err(), SignInError::StateMismatch);
        // Same prefix, one character longer.
        let (r, _) = callback_within(vec![format!("/cb?code=x&state={STATE}0")], short);
        assert_eq!(r.unwrap_err(), SignInError::StateMismatch);
    }

    #[test]
    fn stray_requests_do_not_end_the_sign_in() {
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
        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"G").unwrap();
        let t0 = Instant::now();
        let r = l.wait(STATE, Duration::from_millis(400), &|| false);
        assert_eq!(r.unwrap_err(), SignInError::Timeout);
        assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
        drop(s);

        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET /cb").unwrap();
        let t0 = Instant::now();
        let cancel_at = t0 + Duration::from_millis(300);
        let r = l.wait(STATE, Duration::from_secs(60), &|| {
            Instant::now() >= cancel_at
        });
        assert_eq!(r.unwrap_err(), SignInError::Cancelled);
        assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
        drop(s);
    }

    #[test]
    fn callback_ends_on_our_state_only() {
        let (r, _) = callback(vec![format!("/cb?state={STATE}")]);
        assert_eq!(r.unwrap_err(), SignInError::BadCallback);
        let (r, _) = callback(vec![format!("/cb?error=access_denied&state={STATE}")]);
        assert_eq!(r.unwrap_err(), SignInError::Denied);
    }

    #[test]
    fn callback_timeout_and_cancel() {
        let l = CallbackListener::bind().unwrap();
        let r = l.wait(STATE, Duration::from_millis(100), &|| false);
        assert_eq!(r.unwrap_err(), SignInError::Timeout);
        let l = CallbackListener::bind().unwrap();
        let r = l.wait(STATE, Duration::from_secs(10), &|| true);
        assert_eq!(r.unwrap_err(), SignInError::Cancelled);
    }

    fn named(login: &str, callback: &str) -> Option<SignInTarget> {
        let granted = [NamedHost {
            host: "api.example.org".into(),
            prefix: Some("/in/abc/".into()),
        }];
        SignInTarget::named("api.example.org", login, callback, &granted)
    }

    #[test]
    fn a_named_host_signs_in_where_it_is_granted() {
        let at = named("/in/abc/login", "/api/demo/callback").unwrap();
        assert!(!format!("{at:?}").contains("example"));
        let s = SignInStart::new(at, 49152, CHALLENGE).unwrap();
        assert_eq!(
            s.url(),
            format!(
                "https://api.example.org/in/abc/login?port=49152&state={}&challenge={CHALLENGE}",
                s.state()
            )
        );
        for (login, callback) in [
            ("/login", "/cb"),
            ("/in/abc/../login", "/cb"),
            ("/in/abc/login?x=1", "/cb"),
            ("@other.example.org/", "/cb"),
            ("/in/abc/login", "cb"),
            ("/in/abc/login", "/cb?x"),
            ("/in/abc/login", "/a b"),
            ("/in/abc/login", ""),
        ] {
            assert!(named(login, callback).is_none(), "{login} {callback}");
        }
        assert!(SignInTarget::named("other.example.org", "/in/abc/login", "/cb", &[]).is_none());
        // The relay keeps its own paths.
        let r = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let relay = SignInTarget::from(&r);
        assert_eq!(relay.callback, "/cb");
        assert_eq!(relay.login, "https://relay.example.org/auth/login");
    }

    #[test]
    fn callback_takes_only_the_declared_path_and_state() {
        let start = SignInStart::with(
            named("/in/abc/login", "/api/demo/callback").unwrap(),
            2000,
            CHALLENGE,
            STATE.into(),
        )
        .unwrap();
        let l = CallbackListener::bind().unwrap();
        let port = l.port();
        let t = std::thread::spawn(move || {
            [
                format!("/cb?code=stolen&state={STATE}"),
                format!("/api/demo/callback/?code=stolen&state={STATE}"),
                format!("/api/demo?code=stolen&state={STATE}"),
                format!("/API/demo/callback?code=stolen&state={STATE}"),
                "/api/demo/callback?code=stolen&state=someone-elses-state-xx".into(),
                "/api/demo/callback?code=stolen".into(),
                format!("/api/demo/callback?code=one-time-code&state={STATE}"),
            ]
            .map(|x| get(port, &x))
        });
        let code = l.wait_for(&start, Duration::from_secs(10), &|| false);
        assert_eq!(code.unwrap().expose_secret(), "one-time-code");
        let answers = t.join().unwrap();
        for (a, want) in answers.iter().zip([404, 404, 404, 404, 400, 400, 200]) {
            assert!(a.starts_with(&format!("HTTP/1.1 {want}")), "{a}");
        }
        assert!(answers[6].contains("Sign-in received") && !answers[6].contains("one-time-code"));
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }
}
