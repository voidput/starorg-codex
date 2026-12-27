//! Says where the pre-0.3.0 app folders (`starorg-strings`, `StarOrg Tools\Strings`, the
//! `tools.starorg.strings` webview storage) still are.
//!
//! StarOrg Codex 0.3 to [`LAST_MOVER`] renamed them on the first start. This version only
//! looks for them: an old folder is never read, moved or deleted.
//!
//! The app says it once per folder ([`untold`], [`mark_told`]); `starorg-codex status` and
//! `doctor` always say it, and any other command while an old config or data folder has no new
//! one beside it (settings from 0.2 that nothing has moved).

use crate::appdirs::{AppDirs, Layout, OldFolder};
use std::path::{Path, PathBuf};

/// The last version that moves the old folders to the new names.
pub const LAST_MOVER: &str = "2.0";

/// Which folders the app has told about, one path per line.
const TOLD: &str = "old-folders-told.txt";

/// An old folder that is there, or a link of that name (also a dangling one).
fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// The old folders there are now, from the process environment.
pub fn find() -> Vec<OldFolder> {
    Layout::from_env().map(|l| present(&l)).unwrap_or_default()
}

/// The old folders of `layout` there are now.
pub fn present(layout: &Layout) -> Vec<OldFolder> {
    layout
        .old
        .iter()
        .filter(|p| exists(&p.old))
        .cloned()
        .collect()
}

/// Whether settings or data from before 0.3.0 were never moved: an old config or data folder
/// without the new one. Ask before anything creates the new folders.
pub fn never_moved() -> bool {
    Layout::from_env().is_some_and(|l| waiting(&l))
}

fn waiting(l: &Layout) -> bool {
    l.old
        .iter()
        .any(|p| (p.new == l.config || p.new == l.data) && exists(&p.old) && !exists(&p.new))
}

/// One line on `found`, or `None` when there is nothing to say.
pub fn notice(found: &[OldFolder]) -> Option<String> {
    let list = |f: fn(&OldFolder) -> &PathBuf| {
        found
            .iter()
            .map(|p| f(p).display().to_string())
            .collect::<Vec<_>>()
            .join("; ")
    };
    (!found.is_empty()).then(|| {
        format!(
            "Folders from before version 0.3 are still here: {}. This version does not use them. \
             StarOrg Codex {LAST_MOVER} is the last version that moves them: start it once while \
             the new folders ({}) are not there. Or delete the old ones when you no longer need them.",
            list(|p| &p.old),
            list(|p| &p.new)
        )
    })
}

fn told_file(dirs: &AppDirs) -> PathBuf {
    dirs.data.join(TOLD)
}

/// The folders of `found` the app has not told about yet.
pub fn untold(dirs: &AppDirs, found: Vec<OldFolder>) -> Vec<OldFolder> {
    let told = std::fs::read_to_string(told_file(dirs)).unwrap_or_default();
    found
        .into_iter()
        .filter(|p| !told.lines().any(|l| l == p.old.to_string_lossy()))
        .collect()
}

/// Remember that the app told about `found`.
pub fn mark_told(dirs: &AppDirs, found: &[OldFolder]) -> std::io::Result<()> {
    let mut told = std::fs::read_to_string(told_file(dirs)).unwrap_or_default();
    for p in found {
        told.push_str(&format!("{}\n", p.old.to_string_lossy()));
    }
    std::fs::create_dir_all(&dirs.data)?;
    crate::fsutil::write_atomic(&told_file(dirs), told.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(home: &Path) -> Layout {
        let home = home.as_os_str().to_os_string();
        Layout::from_vars(|k| (k == "HOME").then(|| home.clone()), false).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn told_once_per_folder_and_never_touched() {
        let t = tempfile::tempdir().unwrap();
        let l = layout(t.path());
        assert!(present(&l).is_empty());
        assert_eq!(notice(&[]), None);
        assert!(!waiting(&l));

        let old = t.path().join(".config/starorg-strings");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("config.toml"), "old\n").unwrap();
        assert!(waiting(&l), "settings nothing has moved");
        let found = present(&l);
        assert_eq!(found.len(), 1);
        let said = notice(&found).unwrap();
        assert!(said.contains(&old.display().to_string()), "{said}");
        assert!(said.contains("StarOrg Codex 2.0"), "{said}");

        let dirs = l.dirs();
        assert_eq!(untold(&dirs, found.clone()), found);
        mark_told(&dirs, &found).unwrap();
        assert!(untold(&dirs, found.clone()).is_empty(), "said once");
        // Another old folder turning up is new.
        std::fs::create_dir_all(t.path().join(".cache/starorg-strings")).unwrap();
        let more = untold(&dirs, present(&l));
        assert_eq!(more.len(), 1);
        mark_told(&dirs, &more).unwrap();
        assert!(untold(&dirs, present(&l)).is_empty());

        std::fs::create_dir_all(&l.config).unwrap();
        assert!(!waiting(&l), "a cache alone is nothing to move");
        assert_eq!(
            std::fs::read_to_string(old.join("config.toml")).unwrap(),
            "old\n"
        );
        assert!(!l.config.join("config.toml").exists(), "nothing copied");
    }
}
