//! The table of sandboxed plugins this app release can run, and its rules.

use std::collections::BTreeSet;

use starorg_core::source::plugin_index::PluginSource;
use starorg_plugin_api::Manifest;
use starorg_plugin_api::manifest::{OpenTarget, net_entry};
use starorg_plugin_host::package::PluginKeys;
use starorg_plugin_host::sandbox::values::slug;
use starorg_plugin_net::is_shared_host;

use crate::plugins::TELEMETRY_ID;

/// Most rows.
pub const MAX_SLOTS: usize = 8;
/// Memory cap of a row that has no reason for another, in bytes.
pub const DEFAULT_MEMORY: usize = 16 << 20;
/// Highest memory cap of a row: the engine's own.
pub const MAX_MEMORY: usize = starorg_plugin_wasm::MAX_MEMORY;
/// Largest `plugin.wasm` of a row that has no reason for another, in bytes.
pub const DEFAULT_WASM: usize = 1 << 20;
/// Highest module cap of a row: the engine's own.
pub const MAX_WASM: usize = starorg_plugin_wasm::MAX_MODULE;
/// The charges ([`SlotDef::charge`]) of all rows together, so every row can always start.
pub const MAX_CHARGES: usize = 256 << 20;
/// Bytes a plugin may send in a day, unless its row says otherwise.
pub const DEFAULT_SENT_PER_DAY: u64 = 4 << 20;
pub const MAX_SENT_PER_DAY: u64 = 64 << 20;
/// For a plugin's database: its page cache, the actions that wait and a page of rows.
pub const DATABASE_CHARGE: usize = 4 << 20;
/// Highest `storage` in a stub: the file is written whole at every write.
pub const MAX_SLOT_STORAGE: u64 = 1 << 20;
/// The switch's key in the plugin's option table; no stub may have a setting of this name.
pub const SWITCH: &str = "enabled";

/// App code of its own that one plugin works with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    /// None: the generic services are all it has.
    None,
    /// The Telemetry relay's (`super::relay`).
    #[cfg(feature = "relay-plugin")]
    Relay,
}

/// One sandboxed plugin the app has a slot for.
#[derive(Debug)]
pub struct SlotDef {
    pub id: &'static str,
    /// The text of its stub manifest: the ceiling of what a package may ask for.
    pub stub: &'static str,
    /// The one public repository its releases come from; `None`: a private row
    /// ([`super::private::PRIVATE_ROWS`]), which no list and no request is ever about.
    pub source: Option<PluginSource>,
    /// The minisign public keys its packages may be signed with: the current one and, after it,
    /// a spare. No other row's.
    pub keys: &'static [&'static str],
    pub adapter: Adapter,
    /// Its memory cap in bytes.
    pub memory: usize,
    /// The largest `plugin.wasm` of this id, in bytes.
    pub wasm: usize,
    /// Bytes it may send in a day.
    pub sent_per_day: u64,
}

impl SlotDef {
    /// Holds a plugin signed with a key of the user's.
    pub fn is_private(&self) -> bool {
        self.source.is_none()
    }

    /// What the running plugin can really hold (spec 22.12): its memory, as much again that the
    /// host's buffer behind it may reserve, its module, and the translated code at about 12
    /// bytes for each byte of the module; and [`DATABASE_CHARGE`] when its stub has `data`.
    pub fn charge(&self) -> usize {
        let stub = Manifest::parse(self.stub);
        let data = stub.is_ok_and(|m| m.capabilities.data.is_some());
        self.memory
            .saturating_mul(2)
            .saturating_add(self.wasm.saturating_mul(13))
            .saturating_add(if data { DATABASE_CHARGE } else { 0 })
    }
}

/// The first release brings them (docs/plans/specs/relay-plugin.md): until then no package can be
/// installed.
#[cfg(all(feature = "relay-plugin", not(feature = "local-package")))]
const RELAY_KEYS: &[&str] = &[];
/// The key line of a minisign public key made for tests on this PC.
#[cfg(feature = "local-package")]
const RELAY_KEYS: &[&str] = &[env!("STARORG_LOCAL_PACKAGE_KEY")];

/// Every slot. An earlier row goes first when run time is short.
pub const SANDBOX_SLOTS: &[SlotDef] = &[
    #[cfg(feature = "relay-plugin")]
    SlotDef {
        id: crate::plugins::RELAY_ID,
        stub: include_str!("relay/plugin.toml"),
        source: Some(starorg_core::source::plugin_index::RELAY_SOURCE),
        keys: RELAY_KEYS,
        adapter: Adapter::Relay,
        // A full room and its team take less than half of it. With more, the two private rows
        // would not fit beside it in [`MAX_CHARGES`].
        memory: 32 << 20,
        wasm: 4 << 20,
        // It sends nothing to a named host.
        sent_per_day: DEFAULT_SENT_PER_DAY,
    },
];

/// The caps of each row, and the charges of all of them together.
pub fn check_charges<'a>(
    slots: impl IntoIterator<Item = &'a SlotDef>,
) -> Result<(), (usize, &'static str)> {
    let mut sum = 0usize;
    for (n, slot) in slots.into_iter().enumerate() {
        if slot.memory == 0 || slot.memory > MAX_MEMORY {
            return Err((n, "memory"));
        }
        if slot.wasm == 0 || slot.wasm > MAX_WASM {
            return Err((n, "module size"));
        }
        sum = sum.saturating_add(slot.charge());
        if sum > MAX_CHARGES {
            return Err((n, "memory of all rows"));
        }
    }
    Ok(())
}

/// What is wrong with a table: the row's number and a rule. A test runs it over
/// [`SANDBOX_SLOTS`]; nothing at run time does.
pub fn check_table(slots: &[SlotDef], updater_key: &str) -> Result<(), (usize, &'static str)> {
    if slots.len() > MAX_SLOTS {
        return Err((MAX_SLOTS, "too many rows"));
    }
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    check_charges(slots)?;
    for (n, slot) in slots.iter().enumerate() {
        let rule = |ok: bool, what: &'static str| if ok { Ok(()) } else { Err((n, what)) };
        let stub = Manifest::parse(slot.stub).map_err(|_| (n, "the stub does not parse"))?;
        rule(stub.id.as_str() == slot.id, "the stub has another id")?;
        rule(
            slot.source.is_some_and(|s| s.id == slot.id),
            "the source has another id",
        )?;
        rule(ids.insert(slot.id), "an id in two rows")?;
        rule(
            stub.settings.iter().all(|f| f.key != SWITCH),
            "a setting named like the switch",
        )?;
        rule(slot.sent_per_day <= MAX_SENT_PER_DAY, "sent per day")?;
        let asks = &stub.capabilities;
        rule(
            asks.storage.is_none_or(|n| n <= MAX_SLOT_STORAGE),
            "storage",
        )?;
        rule(
            asks.net.iter().all(|entry| {
                net_entry(entry)
                    .is_some_and(|(host, prefix)| prefix.is_some() || !is_shared_host(host))
            }),
            "a shared host without a path",
        )?;
        rule(
            stub.opens.iter().all(|o| match &o.target {
                OpenTarget::Web { host, path } => path != "/" || !is_shared_host(host),
                OpenTarget::Screen(_) => true,
            }),
            "a button to a shared host without a path",
        )?;
        rule(
            asks.log.is_none()
                || (stub.depends.requires.iter()).any(|id| id.as_str() == TELEMETRY_ID),
            "log without Live telemetry",
        )?;
        if asks.values.is_some() {
            // Its values are `plugin.<that part>.<name>`: whose they are must be plain.
            rule(
                slug(&stub.id).is_some(),
                "values without a usable last part of the id",
            )?;
            let last = |id: &'static str| id.rsplit('.').next();
            let same = slots.iter().filter(|s| last(s.id) == last(slot.id)).count();
            rule(same == 1, "values under another row's name")?;
        }
        rule(slot.keys.len() <= 2, "more than a current and a spare key")?;
        PluginKeys::new(slot.keys, updater_key).map_err(|_| (n, "a key"))?;
        for key in slot.keys {
            // The key line; a `.pub` text has a comment line above it.
            let line = key.trim().lines().last().unwrap_or_default().trim();
            rule(keys.insert(line), "a key twice")?;
        }
    }
    Ok(())
}
