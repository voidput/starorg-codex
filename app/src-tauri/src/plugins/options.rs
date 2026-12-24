//! Where the app keeps plugin options (v2-plugin-host.md, "Options"): `[plugins."<id>"]` in
//! `config.toml` for the real backend, memory for the mock. Read once and kept: only the app
//! writes the table, under the backend's config lock.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use starorg_core::appdirs::AppDirs;
use starorg_core::config::{self, Config};
use starorg_plugin_host::OptionStore;

/// `config.toml`'s `[plugins]` table.
pub struct ConfigOptions {
    dirs: AppDirs,
    /// The backend's config lock (`RealBackend::config_lock`): every config.toml write holds it.
    writes: Arc<Mutex<()>>,
    /// The saved values, read at the first call.
    seen: Mutex<Option<BTreeMap<String, BTreeMap<String, bool>>>>,
}

impl ConfigOptions {
    pub fn new(dirs: AppDirs, writes: Arc<Mutex<()>>) -> Self {
        Self {
            dirs,
            writes,
            seen: Mutex::new(None),
        }
    }

    fn table(&self, id: &str) -> Option<BTreeMap<String, bool>> {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        let all = seen.get_or_insert_with(BTreeMap::new);
        if let Some(t) = all.get(id) {
            return Some(t.clone());
        }
        let cfg = Config::load(&self.dirs).ok()?;
        let t = config::plugin_options(&cfg, id)?;
        all.insert(id.to_string(), t.clone());
        Some(t)
    }

    /// Whether plugin `id` has a table at all (an option was ever saved).
    pub fn has(&self, id: &str) -> bool {
        self.table(id).is_some()
    }

    /// Saves several values of one plugin at once.
    pub fn save(&self, id: &str, values: &[(&str, bool)]) -> Result<(), String> {
        let _w = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        let mut cfg = Config::load(&self.dirs).map_err(|e| e.to_string())?;
        config::set_plugin_options(&mut cfg, id, values);
        cfg.save(&self.dirs).map_err(|e| e.to_string())?;
        let t = config::plugin_options(&cfg, id).unwrap_or_default();
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(BTreeMap::new)
            .insert(id.to_string(), t);
        Ok(())
    }
}

impl OptionStore for ConfigOptions {
    fn get(&self, plugin: &str, key: &str) -> Option<bool> {
        self.table(plugin)?.get(key).copied()
    }

    fn set(&self, plugin: &str, key: &str, on: bool) -> Result<(), String> {
        self.save(plugin, &[(key, on)])
    }
}

/// The mock's options: memory only.
#[derive(Default)]
pub struct MemOptions(Mutex<BTreeMap<(String, String), bool>>);

impl OptionStore for MemOptions {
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
    }
}
