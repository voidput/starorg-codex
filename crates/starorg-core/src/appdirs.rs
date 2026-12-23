//! App directories (spec 4.2), shared by the GUI and the CLI.
//!
//! | Purpose | Linux | Windows |
//! |---|---|---|
//! | Config | `$XDG_CONFIG_HOME/starorg-codex/` (`~/.config/...`) | `%APPDATA%\StarOrg Tools\Codex\config\` |
//! | Data | `$XDG_DATA_HOME/starorg-codex/` (`~/.local/share/...`) | `%APPDATA%\StarOrg Tools\Codex\data\` |
//! | Cache | `$XDG_CACHE_HOME/starorg-codex/` (`~/.cache/...`) | `%LOCALAPPDATA%\StarOrg Tools\Codex\cache\` |
//!
//! Resolved from the environment directly (the same XDG rules the `directories` crate
//! follows), never from Tauri's `AppHandle`. Nothing of ours is stored inside the game
//! directory, so the launcher's "Verify files" cannot remove it.
//!
//! Until 0.3.0 the folders were named `starorg-strings` (Linux) and `StarOrg Tools\Strings`
//! (Windows). [`crate::legacy`] moves them once; until it has, a folder that exists only under
//! the old name is used where it is, so nothing is ever looked for in an empty new folder.
//!
//! `STARORG_CACHE_DIR=<absolute path>` puts the cache folder there instead (config and data
//! stay where they are), for every program that resolves its folders here: the app, the
//! command-line tool and the launch hooks it runs. Two builds of the app (an installed release
//! and a test build) then keep their game data apart instead of refusing each other's. The
//! webview's own cache is not moved, and the folder is never a migration source or target
//! ([`Layout::pairs`]).
//!
//! The cache folder is pruned without asking (`crate::storage::enforce`), so the value is
//! only used for a folder that is the app's alone ([`CacheOverride`]): new or empty (it then
//! gets the [`CACHE_MARKER`] file), or holding that marker already. A relative value, a drive
//! root, the home folder or a folder holding it, one overlapping the app's own folders, or a
//! folder with other files in it is ignored, and the default cache folder is used; the app
//! says so in Activity, the diagnostics and Settings > Storage ([`CacheOverride::warning`]).

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AppDirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

/// Linux XDG folder name.
pub const NAME: &str = "starorg-codex";
/// Linux XDG folder name before 0.3.0 (migration only).
pub const LEGACY_NAME: &str = "starorg-strings";
/// Windows: `%APPDATA%\<VENDOR>\<WIN_NAME>`.
pub const VENDOR: &str = "StarOrg Tools";
pub const WIN_NAME: &str = "Codex";
/// Windows folder name before 0.3.0 (migration only).
pub const LEGACY_WIN_NAME: &str = "Strings";
/// The Tauri identifier: the webview keeps its storage in a folder of this name.
pub const WEBVIEW_ID: &str = "tools.starorg.codex";
/// The Tauri identifier before 0.3.0 (migration only).
pub const LEGACY_WEBVIEW_ID: &str = "tools.starorg.strings";
/// Puts the cache folder elsewhere (an absolute path; see the module notes).
pub const CACHE_ENV: &str = "STARORG_CACHE_DIR";

/// The file that marks a folder [`CACHE_ENV`] names as the app's cache folder, written when
/// the folder is first used (new or empty).
pub const CACHE_MARKER: &str = ".starorg-codex-cache";

/// An absolute, non-empty path from an environment value, else `None`.
/// The folder under `<data>` that holds `<install-id>/<CHANNEL>/` channel data folders.
pub const CHANNELS: &str = "channels";

/// `<data>/locks`.
pub fn locks_in(data: &Path) -> PathBuf {
    data.join("locks")
}

/// `<locks>/<install-id>-<CHANNEL>-blueprints.lock`, `<CHANNEL>` the one whose store the channel
/// uses.
pub fn blueprint_lock_in(locks: &Path, install_id: &str, channel: &str) -> PathBuf {
    let ch = crate::blueprints::store_channel(channel).to_ascii_uppercase();
    locks.join(format!("{install_id}-{ch}-blueprints.lock"))
}

fn absolute(v: Option<OsString>) -> Option<PathBuf> {
    v.filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// What became of [`CACHE_ENV`] ([`Layout::cache_override`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheOverride {
    /// Not set, or set to an empty value.
    Unset,
    /// The cache folder used instead of the default one.
    Used(PathBuf),
    /// Set, but not used (the default cache folder is): the value as given and why.
    Ignored { value: String, why: String },
}

impl CacheOverride {
    /// The folder used, when one is.
    pub fn used(&self) -> Option<&Path> {
        match self {
            Self::Used(p) => Some(p),
            _ => None,
        }
    }

    /// One line for Activity, the diagnostics and Settings > Storage when the value is
    /// ignored; `None` otherwise.
    pub fn warning(&self) -> Option<String> {
        match self {
            Self::Ignored { value, why } => Some(format!(
                "{CACHE_ENV} is set but ignored ({value:?}): {why}. The default cache folder is \
                 used, shared with every other copy of the app started without it."
            )),
            _ => None,
        }
    }
}

/// [`CACHE_ENV`] in this process's environment, judged as [`Layout::from_env`] does:
/// Settings > Storage and the diagnostics say the folder is set so, or that it is ignored.
pub fn cache_override() -> CacheOverride {
    Layout::from_env().map_or(CacheOverride::Unset, |l| l.cache_override)
}

/// A path with its links resolved when it exists (else as given), for comparing folders.
fn resolved(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

/// Judge the [`CACHE_ENV`] value `raw` (see the module notes). `home`: the user's home
/// folder; `own`: the app's config, data and default cache folders, which the cache folder
/// may neither be, hold nor sit in; `roots`: the folders that hold them (and their names
/// before 0.3.0), which it may neither be nor hold. Creates the folder and writes
/// [`CACHE_MARKER`] when it is used.
fn judge_cache(
    raw: Option<OsString>,
    home: Option<&Path>,
    own: &[PathBuf],
    roots: &[PathBuf],
) -> CacheOverride {
    let Some(raw) = raw.filter(|v| !v.is_empty()) else {
        return CacheOverride::Unset;
    };
    let value = raw.to_string_lossy().into_owned();
    let ignored = |why: String| CacheOverride::Ignored {
        value: value.clone(),
        why,
    };
    let p = PathBuf::from(&raw);
    if !p.is_absolute() {
        return ignored("not an absolute path (a leading ~ is not expanded)".into());
    }
    if p.components().any(|c| c == Component::ParentDir) {
        return ignored("the path contains `..`".into());
    }
    let real = resolved(&p);
    if p.parent().is_none() || real.parent().is_none() {
        return ignored("it is a drive or filesystem root".into());
    }
    if let Some(h) = home
        && resolved(h).starts_with(&real)
    {
        return ignored("it is your home folder or a folder that holds it".into());
    }
    for o in own {
        let o = resolved(o);
        if o.starts_with(&real) || real.starts_with(&o) {
            return ignored(format!("it overlaps the app's own folder {}", o.display()));
        }
    }
    for r in roots {
        let r = resolved(r);
        if r.starts_with(&real) {
            return ignored(format!("it holds the app's own folder {}", r.display()));
        }
    }
    let marker = p.join(CACHE_MARKER);
    match std::fs::metadata(&p) {
        Ok(m) if !m.is_dir() => return ignored("it is not a folder".into()),
        Ok(_) if !marker.is_file() => {
            let empty = std::fs::read_dir(&p).is_ok_and(|mut r| r.next().is_none());
            if !empty {
                return ignored(
                    "the folder holds other files and is not a StarOrg Codex cache folder; \
                     use a new, empty folder only for this"
                        .into(),
                );
            }
        }
        _ => {}
    }
    let made = std::fs::create_dir_all(&p).and_then(|()| {
        if marker.is_file() {
            Ok(())
        } else {
            std::fs::write(
                &marker,
                "StarOrg Codex keeps its cache here (STARORG_CACHE_DIR); it may remove \
                 anything in this folder.\n",
            )
        }
    });
    match made {
        Ok(()) => CacheOverride::Used(p),
        Err(e) => ignored(format!("the folder cannot be used: {e}")),
    }
}

/// One app folder under its old and its new name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyPair {
    pub old: PathBuf,
    pub new: PathBuf,
}

impl LegacyPair {
    fn new(parent: &Path, old: &str, new: &str) -> Self {
        Self {
            old: parent.join(old),
            new: parent.join(new),
        }
    }

    /// The folder to use now: the new one, unless only the old one exists (not moved yet,
    /// or the move failed).
    pub fn current(&self) -> &Path {
        if !self.new.exists() && self.old.exists() {
            &self.old
        } else {
            &self.new
        }
    }
}

/// Where the app folders live, under their old and new names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub config: LegacyPair,
    pub data: LegacyPair,
    pub cache: LegacyPair,
    /// Every folder the migration moves, each once: the three above (on Windows the roaming
    /// and local roots that hold them) and the webview's storage.
    pub pairs: Vec<LegacyPair>,
    /// Serialises the migration between processes (outside every folder it moves).
    pub lock: PathBuf,
    /// [`CACHE_ENV`]: the cache folder to use instead of `cache` (never in `pairs`), or why
    /// it is not used.
    pub cache_override: CacheOverride,
    windows: bool,
}

impl Layout {
    /// From the process environment. `None` when no home directory can be found.
    pub fn from_env() -> Option<Self> {
        Self::from_vars(|k| std::env::var_os(k), cfg!(windows))
    }

    /// From `var` (an environment lookup), for Linux or Windows rules.
    pub fn from_vars(var: impl Fn(&str) -> Option<OsString>, windows: bool) -> Option<Self> {
        let cache_raw = var(CACHE_ENV);
        let var = |k: &str| absolute(var(k));
        if windows {
            let roaming = var("APPDATA")?;
            let local = var("LOCALAPPDATA").unwrap_or_else(|| roaming.clone());
            let roam = LegacyPair::new(&roaming.join(VENDOR), LEGACY_WIN_NAME, WIN_NAME);
            let loc = LegacyPair::new(&local.join(VENDOR), LEGACY_WIN_NAME, WIN_NAME);
            let mut pairs = vec![roam.clone()];
            if loc != roam {
                pairs.push(loc.clone());
            }
            pairs.push(LegacyPair::new(&local, LEGACY_WEBVIEW_ID, WEBVIEW_ID));
            let mut l = Self {
                config: roam.clone(),
                data: roam.clone(),
                cache: loc,
                pairs,
                lock: roaming.join(VENDOR).join(".codex-migration.lock"),
                cache_override: CacheOverride::Unset,
                windows,
            };
            l.cache_override = l.judge(cache_raw, var("USERPROFILE").as_deref());
            Some(l)
        } else {
            let home = var("HOME");
            let pick = |xdg: &str, default: &[&str]| -> Option<PathBuf> {
                var(xdg).or_else(|| {
                    let mut p = home.clone()?;
                    for d in default {
                        p.push(d);
                    }
                    Some(p)
                })
            };
            let config_home = pick("XDG_CONFIG_HOME", &[".config"])?;
            let data_home = pick("XDG_DATA_HOME", &[".local", "share"])?;
            let cache_home = pick("XDG_CACHE_HOME", &[".cache"])?;
            let config = LegacyPair::new(&config_home, LEGACY_NAME, NAME);
            let data = LegacyPair::new(&data_home, LEGACY_NAME, NAME);
            let cache = LegacyPair::new(&cache_home, LEGACY_NAME, NAME);
            let mut pairs = vec![config.clone(), data.clone(), cache.clone()];
            // WebKitGTK's storage (the UI's remembered layout and filters).
            pairs.push(LegacyPair::new(&data_home, LEGACY_WEBVIEW_ID, WEBVIEW_ID));
            let wv_cache = LegacyPair::new(&cache_home, LEGACY_WEBVIEW_ID, WEBVIEW_ID);
            if !pairs.contains(&wv_cache) {
                pairs.push(wv_cache);
            }
            pairs.dedup();
            let mut l = Self {
                config,
                data,
                cache,
                pairs,
                lock: data_home.join(".starorg-codex-migration.lock"),
                cache_override: CacheOverride::Unset,
                windows,
            };
            l.cache_override = l.judge(cache_raw, home.as_deref());
            Some(l)
        }
    }

    /// Judge [`CACHE_ENV`]'s value `raw` against this layout's folders.
    fn judge(&self, raw: Option<OsString>, home: Option<&Path>) -> CacheOverride {
        let d = self.default_dirs();
        let roots: Vec<PathBuf> = [&self.config, &self.data, &self.cache]
            .iter()
            .flat_map(|p| [p.old.clone(), p.new.clone()])
            .collect();
        judge_cache(raw, home, &[d.config, d.data, d.cache], &roots)
    }

    /// The folders to use now ([`LegacyPair::current`] for each; the cache folder
    /// [`CACHE_ENV`] names, as given, when it is used: [`CacheOverride`]).
    pub fn dirs(&self) -> AppDirs {
        let mut d = self.default_dirs();
        if let Some(c) = self.cache_override.used() {
            d.cache = c.to_path_buf();
        }
        d
    }

    fn default_dirs(&self) -> AppDirs {
        if self.windows {
            AppDirs {
                config: self.config.current().join("config"),
                data: self.data.current().join("data"),
                cache: self.cache.current().join("cache"),
            }
        } else {
            AppDirs {
                config: self.config.current().to_path_buf(),
                data: self.data.current().to_path_buf(),
                cache: self.cache.current().to_path_buf(),
            }
        }
    }
}

impl AppDirs {
    /// From the process environment. `None` when no home directory can be found.
    ///
    /// The new folders, except one that exists only under its pre-0.3.0 name (see
    /// [`crate::legacy::migrate_from_env`], which every entry point runs first).
    pub fn from_env() -> Option<Self> {
        Layout::from_env().map(|l| l.dirs())
    }

    /// All three under one root (tests).
    pub fn under(root: &Path) -> Self {
        Self {
            config: root.join("config"),
            data: root.join("data"),
            cache: root.join("cache"),
        }
    }

    pub fn config_toml(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    pub fn outputs_json(&self) -> PathBuf {
        self.data.join("outputs.json")
    }

    pub fn user_patches(&self) -> PathBuf {
        self.data.join("patches")
    }

    /// `fleet.json`: the imported fleet (addendum §6.4).
    pub fn fleet_json(&self) -> PathBuf {
        self.data.join("fleet.json")
    }

    /// `ship-names.toml`: shared order, groups, renames and prefix style.
    pub fn ship_names_toml(&self) -> PathBuf {
        self.data.join("ship-names.toml")
    }

    pub fn cfg_dir(&self) -> PathBuf {
        self.data.join("cfg")
    }

    pub fn locks(&self) -> PathBuf {
        locks_in(&self.data)
    }

    /// The lock of a channel's blueprint store. HOTFIX uses LIVE's store and so LIVE's lock
    /// ([`crate::blueprints::store_channel`]): a HOTFIX and a LIVE scan never write it at once.
    pub fn blueprint_lock(&self, install_id: &str, channel: &str) -> PathBuf {
        blueprint_lock_in(&self.locks(), install_id, channel)
    }

    /// `channels/<install-id>/<CHANNEL>/`
    pub fn channel_dir(&self, install_id: &str, channel: &str) -> PathBuf {
        self.data
            .join(CHANNELS)
            .join(install_id)
            .join(channel.to_ascii_uppercase())
    }

    /// `cache/<install-id>/<CHANNEL>/`
    pub fn channel_cache(&self, install_id: &str, channel: &str) -> PathBuf {
        self.cache
            .join(install_id)
            .join(channel.to_ascii_uppercase())
    }

    pub fn channel_lock(&self, install_id: &str, channel: &str) -> PathBuf {
        self.locks().join(format!(
            "{install_id}-{}.lock",
            channel.to_ascii_uppercase()
        ))
    }

    pub fn extract_lock(&self) -> PathBuf {
        self.locks().join("extract.lock")
    }

    pub fn outputs_lock(&self) -> PathBuf {
        self.locks().join("outputs.lock")
    }

    /// `patch-repos.json`: the pin and candidate of every patch repo.
    pub fn patch_repos_json(&self) -> PathBuf {
        self.data.join("patch-repos.json")
    }

    /// The store of downloaded patch repos (data, not cache: clearing the cache keeps it).
    pub fn patch_repos_dir(&self) -> PathBuf {
        self.data.join("patch-repos")
    }

    /// Held for every change to `patch-repos.json`, the store and `[patch_repos]`.
    pub fn patch_repos_lock(&self) -> PathBuf {
        self.locks().join("patch-repos.lock")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(list: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let m: std::collections::HashMap<String, OsString> = list
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn hotfix_takes_lives_blueprint_lock() {
        let d = AppDirs::under(Path::new("/x"));
        let live = d.blueprint_lock("i", "LIVE");
        assert_eq!(live, d.locks().join("i-LIVE-blueprints.lock"));
        assert_eq!(d.blueprint_lock("i", "hotfix"), live);
        assert_eq!(
            d.blueprint_lock("i", "ptu"),
            d.locks().join("i-PTU-blueprints.lock")
        );
    }

    #[test]
    fn the_cache_folder_follows_starorg_cache_dir_on_linux() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let own = t.path().join("test-build-cache");
        let h = home.to_str().unwrap();
        let unset = Layout::from_vars(vars(&[("HOME", h)]), false).unwrap();
        assert_eq!(unset.cache_override, CacheOverride::Unset);
        assert_eq!(unset.dirs().cache, home.join(".cache/starorg-codex"));
        let set = Layout::from_vars(
            vars(&[("HOME", h), (CACHE_ENV, own.to_str().unwrap())]),
            false,
        )
        .unwrap();
        let d = set.dirs();
        assert_eq!(d.cache, own, "used as given, no app folder name added");
        assert!(
            own.join(CACHE_MARKER).is_file(),
            "a new folder gets the marker"
        );
        assert_eq!(set.cache_override.warning(), None);
        assert_eq!(d.config, unset.dirs().config, "config stays");
        assert_eq!(d.data, unset.dirs().data, "data stays");
        assert_eq!(set.pairs, unset.pairs, "never a migration source or target");
        assert_eq!(set.cache, unset.cache);
        assert!(
            !set.pairs.iter().any(|p| p.old == own || p.new == own),
            "{:?}",
            set.pairs
        );
        // The webview's cache stays where Tauri keeps it.
        assert!(
            set.pairs
                .iter()
                .any(|p| p.new == home.join(".cache").join(WEBVIEW_ID))
        );
    }

    #[test]
    fn a_relative_or_empty_starorg_cache_dir_is_ignored() {
        let t = tempfile::tempdir().unwrap();
        let h = t.path().to_str().unwrap();
        for bad in ["", "cache", "./cache", "../elsewhere", "~/cache-test"] {
            let l = Layout::from_vars(vars(&[("HOME", h), (CACHE_ENV, bad)]), false).unwrap();
            assert_eq!(l.cache_override.used(), None, "{bad:?}");
            assert_eq!(
                l.dirs().cache,
                t.path().join(".cache/starorg-codex"),
                "{bad:?}"
            );
            // Set but ignored: said, never silently.
            assert_eq!(
                l.cache_override.warning().is_some(),
                !bad.is_empty(),
                "{bad:?}"
            );
        }
        let l = Layout::from_vars(vars(&[("HOME", h), (CACHE_ENV, "cache-test")]), false).unwrap();
        let w = l.cache_override.warning().unwrap();
        assert!(w.contains("STARORG_CACHE_DIR is set but ignored"), "{w}");
        assert!(w.contains("not an absolute path"), "{w}");
        assert_eq!(absolute(None), None);
    }

    /// The cache folder is pruned without asking: a folder that is not the app's alone is
    /// never used, and nothing is written into it.
    #[test]
    fn a_starorg_cache_dir_that_is_not_the_apps_alone_is_ignored() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let h = home.to_str().unwrap();
        let docs = home.join("Documents/taxes/2024");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("return.pdf"), "x").unwrap();
        let default = home.join(".cache/starorg-codex");
        let judged = |v: &Path| {
            Layout::from_vars(
                vars(&[("HOME", h), (CACHE_ENV, v.to_str().unwrap())]),
                false,
            )
            .unwrap()
        };
        let cases = [
            (home.clone(), "home folder"),
            (t.path().to_path_buf(), "home folder"),
            // The filesystem root here: `/`, or the drive (`C:\`) on Windows, where `/` is not absolute.
            (t.path().ancestors().last().unwrap().to_path_buf(), "root"),
            (home.join("Documents"), "holds other files"),
            (home.join(".local/share"), "overlaps the app's own folder"),
            (
                home.join(".config/starorg-codex"),
                "overlaps the app's own folder",
            ),
            (default.join("sub"), "overlaps the app's own folder"),
            (home.join("x/../Documents"), "`..`"),
            (docs.join("return.pdf"), "not a folder"),
        ];
        for (p, why) in cases {
            let l = judged(&p);
            let w = l.cache_override.warning().unwrap_or_default();
            assert!(w.contains(why), "{}: {w}", p.display());
            assert_eq!(l.dirs().cache, default, "{}", p.display());
        }
        for p in [&home, &home.join("Documents"), &docs] {
            assert!(!p.join(CACHE_MARKER).exists(), "{}", p.display());
        }
        // An empty folder is taken, then known by its marker once it fills up.
        let mine = home.join("cache-test");
        std::fs::create_dir_all(&mine).unwrap();
        assert_eq!(judged(&mine).cache_override.used(), Some(mine.as_path()));
        std::fs::create_dir_all(mine.join("mcp/LIVE")).unwrap();
        assert_eq!(judged(&mine).cache_override.used(), Some(mine.as_path()));
        // The same folder without the marker (another program's) is not.
        std::fs::remove_file(mine.join(CACHE_MARKER)).unwrap();
        assert!(
            judged(&mine)
                .cache_override
                .warning()
                .unwrap()
                .contains("holds other files")
        );
    }

    #[test]
    fn the_cache_folder_follows_starorg_cache_dir_on_windows() {
        let t = tempfile::tempdir().unwrap();
        let roaming = t.path().join("Roaming");
        let local = t.path().join("Local");
        let own = t.path().join("Test Cache");
        let base = [
            ("APPDATA", roaming.to_str().unwrap()),
            ("LOCALAPPDATA", local.to_str().unwrap()),
        ];
        let unset = Layout::from_vars(vars(&base), true).unwrap();
        let mut with = base.to_vec();
        with.push((CACHE_ENV, own.to_str().unwrap()));
        let set = Layout::from_vars(vars(&with), true).unwrap();
        let d = set.dirs();
        assert_eq!(d.cache, own, "no `cache` subfolder added");
        assert_eq!(d.config, roaming.join("StarOrg Tools/Codex/config"));
        assert_eq!(d.data, roaming.join("StarOrg Tools/Codex/data"));
        assert_eq!(
            unset.dirs().cache,
            local.join("StarOrg Tools/Codex/cache"),
            "unset: the default"
        );
        assert_eq!(set.pairs, unset.pairs);
        assert_eq!(set.lock, unset.lock);
        // The user guide's example: a folder beside the default cache folder.
        let mut beside = base.to_vec();
        let test = local.join("StarOrg Tools/Codex/cache-test");
        beside.push((CACHE_ENV, test.to_str().unwrap()));
        let l = Layout::from_vars(vars(&beside), true).unwrap();
        assert_eq!(l.dirs().cache, test);
        // The folder that holds the default one is not.
        let mut holder = base.to_vec();
        let root = local.join("StarOrg Tools/Codex");
        holder.push((CACHE_ENV, root.to_str().unwrap()));
        let l = Layout::from_vars(vars(&holder), true).unwrap();
        assert!(l.cache_override.warning().is_some());
        assert_eq!(l.dirs().cache, local.join("StarOrg Tools/Codex/cache"));
    }
}
