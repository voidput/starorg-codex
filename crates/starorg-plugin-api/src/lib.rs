//! Plugin API for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! This crate holds what a plugin and the host agree on. It does no I/O and starts no thread.
//! The host that runs plugins is `starorg-plugin-host`.

/// The plugin API major this crate implements. A manifest's `api` must equal it.
pub const API_MAJOR: &str = "1";
