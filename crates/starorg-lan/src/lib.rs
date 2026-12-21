//! LAN view plumbing: an HTTP/1.1 server with server-sent events that serves the desktop app's
//! telemetry pages to devices the player paired, on a private network
//! (spec `docs/plans/specs/telemetry-lan-view.md`).
//!
//! A copy-and-adapt of `starorg-bridge` (that crate stays loopback only and unchanged). This
//! crate is only the transport and the primitives: the app registers its routes on a
//! [`Router`], owns pairing, devices and sessions, and every byte that is served. Nothing here
//! reads telemetry, Game.log or settings.
//!
//! - A plain `std::net` server, one thread per connection, no HTTP crate.
//! - [`LanServer::start`] binds only a private IPv4 address ([`bind_allowed`]): never
//!   `0.0.0.0`, loopback, link-local, a globally routable address or IPv6
//!   ([`LanError::BindNotAllowed`]), so a hand-edited config cannot open it wider. A port that
//!   is taken is an error ([`LanError::PortInUse`]); there is never a fallback port. A
//!   loopback bind exists for tests only (feature `test-loopback`, off in every shipped build).
//! - Peers: only private-range sources ([`peer_allowed`]); anything else is closed unanswered.
//! - Every request must name this server in `Host` as the exact IP literal and port, a browser
//!   `Origin` (when sent) must be `http://` plus the same, every `POST` must carry that
//!   `Origin`, and `Sec-Fetch-Site` must be `same-origin` or `none`. No CORS header is ever
//!   sent and `OPTIONS` gets no route.
//! - Caps on the request head, each POST body, open connections (also per peer address) and
//!   open event streams; read and write timeouts and one deadline for the whole request.
//! - Every answer carries a strict content security policy and the other headers in
//!   [`SECURITY_HEADERS`], and closes its connection.
//! - [`crypto`]: SHA-256 / HMAC-SHA-256, a constant-time compare and OS random bytes for the
//!   app's pairing and signed requests.

pub mod bind;
pub mod crypto;
mod guard;
mod reply;
mod request;
mod router;
mod server;
mod sse;

pub use bind::{bind_allowed, peer_allowed};
pub use reply::{Reply, SECURITY_HEADERS};
pub use request::Request;
pub use router::{MAX_POST_BODY, Refused, Router};
pub use server::{Config, LanError, LanServer, OpenStreams};
pub use sse::{SseClosed, SseEvent, SseSender};

/// The LAN view's default port (the telemetry bridge's is 8765).
pub const DEFAULT_PORT: u16 = 8766;

#[cfg(test)]
mod tests;
