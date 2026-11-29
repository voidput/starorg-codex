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
    /// Patch repos (`[patch_repos]`): the download switch, the official repo's switch and the
    /// added repos. Changed only under [`AppDirs::patch_repos_lock`].
    #[serde(default, skip_serializing_if = "PatchRepos::is_default")]
    pub patch_repos: PatchRepos,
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

    /// Write `config.toml` with every table but `[patch_repos]`, which is kept as it is on
    /// disk: that table changes only through
    /// [`update_config`](crate::source::patch_repo::update_config), so a copy loaded before
    /// someone added or switched a repo cannot undo that. Holds the patch-repos lock.
    pub fn save(&self, dirs: &AppDirs) -> std::io::Result<()> {
        crate::source::patch_repo::with_lock(dirs, || {
            let mut out = self.clone();
            if let Ok(disk) = Self::load(dirs) {
                out.patch_repos = disk.patch_repos;
            }
            out.write_locked(dirs).map_err(|e| e.to_string())
        })
        .map_err(std::io::Error::other)
    }

    /// Write `config.toml` as it is, `[patch_repos]` included. Call only under the
    /// patch-repos lock, with a copy loaded under it.
    pub(crate) fn write_locked(&self, dirs: &AppDirs) -> std::io::Result<()> {
        let s = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        fsutil::write_atomic(&dirs.config_toml(), s.as_bytes())
    }

    pub fn find_by_path(&self, root: &Path) -> Option<&InstallEntry> {
        self.installs.iter().find(|i| i.path == root)
    }
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// `[patch_repos]` in `config.toml` (spec patch-repos, Settings and storage). The two
/// switches are on by default and written only when off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchRepos {
    /// The master switch: off means no request for any repo. Pinned content keeps applying.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub download: bool,
    /// The official repo's switch: off, its patches are not applied (nor requested).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub official: bool,
    /// Added repos, in list order (the order between them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repo: Vec<RepoEntry>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl Default for PatchRepos {
    fn default() -> Self {
        Self {
            download: true,
            official: true,
            repo: Vec::new(),
            extra: toml::Table::new(),
        }
    }
}

/// One added repo, `[[patch_repos.repo]]`. A new one starts switched off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepoEntry {
    pub url: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl PatchRepos {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The added repos whose address checks, in list order, with their switch. An address
    /// that fails, repeats an earlier key, is the official repo, or comes after the first
    /// [`MAX_ADDED_REPOS`](crate::source::patch_repo::MAX_ADDED_REPOS) is left out (it is
    /// never requested) and reported with its error.
    pub fn added(
        &self,
    ) -> (
        Vec<(crate::source::patch_repo::RepoAddr, bool)>,
        Vec<crate::patch::PatchFileError>,
    ) {
        use crate::source::patch_repo::{MAX_ADDED_REPOS, RepoAddr};
        let mut ok: Vec<(RepoAddr, bool)> = Vec::new();
        let mut bad = Vec::new();
        for e in &self.repo {
            let error = match RepoAddr::parse(&e.url) {
                Err(error) => error,
                Ok(a) if a.is_official() => "already there as the official repository".into(),
                Ok(a) if ok.iter().any(|(b, _)| *b == a) => "already in the list".into(),
                Ok(_) if ok.len() >= MAX_ADDED_REPOS => {
                    format!("more than {MAX_ADDED_REPOS} added repositories; this one is ignored")
                }
                Ok(a) => {
                    ok.push((a, e.enabled));
                    continue;
                }
            };
            bad.push(crate::patch::PatchFileError {
                name: e.url.clone(),
                error,
            });
        }
        (ok, bad)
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
    fn save_keeps_the_patch_repos_on_disk() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        // A copy loaded before `repos add` (another window, the command-line tool) ...
        let mut stale = Config::load(&dirs).unwrap();
        crate::source::patch_repo::update_config(&dirs, |p| {
            p.download = false;
            p.repo.push(RepoEntry {
                url: "https://github.com/someorg/their-patches".into(),
                enabled: false,
                extra: toml::Table::new(),
            });
            Ok(())
        })
        .unwrap();
        // ... saved after it keeps that change, and still writes its own.
        stale.default_channel = Some("PTU".into());
        stale.save(&dirs).unwrap();
        let now = Config::load(&dirs).unwrap();
        assert_eq!(now.default_channel.as_deref(), Some("PTU"));
        assert_eq!(now.patch_repos.repo.len(), 1);
        assert!(!now.patch_repos.download);
        // `save` never writes a `[patch_repos]` of its own.
        let mut c = now.clone();
        c.patch_repos = PatchRepos::default();
        c.save(&dirs).unwrap();
        assert_eq!(Config::load(&dirs).unwrap().patch_repos, now.patch_repos);
    }

    #[test]
    fn patch_repos_switches_are_on_unless_turned_off() {
        let mut c = Config::default();
        assert!(c.patch_repos.download && c.patch_repos.official);
        let text = toml::to_string(&c).unwrap();
        assert!(!text.contains("patch_repos"), "{text}");
        c.patch_repos.download = false;
        c.patch_repos.repo.push(RepoEntry {
            url: "https://github.com/someorg/their-patches".into(),
            enabled: false,
            extra: toml::Table::new(),
        });
        let text = toml::to_string(&c).unwrap();
        assert!(
            text.contains("[patch_repos]")
                && text.contains("download = false")
                && !text.contains("official"),
            "{text}"
        );
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, c);
        // Keys a newer app wrote survive, in the table and in an entry.
        let newer: Config = toml::from_str(
            "[patch_repos]\nlater = 1\n[[patch_repos.repo]]\nurl = \"https://github.com/a/b\"\nnote = \"x\"\n",
        )
        .unwrap();
        let text = toml::to_string(&newer).unwrap();
        assert!(
            text.contains("later = 1") && text.contains("note = \"x\""),
            "{text}"
        );
        assert!(!newer.patch_repos.repo[0].enabled, "a new repo starts off");
    }

    #[test]
    fn added_repos_drop_bad_repeated_and_official_addresses() {
        let entry = |url: &str| RepoEntry {
            url: url.into(),
            enabled: true,
            extra: toml::Table::new(),
        };
        let mut r = PatchRepos::default();
        for u in [
            "https://github.com/A-B/c",
            "https://github.com/a/b-c.git",
            "https://gitlab.com/a/b",
            "https://github.com/a-b/C/",
            "https://github.com/voidput/starorg-codex-patches",
        ] {
            r.repo.push(entry(u));
        }
        let (ok, bad) = r.added();
        let keys: Vec<String> = ok.iter().map(|(a, _)| a.key()).collect();
        assert_eq!(keys, ["a-b/c", "a/b-c"]);
        let errors: Vec<&str> = bad.iter().map(|e| e.error.as_str()).collect();
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert_eq!(errors[1], "already in the list");
        assert_eq!(errors[2], "already there as the official repository");
        // The cap.
        let mut many = PatchRepos::default();
        for i in 0..25 {
            many.repo.push(entry(&format!("https://github.com/o/r{i}")));
        }
        let (ok, bad) = many.added();
        assert_eq!((ok.len(), bad.len()), (20, 5));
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
