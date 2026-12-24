//! Plugin API for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! This crate holds what a plugin and the host agree on: the [`Manifest`] and its strict
//! parser, ids and versions. It does no I/O and starts no thread. The host that runs plugins
//! is `starorg-plugin-host`.

mod id;
pub mod manifest;

pub use id::{MAX_ID_LEN, PluginId, Version};
pub use manifest::{
    Capabilities, Depends, FrameName, HidEntry, Manifest, ManifestError, PluginKind, Rule,
    SettingField, SettingType, SettingValue, Trusted,
};

/// The plugin API major this crate implements. A manifest's `api` must equal it.
pub const API_MAJOR: &str = "1";
