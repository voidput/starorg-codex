//! Telemetry bridge plumbing: a loopback-only HTTP/1.1 server with server-sent events, for the
//! desktop app (spec `docs/plans/specs/sc-telemetry-port.md`, step D1).
//!
//! The bridge is off by default; the app starts it only when the user turns it on. This crate
//! is only the transport: the app registers its routes on a [`Router`] and owns every piece of
//! data that is served. Nothing here reads telemetry, Game.log or settings.
//!
//! - A plain `std::net` server, one thread per connection, no HTTP crate (like
//!   `starorg-mcp`'s `http.rs`; code is copied, not shared).
//! - Bound to `127.0.0.1` only, on the port the app asks for. A port that is taken is an error
//!   ([`BridgeError::PortInUse`]); there is never a fallback port.
//! - Every request must name this server in `Host` (`127.0.0.1:<port>` or `localhost:<port>`),
//!   and a browser `Origin`, when sent, must be `http://` plus one of those. This is what stops
//!   DNS rebinding: a web page cannot read the bridge through a name of its own. A
//!   `Sec-Fetch-Site` other than `same-origin` or `none` is refused too, so a page on another
//!   site cannot make a route run even with a request that carries no `Origin`.
//! - Caps on the request head, on each POST body (per route), on open connections and on open
//!   event streams; read and write timeouts and one deadline for the whole request, so a slow
//!   or stuck client cannot hold a thread. Any `Transfer-Encoding` is refused (`411`).
//! - `POST` routes take a capped body; [`Router::post_json`] also requires
//!   `Content-Type: application/json` (`415`). Refusals before a handler runs (guard, media
//!   type, size) are reported to [`Router::on_refused`] for the app's own log.
//! - `GET` routes answer JSON, optionally with an `ETag` and `304 Not Modified`
//!   ([`etag_of`], [`Reply::json_etag`]), or a static page the app wrote ([`Reply::html`]:
//!   a strict `Content-Security-Policy`, no framing, no referrer).
//! - Event-stream routes stay open: the app gets an [`SseSender`] per client to push events,
//!   sees when the client went away ([`SseSender::is_closed`]), and ends the stream by dropping
//!   the sender. [`BridgeServer::open_streams`] counts the clients.
//! - Every answer closes its connection (`Connection: close`).
//! - Per server: [`Config::default_headers`] on every answer (the event-stream head and the
//!   server's own refusals included), the stream head's `Cache-Control`
//!   ([`Config::stream_cache_control`]) and the body of the server's own refusals
//!   ([`ErrorBody`]); the bridge keeps the defaults, the stream overlay sets all three.

mod etag;
mod guard;
mod reply;
mod request;
mod router;
mod server;
mod sse;

pub use etag::{canonical_json, etag_matches, etag_of};
pub use reply::{HTML_CSP, Reply};
pub use request::Request;
pub use router::{MAX_POST_BODY, Refused, Router};
pub use server::{
    BridgeError, BridgeServer, Config, EMPTY_HTML, ErrorBody, OpenStreams, peer_allowed,
};
pub use sse::{SseClosed, SseEvent, SseSender};

/// The port both bridge clients (the OpenDeck plugin and Edge Dash) look for by default.
pub const DEFAULT_PORT: u16 = 8765;

#[cfg(test)]
mod tests;
