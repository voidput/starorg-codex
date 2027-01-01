//! Sandboxed plugins in the app (`docs/plans/specs/plugin-sandbox.md` section 22): the
//! compiled-in slots, the engine behind the runner's `Guest`, one thread per plugin, and
//! installing and changing the packages.
//!
//! Only with the cargo feature `sandbox`, which is in `default`; the Store build takes no plugins. The runner itself (queue,
//! grants, budgets, restarts) is `starorg_plugin_host::sandbox`, and what may be installed is
//! decided by `starorg_plugin_host::installer`. Nothing here knows a particular plugin.
//!
//! A slot is a built-in to the plugin host: its stub manifest is the ceiling, its switch an
//! ordinary one. What runs in it is the package the user installed, read from
//! `<data>/plugins` ([`packages`]) at every start and changed by [`install`] alone.

pub mod engine;
pub mod install;
pub mod links;
pub mod packages;
pub mod plugin;
pub mod private;
pub mod services;
pub mod slots;

use std::path::PathBuf;
use std::sync::Arc;

use starorg_core::source::plugin_index::IndexVersion;
use starorg_plugin_api::{Manifest, PluginId};
use starorg_plugin_host::names::AppNames;
use starorg_plugin_host::private::{KeySafe, KeyStore, Reserved};
use starorg_plugin_host::sandbox::Totals;
use starorg_plugin_host::sandbox::values::PluginValues;
use starorg_plugin_host::{OptionStore, Registry};

use packages::{Developer, Packages};
use plugin::SlotPlugin;
use services::Services;
use services::signin::SignInParts;
use slots::SlotDef;

use super::BackendLink;

/// The Store build has sandboxed plugins too (spec section 15). Off: every slot reads "not in
/// the Store build" there, and nothing can be installed.
pub const SANDBOX_IN_STORE: bool = true;
/// And installs them from a file as well (spec 22.6); the official list stays with this off.
pub const FILE_INSTALL_IN_STORE: bool = true;

/// Private plugins (spec 22.15), signed with the user's own or another maker's key: in the Store
/// build too (spec section 15). `false` takes them out of it again, if certification refuses them.
/// `tests/private_tests.rs` needs them on.
pub const PRIVATE_IN_STORE: bool = true;

/// Does this flavour of the app run sandboxed plugins?
pub const fn in_this_flavour() -> bool {
    SANDBOX_IN_STORE || !cfg!(feature = "store")
}

/// Does it install them from a file?
pub const fn files_in_this_flavour() -> bool {
    in_this_flavour() && (FILE_INSTALL_IN_STORE || !cfg!(feature = "store"))
}

/// Does it take private plugins?
pub const fn private_in_this_flavour() -> bool {
    in_this_flavour() && (PRIVATE_IN_STORE || !cfg!(feature = "store"))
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
    /// The names no private plugin is shown with.
    pub names: AppNames,
}

/// The rows for private plugins and what their keys are checked with.
pub struct PrivateRows {
    pub slots: &'static [SlotDef],
    pub safe: Arc<dyn KeySafe>,
    /// The keyring and the browser of their sign-ins.
    pub sign_in: SignInParts,
}

/// Registers every row of `slots` and then those of `private`, in order. `data`: the app's data folder (`None`: no package
/// is ever found). The switches are kept in `options`; the telemetry host, which reads
/// `Game.log`, is behind `link`.
pub fn register(
    r: &mut Registry,
    slots: &'static [SlotDef],
    private: Option<PrivateRows>,
    data: Option<PathBuf>,
    options: Option<Arc<dyn OptionStore>>,
    link: &BackendLink,
) -> Registered {
    let developer = {
        let link = link.clone();
        Arc::new(move || super::backend(&link).is_some_and(|b| b.developer_mode()))
    };
    register_with(r, slots, private, data, options, link, developer)
}

/// [`register`], asking `developer` whether Developer tools is on.
fn register_with(
    r: &mut Registry,
    slots: &'static [SlotDef],
    private: Option<PrivateRows>,
    data: Option<PathBuf>,
    options: Option<Arc<dyn OptionStore>>,
    link: &BackendLink,
    developer: Developer,
) -> Registered {
    let sign_in = private.as_ref().map(|p| p.sign_in.clone());
    let services = Services::new(data.clone(), link.clone()).with_sign_in(sign_in);
    let services = Arc::new(services);
    let own: &'static [SlotDef] = private.as_ref().map_or(&[], |p| p.slots);
    // In a build without them the list of keys is not even read.
    let keys = private
        .filter(|_| private_in_this_flavour())
        .zip(data.clone())
        .map(|(p, data)| Arc::new(KeyStore::new(data, p.safe, reserved(r, slots, own))));
    let names = app_names(r, slots, own);
    let packages = Arc::new(Packages::new(data, developer, slots, keys));
    let totals = Totals::new();
    let mut plugins = Vec::with_capacity(slots.len() + own.len());
    for (rank, slot) in slots.iter().chain(own).enumerate() {
        let plugin = Arc::new(SlotPlugin::new(
            slot,
            rank,
            packages.clone(),
            totals.clone(),
            options.clone(),
            services.clone(),
        ));
        if slot.is_private() {
            r.register_private(plugin.clone());
        } else {
            r.register_builtin(plugin.clone());
        }
        plugins.push(plugin);
    }
    Registered {
        packages,
        plugins,
        values: services.values().clone(),
        names,
    }
}

/// What a private plugin's own name may not read like (spec 22.15.14): every other plugin of this
/// app, both private places, and the app's parts.
fn app_names(r: &Registry, slots: &[SlotDef], private: &[SlotDef]) -> AppNames {
    let stubs = slots.iter().chain(private).map(|s| s.stub);
    let mut all = r.names();
    all.extend(stubs.filter_map(|s| Manifest::parse(s).ok().map(|m| m.name)));
    AppNames::new(all.iter().map(String::as_str).chain(private::APP_PARTS))
}

/// The keys and ids of this app, which no private plugin may use.
fn reserved(r: &Registry, slots: &[SlotDef], private: &[SlotDef]) -> Reserved {
    let updater = updater_key();
    let keys = slots.iter().flat_map(|s| s.keys).copied();
    let ids = slots.iter().chain(private).map(|s| s.id);
    let mut all = r.ids();
    all.extend(ids.filter_map(|id| PluginId::parse(id).ok()));
    Reserved::new(keys.chain(updater.as_deref()), all)
}

/// The app updater's public key, as minisign writes it.
fn updater_key() -> Option<String> {
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(crate::update::host::UPDATER_PUBKEY.trim())
        .ok()?;
    String::from_utf8(raw).ok()
}

#[cfg(test)]
mod tests;
