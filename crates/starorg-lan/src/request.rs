//! Reading one request: the head first (capped), the body only once the route allows one.
//! Copied from `starorg-bridge` (not shared), with more headers that must not repeat.

use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::net::{IpAddr, TcpStream};
use std::time::{Duration, Instant};

/// The socket a request is read from, with one deadline for the whole request (head and
/// body): each read waits at most the per-read timeout and never past the deadline, so a
/// client that sends a byte every few seconds is still cut off when the deadline passes.
pub(crate) struct Timed<'a> {
    stream: &'a TcpStream,
    per_read: Duration,
    deadline: Instant,
}

impl<'a> Timed<'a> {
    pub(crate) fn new(stream: &'a TcpStream, per_read: Duration, deadline: Instant) -> Self {
        Self {
            stream,
            per_read,
            deadline,
        }
    }
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        // A zero timeout means "wait forever" to the socket, so never pass one.
        let wait = left.min(self.per_read).max(Duration::from_millis(1));
        self.stream.set_read_timeout(Some(wait))?;
        (&*self.stream).read(buf)
    }
}

/// One request, as a route handler sees it. The body is empty except on POST routes.
#[derive(Debug, Clone)]
pub struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
    pub(crate) peer: IpAddr,
}

impl Request {
    /// A request built by hand (the app's unit tests of its handlers).
    pub fn new(
        method: &str,
        target: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
        peer: IpAddr,
    ) -> Self {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        Self {
            method: method.into(),
            path: path.into(),
            query: query.into(),
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            body,
            peer,
        }
    }

    /// The peer's address (for per-address limits; never stored).
    pub fn peer(&self) -> IpAddr {
        self.peer
    }

    pub fn method(&self) -> &str {
        &self.method
    }

    /// The path without the query string.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The raw query string, without `?` (empty when there is none).
    pub fn query(&self) -> &str {
        &self.query
    }

    /// First value of a header, name matched without regard to letter case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// A query parameter, percent-decoded (`+` reads as a space). `None` when absent or not
    /// valid UTF-8 once decoded.
    pub fn query_param(&self, name: &str) -> Option<String> {
        self.query
            .split('&')
            .filter_map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                (decode(k)? == name).then(|| decode(v)).flatten()
            })
            .next()
    }
}

fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                if !hex.bytes().all(|h| h.is_ascii_hexdigit()) {
                    return None;
                }
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Why a request got no route: the status and a plain message for the client.
pub(crate) type Refusal = (u16, &'static str);

/// A parsed request head; the body is still unread on the socket.
pub(crate) struct Head {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) headers: Vec<(String, String)>,
}

impl Head {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn count(&self, name: &str) -> usize {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .count()
    }

    /// The declared body length: `None` for no body, refused when repeated or bad. Any
    /// `Transfer-Encoding` at all is refused (`411`), `identity` too: only a plain
    /// `Content-Length` body is read, so no pair of framing headers can disagree.
    pub(crate) fn content_length(&self) -> Result<Option<usize>, Refusal> {
        if self.count("transfer-encoding") > 0 {
            return Err((411, "send the body with a Content-Length"));
        }
        match self.header("content-length") {
            None => Ok(None),
            Some(v) if v.bytes().all(|b| b.is_ascii_digit()) && !v.is_empty() => {
                v.parse().map(Some).map_err(|_| (413, "body too large"))
            }
            Some(_) => Err((400, "bad Content-Length")),
        }
    }

    pub(crate) fn into_request(self, body: Vec<u8>, peer: IpAddr) -> Request {
        Request {
            method: self.method,
            path: self.path,
            query: self.query,
            headers: self.headers,
            body,
            peer,
        }
    }
}

/// `Ok(None)`: the client connected and closed without sending anything.
pub(crate) fn read_head(
    r: &mut BufReader<Timed<'_>>,
    max_head: usize,
) -> Result<Option<Head>, Refusal> {
    let mut head = Vec::new();
    loop {
        let mut line = Vec::new();
        let room = (max_head.saturating_sub(head.len())) as u64 + 1;
        let n = r
            .by_ref()
            .take(room)
            .read_until(b'\n', &mut line)
            .map_err(io_refusal)?;
        if n == 0 {
            if head.is_empty() {
                return Ok(None);
            }
            return Err((400, "incomplete request"));
        }
        head.extend_from_slice(&line);
        if head.len() > max_head {
            return Err((431, "request headers too large"));
        }
        if line == b"\r\n" || line == b"\n" {
            break;
        }
    }
    let text = String::from_utf8(head).map_err(|_| (400, "request headers are not UTF-8"))?;
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let parts: Vec<&str> = first.split(' ').collect();
    let [method, target, version] = parts[..] else {
        return Err((400, "bad request line"));
    };
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Err((400, "only HTTP/1.1 is served"));
    }
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err((400, "bad request method"));
    }
    // Origin form only: an absolute URL in the request line could name another host than the
    // Host header the guard checks.
    if !target.starts_with('/') {
        return Err((400, "the request target must be a path"));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut headers = Vec::new();
    for l in lines {
        if l.is_empty() {
            continue;
        }
        if l.starts_with([' ', '\t']) {
            return Err((400, "folded headers are not accepted"));
        }
        let Some((k, v)) = l.split_once(':') else {
            return Err((400, "bad header line"));
        };
        if k.is_empty() || !k.bytes().all(is_token) {
            return Err((400, "bad header name"));
        }
        headers.push((k.to_string(), v.trim().to_string()));
    }
    let head = Head {
        method: method.to_string(),
        path: path.to_string(),
        query: query.to_string(),
        headers,
    };
    if [
        "host",
        "content-length",
        "content-type",
        "origin",
        "sec-fetch-site",
        "authorization",
    ]
    .iter()
    .any(|h| head.count(h) > 1)
    {
        return Err((400, "a header that must be sent once is repeated"));
    }
    Ok(Some(head))
}

pub(crate) fn read_body(r: &mut BufReader<Timed<'_>>, len: usize) -> Result<Vec<u8>, Refusal> {
    let mut body = vec![0; len];
    r.read_exact(&mut body).map_err(|e| match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => (408, "the request took too long"),
        _ => (400, "body shorter than Content-Length"),
    })?;
    Ok(body)
}

fn io_refusal(e: std::io::Error) -> Refusal {
    match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => (408, "the request took too long"),
        _ => (400, "unreadable request"),
    }
}

fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}
