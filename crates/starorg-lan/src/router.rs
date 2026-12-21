//! The routes the app registers. Paths match exactly (no prefix, no trailing-slash fix-up, no
//! path joining): a static file is served only under the one path registered for it.

use crate::reply::Reply;
use crate::request::Request;
use crate::sse::SseSender;
use std::sync::Arc;

pub(crate) type Plain = Arc<dyn Fn(&Request) -> Reply + Send + Sync>;
pub(crate) type Open = Arc<dyn Fn(&Request, SseSender) -> Result<(), Reply> + Send + Sync>;
pub(crate) type OnRefused = Arc<dyn Fn(&Refused) + Send + Sync>;

/// A request refused before any route handler ran (the guard, a POST body's media type,
/// length or size), for the app's own counters. Only what the server checked: the method, the
/// path, the status sent and the peer address; never a header value or the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub method: String,
    pub path: String,
    pub status: u16,
    pub peer: std::net::IpAddr,
}

/// The largest body any POST route may accept, whatever it asks for.
pub const MAX_POST_BODY: usize = 16 << 10;

#[derive(Clone)]
pub(crate) enum Handler {
    Get(Plain),
    /// Always `Content-Type: application/json`; anything else gets `415`.
    Post {
        max_body: usize,
        f: Plain,
    },
    Stream(Open),
}

impl Handler {
    fn method(&self) -> &'static str {
        match self {
            Handler::Get(_) | Handler::Stream(_) => "GET",
            Handler::Post { .. } => "POST",
        }
    }
}

/// Routes, built before the server starts.
#[derive(Clone, Default)]
pub struct Router {
    routes: Vec<(String, Handler)>,
    pub(crate) on_refused: Option<OnRefused>,
}

pub(crate) enum Found<'a> {
    Route(&'a Handler),
    NoPath,
    /// The path exists for other methods (the `Allow` list).
    WrongMethod(String),
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    fn add(mut self, path: &str, h: Handler) -> Self {
        assert!(path.starts_with('/'), "route paths start with /: {path}");
        assert!(
            !path.contains("..") && !path.contains('\\') && !path.contains('?'),
            "route paths are plain: {path}"
        );
        assert!(
            !self
                .routes
                .iter()
                .any(|(p, x)| p == path && x.method() == h.method()),
            "route registered twice: {} {path}",
            h.method()
        );
        self.routes.push((path.to_string(), h));
        self
    }

    /// `GET path` answered by `f`.
    pub fn get(self, path: &str, f: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        self.add(path, Handler::Get(Arc::new(f)))
    }

    /// `POST path` with a JSON body of at most `max_body` bytes (capped at
    /// [`MAX_POST_BODY`]). Another media type gets `415`, a larger body `413`, a chunked or
    /// length-less one `411`, before `f` runs.
    pub fn post_json(
        self,
        path: &str,
        max_body: usize,
        f: impl Fn(&Request) -> Reply + Send + Sync + 'static,
    ) -> Self {
        self.add(
            path,
            Handler::Post {
                max_body: max_body.min(MAX_POST_BODY),
                f: Arc::new(f),
            },
        )
    }

    /// Called for every request refused before a handler ran (see [`Refused`]), on the
    /// connection's own thread.
    pub fn on_refused(mut self, f: impl Fn(&Refused) + Send + Sync + 'static) -> Self {
        self.on_refused = Some(Arc::new(f));
        self
    }

    /// `GET path` as a long-lived `text/event-stream`. `open` gets the client's
    /// [`SseSender`] and keeps it to push events; returning `Err(reply)` refuses the stream
    /// with that answer instead.
    pub fn sse(
        self,
        path: &str,
        open: impl Fn(&Request, SseSender) -> Result<(), Reply> + Send + Sync + 'static,
    ) -> Self {
        self.add(path, Handler::Stream(Arc::new(open)))
    }

    /// Every registered `(method, path)`, in order (for tests and the app's route list).
    pub fn paths(&self) -> Vec<(&'static str, String)> {
        self.routes
            .iter()
            .map(|(p, h)| (h.method(), p.clone()))
            .collect()
    }

    pub(crate) fn find(&self, method: &str, path: &str) -> Found<'_> {
        let mut allow: Vec<&str> = Vec::new();
        for (p, h) in &self.routes {
            if p == path {
                if h.method() == method {
                    return Found::Route(h);
                }
                allow.push(h.method());
            }
        }
        if allow.is_empty() {
            Found::NoPath
        } else {
            Found::WrongMethod(allow.join(", "))
        }
    }
}
