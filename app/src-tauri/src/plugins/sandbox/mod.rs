//! Sandboxed plugins in the app (`docs/plans/specs/plugin-sandbox.md` section 22): the
//! compiled-in slots, the engine behind the runner's `Guest`, one thread per plugin, and
//! installing and changing the packages.
//!
//! Only with the cargo feature `sandbox`, which no shipped build has. The runner itself (queue,
//! grants, budgets, restarts) is `starorg_plugin_host::sandbox`, and what may be installed is
//! decided by `starorg_plugin_host::installer`. App code of one plugin is an adapter
//! ([`slots::Adapter`]) in a folder of its own; the one there is, `relay`, and its row of
//! [`slots::SANDBOX_SLOTS`] come with the feature `relay-plugin`. Nothing else here knows a
//! particular plugin.
//!
//! A slot is a built-in to the plugin host: its stub manifest is the ceiling, its switch an
//! ordinary one. What runs in it is the package the user installed, read from
//! `<data>/plugins` ([`packages`]) at every start and changed by [`install`] alone.

pub mod engine;
pub mod install;
pub mod packages;
pub mod plugin;
#[cfg(feature = "relay-plugin")]
pub mod relay;
pub mod services;
pub mod slots;

use std::path::PathBuf;
use std::sync::Arc;

use starorg_core::source::plugin_index::IndexVersion;
use starorg_plugin_host::sandbox::Totals;
use starorg_plugin_host::sandbox::values::PluginValues;
use starorg_plugin_host::{OptionStore, Registry};

use packages::Packages;
use plugin::SlotPlugin;
use services::Services;
use slots::SlotDef;

use super::BackendLink;

#[cfg(all(
    feature = "local-package",
    any(not(debug_assertions), feature = "store")
))]
compile_error!("the feature `local-package` is for a debug build on your own PC, never a release");

/// The Store build has sandboxed plugins too (spec section 15). Off: every slot reads "not in
/// the Store build" there, and nothing can be installed.
pub const SANDBOX_IN_STORE: bool = true;
/// And installs them from a file as well (spec 22.6); the official list stays with this off.
pub const FILE_INSTALL_IN_STORE: bool = true;

/// Does this flavour of the app run sandboxed plugins?
pub const fn in_this_flavour() -> bool {
    SANDBOX_IN_STORE || !cfg!(feature = "store")
}

/// Does it install them from a file?
pub const fn files_in_this_flavour() -> bool {
    in_this_flavour() && (FILE_INSTALL_IN_STORE || !cfg!(feature = "store"))
}

/// This app's version; one that does not read is below every `min_app`.
fn app_version() -> IndexVersion {
    IndexVersion::parse(env!("CARGO_PKG_VERSION")).unwrap_or(IndexVersion::ZERO)
}

/// What [`register`] put into the registry, for [`install::Store`].
pub struct Registered {
    pub packages: Arc<Packages>,
    pub plugins: Vec<Arc<SlotPlugin>>,
    /// The live values of the plugins that run.
    pub values: PluginValues,
}

/// Registers every row of `slots`, in order. `data`: the app's data folder (`None`: no package
/// is ever found). The switches are kept in `options`; the telemetry host, which reads
/// `Game.log`, is behind `link`.
pub fn register(
    r: &mut Registry,
    slots: &'static [SlotDef],
    data: Option<PathBuf>,
    options: Option<Arc<dyn OptionStore>>,
    link: &BackendLink,
) -> Registered {
    let services = Arc::new(Services::new(data.clone(), link.clone()));
    let developer = {
        let link = link.clone();
        Arc::new(move || super::backend(&link).is_some_and(|b| b.developer_mode()))
    };
    let packages = Arc::new(Packages::new(data, developer, slots));
    let totals = Totals::new();
    let mut plugins = Vec::with_capacity(slots.len());
    for (rank, slot) in slots.iter().enumerate() {
        let plugin = Arc::new(SlotPlugin::new(
            slot,
            rank,
            packages.clone(),
            totals.clone(),
            options.clone(),
            services.clone(),
        ));
        r.register_builtin(plugin.clone());
        plugins.push(plugin);
    }
    Registered {
        packages,
        plugins,
        values: services.values().clone(),
    }
}

#[cfg(test)]
mod tests;
