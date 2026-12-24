//! Plugin host for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! Runs the plugins `starorg-plugin-api` describes. No Tauri, no async runtime, no game
//! knowledge, and no file: the host keeps no state on disk.
//!
//! - [`Registry`] takes the built-ins and [`Registry::seal`] checks the graph.
//! - [`Host`] runs one reconciler thread that owns every state change; commands wait for
//!   their pass and return settled states.

mod actions;
mod audit;
mod grants;
mod host;
mod link;
mod reconcile;
mod registry;
mod status;

pub use actions::{
    AUDIT_ACTION_CHARS, ActionPort, ActionProvider, ActionService, Origin, OriginKind, Press,
    PressError, PressOutcome, TriggersSwitch,
};
pub use audit::{AUDIT_ENTRIES, AuditEntry, AuditKind};
pub use host::{Clock, HOST_HOLDER_PREFIX, Host, LOG_LINE_CHARS, LOG_LINES, LogLine, Sink};
pub use link::FrameReader;
pub use registry::{BUILT_IN_PREFIX, Node, PluginOrigin, Registry, SealError, SealErrors, Sealed};
pub use status::{Capability, Grant, GrantOrigin, PluginList, PluginStatus, SetOutcome, SetResult};

#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod broker_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod registry_tests;
// Scripted plugins: a toolbox, not every helper is used by every test.
#[cfg(test)]
#[allow(dead_code)]
mod testing;
