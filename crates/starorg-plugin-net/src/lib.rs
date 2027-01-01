//! Host network services for sandboxed plugins ([plugin sandbox spec] sections 9 and 22.4.2).
//!
//! A sandboxed plugin has no socket. What it may ask for over the network, the host does here:
//!
//! - [`named`]: requests to the hosts a plugin's manifest names, and the exchange of a sign-in
//!   there ([`NamedService`]);
//! - [`target`]: the address check on **every** request: each answer of the name lookup must be
//!   a plain public address, and the connection goes to a checked address with the host name
//!   for TLS ([`check_target`]);
//! - [`http`]: the agent, the answer and the failure classes;
//! - [`signin`]: the loopback callback listener, the `state` and the browser URL built from a
//!   challenge it validates ([`CallbackListener`], [`SignInStart`]). It does not open the
//!   browser (the app does);
//! - [`server`]: the address of a server the user enters for a private plugin
//!   ([`ServerAddress`]);
//! - [`secret`]: a value that never shows in `Debug` or logs.
//!
//! Secrets and player data are never in `Debug`, logs or error text. Only the desktop app may
//! depend on this crate; the CLI and the MCP server never (`no_http.rs`, CI `cli-deps`).
//!
//! [plugin sandbox spec]: ../../../docs/plans/specs/plugin-sandbox.md

pub mod http;
pub mod named;
pub mod secret;
pub mod server;
pub mod signin;
pub mod target;

pub use http::{HttpAnswer, PostFailure};
pub use named::{
    ExchangeAt, InFlight, NamedHost, NamedRequest, NamedService, SHARED_HOSTS, Ticket,
    is_shared_host,
};
pub use secret::Secret;
pub use server::{AddressError, ServerAddress};
pub use signin::{CallbackListener, PendingExchange, SignInError, SignInStart, SignInTarget};
pub use target::{
    AddrClass, CheckError, Checked, Refusal, Resolve, SystemResolver, Target, check_target,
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
