//! Private plugins in the app (spec 22.15): the two rows for a plugin signed with a key the user
//! added on this PC, and the keyring entry behind the list of those keys.
//!
//! The rows are the app's own words. Of what a package says of itself the lists show its name
//! alone, when it passes `starorg_plugin_host::names` (spec 22.15.14); only the review, the
//! plugin's own page and the questions show its id and the key's label.

use std::sync::Arc;

use starorg_plugin_host::package::PrivateLimits;
use starorg_plugin_host::private::{KeySafe, PRIVATE_SLOTS, SafeError};
use starorg_plugin_net::is_shared_host;

use super::slots::{DEFAULT_MEMORY, DEFAULT_WASM, SlotDef};
use crate::tokens::{Keyring, OsKeyring, Slot};

/// Bytes a private plugin may send in a day.
const SENT_PER_DAY: u64 = 16 << 20;

const fn row(id: &'static str, stub: &'static str) -> SlotDef {
    SlotDef {
        id,
        stub,
        source: None,
        keys: &[],
        memory: DEFAULT_MEMORY,
        wasm: DEFAULT_WASM,
        sent_per_day: SENT_PER_DAY,
    }
}

/// After every row of [`super::slots::SANDBOX_SLOTS`].
pub const PRIVATE_ROWS: &[SlotDef] = &[
    row(PRIVATE_SLOTS[0], include_str!("private1.toml")),
    row(PRIVATE_SLOTS[1], include_str!("private2.toml")),
];

/// The names in the app's own sidebar and settings: a plugin of the same name is shown as "Private
/// plugin <n>". A test reads the window's lists and looks for each here
/// (`app/tests/pluginpackages.test.ts`).
pub const APP_PARTS: [&str; 74] = [
    "Activity",
    "Add-ons",
    "Advanced",
    "App",
    "Appearance",
    "Backups",
    "Blueprints",
    "Cockpit view",
    "Cockpits",
    "Command line",
    "Commodities",
    "Datasets",
    "Designer",
    "Dev",
    "Developer tools",
    "Devices",
    "Diagnostics",
    "Diff",
    "Downloads",
    "Dumper's Repo",
    "Enhancements",
    "Explorer",
    "Export a pack",
    "Files",
    "Game",
    "Game data",
    "Game overlay",
    "Game text",
    "Home",
    "Install",
    "Joystick slots",
    "Joysticks",
    "LAN view",
    "Launch hooks",
    "Lights",
    "Live",
    "Live telemetry",
    "Local MCP server",
    "Look and window",
    "Loot",
    "Makers you trust",
    "Mining",
    "Missions & stats",
    "My stuff",
    "Navigation",
    "Online and privacy",
    "Overlays & screens",
    "Packs",
    "Palette",
    "Patches",
    "Phone or tablet",
    "Plugins",
    "Plugins from a file",
    "Private plugin",
    "Programs on this PC",
    "Settings",
    "Settings backup",
    "Setup",
    "Sharing",
    "Ships",
    "Shops",
    "StarOrg Tools",
    "Storage",
    "Storage and help",
    "Stream overlay",
    "Strings",
    "Telemetry bridge",
    "Timers",
    "Trade log",
    "Update",
    "Updates",
    "Virpil LEDs",
    "Wikelo",
    "Window",
];

/// The same for every private package, at install and at every start.
pub const LIMITS: PrivateLimits = PrivateLimits {
    max_wasm: DEFAULT_WASM as u64,
    shared_host: is_shared_host,
};

/// The secret behind `private.toml`, in the system's keyring and nowhere else: in a file beside
/// it, another program could write both. Without a keyring there are no private plugins.
pub struct SystemSafe(Arc<dyn Keyring>);

impl SystemSafe {
    pub fn new() -> SystemSafe {
        SystemSafe::with(Arc::new(OsKeyring))
    }

    pub fn with(keyring: Arc<dyn Keyring>) -> SystemSafe {
        SystemSafe(keyring)
    }
}

impl Default for SystemSafe {
    fn default() -> Self {
        SystemSafe::new()
    }
}

impl KeySafe for SystemSafe {
    fn get(&self) -> Result<Option<String>, SafeError> {
        match self.0.get(Slot::PrivatePluginKeys) {
            Ok(text) => Ok(Some(text)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SafeError),
        }
    }

    fn set(&self, text: &str) -> Result<(), SafeError> {
        let set = self.0.set(Slot::PrivatePluginKeys, text);
        set.map_err(|_| SafeError)?;
        // Some Secret Service setups accept a write and lose it.
        match self.get()?.as_deref() == Some(text) {
            true => Ok(()),
            false => Err(SafeError),
        }
    }

    fn random(&self) -> Option<[u8; 32]> {
        let mut b = [0u8; 32];
        getrandom::fill(&mut b).ok()?;
        Some(b)
    }
}
