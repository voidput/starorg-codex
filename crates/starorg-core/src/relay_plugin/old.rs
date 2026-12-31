//! What the built-in relay of 2.0 to 2.2 left in `config.toml`, and how it moves to the plugin
//! (docs/plans/specs/relay-plugin.md, section 6).
//!
//! - [`settle_old_relay`], at **every** start: whatever 2.0 to 2.2 would share, show or rejoin with
//!   goes off in `[relay]`, so that going back to one of them never joins by itself. The address,
//!   room, name and groups stay. It is the one thing written there but the room id
//!   ([`forget_old_room_id`]); `enabled`, a consent and a `resume` are never written.
//! - Two questions, each asked once ([`migration`]): the note that the relay is a plugin now, and
//!   "Use your saved relay settings?" after an install.
//!
//! The secrets are the app's to move; nothing here knows the keyring.

use super::{RELAY, relay_plugin_prefs, set, table, table_mut, update};
use crate::appdirs::AppDirs;
use crate::config::{Config, RelayPrefs, RelayResume, relay_prefs};
use toml::{Table, Value};

/// In `[relay_plugin]`: the note was answered.
const NOTE_SEEN: &str = "migrated";
/// The import question was answered, either way.
const IMPORT_ASKED: &str = "import_asked";
/// An old keyring entry could not be deleted.
const OLD_LEFT: &str = "old_sign_in_left";

fn old_table(cfg: &Config) -> Option<&Table> {
    cfg.extra.get(RELAY)?.as_table()
}

fn is_on(t: &Table, key: &str) -> bool {
    t.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Anything but an empty list or text.
fn holds_something(v: &Value) -> bool {
    match v {
        Value::Array(a) => !a.is_empty(),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn needs_settling(t: &Table) -> bool {
    is_on(t, "enabled") || is_on(t, "team") || t.get("resume").is_some_and(holds_something)
}

/// Switches `[relay]` off for a later start of 2.0 to 2.2. `true`: something was on. Takes the
/// config lock and writes only then.
pub fn settle_old_relay(dirs: &AppDirs) -> Result<bool, String> {
    let wanted = |cfg: &Config| old_table(cfg).is_some_and(needs_settling);
    if !wanted(&Config::load(dirs).map_err(|e| e.to_string())?) {
        return Ok(false);
    }
    crate::source::patch_repo::with_lock(dirs, || {
        let mut cfg = Config::load(dirs).map_err(|e| e.to_string())?;
        if !wanted(&cfg) {
            return Ok(false);
        }
        if let Some(Value::Table(t)) = cfg.extra.get_mut(RELAY) {
            // Those versions say from it why sharing is off. Not for See my team alone.
            if is_on(t, "enabled") {
                t.insert("was_on".into(), Value::Boolean(true));
            }
            for key in ["enabled", "team", "consent", "resume"] {
                t.remove(key);
            }
            if t.is_empty() {
                cfg.extra.remove(RELAY);
            }
        }
        cfg.write_locked(dirs).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

/// What is left to ask or offer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Migration {
    /// Show the note: a relay was set up, the plugin is not installed, and nobody answered yet.
    pub note: bool,
    /// Ask "Use your saved relay settings?".
    pub import: bool,
    /// The address and room of `[relay]`, as saved.
    pub address: String,
    pub room: String,
    /// `[relay]` holds something, or the plugin has a secret: "Remove saved relay sign-in" is
    /// offered. The keyring is not opened to find out.
    pub saved: bool,
    /// An old entry could not be deleted from the keyring.
    pub left: bool,
}

/// `installed`: the plugin's package is there and may run.
pub fn migration(cfg: &Config, installed: bool) -> Migration {
    let old = relay_prefs(cfg);
    let answered = |k: &str| table(cfg).is_some_and(|t| is_on(t, k));
    let had = !old.address.is_empty();
    let empty = relay_plugin_prefs(cfg).address.is_empty();
    let import_open = had && empty && !answered(IMPORT_ASKED);
    Migration {
        note: import_open && !installed && !answered(NOTE_SEEN),
        import: import_open && installed,
        saved: old_table(cfg).is_some_and(|t| !t.is_empty())
            || !super::relay_plugin_secrets(cfg).is_empty(),
        left: answered(OLD_LEFT),
        address: old.address,
        room: old.room,
    }
}

fn mark(dirs: &AppDirs, key: &str, on: bool) -> Result<(), String> {
    update(dirs, |cfg| {
        if table(cfg).is_some_and(|t| is_on(t, key)) == on {
            return;
        }
        if on {
            table_mut(cfg).insert(key.into(), Value::Boolean(true));
        } else {
            table_mut(cfg).remove(key);
        }
    })
}

/// The note was answered.
pub fn note_seen(dirs: &AppDirs) -> Result<(), String> {
    mark(dirs, NOTE_SEEN, true)
}

pub fn set_old_left(dirs: &AppDirs, left: bool) -> Result<(), String> {
    mark(dirs, OLD_LEFT, left)
}

/// The import question was answered: `copy` takes the settings over, with sharing and See my team
/// off and nothing to reconnect to. `false`: it was not open any more; nothing is written.
pub fn answer_import(dirs: &AppDirs, copy: bool) -> Result<bool, String> {
    update(dirs, |cfg| {
        if !migration(cfg, true).import {
            return false;
        }
        if copy {
            let old = relay_prefs(cfg);
            let taken = RelayPrefs {
                enabled: false,
                team: false,
                resume: RelayResume::default(),
                ..old
            };
            set(cfg, &taken);
        }
        let t = table_mut(cfg);
        for key in [NOTE_SEEN, IMPORT_ASKED] {
            t.insert(key.into(), Value::Boolean(true));
        }
        true
    })
}

/// `room_id` of `[relay]` goes, with the sign-in it was learned with.
pub fn forget_old_room_id(dirs: &AppDirs) -> Result<(), String> {
    crate::source::patch_repo::with_lock(dirs, || {
        let mut cfg = Config::load(dirs).map_err(|e| e.to_string())?;
        let Some(Value::Table(t)) = cfg.extra.get_mut(RELAY) else {
            return Ok(());
        };
        if t.remove("room_id").is_none() {
            return Ok(());
        }
        if t.is_empty() {
            cfg.extra.remove(RELAY);
        }
        cfg.write_locked(dirs).map_err(|e| e.to_string())
    })
}

/// Empties the address and room (and what belongs to them) of `[relay_plugin]`, for an uninstall
/// that asks for it. `[relay]` is not touched, and neither question is asked again.
pub fn forget_relay_plugin_address(dirs: &AppDirs) -> Result<(), String> {
    update(dirs, |cfg| {
        let old = relay_plugin_prefs(cfg);
        let gone = RelayPrefs {
            enabled: false,
            team: false,
            address: String::new(),
            room: String::new(),
            room_id: None,
            resume: RelayResume::default(),
            ..old
        };
        set(cfg, &gone);
        let t = table_mut(cfg);
        t.remove(super::CONFIRMED);
        for key in [NOTE_SEEN, IMPORT_ASKED] {
            t.insert(key.into(), Value::Boolean(true));
        }
    })
}

#[cfg(test)]
mod tests;
