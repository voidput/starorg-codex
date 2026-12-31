//! Where the relay's settings and secrets are while its plugin does the work: `[relay_plugin]`
//! ([`starorg_core::relay_plugin`]) and keyring entries of their own, one for each address (and
//! room). `[relay]` and the entries of the built-in relay are never read or written here.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::contract::types::TokenStoreKind;
use starorg_core::appdirs::AppDirs;
use starorg_core::config::{Config, RelayPrefs, RelayResume};
use starorg_core::relay_plugin::{
    confirm_relay_plugin_address, note_relay_plugin_secret, relay_plugin_confirmed,
    relay_plugin_prefs, relay_plugin_secrets, update_relay_plugin_prefs,
};
use starorg_plugin_net::Confirmed;
use starorg_relay::{RelayAddress, normalize_label};

use crate::plugins::RELAY_ID;
use crate::relay::RelayConfigStore;
use crate::tokens::{DeleteError, KeptIn, Slot, TokenStore, plugin_secret};

/// `[relay_plugin]`. While the gate is closed ([`Self::set_open`]) no save switches sharing or
/// See my team on, whichever command was on its way.
pub struct SlotConfig {
    dirs: AppDirs,
    open: AtomicBool,
}

impl SlotConfig {
    pub fn new(dirs: AppDirs) -> Self {
        Self {
            dirs,
            open: AtomicBool::new(false),
        }
    }

    pub fn set_open(&self, open: bool) {
        self.open.store(open, Ordering::SeqCst);
    }

    fn change(&self, f: impl FnOnce(&mut RelayPrefs)) -> Result<bool, String> {
        update_relay_plugin_prefs(&self.dirs, |p| {
            let before = p.clone();
            f(p);
            *p != before
        })
    }

    /// Sharing off, and nothing to reconnect to.
    pub fn sharing_off(&self) -> Result<(), String> {
        self.join(|_| {})
    }

    /// Another relay and room (`to`) before anything may connect there: sharing off, and nothing
    /// to reconnect to.
    pub fn join(&self, to: impl FnOnce(&mut RelayPrefs)) -> Result<(), String> {
        self.change(|p| {
            *p = p.clone().switched(false);
            p.resume = RelayResume::default();
            to(p);
        })
        .map(drop)
    }

    /// Sharing and See my team off, and nothing to reconnect to. Was there anything?
    pub fn end_consent(&self) -> Result<bool, String> {
        self.change(|p| {
            *p = p.clone().switched(false);
            p.team = false;
            p.resume = RelayResume::default();
        })
    }

    pub fn confirm(&self, origin: &str, kinds: (bool, bool)) -> Result<(), String> {
        confirm_relay_plugin_address(&self.dirs, origin, kinds)
    }

    /// The kinds of address confirmed for `origin`, and the ports this app listens on or dials.
    pub fn network(&self, origin: &str) -> (Confirmed, Vec<u16>) {
        let Ok(cfg) = Config::load(&self.dirs) else {
            return (Confirmed::PUBLIC_ONLY, Vec::new());
        };
        let (private, loopback) = relay_plugin_confirmed(&cfg, origin);
        let ports = vec![
            starorg_core::telemetry::settings(&cfg).port,
            starorg_core::config::bridge_prefs(&cfg).port,
            starorg_core::config::lan_prefs(&cfg).port,
            starorg_core::config::overlay_prefs(&cfg).port,
        ];
        (Confirmed { private, loopback }, ports)
    }

    /// Every secret the plugin ever had here, and the room id. What cannot be removed holds up
    /// nothing else; the first error is told at the end.
    pub fn forget_all(&self, tokens: &dyn TokenStore) -> Result<(), String> {
        let kept = Config::load(&self.dirs).map_err(|e| e.to_string())?;
        let mut failed: Option<String> = None;
        let mut fail = |why| {
            failed.get_or_insert(why);
        };
        for name in relay_plugin_secrets(&kept) {
            // A name that does not read is no entry of ours.
            if let Some(slot) = slot_named(&name)
                && let Err(e) = tokens.delete(slot)
            {
                fail(format!("A saved sign-in could not be removed: {}", e.why));
                continue;
            }
            // Its name stays: only a name of nothing, asked for again at the next removal.
            if let Err(e) = note_relay_plugin_secret(&self.dirs, &name, false) {
                fail(format!("config.toml not saved: {e}"));
            }
        }
        if let Err(e) = self.change(|p| p.room_id = None) {
            fail(format!("config.toml not saved: {e}"));
        }
        failed.map_or(Ok(()), Err)
    }

    fn note(&self, slot: Slot, kept: bool) -> Result<(), String> {
        match slot {
            Slot::PluginSecret(id) => {
                note_relay_plugin_secret(&self.dirs, &format!("{id:032x}"), kept)
            }
            _ => Ok(()),
        }
    }
}

fn slot_named(name: &str) -> Option<Slot> {
    let ok = name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then(|| u128::from_str_radix(name, 16).ok())
        .flatten()
        .map(Slot::PluginSecret)
}

impl RelayConfigStore for SlotConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        Config::load(&self.dirs)
            .map(|c| relay_plugin_prefs(&c))
            .map_err(|e| e.to_string())
    }

    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        self.change(|p| {
            *p = RelayPrefs {
                plugin: false,
                was_on: false,
                ..prefs.clone()
            };
            // Read under the config lock: whatever closes the gate writes after this.
            if !self.open.load(Ordering::SeqCst) {
                *p = p.clone().switched(false);
                p.team = false;
            }
        })
        .map(drop)
    }

    fn secrets_by_address(&self) -> bool {
        true
    }
}

/// The relay's two secrets under hashed names of the plugin, the secret, the address and, for
/// the door, the room ([`plugin_secret`]). A read and a delete are about the address and
/// room in the settings, a write about the ones its record names.
pub struct SlotTokens {
    pub inner: Arc<dyn TokenStore>,
    pub config: Arc<SlotConfig>,
}

fn slot_for(slot: Slot, origin: &str, room: &str) -> Option<Slot> {
    match slot {
        Slot::RelayToken => Some(Slot::PluginSecret(plugin_secret(&[
            RELAY_ID, "token", origin,
        ]))),
        Slot::RelayDoor => {
            let room = normalize_label(room)?;
            Some(Slot::PluginSecret(plugin_secret(&[
                RELAY_ID, "door", origin, &room,
            ])))
        }
        // The plugin's own already.
        Slot::PluginSecret(_) => Some(slot),
        _ => None,
    }
}

impl SlotTokens {
    fn current(&self, slot: Slot) -> Result<Option<Slot>, String> {
        if matches!(slot, Slot::PluginSecret(_)) {
            return Ok(Some(slot));
        }
        let p = self.config.load()?;
        Ok(RelayAddress::parse_setting(&p.address)
            .ok()
            .and_then(|r| slot_for(slot, r.origin(), &p.room)))
    }
}

impl TokenStore for SlotTokens {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        match self.current(slot)? {
            Some(s) => self.inner.get(s),
            None => Ok(None),
        }
    }

    fn set(&self, slot: Slot, text: &str) -> Result<TokenStoreKind, String> {
        let record: serde_json::Value =
            serde_json::from_str(text).map_err(|_| "not a record of the relay")?;
        let field = |k: &str| record.get(k).and_then(|v| v.as_str()).unwrap_or_default();
        let slot = slot_for(slot, field("origin"), field("room"))
            .ok_or("not a secret of the relay plugin")?;
        // First: an entry nobody knows of could not be removed with the plugin.
        self.config.note(slot, true)?;
        self.inner.set(slot, text)
    }

    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        let failed = |e| DeleteError::new(KeptIn::Unknown, e);
        let Some(slot) = self.current(slot).map_err(failed)? else {
            return Ok(());
        };
        self.inner.delete(slot)?;
        // Left over it is only a name of nothing.
        let _ = self.config.note(slot, false);
        Ok(())
    }
}
