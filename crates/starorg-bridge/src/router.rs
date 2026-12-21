//! The routes the app registers. Paths match exactly (no prefix, no trailing-slash fix-up).

use crate::reply::Reply;
use crate::request::Request;
use crate::sse::SseSender;
use serde_json::Value;
use std::sync::Arc;

pub(crate) type Plain = Arc<dyn Fn(&Request) -> Reply + Send + Sync>;
pub(crate) type Open = Arc<dyn Fn(&Request, SseSender) -> Result<(), Reply> + Send + Sync>;
pub(crate) type OnRefused = Arc<dyn Fn(&Refused) + Send + Sync>;

/// A request refused before any route handler ran (the Host/Origin guard, a POST body's
/// media type, length or size), for the app's own log. Only what the server checked: the
/// method, the path and the status sent; never a header value or the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub method: String,
    pub path: String,
    pub status: u16,
}

/// The largest body any POST route may accept, whatever it asks for.
pub const MAX_POST_BODY: usize = 1 << 20;

#[derive(Clone)]
pub(crate) enum Handler {
    Get(Plain),
    Post {
        max_body: usize,
        /// Only `Content-Type: application/json` is read; anything else gets `415`.
        json_only: bool,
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

    /// `GET path` answering `200` with the JSON `f` returns (no `ETag`, `no-store`).
    pub fn get_json(
        self,
        path: &str,
        f: impl Fn(&Request) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.get(path, move |req| Reply::json(200, &f(req)))
    }

    /// `GET path` answering the JSON `f` returns with an `ETag`, or `304` when the client
    /// already has it.
    pub fn get_json_etag(
        self,
        path: &str,
        f: impl Fn(&Request) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.get(path, move |req| Reply::json_etag(req, &f(req)))
    }

    /// `POST path` with a body of at most `max_body` bytes (capped at [`MAX_POST_BODY`]).
    /// Larger bodies get `413`, chunked or length-less ones `411`, before `f` runs.
    pub fn post(
        self,
        path: &str,
        max_body: usize,
        f: impl Fn(&Request) -> Reply + Send + Sync + 'static,
    ) -> Self {
        self.add(
            path,
            Handler::Post {
                max_body: max_body.min(MAX_POST_BODY),
                json_only: false,
                f: Arc::new(f),
            },
        )
    }

    /// As [`Router::post`], and the body must be sent as `Content-Type: application/json`
    /// (parameters such as `charset` allowed): anything else gets `415` before the size is
    /// looked at and before `f` runs.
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
                json_only: true,
                f: Arc::new(f),
            },
        )
    }

    /// Called for every request refused before a handler ran (see [`Refused`]), on the
    /// connection's own thread. A route the server never reached (an unknown path, a wrong
    /// method) is not reported.
    pub fn on_refused(mut self, f: impl Fn(&Refused) + Send + Sync + 'static) -> Self {
        self.on_refused = Some(Arc::new(f));
        self
    }

    /// `GET path` as a long-lived `text/event-stream`. `open` gets the client's
    /// [`SseSender`] and keeps it to push events; returning `Err(reply)` refuses the stream
    /// with that answer instead. Events sent from inside `open` go out right after the
    /// response head.
    pub fn sse(
        self,
        path: &str,
        open: impl Fn(&Request, SseSender) -> Result<(), Reply> + Send + Sync + 'static,
    ) -> Self {
        self.add(path, Handler::Stream(Arc::new(open)))
    }

    /// Every registered route as `(method, path)`, in the order they were added (event
    /// streams are `GET`). For the app's own index page and its tests.
    pub fn routes(&self) -> Vec<(&'static str, String)> {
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
