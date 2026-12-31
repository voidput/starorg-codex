//! Host network services for sandboxed plugins ([plugin sandbox spec] section 9, task S7).
//!
//! A sandboxed plugin has no socket. What it may ask for over the network, the host does here,
//! with no relay protocol knowledge beyond what section 9 lists:
//!
//! - [`target`]: the address check on **every** WebSocket connect, POST and GET: every answer of
//!   the name lookup sorted into public, private or link-local, and loopback; refused when any
//!   answer is in a class the user has not confirmed, unspecified, multicast or reserved, or
//!   when the port is one of the app's own; the connection goes to a checked address with the
//!   typed host name for TLS ([`check_target`]);
//! - [`ws`]: one WebSocket on the fixed path `/ws`, text only, with section 7's caps, the
//!   reconnect floor, the final-close lock (host state keyed by address and room, outside any
//!   connection) and the host's typed read of `room_id` from a `welcome` ([`WsService`]);
//! - [`http`]: the two POSTs, `exchange` and `refresh`, as a closed enum ([`Post`]): the host
//!   adds the code or the token; no redirect; 6 a minute ([`PostService`]);
//! - [`rooms`]: the host's room check, `GET /rooms` with the token and `GET /healthz` with
//!   nothing of the player ([`RoomCheck`]);
//! - [`signin`]: the loopback callback listener, the `state` and the browser URL built from a
//!   challenge it validates ([`CallbackListener`], [`SignInStart`]). It does not open the
//!   browser (the app does).
//!
//! The original code lives in `starorg-relay` (`publisher.rs`, `signin.rs`, `rooms.rs`) and
//! stays there until task S16; this crate holds copies reshaped into host services. Nothing in
//! the running app calls it yet (phase A).
//!
//! Secrets, player and team data are never in `Debug`, logs or error text. Only the desktop
//! app may depend on this crate; the CLI and the MCP server never (`no_http.rs`, CI
//! `cli-deps`).
//!
//! [plugin sandbox spec]: ../../../docs/plans/specs/plugin-sandbox.md

pub mod http;
pub mod named;
pub mod rooms;
pub mod signin;
pub mod target;
pub mod ws;

pub use http::{HttpAnswer, Post, PostFailure, PostService};
pub use named::{
    ExchangeAt, InFlight, NamedHost, NamedRequest, NamedService, SHARED_HOSTS, Ticket,
    is_shared_host,
};
pub use rooms::{HealthError, RoomCheck};
pub use signin::{CallbackListener, PendingExchange, SignInError, SignInStart, SignInTarget};
/// For the code and what an exchange answered.
pub use starorg_share::Secret;
pub use target::{
    AddrClass, CheckError, Checked, Confirmed, Policy, Refusal, Resolve, SystemResolver, Target,
    check_target,
};
pub use ws::{
    FinalCloseLocks, OpenRefused, SendRefused, WsEvent, WsFailure, WsMode, WsOpen, WsService,
};

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A sliding-window rate limit: at most `max` in any `span`.
#[derive(Debug)]
pub(crate) struct Window {
    max: usize,
    span: Duration,
    times: VecDeque<Instant>,
}

impl Window {
    pub(crate) fn new(max: usize, span: Duration) -> Self {
        Self {
            max,
            span,
            times: VecDeque::with_capacity(max),
        }
    }

    /// Take one at `now`, or say how long until one is free.
    pub(crate) fn take(&mut self, now: Instant) -> Result<(), Duration> {
        while self
            .times
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= self.span)
        {
            self.times.pop_front();
        }
        if self.times.len() >= self.max {
            let oldest = self.times.front().copied().unwrap_or(now);
            return Err((oldest + self.span).saturating_duration_since(now));
        }
        self.times.push_back(now);
        Ok(())
    }
}

/// A poisoned lock still holds valid state here (every critical section is a few plain
/// assignments): take it rather than panic.
pub(crate) fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_slides() {
        let t0 = Instant::now();
        let mut w = Window::new(3, Duration::from_secs(60));
        for i in 0..3 {
            assert!(w.take(t0 + Duration::from_secs(i)).is_ok());
        }
        assert_eq!(
            w.take(t0 + Duration::from_secs(10)),
            Err(Duration::from_secs(50))
        );
        assert!(w.take(t0 + Duration::from_secs(60)).is_ok());
        assert!(w.take(t0 + Duration::from_secs(60)).is_err());
    }
}
