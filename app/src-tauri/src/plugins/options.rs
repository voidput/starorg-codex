//! Where the app keeps plugin options (v2-plugin-host.md, "Options"): `[plugins."<id>"]` in
//! `config.toml` for the real backend, memory for the mock. Read once and kept: only the app
//! writes the table, under the backend's config lock.
//!
//! A plugin whose options replace an older switch has a legacy value
//! ([`ConfigOptions::set_legacy`]): until its table exists, its options read as that value.
//! The first write of any of them, or [`ConfigOptions::freeze`], saves them all with their
//! current values first, so nothing flips later.
//!
//! An unreadable `config.toml` reads as no saved values and is not read again until the file
//! changes (time or size) or [`RETRY`] has passed: a plugin may ask every moment.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use starorg_core::appdirs::AppDirs;
use starorg_core::config::{self, Config};
use starorg_plugin_host::OptionStore;

/// `config.toml`'s `[plugins]` table.
pub struct ConfigOptions {
    dirs: AppDirs,
    /// The backend's config lock (`RealBackend::config_lock`): every config.toml write holds it.
    writes: Arc<Mutex<()>>,
    /// Per plugin, its saved values (`None`: no table), read at its first call.
    seen: Mutex<BTreeMap<String, Option<BTreeMap<String, bool>>>>,
    /// Per plugin: its option keys and the value they take until its table exists.
    legacy: Mutex<BTreeMap<String, (Vec<String>, bool)>>,
    /// Per plugin, its saved choices (text values), read at its first call.
    choices: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
    /// The last read that failed: when, and the file as it was then.
    failed: Mutex<Option<(Instant, Option<Stamp>)>>,
    /// How long a failed read stands while the file does not change.
    retry: Duration,
}

/// After a failed read, `config.toml` is read again no sooner than this unless it changed.
pub const RETRY: Duration = Duration::from_secs(5);

/// What tells a changed file: its modification time and size.
type Stamp = (SystemTime, u64);

fn stamp(path: &std::path::Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl ConfigOptions {
    pub fn new(dirs: AppDirs, writes: Arc<Mutex<()>>) -> Self {
        Self {
            dirs,
            writes,
            seen: Mutex::default(),
            legacy: Mutex::default(),
            choices: Mutex::default(),
            failed: Mutex::default(),
            retry: RETRY,
        }
    }

    /// `config.toml` for the read side, or `None` while it is unreadable. A failure is kept:
    /// the file is not read (nor parsed) again until it changes or `retry` has passed.
    fn load(&self) -> Option<Config> {
        let now = stamp(&self.dirs.config_toml());
        let mut failed = self.failed.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, was)) = &*failed
            && *was == now
            && at.elapsed() < self.retry
        {
            return None;
        }
        match Config::load(&self.dirs) {
            Ok(c) => {
                *failed = None;
                Some(c)
            }
            Err(_) => {
                *failed = Some((Instant::now(), now));
                None
            }
        }
    }

    /// Until plugin `id` has a table, its `keys` read as `on` (Developer tools: Developer
    /// mode's value at start; the backend freezes before Developer mode changes).
    pub fn set_legacy(&self, id: &str, keys: &[&str], on: bool) {
        self.legacy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                id.to_string(),
                (keys.iter().map(|k| (*k).to_string()).collect(), on),
            );
    }

    fn legacy(&self, id: &str) -> Option<(Vec<String>, bool)> {
        self.legacy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
    }

    /// Saves plugin `id`'s legacy values when it has no table yet; nothing otherwise.
    pub fn freeze(&self, id: &str) -> Result<(), String> {
        self.save(id, &[])
    }

    fn table(&self, id: &str) -> Option<BTreeMap<String, bool>> {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = seen.get(id) {
            return t.clone();
        }
        // An unreadable file is not kept per plugin: once it changes it is read again.
        let cfg = self.load()?;
        let t = config::plugin_options(&cfg, id);
        seen.insert(id.to_string(), t.clone());
        t
    }

    /// Whether plugin `id` has a table at all (an option was ever saved).
    pub fn has(&self, id: &str) -> bool {
        self.table(id).is_some()
    }

    /// Saves several values of one plugin at once; with no table yet, its legacy values
    /// first. Nothing is written when there is nothing to save.
    pub fn save(&self, id: &str, values: &[(&str, bool)]) -> Result<(), String> {
        self.write(id, values, None)
    }

    /// The one write path for switches and choices: with no table yet, plugin `id`'s legacy
    /// switches are saved first, so a first write of either kind never flips them to the
    /// manifest defaults.
    fn write(
        &self,
        id: &str,
        values: &[(&str, bool)],
        choice: Option<(&str, &str)>,
    ) -> Result<(), String> {
        let legacy = self.legacy(id).filter(|_| !self.has(id));
        if values.is_empty() && choice.is_none() && legacy.is_none() {
            return Ok(());
        }
        let _w = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        let mut cfg = Config::load(&self.dirs).map_err(|e| e.to_string())?;
        if let Some((keys, on)) = &legacy {
            let all: Vec<(&str, bool)> = keys.iter().map(|k| (k.as_str(), *on)).collect();
            config::set_plugin_options(&mut cfg, id, &all);
        }
        config::set_plugin_options(&mut cfg, id, values);
        if let Some((key, value)) = choice {
            config::set_plugin_choice(&mut cfg, id, key, value);
        }
        cfg.save(&self.dirs).map_err(|e| e.to_string())?;
        let t = config::plugin_options(&cfg, id).unwrap_or_default();
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_string(), Some(t));
        self.choices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_string(), config::plugin_choices(&cfg, id));
        Ok(())
    }
}

impl OptionStore for ConfigOptions {
    fn get(&self, plugin: &str, key: &str) -> Option<bool> {
        match self.table(plugin) {
            Some(t) => t.get(key).copied(),
            None => self
                .legacy(plugin)
                .and_then(|(keys, on)| keys.iter().any(|k| k == key).then_some(on)),
        }
    }

    fn set(&self, plugin: &str, key: &str, on: bool) -> Result<(), String> {
        self.save(plugin, &[(key, on)])
    }

    fn keys(&self, plugin: &str) -> Vec<String> {
        let table = self.table(plugin).unwrap_or_default();
        table.into_keys().collect()
    }

    /// Read once per plugin and kept, as the switches are: a plugin may read it every moment.
    fn get_choice(&self, plugin: &str, key: &str) -> Option<String> {
        let mut c = self.choices.lock().unwrap_or_else(|e| e.into_inner());
        if !c.contains_key(plugin) {
            // An unreadable file is not kept per plugin: once it changes it is read again.
            let cfg = self.load()?;
            c.insert(plugin.to_string(), config::plugin_choices(&cfg, plugin));
        }
        c.get(plugin)?.get(key).cloned()
    }

    fn set_choice(&self, plugin: &str, key: &str, value: &str) -> Result<(), String> {
        self.write(plugin, &[], Some((key, value)))
    }
}

/// The mock's options: memory only.
#[derive(Default)]
pub struct MemOptions(
    Mutex<BTreeMap<(String, String), bool>>,
    Mutex<BTreeMap<(String, String), String>>,
);

impl OptionStore for MemOptions {
    fn keys(&self, plugin: &str) -> Vec<String> {
        let all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let own = all.keys().filter(|(p, _)| p == plugin);
        own.map(|(_, key)| key.clone()).collect()
    }

    fn get(&self, plugin: &str, key: &str) -> Option<bool> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(plugin.to_string(), key.to_string()))
            .copied()
    }

    fn set(&self, plugin: &str, key: &str, on: bool) -> Result<(), String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((plugin.to_string(), key.to_string()), on);
        Ok(())
    }

    fn get_choice(&self, plugin: &str, key: &str) -> Option<String> {
        self.1
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(plugin.to_string(), key.to_string()))
            .cloned()
    }

    fn set_choice(&self, plugin: &str, key: &str, value: &str) -> Result<(), String> {
        self.1
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((plugin.to_string(), key.to_string()), value.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_options_are_saved_in_config_toml_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        let o = ConfigOptions::new(dirs.clone(), Arc::default());
        assert!(!o.has("tools.starorg.devtools"));
        assert_eq!(o.get("tools.starorg.devtools", "model_exports"), None);
        o.set("tools.starorg.devtools", "model_exports", true)
            .unwrap();
        assert!(o.has("tools.starorg.devtools"));
        // A new store (the next start) reads the file.
        let again = ConfigOptions::new(dirs.clone(), Arc::default());
        assert_eq!(
            again.get("tools.starorg.devtools", "model_exports"),
            Some(true)
        );
        let text = std::fs::read_to_string(dirs.config_toml()).unwrap();
        assert!(
            text.contains("[plugins.\"tools.starorg.devtools\"]"),
            "{text}"
        );
        // A choice beside the switches, read back by the next start; the switches stay.
        assert_eq!(again.get_choice("tools.starorg.nav", "arrive"), None);
        again
            .set_choice("tools.starorg.nav", "arrive", "5 km")
            .unwrap();
        let third = ConfigOptions::new(dirs.clone(), Arc::default());
        assert_eq!(
            third.get_choice("tools.starorg.nav", "arrive").as_deref(),
            Some("5 km")
        );
        assert_eq!(
            third.get("tools.starorg.devtools", "model_exports"),
            Some(true)
        );
    }

    /// The Developer tools migration: Developer mode on before options existed gives both
    /// exports on; the first write (one option, or a freeze before Developer mode changes)
    /// saves both, so they no longer follow it.
    #[test]
    fn legacy_values_hold_until_the_first_write_saves_them_all() {
        const ID: &str = "tools.starorg.devtools";
        const KEYS: [&str; 2] = ["model_exports", "sound_exports"];
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());

        let o = ConfigOptions::new(dirs.clone(), Arc::default());
        o.set_legacy(ID, &KEYS, true);
        assert_eq!(o.get(ID, "model_exports"), Some(true));
        assert_eq!(o.get(ID, "sound_exports"), Some(true));
        assert_eq!(o.get(ID, "other"), None);
        assert!(!dirs.config_toml().exists(), "reading writes nothing");
        o.set(ID, "model_exports", false).unwrap();
        let again = ConfigOptions::new(dirs.clone(), Arc::default());
        // Developer mode is off at the next start: the saved values win.
        again.set_legacy(ID, &KEYS, false);
        assert_eq!(again.get(ID, "model_exports"), Some(false));
        assert_eq!(again.get(ID, "sound_exports"), Some(true));

        // Developer mode was off: a freeze saves both off, and turning it on changes nothing.
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        let o = ConfigOptions::new(dirs.clone(), Arc::default());
        o.set_legacy(ID, &KEYS, false);
        o.freeze(ID).unwrap();
        let again = ConfigOptions::new(dirs.clone(), Arc::default());
        again.set_legacy(ID, &KEYS, true);
        assert_eq!(again.get(ID, "model_exports"), Some(false));
        assert_eq!(again.get(ID, "sound_exports"), Some(false));
        // A freeze with a table already there writes nothing new.
        let before = std::fs::read_to_string(dirs.config_toml()).unwrap();
        again.freeze(ID).unwrap();
        assert_eq!(std::fs::read_to_string(dirs.config_toml()).unwrap(), before);
    }

    /// A made-up plugin with legacy switches and a choice: saving the choice first keeps the
    /// switches at their legacy values (they are saved with it), not the manifest defaults.
    #[test]
    fn a_choice_saved_first_keeps_the_legacy_switches() {
        const ID: &str = "test.both";
        const KEYS: [&str; 2] = ["one", "two"];
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        let o = ConfigOptions::new(dirs.clone(), Arc::default());
        o.set_legacy(ID, &KEYS, true);
        o.set_choice(ID, "mode", "fast").unwrap();
        assert_eq!(o.get(ID, "one"), Some(true));
        assert_eq!(o.get(ID, "two"), Some(true));
        // The next start, with the legacy value changed: the saved switches win.
        let again = ConfigOptions::new(dirs.clone(), Arc::default());
        again.set_legacy(ID, &KEYS, false);
        assert_eq!(again.get(ID, "one"), Some(true));
        assert_eq!(again.get(ID, "two"), Some(true));
        assert_eq!(again.get_choice(ID, "mode").as_deref(), Some("fast"));
        // A plugin without legacy switches: the choice alone.
        again.set_choice("test.plain", "mode", "slow").unwrap();
        assert_eq!(again.get("test.plain", "one"), None);
        assert_eq!(
            again.get_choice("test.plain", "mode").as_deref(),
            Some("slow")
        );
    }

    /// An unreadable config.toml (the nav thread asks every 250 ms) is read once; not again
    /// while the file is the same, again once it changes or the back-off has passed.
    #[test]
    fn an_unreadable_file_is_not_read_again_until_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        let path = dirs.config_toml();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bad = "[plugins.\"test.p\"\nmode = 'x'\n";
        let good = "[plugins.\"test.p\"]\nmode = \"x\"";
        assert_eq!(bad.len(), good.len(), "same size: only the time tells");
        std::fs::write(&path, bad).unwrap();
        let then = std::fs::metadata(&path).unwrap().modified().unwrap();
        let o = ConfigOptions::new(dirs.clone(), Arc::default());
        assert_eq!(o.get_choice("test.p", "mode"), None);
        // Mended behind its back, same size and time: the failure stands (not read again).
        std::fs::write(&path, good).unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(then).unwrap();
        assert_eq!(o.get_choice("test.p", "mode"), None);
        assert_eq!(o.get("test.p", "other"), None);
        // The file changes: read again.
        f.set_modified(then + Duration::from_secs(2)).unwrap();
        assert_eq!(o.get_choice("test.p", "mode").as_deref(), Some("x"));

        // With no back-off, the same unchanged file is read again at once.
        std::fs::write(&path, bad).unwrap();
        let then = std::fs::metadata(&path).unwrap().modified().unwrap();
        let o = ConfigOptions {
            retry: Duration::ZERO,
            ..ConfigOptions::new(dirs.clone(), Arc::default())
        };
        assert_eq!(o.get_choice("test.p", "mode"), None);
        std::fs::write(&path, good).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(then)
            .unwrap();
        assert_eq!(o.get_choice("test.p", "mode").as_deref(), Some("x"));
    }
}
