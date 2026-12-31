//! The generic runner of sandboxed plugins (`docs/plans/specs/plugin-sandbox.md` section 22,
//! task S9a).
//!
//! Pure: no engine, no async runtime, no network, no file. The app gives it a [`Guest`] (the
//! engine) and the [`Service`]s that do I/O, and runs one [`Runner`] per plugin id on its own
//! thread with [`run`].
//!
//! ```text
//! sources, services --EventSink--> Inbox (256 events) --> Runner --> Guest
//!                                                           ^  |
//!                            Totals (4 s in 10 s, by rank) -+  +-- actions --> gate --> Service
//! ```
//!
//! - **An instance is bound to its grants.** [`Granted`] never changes under a running
//!   instance: [`Control::regrant`] drops what is queued, ends the instance and starts a fresh
//!   one. An [`EventSink`] belongs to one instance; what a late worker thread pushes afterwards
//!   goes nowhere.
//! - **Everything is gated twice**: an action by its type before any service sees it, an event
//!   by its type before it is queued ([`gate`]); the service checks the value. A refusal is
//!   dropped and counted ([`Counts`]), by names only.
//! - **A new kind of grant does not touch the runner**: it is a row of the table in
//!   [`grants`], a line in [`gate`] for its actions and events, and a service that names it. A
//!   grant nobody serves is refused before anything starts ([`GrantError::NoService`]).
//! - **A plugin fails only for what it does itself.** The engine counts its budgets; the total
//!   of all plugins ([`Totals`]) only delays delivery.
//!
//! Nothing here prints an event, an action's value or a host name.

pub mod data;
pub mod gate;
pub mod grants;
mod inbox;
mod package_state;
mod runner;
mod service;
mod status;
mod timers;
mod totals;
pub mod values;

pub use grants::{GrantError, Granted, LogGrant, NetGrant};
pub use inbox::{Control, EventSink, MAX_QUEUED_BYTES, Pushed, QUEUE, Room};
pub(crate) use package_state::{InList, copy_of, unfit};
pub use package_state::{PackageFacts, PackageState, Unfit, package_state};
pub use runner::{
    Answered, Clock, Ended, Failure, Fault, Guest, Interrupt, Runner, RunnerParts, Step,
    SystemClock, run,
};
pub use service::{Counts, Cx, Outcome, Service, StartProfile, StopCause};
pub use status::{STATUS_PER_SECOND, StatusBoard};
pub use totals::{MAX_TOTAL_WORK, TOTAL_WINDOW, Totals};

/// Writes a refusal to the host's audit list, under the plugin and start of `ctx`. `what` is
/// made of fixed names (`ws_open`, `net`), never a value.
pub fn audit_denied(ctx: &starorg_plugin_api::PluginCtx, scope: &'static str, what: &'static str) {
    crate::link::audit_denied(ctx, &format!("{scope}:{what}"));
}

/// Writes how much a plugin was given to the audit list: `log:batches=3 lines=40`. Names and
/// numbers only, so no value can get in.
pub fn audit_counts(
    ctx: &starorg_plugin_api::PluginCtx,
    scope: &'static str,
    counts: &[(&'static str, u64)],
) {
    let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{k}={n}")).collect();
    let what = format!("{scope}:{}", parts.join(" "));
    crate::link::audit(ctx, crate::audit::AuditKind::Counts, &what);
}

#[cfg(test)]
mod tests;
