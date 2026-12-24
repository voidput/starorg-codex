//! The binding engine and its storage (P3, `docs/plans/specs/v2-devices-and-bindings.md`).
//!
//! - [`store`]: the `[devices]` table of `profile.toml` (schema 4).

pub mod store;

#[cfg(test)]
mod store_tests;

pub use store::{
    Binding, Blink, DeviceEntry, DevicesTable, Idle, LoadError, ReadOnly, Rule, Show, When,
};
