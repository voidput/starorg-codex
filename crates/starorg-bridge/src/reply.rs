//! Answers to plain (non-stream) requests.

use crate::etag::{etag_matches, etag_of};
use crate::request::Request;
use serde_json::Value;

/// A whole answer: status, extra headers, body. `Content-Length`, `Connection: close` and,
/// unless set here, `Cache-Control: no-store` are added when it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

pub(crate) const JSON: &str = "application/json";

/// The policy of [`Reply::html`]: nothing loads, nothing frames it, no form goes anywhere.
pub const HTML_CSP: &str =
    "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

impl Reply {
    pub fn new(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Adds a header. CR and LF are removed from both parts, so a value can never start a new
    /// header line.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        let clean = |s: &str| s.chars().filter(|c| *c != '\r' && *c != '\n').collect();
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

    /// `200` with an `ETag`, or `304` without a body when the request's `If-None-Match`
    /// already names that tag. The tag is [`etag_of`] the value.
    pub fn json_etag(req: &Request, value: &Value) -> Self {
        let tag = etag_of(value);
        Self::json_with_tag(req, value, &tag)
    }

    /// As [`Reply::json_etag`], with a tag the caller keeps (for a body that rarely changes).
    pub fn json_with_tag(req: &Request, value: &Value, tag: &str) -> Self {
        let base = if etag_matches(req.header("if-none-match"), tag) {
            Self::new(304)
        } else {
            Self::json(200, value)
        };
        base.header("ETag", tag).header("Cache-Control", "no-cache")
    }

    /// A static HTML page (the bridge's own `GET /`): no script, style, image, frame or form may
    /// load (`Content-Security-Policy: default-src 'none'`), it cannot be framed, sends no
    /// referrer and is not readable from another origin. Only for text the app wrote itself:
    /// never for anything built from a request or from telemetry.
    pub fn html(status: u16, body: &'static str) -> Self {
        Self::new(status)
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Content-Security-Policy", HTML_CSP)
            .header("X-Frame-Options", "DENY")
            .header("Referrer-Policy", "no-referrer")
            .header("Cross-Origin-Resource-Policy", "same-origin")
            .body(body)
    }

    /// A plain-text body.
    pub fn text(status: u16, message: &str) -> Self {
        Self::new(status)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(message)
    }

    /// `404` with the body sc-telemetry's server (FastAPI) sends.
    pub fn not_found() -> Self {
        Self::json(404, &serde_json::json!({"detail": "Not Found"}))
    }

    /// `403` in the shape the OpenDeck plugin reads (`FORBIDDEN` shows as DENIED on a key).
    pub fn forbidden(message: &str) -> Self {
        Self::json(
            403,
            &serde_json::json!({"status": "FORBIDDEN", "message": message}),
        )
    }

    /// A refused request in the shape the bridge clients read: `{"status": NAME, "message"}`
    /// (`PAYLOAD_TOO_LARGE`, `UNSUPPORTED_MEDIA_TYPE`, `BAD_REQUEST`, ... from the status).
    pub fn refusal(status: u16, message: &str) -> Self {
        let name = match status {
            400 => "BAD_REQUEST",
            403 => "FORBIDDEN",
            408 => "REQUEST_TIMEOUT",
            411 => "LENGTH_REQUIRED",
            413 => "PAYLOAD_TOO_LARGE",
            415 => "UNSUPPORTED_MEDIA_TYPE",
            _ => "BAD_REQUEST",
        };
        Self::json(
            status,
            &serde_json::json!({"status": name, "message": message}),
        )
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
        head.push_str("Connection: close\r\nX-Content-Type-Options: nosniff\r\n");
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
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Status",
    }
}
