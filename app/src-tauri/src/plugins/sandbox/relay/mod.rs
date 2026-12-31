//! The Telemetry relay as a sandboxed plugin: the app code only this plugin has (`adapter =
//! Relay`, docs/plans/specs/plugin-sandbox.md section 22.2 and docs/plans/specs/relay-plugin.md).
//!
//! [`crate::relay::RelayHost`] decides as it does for the built-in relay: what is shared, with
//! whom, and whether at all. Here is what stands where its publisher was:
//!
//! - [`link`]: the connection as the host wants it and the plugin's instance that serves it. An
//!   instance is made for one mode, address, room, sign-in and choice of groups; when any of
//!   them changes in a way that must not carry over, it is ended and a fresh one starts.
//! - [`service`]: what the plugin may ask for and what it gets, through the runner.
//! - [`auth`]: the browser half of a sign-in, and the checks before "Reconnect?".
//! - [`store`]: `[relay_plugin]` and the secrets of each address.
//!
//! The plugin gets the filtered frame, signals and session, and only while sharing is on. The
//! sockets, the room id, the final closes, the words of a status and the rebuilt team are here.

pub mod auth;
pub mod link;
pub mod service;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;

use starorg_core::appdirs::AppDirs;
use starorg_plugin_host::sandbox::{Failure, PackageState};
use starorg_plugin_host::{Host, SetOutcome};
use starorg_plugin_net::{Policy, Resolve, SystemResolver};

use super::slots::{Adapter, SlotDef};
use crate::contract::types::{AppError, CmdResult, ErrorCode};
use crate::plugins::{BackendLink, RELAY_ID, backend};
use crate::relay::old::OldRelay;
use crate::relay::{RelayDeps, RelayHost, SignedOutFile};
use crate::tokens::TokenStore;

pub use link::Link;
use store::{SlotConfig, SlotTokens};

/// The relay host of the app: over `config.toml`, the keyring and the system's browser.
pub fn host(dirs: &AppDirs, token_dir: PathBuf) -> RelayHost {
    let keyring = Arc::new(crate::tokens::KeyringOrFile::new(token_dir.clone()));
    let browser: crate::relay::Browser =
        Arc::new(|url| open::that_detached(url).map_err(|e| e.to_string()));
    host_over(dirs, token_dir, keyring, browser, Arc::new(SystemResolver))
}

/// [`host`] over another keyring, browser and name lookup.
pub(super) fn host_over(
    dirs: &AppDirs,
    token_dir: PathBuf,
    keyring: Arc<dyn TokenStore>,
    browser: crate::relay::Browser,
    resolver: Arc<dyn Resolve>,
) -> RelayHost {
    let config = Arc::new(SlotConfig::new(dirs.clone()));
    let link = {
        let config = config.clone();
        Link::new(resolver, move |relay| {
            let (confirmed, own_ports) = config.network(relay.origin());
            Policy {
                confirmed,
                own_ports,
                strict: false,
            }
        })
    };
    let marks = || SignedOutFile {
        path: dirs.data.join("relay-plugin-signed-out.json"),
        backup: token_dir.join("relay-plugin-signed-out.json"),
    };
    let tokens = Arc::new(SlotTokens {
        inner: keyring.clone(),
        config: config.clone(),
    });
    let old = OldRelay::new(dirs.clone(), &token_dir, keyring, tokens.clone(), marks());
    let deps = RelayDeps {
        config: config.clone(),
        tokens,
        signed_out: Arc::new(marks()),
        spawn: link.spawner(),
        auth: Arc::new(auth::PluginAuth(link.clone())),
        browser,
    };
    let host = RelayHost::with_slot(deps, super::in_this_flavour(), link, config);
    host.set_old(old);
    host
}

/// The relay host behind a slot with this adapter, once the backend is there.
pub(super) fn of(slot: &SlotDef, app: &BackendLink) -> Option<RelayHost> {
    match slot.adapter {
        Adapter::Relay => {
            let host = backend(app)?.relay_host().clone();
            host.slot().is_some().then_some(host)
        }
        Adapter::None => None,
    }
}

/// A plugin that did not start or ended by itself: when its file is not the one the user
/// installed, the consent went with it.
pub(super) fn failed(host: &RelayHost, why: &Failure) {
    host.set_gate(PackageState::Ready, false);
    if *why == super::packages::CHANGED_FILE {
        // Nothing to undo if it cannot be saved: this file never runs, and another one is
        // installed only once the consent is over on disk.
        let _ = host.plugin_consent_ended();
    }
}

/// The row's line while the plugin runs: what is sent where, or why nothing is.
pub(super) fn activity(host: &RelayHost) -> String {
    use crate::plugins::relay::{activity_of, readiness_of};
    let facts = host.facts();
    match readiness_of(&facts) {
        starorg_plugin_api::Readiness::Blocked(why) => why.text,
        starorg_plugin_api::Readiness::Ready => activity_of(&facts),
    }
}

/// The user confirmed a join link: the plugin's switch goes on, as the dialog said, once the
/// link's room is saved ([`RelayHost::join_before_on`]). Sharing stays off.
pub fn turn_on(relay: &RelayHost, plugins: &Host) -> CmdResult<()> {
    if relay.on() {
        return Ok(());
    }
    if let Some(refused) = relay.missing_plugin() {
        return Err(AppError::new(ErrorCode::Invalid, refused.message));
    }
    if let SetOutcome::Refused(why) = plugins.set_enabled(RELAY_ID, true, false).outcome {
        return Err(AppError::new(ErrorCode::Invalid, why));
    }
    // The gate opens on a thread of its own, right after the pass.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !relay.on() {
        if std::time::Instant::now() > end {
            return Err(AppError::new(ErrorCode::Invalid, crate::relay::PLUGIN_OFF));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(test)]
mod old_tests;
#[cfg(test)]
mod ported;
#[cfg(test)]
pub(super) mod tests;
