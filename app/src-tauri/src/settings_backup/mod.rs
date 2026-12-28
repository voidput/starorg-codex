//! Settings backup (the built-in plugin `tools.starorg.settingsbackup`;
//! docs/plans/specs/v2-settings-backup-plugin.md): copies of what a player sets up in the game,
//! and putting one back.
//!
//! No Tauri and no app state here: folders, a clock value and a "does the game run" check in,
//! results out, so every rule is tested on temp folders. The real backend
//! (`contract/real/settings_backup.rs`) finds the channels and owns the locks.
//!
//! - [`files`]: what belongs to a copy, what never does, and reading it.
//! - [`store`]: the copies on disk, the keep rules, the player's own folder.
//! - [`restore`]: what a restore would change, and the restore.
//!
//! File names can say who the player is (a saved character) or what is on the desk (an exported
//! mapping), so no error or log text made here names a file; [`known_name`] is the short list
//! that may be named.

pub mod files;
pub mod restore;
pub mod store;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use starorg_core::fsutil;

/// The set of the channels that share one `user/` folder.
pub const SHARED: &str = "shared";

/// Why a copy was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The game started.
    Start,
    /// The game closed.
    Exit,
    /// The app started, or the plugin was switched on.
    App,
    /// "Back up now".
    Manual,
    /// Taken by a restore, of what it replaces.
    BeforeRestore,
}

impl Reason {
    /// The last part of a copy's folder name.
    pub fn slug(self) -> &'static str {
        match self {
            Reason::Start => "start",
            Reason::Exit => "exit",
            Reason::App => "app",
            Reason::Manual => "manual",
            Reason::BeforeRestore => "before-restore",
        }
    }
}

/// A channel of an install, as the discovery found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelDir {
    pub name: String,
    pub dir: PathBuf,
}

/// What is copied together: one channel's own files, or the one `user/` several channels share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    /// Its folder name: the channel, or [`SHARED`] (`shared-2` for a second group).
    pub key: String,
    /// The channels these files belong to.
    pub channels: Vec<String>,
    /// The real `user/` folder.
    pub user: Option<PathBuf>,
    /// The channel folder whose `USER.cfg` belongs here.
    pub cfg_dir: Option<PathBuf>,
}

/// The real path of a channel's `user/` folder; `None` when there is none.
pub fn user_dir(channel: &Path) -> Option<PathBuf> {
    let r = starorg_core::paths::resolve_ci(channel, &["user"]).ok()?;
    if !r.exists() {
        return None;
    }
    fsutil::canonicalize(&r.path).ok().filter(|p| p.is_dir())
}

/// The sets of an install. Channels whose `user/` is the same real folder share one set, and each
/// keeps a set of its own for its `USER.cfg`. A channel folder that is another one under a
/// second name counts once.
pub fn sets(channels: &[ChannelDir]) -> Vec<Set> {
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut each: Vec<(&ChannelDir, Option<PathBuf>)> = Vec::new();
    for c in channels {
        let real = fsutil::canonicalize(&c.dir).unwrap_or_else(|_| c.dir.clone());
        if seen.contains(&real) {
            continue;
        }
        seen.push(real);
        each.push((c, user_dir(&c.dir)));
    }
    let mut out: Vec<Set> = Vec::new();
    for (c, user) in &each {
        let sharing = |u: &PathBuf| each.iter().filter(|(_, x)| x.as_ref() == Some(u)).count() > 1;
        let own = match user {
            Some(u) if sharing(u) => {
                match out.iter_mut().find(|s| s.user.as_ref() == Some(u)) {
                    Some(s) => s.channels.push(c.name.clone()),
                    None => {
                        let n = out.iter().filter(|s| s.cfg_dir.is_none()).count();
                        out.push(Set {
                            key: if n == 0 {
                                SHARED.into()
                            } else {
                                format!("{SHARED}-{}", n + 1)
                            },
                            channels: vec![c.name.clone()],
                            user: Some(u.clone()),
                            cfg_dir: None,
                        });
                    }
                }
                None
            }
            u => u.clone(),
        };
        out.push(Set {
            key: key_of(&c.name),
            channels: vec![c.name.clone()],
            user: own,
            cfg_dir: Some(c.dir.clone()),
        });
    }
    out
}

/// The set key of a channel: its name as one plain folder name.
pub fn key_of(channel: &str) -> String {
    channel
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '-' => c.to_ascii_uppercase(),
            _ => '_',
        })
        .take(64)
        .collect()
}

/// Whether a set key read from a request is one plain folder name of ours.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The name a text outside the window may use for a file; `None` for one that could name a
/// character or a device.
pub fn known_name(path: &str) -> Option<&'static str> {
    const KNOWN: [&str; 4] = ["actionmaps.xml", "attributes.xml", "game.cfg", "USER.cfg"];
    let name = path.rsplit('/').next()?;
    KNOWN.into_iter().find(|k| k.eq_ignore_ascii_case(name))
}

/// "actionmaps.xml and 3 other files", for Activity.
pub fn names_for_log(paths: &[String]) -> String {
    let mut known: Vec<&str> = paths.iter().filter_map(|p| known_name(p)).collect();
    known.sort_unstable();
    known.dedup();
    let rest = paths.iter().filter(|p| known_name(p).is_none()).count();
    let files = |n: usize| if n == 1 { "file" } else { "files" };
    match (known.is_empty(), rest) {
        (true, n) => format!("{n} {}", files(n)),
        (false, 0) => known.join(", "),
        (false, n) => format!("{} and {n} other {}", known.join(", "), files(n)),
    }
}
