//! `config.toml` (installs and their ids, default channel) and `outputs.json` (every output
//! we ever wrote), spec 4.2.
//!
//! **Install id.** A random id created when an install is first seen, stored with its last
//! known canonical path. It is not derived from the path, so moving or remounting a prefix
//! does not orphan the profile, overrides and backups.
//!
//! **Re-link.** When discovery finds an install at an unknown path and a stored install's path
//! no longer exists, the two are matched if a loose `global.ini` there is in `outputs.json`
//! (the CLI re-links by itself only on this match), or, weaker, when the channel names and
//! change numbers equal the stored ones (the GUI asks first; [`weak_relink_candidates`]).

use crate::appdirs::AppDirs;
use crate::discovery::Install;
use crate::fsutil::{self, read_json, write_json};
use crate::paths::find_existing_ci;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Newest entries kept in `outputs.json`.
pub const OUTPUTS_KEEP: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_channel: Option<String>,
    #[serde(default)]
    pub installs: Vec<InstallEntry>,
    /// StarOrg Tools environment and what to sync (`[sync]`, [`crate::starorg`]).
    #[serde(default)]
    pub sync: crate::starorg::SyncPrefs,
    /// Keys a newer app version wrote; kept on write.
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstallEntry {
    pub id: String,
    /// Last known canonical library root.
    pub path: PathBuf,
    /// Channel name -> change number at last sight (for the weak re-link match).
    #[serde(default)]
    pub channels: BTreeMap<String, u64>,
}

impl Config {
    pub fn load(dirs: &AppDirs) -> std::io::Result<Self> {
        match fsutil::read_limited(&dirs.config_toml(), 1 << 20)? {
            None => Ok(Self::default()),
            Some(b) => {
                let s = String::from_utf8(b).map_err(std::io::Error::other)?;
                toml::from_str(&s).map_err(|e| {
                    std::io::Error::other(format!("{}: {e}", dirs.config_toml().display()))
                })
            }
        }
    }

    pub fn save(&self, dirs: &AppDirs) -> std::io::Result<()> {
        let s = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        fsutil::write_atomic(&dirs.config_toml(), s.as_bytes())
    }

    pub fn find_by_path(&self, root: &Path) -> Option<&InstallEntry> {
        self.installs.iter().find(|i| i.path == root)
    }
}

fn channel_changes(install: &Install) -> BTreeMap<String, u64> {
    install
        .channels
        .iter()
        .filter_map(|c| Some((c.name.clone(), c.build.as_ref()?.change?)))
        .collect()
}

/// How an install id was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IdOrigin {
    Known,
    /// Matched a stored install whose path is gone, by a loose file in `outputs.json`.
    Relinked {
        old_path: PathBuf,
    },
    New,
}

/// Look up the id of `install` without changing anything. Returns the id (or `None` for an
/// install never seen) and, when it would be re-linked, the stored entry it matches.
pub fn lookup_install(
    config: &Config,
    outputs: &Outputs,
    install: &Install,
) -> Option<(String, IdOrigin)> {
    if let Some(e) = config.find_by_path(&install.root) {
        return Some((e.id.clone(), IdOrigin::Known));
    }
    // Re-link on an outputs.json match only.
    let gone: Vec<&InstallEntry> = config
        .installs
        .iter()
        .filter(|e| !e.path.exists())
        .collect();
    if gone.is_empty() {
        return None;
    }
    for ch in &install.channels {
        let Ok(Some(ini)) = find_existing_ci(&ch.dir, LOOSE_INI) else {
            continue;
        };
        let Ok(sha) = fsutil::sha256_file(&ini) else {
            continue;
        };
        let ids: Vec<&str> = outputs
            .entries
            .iter()
            .filter(|o| o.sha256 == sha)
            .map(|o| o.install_id.as_str())
            .collect();
        if let Some(e) = gone.iter().find(|e| ids.contains(&e.id.as_str())) {
            return Some((
                e.id.clone(),
                IdOrigin::Relinked {
                    old_path: e.path.clone(),
                },
            ));
        }
    }
    None
}

/// Stored installs whose path is gone and whose channel names and change numbers equal the
/// ones found now. The GUI asks "Is this the same install, moved?"; the CLI never re-links on
/// this alone.
pub fn weak_relink_candidates<'a>(config: &'a Config, install: &Install) -> Vec<&'a InstallEntry> {
    let now = channel_changes(install);
    config
        .installs
        .iter()
        .filter(|e| !e.path.exists() && !e.channels.is_empty() && e.channels == now)
        .collect()
}

/// Find or create the id of `install` and save the config. Used by commands that write.
pub fn register_install(
    dirs: &AppDirs,
    config: &mut Config,
    outputs: &Outputs,
    install: &Install,
) -> std::io::Result<(String, IdOrigin)> {
    let (id, origin) = match lookup_install(config, outputs, install) {
        Some(found) => found,
        None => (fsutil::random_id(8), IdOrigin::New),
    };
    let changes = channel_changes(install);
    let before = config.clone();
    match config.installs.iter_mut().find(|e| e.id == id) {
        Some(e) => {
            e.path = install.root.clone();
            e.channels = changes;
        }
        None => config.installs.push(InstallEntry {
            id: id.clone(),
            path: install.root.clone(),
            channels: changes,
        }),
    }
    // Write only when something changed: `apply --if-stale` must stay a cheap no-op.
    if *config != before || !dirs.config_toml().exists() {
        config.save(dirs)?;
    }
    Ok((id, origin))
}

/// `Data/Localization/english/global.ini`, in the spelling the game uses on Windows.
pub const LOOSE_INI: &[&str] = &["Data", "Localization", "english", "global.ini"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outputs {
    /// Newest last.
    #[serde(default)]
    pub entries: Vec<OutputEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputEntry {
    pub sha256: String,
    pub install_id: String,
    pub channel: String,
    pub change: Option<u64>,
    pub time: String,
}

impl Outputs {
    pub fn load(dirs: &AppDirs) -> std::io::Result<Self> {
        Ok(read_json(&dirs.outputs_json())?.unwrap_or_default())
    }

    pub fn contains(&self, sha256: &str) -> bool {
        self.entries.iter().any(|e| e.sha256 == sha256)
    }

    /// Add an entry (moving an existing equal hash to the end) and keep the newest 200.
    pub fn add(&mut self, entry: OutputEntry) {
        self.entries.retain(|e| {
            !(e.sha256 == entry.sha256
                && e.install_id == entry.install_id
                && e.channel == entry.channel)
        });
        self.entries.push(entry);
        if self.entries.len() > OUTPUTS_KEEP {
            let drop = self.entries.len() - OUTPUTS_KEEP;
            self.entries.drain(..drop);
        }
    }

    pub fn save(&self, dirs: &AppDirs) -> std::io::Result<()> {
        write_json(&dirs.outputs_json(), self)
    }
}

/// `[data] prebuilt_dumps` in `config.toml`: Settings -> Game data -> "Download prebuilt
/// game data" (on unless set to false). The app downloads with it; the command-line tool and
/// the MCP server read it only to know whether a dataset the app downloaded may be served.
pub fn prebuilt_dumps(cfg: &Config) -> bool {
    cfg.extra
        .get("data")
        .and_then(|t| t.as_table())
        .and_then(|t| t.get("prebuilt_dumps"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(true)
}

/// Set `[data] prebuilt_dumps` (the default, on, is stored as no key).
pub fn set_prebuilt_dumps(cfg: &mut Config, on: bool) {
    let t = cfg
        .extra
        .entry("data")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    if on {
        t.remove("prebuilt_dumps");
    } else {
        t.insert("prebuilt_dumps".into(), toml::Value::Boolean(false));
    }
    if t.is_empty() {
        cfg.extra.remove("data");
    }
}

/// `[window]` in `config.toml`: Settings -> Window in the app (the command-line tool never
/// reads it). Every switch is off unless set to true; off is stored as no key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowPrefs {
    /// `close_to_tray`: closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// `minimize_to_tray`: minimizing the window hides it to the tray.
    pub minimize_to_tray: bool,
    /// `start_minimized`: the app starts without showing its window.
    pub start_minimized: bool,
}

impl WindowPrefs {
    /// Any switch on: the app keeps a tray icon.
    pub fn any(&self) -> bool {
        self.close_to_tray || self.minimize_to_tray || self.start_minimized
    }

    fn keys(&self) -> [(&'static str, bool); 3] {
        [
            ("close_to_tray", self.close_to_tray),
            ("minimize_to_tray", self.minimize_to_tray),
            ("start_minimized", self.start_minimized),
        ]
    }
}

/// The `[window]` switches (a missing or non-boolean key is off).
pub fn window_prefs(cfg: &Config) -> WindowPrefs {
    let t = cfg.extra.get("window").and_then(|t| t.as_table());
    let on = |k: &str| {
        t.and_then(|t| t.get(k))
            .and_then(toml::Value::as_bool)
            .unwrap_or(false)
    };
    WindowPrefs {
        close_to_tray: on("close_to_tray"),
        minimize_to_tray: on("minimize_to_tray"),
        start_minimized: on("start_minimized"),
    }
}

/// Set the `[window]` switches; other keys in the table stay.
pub fn set_window_prefs(cfg: &mut Config, p: WindowPrefs) {
    let t = cfg
        .extra
        .entry("window")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !t.is_table() {
        *t = toml::Value::Table(toml::Table::new());
    }
    let t = t.as_table_mut().expect("table");
    for (k, on) in p.keys() {
        if on {
            t.insert(k.into(), toml::Value::Boolean(true));
        } else {
            t.remove(k);
        }
    }
    if t.is_empty() {
        cfg.extra.remove("window");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prebuilt_dumps_is_on_unless_turned_off() {
        let mut c = Config::default();
        assert!(prebuilt_dumps(&c));
        set_prebuilt_dumps(&mut c, false);
        assert!(!prebuilt_dumps(&c));
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[data]") && text.contains("prebuilt_dumps = false"),
            "{text}"
        );
        set_prebuilt_dumps(&mut c, true);
        assert!(prebuilt_dumps(&c) && c.extra.is_empty());
    }

    #[test]
    fn window_prefs_are_off_unless_turned_on() {
        let mut c = Config::default();
        assert_eq!(window_prefs(&c), WindowPrefs::default());
        assert!(!window_prefs(&c).any());
        let on = WindowPrefs {
            close_to_tray: true,
            minimize_to_tray: false,
            start_minimized: true,
        };
        set_window_prefs(&mut c, on);
        assert_eq!(window_prefs(&c), on);
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[window]")
                && text.contains("close_to_tray = true")
                && text.contains("start_minimized = true")
                && !text.contains("minimize_to_tray"),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(window_prefs(&back), on);
        set_window_prefs(&mut c, WindowPrefs::default());
        assert!(c.extra.is_empty());
        // Hand edits: a non-boolean is off, a key the app does not know stays.
        let mut hand: Config =
            toml::from_str("[window]\nclose_to_tray = \"yes\"\nfuture = 1\n").unwrap();
        assert!(!window_prefs(&hand).any());
        set_window_prefs(&mut hand, WindowPrefs::default());
        assert!(toml::to_string(&hand).unwrap().contains("future = 1"));
    }

    #[test]
    fn config_keeps_unknown_keys() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        std::fs::create_dir_all(&dirs.config).unwrap();
        std::fs::write(
            dirs.config_toml(),
            "future_switch = true\n[[installs]]\nid = \"abc\"\npath = \"/x\"\n",
        )
        .unwrap();
        let c = Config::load(&dirs).unwrap();
        assert_eq!(c.installs[0].id, "abc");
        c.save(&dirs).unwrap();
        let again = std::fs::read_to_string(dirs.config_toml()).unwrap();
        assert!(again.contains("future_switch = true"), "{again}");
    }

    #[test]
    fn outputs_keep_newest_200() {
        let mut o = Outputs::default();
        for i in 0..250 {
            o.add(OutputEntry {
                sha256: format!("{i}"),
                install_id: "a".into(),
                channel: "LIVE".into(),
                change: None,
                time: String::new(),
            });
        }
        assert_eq!(o.entries.len(), 200);
        assert!(o.contains("249") && !o.contains("49"));
    }
}
