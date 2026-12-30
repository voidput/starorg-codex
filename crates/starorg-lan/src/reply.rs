//! Answers to plain (non-stream) requests.

use serde_json::Value;

/// A whole answer: status, extra headers, body. `Content-Length`, `Connection: close`,
/// [`SECURITY_HEADERS`] and, unless set here, `Cache-Control: no-store` are added when it is
/// written.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

pub(crate) const JSON: &str = "application/json";

/// Sent on every answer, event streams included. The page may load only its own scripts,
/// styles, fonts and images, play only media written into its own script (the silent video
/// of "Keep screen on") and talk only to this server; nothing may frame it; no
/// referrer leaves it; no other site may read its resources.
pub const SECURITY_HEADERS: [(&str, &str); 4] = [
    (
        "Content-Security-Policy",
        "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
         font-src 'self'; img-src 'self'; media-src data:; connect-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'",
    ),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
];

impl Reply {
    pub fn new(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Adds a header. CR and LF are removed from both parts, so a value can never start a new
    /// header line. The security headers cannot be replaced.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        let clean = |s: &str| s.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        if SECURITY_HEADERS
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(name))
        {
            return self;
        }
        self.headers.push((clean(name), clean(value)));
        self
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// A JSON body.
    pub fn json(status: u16, value: &Value) -> Self {
        Self::json_bytes(status, serde_json::to_vec(value).unwrap_or_default())
    }

    /// An already serialised JSON body.
    pub fn json_bytes(status: u16, body: Vec<u8>) -> Self {
        Self::new(status).header("Content-Type", JSON).body(body)
    }

    /// A static file's bytes with its media type.
    pub fn bytes(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self::new(status)
            .header("Content-Type", content_type)
            .body(body)
    }

    /// A plain-text body.
    pub fn text(status: u16, message: &str) -> Self {
        Self::new(status)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(message)
    }

    /// `404` with a fixed body.
    pub fn not_found() -> Self {
        Self::json(404, &serde_json::json!({"error": "not_found"}))
    }

    /// A refusal as `{"error": code}` (a fixed code, never request text).
    pub fn error(status: u16, code: &str) -> Self {
        Self::json(status, &serde_json::json!({"error": code}))
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn body_bytes(&self) -> &[u8] {
        &self.body
    }

    /// The bytes on the wire.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut head = format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status));
        // 1xx, 204 and 304 carry no body.
        let bodiless = self.status < 200 || self.status == 204 || self.status == 304;
        if !bodiless {
            head.push_str(&format!("Content-Length: {}\r\n", self.body.len()));
        }
        head.push_str("Connection: close\r\n");
        for (k, v) in SECURITY_HEADERS {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        if self.get_header("cache-control").is_none() {
            head.push_str("Cache-Control: no-store\r\n");
        }
        for (k, v) in &self.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        if !bodiless {
            out.extend_from_slice(&self.body);
        }
        out
    }
}

pub(crate) fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}
