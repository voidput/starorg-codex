//! The streamable-HTTP transport (MCP 2025-06-18), for the app: loopback only, bearer token.
//!
//! A small `std::net` HTTP/1.1 server, no HTTP crate. One endpoint, `/mcp`:
//!
//! - `POST` a JSON-RPC message; the answer comes back as one `application/json` body (this
//!   server never streams, so no SSE), or `202 Accepted` for a notification.
//! - `GET` is `405` (no server-initiated stream); `DELETE` ends the session.
//!
//! Every request needs `Authorization: Bearer <token>` (`401` otherwise). The socket is bound
//! to `127.0.0.1` only, a browser `Origin` other than localhost is refused (`403`, against
//! DNS rebinding), bodies are capped at 1 MiB, and each connection is closed after its
//! answer. A request must arrive whole within [`REQUEST_DEADLINE`] of its connection, and the
//! body is read only after the origin and token checks, so a caller without the token holds a
//! connection for seconds and at most 16 KiB of headers. Those refused requests are only
//! counted ([`HttpServer::refused`]), not passed to the request log one by one.
//! At most [`MAX_CONNECTIONS`] are answered at once; one more waits for a slot (an assistant
//! asks many questions in one go), and only some seconds after [`REQUEST_DEADLINE`] is it told
//! `503`.
//! `design_draft_wait` holds its connection until something happened: at most
//! [`crate::protocol::MAX_WAITS`] of them, and never all connections. It ends when the client
//! cancels it, closes the connection or ends its session, and when the server stops.
//! [`HttpServer::stop`] (or dropping it) stops accepting and joins the thread.

use crate::protocol::{Handled, PROTOCOL_VERSIONS, Server};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const PATH: &str = "/mcp";
const MAX_BODY: usize = 1 << 20;
const MAX_HEAD: usize = 16 << 10;
/// Connections answered at once by default; more wait, then get `503`. Enough for the app's own
/// clients; a server shared by many (a gateway) raises it with [`HttpServer::start_limited`].
pub const MAX_CONNECTIONS: usize = 8;
/// How long one request may take to arrive, head and body, from its connection.
pub const REQUEST_DEADLINE: Duration = Duration::from_secs(10);

/// One HTTP request with the right token that the server answered, for the app's request log.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestLog {
    pub status: u16,
    /// JSON-RPC method, when the body had one.
    pub method: Option<String>,
    pub tool: Option<String>,
    pub ok: bool,
    pub millis: u64,
}

pub type OnRequest = Arc<dyn Fn(RequestLog) + Send + Sync>;

/// A random 256-bit token, hex.
pub fn new_token() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| format!("no randomness for the token: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Equal without leaking where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub struct HttpServer {
    addr: SocketAddr,
    token: String,
    stop: Arc<AtomicBool>,
    refused: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    server: Server,
    token: String,
    sessions: Mutex<Vec<String>>,
    on_request: Option<OnRequest>,
    open: AtomicUsize,
    /// Connections answered at once; more wait, then get `503`.
    max: usize,
    deadline: Duration,
    refused: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl HttpServer {
    /// Listen on `127.0.0.1:<port>` (0 = any free port).
    pub fn start(
        server: Server,
        port: u16,
        token: String,
        on_request: Option<OnRequest>,
    ) -> std::io::Result<Self> {
        Self::start_with(
            server,
            port,
            token,
            on_request,
            REQUEST_DEADLINE,
            MAX_CONNECTIONS,
        )
    }

    /// [`HttpServer::start`] answering up to `max` connections at once (at least 1), for a
    /// server that many clients share.
    pub fn start_limited(
        server: Server,
        port: u16,
        token: String,
        on_request: Option<OnRequest>,
        max: usize,
    ) -> std::io::Result<Self> {
        Self::start_with(
            server,
            port,
            token,
            on_request,
            REQUEST_DEADLINE,
            max.max(1),
        )
    }

    fn start_with(
        server: Server,
        port: u16,
        token: String,
        on_request: Option<OnRequest>,
        deadline: Duration,
        max: usize,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let refused = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(Shared {
            server,
            token: token.clone(),
            sessions: Mutex::new(Vec::new()),
            on_request,
            open: AtomicUsize::new(0),
            max,
            deadline,
            refused: refused.clone(),
            stop: stop.clone(),
        });
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("mcp-http".into())
            .spawn(move || accept_loop(listener, shared, flag))?;
        Ok(Self {
            addr,
            token,
            stop,
            refused,
            thread: Some(thread),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn url(&self) -> String {
        format!("http://{}{PATH}", self.addr)
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Requests refused before the token was checked or because it was missing or wrong
    /// (`400`, `403`, `408`, `401`...): counted here instead of the request log.
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::SeqCst)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One counted open connection; dropping it frees the count, also on unwind.
struct Slot(Arc<Shared>);

impl Slot {
    fn take(shared: Arc<Shared>) -> Self {
        shared.open.fetch_add(1, Ordering::SeqCst);
        Self(shared)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                // Bound to loopback, so this holds; checked anyway.
                if !peer.ip().is_loopback() {
                    continue;
                }
                // Later callers wait in the listener's queue meanwhile.
                // Longer than a silent connection may hold a slot (its read timeout can run
                // half a second over), so eight of those never turn a real caller away.
                let patience = shared.deadline + shared.deadline.min(Duration::from_secs(2));
                let waiting = Instant::now();
                while shared.open.load(Ordering::SeqCst) >= shared.max
                    && waiting.elapsed() < patience
                    && !stop.load(Ordering::SeqCst)
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if shared.open.load(Ordering::SeqCst) >= shared.max {
                    turn_away(&stream);
                    continue;
                }
                let slot = Slot::take(shared.clone());
                let accepted = Instant::now();
                // The slot is freed when the closure is dropped: after `connection` returns,
                // when it panics, or when the thread cannot be spawned.
                let _ = std::thread::Builder::new()
                    .name("mcp-http-conn".into())
                    .spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                        connection(&stream, &slot.0, accepted + slot.0.deadline);
                    });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

/// `503` for a caller no slot came free for. What it already sent is read first: closing a
/// socket with unread data resets it, and the caller would see a broken connection instead
/// of the answer.
fn turn_away(stream: &TcpStream) {
    let _ = stream.set_nonblocking(true);
    let mut buf = [0u8; 4096];
    let mut s = stream;
    for _ in 0..(MAX_HEAD / 4096) {
        if !matches!(s.read(&mut buf), Ok(n) if n > 0) {
            break;
        }
    }
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let _ = respond(stream, 503, &[("Retry-After", "5".to_string())], b"busy");
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Reads from the stream until `until`: each read waits only for the time left, so a peer
/// that sends a byte now and then cannot stretch a request past the deadline.
struct Timed<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut s = self.stream;
        s.read(buf)
    }
}

fn unreadable(e: std::io::Error) -> (u16, &'static str) {
    match e.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            (408, "the request took too long")
        }
        _ => (400, "unreadable request"),
    }
}

/// The request line and headers (at most [`MAX_HEAD`] bytes); the body is left unread.
fn read_head(r: &mut impl BufRead) -> Result<Request, (u16, &'static str)> {
    let mut head = Vec::new();
    loop {
        let mut line = Vec::new();
        let n = r
            .by_ref()
            .take((MAX_HEAD - head.len().min(MAX_HEAD)) as u64 + 1)
            .read_until(b'\n', &mut line)
            .map_err(unreadable)?;
        if n == 0 {
            return Err((400, "incomplete request"));
        }
        head.extend_from_slice(&line);
        if head.len() > MAX_HEAD {
            return Err((431, "headers too large"));
        }
        if line == b"\r\n" || line == b"\n" {
            break;
        }
    }
    let text = String::from_utf8(head).map_err(|_| (400, "headers are not UTF-8"))?;
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let (method, path) = (
        parts.next().unwrap_or("").to_string(),
        parts.next().unwrap_or("").to_string(),
    );
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    Ok(Request {
        method,
        path,
        headers,
        body: Vec::new(),
    })
}

/// The body after the head, at most [`MAX_BODY`] bytes. Only for a caller with the token.
fn read_body(r: &mut impl Read, req: &mut Request) -> Result<(), (u16, &'static str)> {
    if req
        .header("transfer-encoding")
        .is_some_and(|t| !t.eq_ignore_ascii_case("identity"))
    {
        return Err((411, "send a Content-Length body"));
    }
    let len: usize = match req.header("content-length") {
        Some(v) => v.parse().map_err(|_| (400, "bad Content-Length"))?,
        None => 0,
    };
    if len > MAX_BODY {
        return Err((413, "body too large"));
    }
    req.body = vec![0; len];
    r.read_exact(&mut req.body)
        .map_err(|e| match unreadable(e) {
            (408, m) => (408, m),
            _ => (400, "body shorter than Content-Length"),
        })
}

/// After a refusal: stop sending, then throw away what the peer still sends (a few KiB, until
/// the deadline), so closing does not reset the connection before it read the answer.
fn drain(r: &mut impl Read) {
    let mut buf = [0u8; 4096];
    let mut left = MAX_HEAD;
    while left > 0 {
        match r.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => left = left.saturating_sub(n),
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

fn respond(
    mut stream: &TcpStream,
    status: u16,
    headers: &[(&str, String)],
    body: &[u8],
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        reason(status),
        body.len()
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Only pages served from this computer may call (a browser sends `Origin`; CLIs do not).
fn origin_ok(origin: Option<&str>) -> bool {
    let Some(o) = origin else {
        return true;
    };
    let rest = o
        .strip_prefix("http://")
        .or_else(|| o.strip_prefix("https://"));
    let host = rest.map(|r| r.split('/').next().unwrap_or(""));
    match host {
        Some(h) => {
            let name = h.rsplit_once(':').map_or(h, |(n, port)| {
                if port.bytes().all(|b| b.is_ascii_digit()) {
                    n
                } else {
                    h
                }
            });
            matches!(name, "127.0.0.1" | "localhost" | "[::1]")
        }
        None => false,
    }
}

/// Whether the client closed the connection. Its request was read whole, so there is nothing to
/// read but the end.
fn closed(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let seen = stream.peek(&mut [0u8; 1]);
    let _ = stream.set_nonblocking(false);
    match seen {
        Ok(n) => n == 0,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
        ),
    }
}

fn connection(stream: &TcpStream, s: &Shared, until: Instant) -> Option<RequestLog> {
    let started = Instant::now();
    let mut log = RequestLog {
        status: 0,
        method: None,
        tool: None,
        ok: false,
        millis: 0,
    };
    // Logged before the answer goes out, so a client that has its answer sees it logged.
    let finish = |mut log: RequestLog, status: u16, headers: &[(&str, String)], body: &[u8]| {
        log.status = status;
        log.millis = started.elapsed().as_millis() as u64;
        if let Some(cb) = &s.on_request {
            cb(log.clone());
        }
        let _ = respond(stream, status, headers, body);
        Some(log)
    };
    let text = |m: &str| m.as_bytes().to_vec();
    let mut r = BufReader::new(Timed { stream, until });
    // Before the token is known good: count, answer, and do not log or read a body.
    let refuse = |r: &mut BufReader<Timed>, status: u16, headers: &[(&str, String)], msg: &str| {
        s.refused.fetch_add(1, Ordering::SeqCst);
        let _ = respond(stream, status, headers, msg.as_bytes());
        let _ = stream.shutdown(Shutdown::Write);
        drain(r);
        None
    };
    let mut req = match read_head(&mut r) {
        Ok(req) => req,
        Err((status, msg)) => return refuse(&mut r, status, &[], msg),
    };
    if !origin_ok(req.header("origin")) {
        return refuse(&mut r, 403, &[], "origin not allowed");
    }
    let auth = req
        .header("authorization")
        .and_then(|a| a.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, t)| t.trim());
    if !auth.is_some_and(|t| same(t.as_bytes(), s.token.as_bytes())) {
        return refuse(
            &mut r,
            401,
            &[("WWW-Authenticate", "Bearer".to_string())],
            "missing or wrong bearer token",
        );
    }
    if let Err((status, msg)) = read_body(&mut r, &mut req) {
        return finish(log, status, &[], &text(msg));
    }
    let path = req.path.split('?').next().unwrap_or("");
    if path != PATH {
        return finish(log, 404, &[], &text("not found; the endpoint is /mcp"));
    }
    if let Some(v) = req.header("mcp-protocol-version")
        && !PROTOCOL_VERSIONS.contains(&v)
    {
        return finish(log, 400, &[], &text("unsupported MCP-Protocol-Version"));
    }
    let session = req.header("mcp-session-id").map(str::to_string);
    let known = |id: &str| {
        s.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|x| x == id)
    };
    match req.method.as_str() {
        "GET" => finish(log, 405, &[("Allow", "POST, DELETE".to_string())], &[]),
        "DELETE" => {
            if let Some(id) = &session {
                s.sessions
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .retain(|x| x != id);
                s.server.end_waits(id);
            }
            log.ok = true;
            finish(log, 200, &[], &[])
        }
        "POST" => {
            if let Some(id) = &session
                && !known(id)
            {
                return finish(log, 404, &[], &text("unknown or ended session"));
            }
            let ct = req.header("content-type").unwrap_or("");
            if !ct.to_ascii_lowercase().starts_with("application/json") {
                return finish(
                    log,
                    415,
                    &[],
                    &text("Content-Type must be application/json"),
                );
            }
            let msg: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    let body = serde_json::json!({"jsonrpc": "2.0", "id": null,
                        "error": {"code": crate::protocol::code::PARSE, "message": format!("parse error: {e}")}});
                    return finish(
                        log,
                        400,
                        &[("Content-Type", "application/json".into())],
                        body.to_string().as_bytes(),
                    );
                }
            };
            let initialize =
                msg.get("method").and_then(serde_json::Value::as_str) == Some("initialize");
            let mut handled: Vec<Handled> = Vec::new();
            let of = session.as_deref();
            let answer = match s.server.start_wait(of, &msg, s.max.saturating_sub(1)) {
                Some(ticket) => {
                    let gone = || s.stop.load(Ordering::SeqCst) || closed(stream);
                    s.server.handle_wait(&msg, ticket, &gone, &mut handled)
                }
                None => s.server.handle_from(of, &msg, &mut handled),
            };
            if let Some(h) = handled.first() {
                log.method = Some(h.method.clone());
                log.tool = h.tool.clone();
                log.ok = h.ok;
            } else {
                log.ok = true;
            }
            match answer {
                None => finish(log, 202, &[], &[]),
                Some(a) => {
                    let mut headers = vec![("Content-Type", "application/json".to_string())];
                    if initialize
                        && a.get("result").is_some()
                        && let Ok(id) = new_token()
                    {
                        let id = id[..32].to_string();
                        let mut list = s
                            .sessions
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        list.push(id.clone());
                        // A handful of clients at most; forget the oldest.
                        while list.len() > 32 {
                            list.remove(0);
                        }
                        headers.push(("Mcp-Session-Id", id));
                    }
                    finish(log, 200, &headers, a.to_string().as_bytes())
                }
            }
        }
        _ => finish(log, 405, &[("Allow", "POST, DELETE".to_string())], &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert!(origin_ok(None));
        assert!(origin_ok(Some("http://localhost:5173")));
        assert!(origin_ok(Some("http://127.0.0.1")));
        assert!(!origin_ok(Some("https://evil.example")));
        assert!(!origin_ok(Some("http://localhost.evil.example")));
        assert!(!origin_ok(Some("null")));
    }

    struct NoExtract;
    impl crate::worker::Extractor for NoExtract {
        fn extract(
            &self,
            _: &std::path::Path,
            d: &str,
            _: &std::path::Path,
        ) -> Result<crate::worker::Measurement, String> {
            Err(format!("{d}: no game in this test"))
        }
    }

    fn start(dir: &std::path::Path, deadline: Duration, log: OnRequest) -> HttpServer {
        start_max(dir, deadline, log, MAX_CONNECTIONS)
    }

    fn start_max(
        dir: &std::path::Path,
        deadline: Duration,
        log: OnRequest,
        max: usize,
    ) -> HttpServer {
        let cfg = crate::store::StoreConfig {
            channels: vec![],
            default_channel: None,
            cache_dir: dir.join("mcp"),
            uex_dir: None,
            our_outputs: vec![],
            extractor: Arc::new(NoExtract),
            cache_cap: None,
            prebuilt: None,
            serve_dumps: true,
            published: None,
            uex_api: None,
            wiki_api: None,
            designs: None,
        };
        HttpServer::start_with(
            crate::server(cfg, None),
            0,
            new_token().unwrap(),
            Some(log),
            deadline,
            max,
        )
        .unwrap()
    }

    fn ping(addr: SocketAddr, token: &str) -> String {
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            c,
            "POST /mcp HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        // A busy answer closes with the body unread, which may reset the connection.
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    /// A raised limit answers a caller while more than the default eight are held.
    #[test]
    fn a_raised_limit_answers_past_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let srv = start_max(
            dir.path(),
            Duration::from_secs(5),
            Arc::new(|_| {}),
            MAX_CONNECTIONS + 4,
        );
        let idle: Vec<TcpStream> = (0..MAX_CONNECTIONS + 2)
            .map(|_| TcpStream::connect(srv.addr()).unwrap())
            .collect();
        std::thread::sleep(Duration::from_millis(200));
        let out = ping(srv.addr(), srv.token());
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert_eq!(srv.refused(), 0);
        drop(idle);
    }

    /// Eight connections that send nothing hold every slot only until the deadline; then a
    /// caller with the token is answered, and the idle ones are counted, not logged.
    #[test]
    fn idle_connections_give_their_slot_back_at_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let log: Arc<Mutex<Vec<RequestLog>>> = Arc::default();
        let l2 = log.clone();
        let srv = start(
            dir.path(),
            Duration::from_secs(1),
            Arc::new(move |r| l2.lock().unwrap().push(r)),
        );
        let idle: Vec<TcpStream> = (0..MAX_CONNECTIONS)
            .map(|_| TcpStream::connect(srv.addr()).unwrap())
            .collect();
        // Well inside the deadline, so a slow runner still finds every slot taken.
        std::thread::sleep(Duration::from_millis(200));
        // A byte now and then does not stretch the deadline either.
        let mut drip = &idle[0];
        let _ = drip.write_all(b"P");
        // Asked while every slot is taken: waits for one instead of being refused.
        let started = Instant::now();
        let out = ping(srv.addr(), srv.token());
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(started.elapsed() > Duration::from_millis(100));
        // The first slot that came free answered the ping; the other idle ones reach their
        // deadline a moment later (they are still open here, so nothing else ends them).
        let until = Instant::now() + Duration::from_secs(10);
        while srv.refused() < MAX_CONNECTIONS as u64 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(srv.refused(), MAX_CONNECTIONS as u64);
        drop(idle);
        let log = log.lock().unwrap();
        assert_eq!(log.len(), 1, "{log:?}");
        assert_eq!(log[0].method.as_deref(), Some("ping"));
    }

    /// More callers at once than slots: every one is answered (an assistant can ask twenty
    /// questions in one go; the ones past the eighth used to see a reset connection).
    #[test]
    fn many_requests_at_once_are_all_answered() {
        let dir = tempfile::tempdir().unwrap();
        // Each answer takes a moment, so the slots do fill.
        let srv = start(
            dir.path(),
            Duration::from_secs(10),
            Arc::new(|_| std::thread::sleep(Duration::from_millis(30))),
        );
        let (addr, token) = (srv.addr(), srv.token().to_string());
        let all: Vec<_> = (0..40)
            .map(|_| {
                let token = token.clone();
                std::thread::spawn(move || ping(addr, &token))
            })
            .collect();
        for t in all {
            let out = t.join().unwrap();
            assert!(out.starts_with("HTTP/1.1 200"), "{out:?}");
        }
    }

    /// With no slot free for the whole wait the caller reads a `503`, not a reset, and a
    /// stop meanwhile does not wait for it.
    #[test]
    fn a_full_server_says_busy_and_still_stops() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(AtomicBool::new(false));
        let g2 = gate.clone();
        let mut srv = start(
            dir.path(),
            Duration::from_millis(300),
            Arc::new(move |_| {
                while !g2.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }),
        );
        let (addr, token) = (srv.addr(), srv.token().to_string());
        let held: Vec<_> = (0..MAX_CONNECTIONS)
            .map(|_| {
                let token = token.clone();
                std::thread::spawn(move || ping(addr, &token))
            })
            .collect();
        std::thread::sleep(Duration::from_millis(200));
        let out = ping(addr, &token);
        assert!(out.starts_with("HTTP/1.1 503"), "{out:?}");
        assert!(out.ends_with("busy"), "{out:?}");
        let started = Instant::now();
        srv.stop();
        assert!(started.elapsed() < Duration::from_secs(1));
        gate.store(true, Ordering::SeqCst);
        for t in held {
            assert!(t.join().unwrap().starts_with("HTTP/1.1 200"));
        }
    }

    #[test]
    fn the_bearer_word_is_read_in_any_case() {
        let dir = tempfile::tempdir().unwrap();
        let srv = start(dir.path(), Duration::from_secs(5), Arc::new(|_| {}));
        let mut c = TcpStream::connect(srv.addr()).unwrap();
        write!(
            c,
            "GET /mcp HTTP/1.1\r\nAuthorization: BEARER {}\r\n\r\n",
            srv.token()
        )
        .unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 405"));
    }

    /// Without the token the answer is `401` at once: the announced 1 MiB body is never read.
    #[test]
    fn a_401_comes_before_the_body() {
        let dir = tempfile::tempdir().unwrap();
        let srv = start(dir.path(), Duration::from_secs(30), Arc::new(|_| {}));
        let mut c = TcpStream::connect(srv.addr()).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let started = Instant::now();
        write!(
            c,
            "POST /mcp HTTP/1.1\r\nAuthorization: Bearer wrong\r\nContent-Type: application/json\r\nContent-Length: {MAX_BODY}\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 401"), "{out}");
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(srv.refused(), 1);
    }

    #[test]
    fn tokens() {
        let a = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert_ne!(a, new_token().unwrap());
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
    }
}
