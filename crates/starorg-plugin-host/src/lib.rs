//! Plugin host for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! Runs the plugins `starorg-plugin-api` describes. No Tauri, no async runtime and no game
//! knowledge. The host itself touches plugin storage only (one capped file per plugin id in
//! the folder the app gives it); its own state stays in memory.
//!
//! For sandboxed plugins (`docs/plans/specs/plugin-sandbox.md`), used by the app's cargo feature
//! `sandbox` only: [`sandbox`] is their generic runner, and [`installer`] installs, updates and
//! removes them, from the official list and from a file. Under it are [`bundle`] and [`package`]
//! (reading a file nobody has checked), [`content`], [`review`] (what the user is shown and
//! asked), [`private`] (the user's own signing keys), [`statement`] (the signed statement of the plugin index), [`installed`]
//! (`installed.toml` and the package folders) and [`saved`] (what plugins saved): these write
//! below the data folder they are given. Nothing calls [`team_input`] yet (a plugin's `team`
//! action rebuilt into the team the window reads).
//!
//! [`text`] is the one rule for shown text that came in a package or a pack.
//!
//! - [`Registry`] takes the built-ins and [`Registry::seal`] checks the graph.
//! - [`Host`] runs one reconciler thread that owns every state change; commands wait for
//!   their pass and return settled states.

mod actions;
mod audit;
pub mod bindings;
pub mod bundle;
pub mod content;
mod grants;
mod host;
pub mod installed;
pub mod installer;
mod link;
mod options;
pub mod package;
pub mod private;
mod reconcile;
mod registry;
pub mod review;
pub mod sandbox;
pub mod saved;
pub mod statement;
mod status;
mod storage;
pub mod team_input;
#[cfg(any(test, feature = "test-packages"))]
pub mod testkeys;
pub mod text;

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
pub use storage::{SpaceFile, size as space_size};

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
#[cfg(all(test, windows))]
mod windows_tests;
// Scripted plugins: a toolbox, not every helper is used by every test.
#[cfg(test)]
#[allow(dead_code)]
mod testing;
