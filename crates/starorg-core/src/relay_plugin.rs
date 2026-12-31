//! `[relay_plugin]` in `config.toml`: the host-owned settings of the Telemetry relay as a
//! sandboxed plugin (docs/plans/specs/relay-plugin.md). It never touches `[relay]`, the table of
//! the built-in relay, and `[relay]` never counts here.
//!
//! The same settings as [`RelayPrefs`], under their own names: `sharing` and `name` where
//! `[relay]` has `enabled` and `member_name`. `sharing` counts only with `consent = 3`, the
//! question asked for the plugin. There is no `plugin` and no `was_on`: the switch is an option of
//! the plugin host. Keys of this table that are not known here stay as they are.

use crate::appdirs::AppDirs;
use crate::config::{Config, RELAY_CONSENT, RelayPrefs, relay_prefs, set_relay_prefs};
use toml::{Table, Value};

pub mod old;

/// The table's key in [`Config::extra`].
pub const RELAY_PLUGIN: &str = "relay_plugin";
/// What `consent` must be for sharing to run: the question asked for the sandboxed plugin.
pub const RELAY_PLUGIN_CONSENT: u32 = 3;

/// The table of [`RelayPrefs`]' own reader and writer.
const RELAY: &str = "relay";
/// (here, in `[relay]`)
const RENAMED: [(&str, &str); 2] = [("sharing", "enabled"), ("name", "member_name")];
/// Every other key [`RelayPrefs`] has here.
const SAME: [&str; 8] = [
    "team",
    "address",
    "room",
    "room_id",
    "groups",
    "on_start",
    "leave_after_min",
    "resume",
];
const CONFIRMED: &str = "confirmed";
const SECRETS: &str = "secrets";

fn table(cfg: &Config) -> Option<&Table> {
    cfg.extra.get(RELAY_PLUGIN)?.as_table()
}

/// The settings; a missing or mistyped key is off or empty. `plugin` is always `false`: not
/// kept here.
pub fn relay_plugin_prefs(cfg: &Config) -> RelayPrefs {
    let Some(t) = table(cfg) else {
        return RelayPrefs::default();
    };
    let mut old = Table::new();
    for (here, there) in RENAMED.into_iter().chain(SAME.map(|k| (k, k))) {
        if let Some(v) = t.get(here) {
            old.insert(there.into(), v.clone());
        }
    }
    let asked = t.get("consent").and_then(Value::as_integer) == Some(RELAY_PLUGIN_CONSENT.into());
    if asked {
        old.insert("consent".into(), Value::Integer(RELAY_CONSENT.into()));
    } else {
        old.remove("enabled");
    }
    let mut as_old = Config::default();
    as_old.extra.insert(RELAY.into(), Value::Table(old));
    relay_prefs(&as_old)
}

fn set(cfg: &mut Config, p: &RelayPrefs) {
    let mut as_old = Config::default();
    // Without a consent `sharing` is not kept either.
    let p = RelayPrefs {
        plugin: false,
        was_on: false,
        enabled: p.sharing(),
        ..p.clone()
    };
    set_relay_prefs(&mut as_old, &p);
    let mut old = match as_old.extra.remove(RELAY) {
        Some(Value::Table(t)) => t,
        _ => Table::new(),
    };
    let t = table_mut(cfg);
    for (here, there) in RENAMED.into_iter().chain(SAME.map(|k| (k, k))) {
        match old.remove(there) {
            Some(v) => t.insert(here.into(), v),
            None => t.remove(here),
        };
    }
    if p.enabled {
        t.insert(
            "consent".into(),
            Value::Integer(RELAY_PLUGIN_CONSENT.into()),
        );
    } else {
        t.remove("consent");
    }
}

fn table_mut(cfg: &mut Config) -> &mut Table {
    let v = cfg
        .extra
        .entry(RELAY_PLUGIN)
        .or_insert_with(|| Value::Table(Table::new()));
    if !v.is_table() {
        *v = Value::Table(Table::new());
    }
    v.as_table_mut().expect("just made one")
}

/// Changes only this table, under the lock [`Config::save`] holds; writes nothing when `f`
/// changed nothing.
fn update<T>(dirs: &AppDirs, f: impl FnOnce(&mut Config) -> T) -> Result<T, String> {
    crate::source::patch_repo::with_lock(dirs, || {
        let mut cfg = Config::load(dirs).map_err(|e| e.to_string())?;
        let before = cfg.extra.get(RELAY_PLUGIN).cloned();
        let out = f(&mut cfg);
        if table(&cfg).is_some_and(Table::is_empty) {
            cfg.extra.remove(RELAY_PLUGIN);
        }
        if cfg.extra.get(RELAY_PLUGIN) != before.as_ref() {
            cfg.write_locked(dirs).map_err(|e| e.to_string())?;
        }
        Ok(out)
    })
}

/// Changes the settings of `[relay_plugin]`, read and written under the config lock.
pub fn update_relay_plugin_prefs<T>(
    dirs: &AppDirs,
    f: impl FnOnce(&mut RelayPrefs) -> T,
) -> Result<T, String> {
    update(dirs, |cfg| {
        let before = relay_plugin_prefs(cfg);
        let mut p = before.clone();
        let out = f(&mut p);
        if p != before {
            set(cfg, &p);
        }
        out
    })
}

/// The kinds of address on the user's own network that they confirmed for `origin`:
/// `(private, loopback)`. A confirmation is for one address and gone with it.
pub fn relay_plugin_confirmed(cfg: &Config, origin: &str) -> (bool, bool) {
    let Some(c) = table(cfg).and_then(|t| t.get(CONFIRMED)?.as_table()) else {
        return (false, false);
    };
    if c.get("address").and_then(Value::as_str) != Some(origin) {
        return (false, false);
    }
    let on = |k: &str| c.get(k).and_then(Value::as_bool).unwrap_or(false);
    (on("private"), on("loopback"))
}

/// Keeps what the user confirmed for `origin`, in place of what was confirmed for another one.
pub fn confirm_relay_plugin_address(
    dirs: &AppDirs,
    origin: &str,
    (private, loopback): (bool, bool),
) -> Result<(), String> {
    update(dirs, |cfg| {
        let mut c = Table::new();
        c.insert("address".into(), Value::String(origin.into()));
        c.insert("private".into(), Value::Boolean(private));
        c.insert("loopback".into(), Value::Boolean(loopback));
        table_mut(cfg).insert(CONFIRMED.into(), Value::Table(c));
    })
}

/// The names of the plugin's keyring entries (hashes, no secret and no address), so that a
/// removal finds the ones of an address that is not set any more.
pub fn relay_plugin_secrets(cfg: &Config) -> Vec<String> {
    let list = table(cfg).and_then(|t| t.get(SECRETS)?.as_array());
    let names = list.into_iter().flatten().filter_map(Value::as_str);
    names.map(str::to_string).collect()
}

/// Adds or removes one name of [`relay_plugin_secrets`].
pub fn note_relay_plugin_secret(dirs: &AppDirs, name: &str, kept: bool) -> Result<(), String> {
    update(dirs, |cfg| {
        let mut names = relay_plugin_secrets(cfg);
        if names.iter().any(|n| n == name) == kept {
            return;
        }
        names.retain(|n| n != name);
        if kept {
            names.push(name.into());
        }
        if names.is_empty() {
            table_mut(cfg).remove(SECRETS);
        } else {
            let names = names.into_iter().map(Value::String).collect();
            table_mut(cfg).insert(SECRETS.into(), Value::Array(names));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{RelayLeaveAfter, RelayOnStart, RelayResume, update_relay_prefs};

    fn dirs(root: &std::path::Path) -> AppDirs {
        AppDirs::under(root)
    }

    fn all() -> RelayPrefs {
        RelayPrefs {
            address: "https://relay.example".into(),
            room: "Blue".into(),
            room_id: Some("0123456789abcdef0123456789abcdef".into()),
            member_name: Some("Test Pilot".into()),
            team: true,
            on_start: RelayOnStart::Reconnect,
            leave_after: RelayLeaveAfter::minutes(5),
            resume: RelayResume {
                share: true,
                team: false,
            },
            ..RelayPrefs::default()
        }
        .switched(true)
    }

    #[test]
    fn the_settings_come_back_and_the_old_table_is_not_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        update_relay_prefs(&dirs, |p| {
            p.address = "https://old.example".into();
            p.plugin = true;
        })
        .unwrap();
        // Nothing of the old table counts here.
        let read = |d: &AppDirs| relay_plugin_prefs(&Config::load(d).unwrap());
        assert_eq!(read(&dirs), RelayPrefs::default());

        // A copy that is saved later keeps what is written here, as for `[relay]`.
        let stale = Config::load(&dirs).unwrap();
        update_relay_plugin_prefs(&dirs, |p| *p = all()).unwrap();
        stale.save(&dirs).unwrap();
        assert_eq!(read(&dirs), all());
        let cfg = Config::load(&dirs).unwrap();
        let t = cfg.extra[RELAY_PLUGIN].as_table().unwrap();
        assert_eq!(t["consent"].as_integer(), Some(3));
        assert_eq!(t["sharing"].as_bool(), Some(true));
        assert!(!t.contains_key("enabled") && !t.contains_key("plugin"));
        assert_eq!(relay_prefs(&cfg).address, "https://old.example");
        assert!(relay_prefs(&cfg).plugin && !relay_prefs(&cfg).enabled);

        update_relay_plugin_prefs(&dirs, |p| *p = p.clone().switched(false)).unwrap();
        let cfg = Config::load(&dirs).unwrap();
        let t = cfg.extra[RELAY_PLUGIN].as_table().unwrap();
        assert!(!t.contains_key("sharing") && !t.contains_key("consent"));
    }

    /// Only the plugin's own question counts: not 2, not a later number, not none.
    #[test]
    fn only_consent_three_counts() {
        for (consent, on) in [("", false), ("consent = 2", false), ("consent = 3", true)] {
            let text = format!("[relay_plugin]\nsharing = true\n{consent}\nmigrated = true\n");
            let cfg: Config = toml::from_str(&text).unwrap();
            let p = relay_plugin_prefs(&cfg);
            assert_eq!((p.enabled, p.sharing()), (on, on), "{consent}");
        }
    }

    #[test]
    fn unknown_keys_confirmations_and_names_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        update(&dirs, |cfg| {
            table_mut(cfg).insert("migrated".into(), Value::Boolean(true));
        })
        .unwrap();
        confirm_relay_plugin_address(&dirs, "http://localhost:1234", (false, true)).unwrap();
        note_relay_plugin_secret(&dirs, "aa", true).unwrap();
        note_relay_plugin_secret(&dirs, "bb", true).unwrap();
        note_relay_plugin_secret(&dirs, "aa", true).unwrap();
        note_relay_plugin_secret(&dirs, "aa", false).unwrap();
        update_relay_plugin_prefs(&dirs, |p| *p = all()).unwrap();
        update_relay_plugin_prefs(&dirs, |p| *p = RelayPrefs::default()).unwrap();
        let cfg = Config::load(&dirs).unwrap();
        assert_eq!(table(&cfg).unwrap()["migrated"].as_bool(), Some(true));
        let confirmed = |o| relay_plugin_confirmed(&cfg, o);
        assert_eq!(confirmed("http://localhost:1234"), (false, true));
        assert_eq!(confirmed("http://localhost:1235"), (false, false));
        assert_eq!(relay_plugin_secrets(&cfg), ["bb"]);
    }
}
