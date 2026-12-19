//! The listener: loopback bind, accept loop, one thread per connection, stop.

use crate::guard;
use crate::reply::Reply;
use crate::request::{self, Request};
use crate::router::{Found, Handler, Refused, Router};
use crate::sse::{SseEvent, SseSender};
use std::io::{BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often idle loops look at the stop flag (accept) and at the client (streams).
const ACCEPT_POLL: Duration = Duration::from_millis(25);
const STREAM_POLL: Duration = Duration::from_millis(200);
/// How long [`BridgeServer::stop`] waits for open connections to finish.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// Limits and the port. [`Config::new`] has the defaults the app uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The port on 127.0.0.1. Taken = [`BridgeError::PortInUse`], never another port. `0`
    /// lets the system pick a free one (tests only; the app always passes its setting).
    pub port: u16,
    /// Open connections of any kind (streams included); more get `503`.
    pub max_connections: usize,
    /// Open event streams; more get `503`.
    pub max_streams: usize,
    /// Request line plus headers, in bytes; more get `431`.
    pub max_head: usize,
    /// Per read while a request comes in; a client that stalls gets `408`.
    pub read_timeout: Duration,
    /// The whole request (head and body) from the moment it is accepted; a client that
    /// trickles it in slower gets `408` too.
    pub request_timeout: Duration,
    /// Per write; a client that stops reading (a stuck stream too) is cut off.
    pub write_timeout: Duration,
    /// Events queued per stream before new ones are dropped for that client.
    pub stream_queue: usize,
}

impl Config {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            max_connections: 32,
            max_streams: 8,
            max_head: 16 << 10,
            read_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(10),
            write_timeout: Duration::from_secs(10),
            stream_queue: 64,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new(crate::DEFAULT_PORT)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BridgeError {
    #[error(
        "Port {port} is already in use by another program, so the bridge is off. Close that program or choose another port."
    )]
    PortInUse { port: u16 },
    #[error("The bridge could not listen on 127.0.0.1:{port}: {source}")]
    Listen {
        port: u16,
        #[source]
        source: std::io::Error,
    },
}

/// A live count of open event streams, readable from anywhere.
#[derive(Debug, Clone, Default)]
pub struct OpenStreams(Arc<AtomicUsize>);

impl OpenStreams {
    pub fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

struct Shared {
    router: Router,
    config: Config,
    /// The bound port (differs from `config.port` only when that was 0).
    port: u16,
    stop: AtomicBool,
    open: AtomicUsize,
    streams: OpenStreams,
    next_id: AtomicU64,
}

/// The running bridge. [`BridgeServer::stop`] (or dropping it) stops accepting, ends every
/// open stream and frees the port.
pub struct BridgeServer {
    addr: SocketAddr,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl BridgeServer {
    /// Listens on `127.0.0.1:<config.port>`.
    pub fn start(config: Config, router: Router) -> Result<Self, BridgeError> {
        let port = config.port;
        let fail = |source: std::io::Error| {
            if source.kind() == ErrorKind::AddrInUse {
                BridgeError::PortInUse { port }
            } else {
                BridgeError::Listen { port, source }
            }
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(fail)?;
        listener.set_nonblocking(true).map_err(fail)?;
        let addr = listener.local_addr().map_err(fail)?;
        let shared = Arc::new(Shared {
            router,
            config,
            port: addr.port(),
            stop: AtomicBool::new(false),
            open: AtomicUsize::new(0),
            streams: OpenStreams::default(),
            next_id: AtomicU64::new(1),
        });
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("bridge-http".into())
            .spawn(move || accept_loop(listener, s))
            .map_err(fail)?;
        Ok(Self {
            addr,
            shared,
            thread: Some(thread),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Event streams open right now.
    pub fn open_streams(&self) -> usize {
        self.shared.streams.get()
    }

    /// The same count, as a handle the app can keep after moving the server elsewhere.
    pub fn streams(&self) -> OpenStreams {
        self.shared.streams.clone()
    }

    /// Connections of any kind open right now.
    pub fn open_connections(&self) -> usize {
        self.shared.open.load(Ordering::SeqCst)
    }

    pub fn is_stopped(&self) -> bool {
        self.thread.is_none()
    }

    /// Stops accepting, frees the port, and ends open streams (waits up to 2 s for them).
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let deadline = Instant::now() + STOP_WAIT;
        while self.shared.open.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One counted open connection; dropping it frees the count, also on unwind.
struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One counted open stream; dropping it marks the sender closed and frees the count.
struct StreamSlot {
    count: OpenStreams,
    closed: Arc<AtomicBool>,
}

impl Drop for StreamSlot {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        self.count.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                // Bound to loopback, so this holds; checked anyway.
                if !peer.ip().is_loopback() {
                    continue;
                }
                let _ = stream.set_nonblocking(false);
                if shared.open.load(Ordering::SeqCst) >= shared.config.max_connections {
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                    // Through `finish`, not a bare write: the client's request is still
                    // unread, and closing over it resets the connection on Windows before
                    // the client has read the 503. `finish` waits at most a moment.
                    finish(&stream, &busy());
                    continue;
                }
                shared.open.fetch_add(1, Ordering::SeqCst);
                let slot = Slot(shared.clone());
                // The slot is freed when the closure is dropped: after `connection` returns,
                // when it panics, or when the thread cannot be spawned.
                let _ = std::thread::Builder::new()
                    .name("bridge-conn".into())
                    .spawn(move || connection(&stream, &slot.0));
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(ACCEPT_POLL),
            Err(_) => std::thread::sleep(ACCEPT_POLL),
        }
    }
}

fn busy() -> Reply {
    Reply::text(503, "the bridge is busy; try again shortly").header("Retry-After", "1")
}

enum Outcome {
    Reply(Reply),
    /// Nothing to answer (the client sent nothing), or a stream already answered.
    Done,
}

fn connection(stream: &TcpStream, s: &Shared) {
    let deadline = Instant::now() + s.config.request_timeout;
    let _ = stream.set_write_timeout(Some(s.config.write_timeout));
    let mut r = BufReader::new(request::Timed::new(stream, s.config.read_timeout, deadline));
    if let Outcome::Reply(reply) = handle(&mut r, stream, s) {
        finish(stream, &reply);
    }
}

fn handle(r: &mut BufReader<request::Timed<'_>>, stream: &TcpStream, s: &Shared) -> Outcome {
    let refuse = |(status, msg): request::Refusal| Outcome::Reply(Reply::text(status, msg));
    let head = match request::read_head(r, s.config.max_head) {
        Ok(Some(h)) => h,
        Ok(None) => return Outcome::Done,
        Err(e) => return refuse(e),
    };
    let report = |status: u16| {
        if let Some(f) = &s.router.on_refused {
            let r = Refused {
                method: head.method.clone(),
                path: head.path.clone(),
                status,
            };
            let _ = catch_unwind(AssertUnwindSafe(|| f(&r)));
        }
    };
    let seen = guard::Seen {
        host: head.header("host"),
        origin: head.header("origin"),
        fetch_site: head.header("sec-fetch-site"),
    };
    if let Err(msg) = guard::check(s.port, seen) {
        report(403);
        return Outcome::Reply(Reply::forbidden(&msg));
    }
    if s.stop.load(Ordering::SeqCst) {
        return Outcome::Reply(busy());
    }
    let handler = match s.router.find(&head.method, &head.path) {
        Found::Route(h) => h.clone(),
        Found::NoPath => return Outcome::Reply(Reply::not_found()),
        Found::WrongMethod(allow) => {
            return Outcome::Reply(
                Reply::json(405, &serde_json::json!({"detail": "Method Not Allowed"}))
                    .header("Allow", &allow),
            );
        }
    };
    // A POST body's refusals come as JSON in the shape the bridge clients read
    // (`{"status", "message"}`), and are reported.
    let refuse_post = |(status, msg): request::Refusal| {
        report(status);
        Outcome::Reply(Reply::refusal(status, msg))
    };
    if let Handler::Post {
        json_only: true, ..
    } = handler
        && !is_json(head.header("content-type"))
    {
        return refuse_post((415, "Content-Type must be application/json"));
    }
    let declared = match head.content_length() {
        Ok(n) => n,
        Err(e) if matches!(handler, Handler::Post { .. }) => return refuse_post(e),
        Err(e) => return refuse(e),
    };
    match handler {
        Handler::Get(f) => {
            if declared.unwrap_or(0) > 0 {
                return refuse((400, "a GET request has no body"));
            }
            Outcome::Reply(run(&f, &head.into_request(Vec::new())))
        }
        Handler::Post { max_body, f, .. } => {
            let Some(len) = declared else {
                return refuse_post((411, "send the body with a Content-Length"));
            };
            if len > max_body {
                return refuse_post((413, "body too large"));
            }
            let body = match request::read_body(r, len) {
                Ok(b) => b,
                Err(e) => return refuse_post(e),
            };
            Outcome::Reply(run(&f, &head.into_request(body)))
        }
        Handler::Stream(open) => {
            if declared.unwrap_or(0) > 0 {
                return refuse((400, "a GET request has no body"));
            }
            let n = s.streams.0.fetch_add(1, Ordering::SeqCst) + 1;
            let closed = Arc::new(AtomicBool::new(false));
            let slot = StreamSlot {
                count: s.streams.clone(),
                closed: closed.clone(),
            };
            if n > s.config.max_streams {
                return Outcome::Reply(busy());
            }
            let (tx, rx) = sync_channel(s.config.stream_queue.max(1));
            let sender = SseSender {
                id: s.next_id.fetch_add(1, Ordering::SeqCst),
                tx,
                closed,
            };
            let req = head.into_request(Vec::new());
            match catch_unwind(AssertUnwindSafe(|| open(&req, sender))) {
                Ok(Ok(())) => {
                    stream_loop(stream, s, rx);
                    drop(slot);
                    let _ = stream.shutdown(Shutdown::Both);
                    Outcome::Done
                }
                Ok(Err(reply)) => Outcome::Reply(reply),
                Err(_) => Outcome::Reply(Reply::text(500, "the bridge failed to answer")),
            }
        }
    }
}

/// `application/json`, with or without parameters, letter case ignored.
fn is_json(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|t| {
        t.split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case("application/json")
    })
}

fn run(f: &crate::router::Plain, req: &Request) -> Reply {
    catch_unwind(AssertUnwindSafe(|| f(req)))
        .unwrap_or_else(|_| Reply::text(500, "the bridge failed to answer"))
}

/// Writes the answer, then lets the client read it before the socket closes: unread request
/// bytes (a refused body) would otherwise turn the close into a reset that can lose it.
fn finish(stream: &TcpStream, reply: &Reply) {
    let mut w = stream;
    if w.write_all(&reply.encode())
        .and_then(|()| w.flush())
        .is_err()
    {
        return;
    }
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut sink = [0u8; 4096];
    let mut left = 256usize << 10;
    while left > 0 && Instant::now() < deadline {
        match (&*stream).read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(n) => left = left.saturating_sub(n),
        }
    }
}

const STREAM_HEAD: &[u8] = b"HTTP/1.1 200 OK\r\n\
Content-Type: text/event-stream\r\n\
Cache-Control: no-cache\r\n\
Connection: close\r\n\
X-Accel-Buffering: no\r\n\
X-Content-Type-Options: nosniff\r\n\r\n";

/// Streams events until the app drops every sender, the client goes away, a write fails or
/// times out, or the server stops.
fn stream_loop(stream: &TcpStream, s: &Shared, rx: Receiver<SseEvent>) {
    let mut w = stream;
    if w.write_all(STREAM_HEAD).and_then(|()| w.flush()).is_err() {
        return;
    }
    let mut checked = Instant::now();
    while !s.stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(STREAM_POLL) {
            Ok(first) => {
                let mut buf = first.as_bytes().to_vec();
                while buf.len() < (256 << 10) {
                    match rx.try_recv() {
                        Ok(more) => buf.extend_from_slice(more.as_bytes()),
                        Err(_) => break,
                    }
                }
                if w.write_all(&buf).and_then(|()| w.flush()).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if checked.elapsed() >= STREAM_POLL {
            checked = Instant::now();
            if peer_gone(stream) {
                return;
            }
        }
    }
}

/// Whether the client closed its end. Anything it sends on a stream is read and ignored.
fn peer_gone(stream: &TcpStream) -> bool {
    if stream
        .set_read_timeout(Some(Duration::from_millis(1)))
        .is_err()
    {
        return true;
    }
    let mut sink = [0u8; 512];
    match (&*stream).read(&mut sink) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(
            e.kind(),
            ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
        ),
    }
}
