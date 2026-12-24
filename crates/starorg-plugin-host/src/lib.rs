//! Plugin host for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! Runs the plugins `starorg-plugin-api` describes. No Tauri, no async runtime, no game
//! knowledge, and no file: the host keeps no state on disk.

mod registry;

pub use registry::{BUILT_IN_PREFIX, Node, PluginOrigin, Registry, SealError, SealErrors, Sealed};

#[cfg(test)]
mod registry_tests;
// Scripted plugins: a toolbox, not every helper is used by every test.
#[cfg(test)]
#[allow(dead_code)]
mod testing;
