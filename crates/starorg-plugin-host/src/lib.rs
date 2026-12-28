//! Plugin host for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! Runs the plugins `starorg-plugin-api` describes. No Tauri, no async runtime and no game
//! knowledge. The only files it touches are plugin storage (one capped file per plugin id in
//! the folder the app gives it); the host's own state stays in memory. [`package`] and
//! [`installed`] (sandboxed plugin packages and `installed.toml`, task S4 of
//! `docs/plans/specs/plugin-sandbox.md`) also write below the data folder they are given, but
//! nothing calls them yet. Neither does [`statement`] (the signed statement of the plugin index,
//! verified then parsed, task S5) nor [`team_input`] (a sandboxed plugin's `team` action
//! rebuilt into the team the window reads, task S6).
//!
//! - [`Registry`] takes the built-ins and [`Registry::seal`] checks the graph.
//! - [`Host`] runs one reconciler thread that owns every state change; commands wait for
//!   their pass and return settled states.

mod actions;
mod audit;
pub mod bindings;
mod grants;
mod host;
pub mod installed;
mod link;
mod options;
pub mod package;
mod reconcile;
mod registry;
pub mod statement;
mod status;
mod storage;
pub mod team_input;

pub use actions::{
    AUDIT_ACTION_CHARS, ActionPort, ActionProvider, ActionService, Origin, OriginKind, Press,
    PressError, PressOutcome, ProviderSlot, TriggersSwitch,
};
pub use audit::{
    AUDIT_DENIED, AUDIT_DENIED_PER_PLUGIN, AUDIT_ENTRIES, AuditEntry, AuditKind, MORE_REFUSED,
};
pub use host::{
    Clock, HOST_HOLDER_PREFIX, Host, HostOptions, LOG_LINE_CHARS, LOG_LINES, LOG_LINES_PER_PLUGIN,
    LogLine, REPORTS_QUEUED, Sink,
};
pub use link::FrameReader;
pub use options::{OptionStatus, OptionStore};
pub use registry::{BUILT_IN_PREFIX, Node, PluginOrigin, Registry, SealError, SealErrors, Sealed};
pub use status::{Capability, Grant, GrantOrigin, PluginList, PluginStatus, SetOutcome, SetResult};

#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod broker_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod installed_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod ownership_tests;
#[cfg(test)]
mod package_tests;
#[cfg(test)]
mod registry_tests;
#[cfg(test)]
mod statement_tests;
#[cfg(test)]
mod storage_tests;
#[cfg(test)]
mod team_input_tests;
// Scripted plugins: a toolbox, not every helper is used by every test.
#[cfg(test)]
#[allow(dead_code)]
mod testing;
