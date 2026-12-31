//! Plugin API for the 2.x plugin framework (spec: `docs/plans/specs/v2-plugin-host.md`).
//!
//! This crate holds what a plugin and the host agree on: the [`Manifest`] and its strict
//! parser, the [`Plugin`] trait, the [`PluginCtx`] a running plugin gets, and the state types.
//! It does no I/O and starts no thread. The host that runs plugins is `starorg-plugin-host`.
//! The sandboxed plugin interface (events, actions, closed lists) is in [`wasm`].
//!
//! A minimal plugin, started by hand with a context whose backend refuses everything:
//!
//! ```
//! use std::sync::Arc;
//! use std::sync::atomic::{AtomicBool, Ordering};
//! use starorg_plugin_api::*;
//! use starorg_signals::{Publisher, Subscription};
//!
//! struct Hello {
//!     on: AtomicBool,
//! }
//!
//! impl Plugin for Hello {
//!     fn manifest(&self) -> &'static str {
//!         r#"
//!         [plugin]
//!         id = "com.example.hello"
//!         name = "Hello"
//!         description = "Says hello."
//!         version = "0.1.0"
//!         api = "1"
//!         kind = ["sink"]
//!         "#
//!     }
//!     fn enabled(&self) -> bool {
//!         self.on.load(Ordering::SeqCst)
//!     }
//!     fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
//!         self.on.store(on, Ordering::SeqCst);
//!         Ok(SwitchOutcome::Done)
//!     }
//!     fn readiness(&self) -> Readiness {
//!         Readiness::Ready
//!     }
//!     fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
//!         ctx.log(LogLevel::Info, "hello");
//!         Ok(())
//!     }
//!     fn stop(&self, _why: StopReason) {}
//! }
//!
//! struct Refuse;
//! impl CtxBackend for Refuse {
//!     fn subscribe(&self, p: &str) -> Result<Subscription, Denied> {
//!         Err(Denied::new(p, "no"))
//!     }
//!     fn publisher(&self, f: &str) -> Result<Publisher, Denied> {
//!         Err(Denied::new(f, "no"))
//!     }
//!     fn dependency(&self, id: &str) -> Result<PluginState, Denied> {
//!         Err(Denied::new(id, "no"))
//!     }
//!     fn report(&self, _: Report) {}
//!     fn log(&self, _: LogLevel, _: &str) {}
//! }
//!
//! let hello = Hello { on: AtomicBool::new(false) };
//! let manifest = Manifest::parse(hello.manifest()).unwrap();
//! assert_eq!(manifest.id.as_str(), "com.example.hello");
//! assert_eq!(hello.set_enabled(true), Ok(SwitchOutcome::Done));
//! let ctx = PluginCtx::new(manifest.id.clone(), Arc::new(Refuse));
//! hello.start(ctx.clone()).unwrap();
//! assert!(ctx.subscribe("control.*").is_err());
//! hello.stop(StopReason::SwitchedOff);
//! ```

mod ceiling;
mod id;
pub mod manifest;
mod plugin;
mod state;
mod storage;
pub mod wasm;

pub use ceiling::{
    CeilingError, PRIVATE_LOG, PRIVATE_MEMORY, PRIVATE_NET, PRIVATE_REQUIRES, PRIVATE_STORAGE,
    names_its_sign_in, within_ceiling, within_private_maximum,
};
pub use id::{MAX_ID_LEN, PluginId, Version};
pub use manifest::{
    Capabilities, ContentGrant, Depends, FrameName, HidEntry, LinkDecl, LinkParam, LinkParamKind,
    LogGrant, MAX_STORAGE, Manifest, ManifestError, OpenDecl, OpenTarget, Party, PluginKind, Rule,
    SecretGrant, SettingField, SettingType, SettingValue, SharedGrant, SignIn, TokenBody, Trusted,
    UserOriginGrant,
};
pub use plugin::{CtxBackend, Plugin, PluginCtx};
pub use state::{
    Availability, Denied, LogLevel, PluginError, PluginRef, PluginState, ProviderState, Readiness,
    Reason, Report, SetupTarget, StopReason, SwitchOutcome, Unavailable, WaitCause,
};
pub use storage::{MAX_KEY_LEN, Storage, StorageBackend, StorageError, check_key};

/// The plugin API major this crate implements. A manifest's `api` must equal it.
pub const API_MAJOR: &str = "1";
