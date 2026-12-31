//! Says where the pre-0.3.0 app folders (`starorg-strings`, `StarOrg Tools\Strings`, the
//! `tools.starorg.strings` webview storage) still are.
//!
//! StarOrg Codex 0.3 to [`LAST_MOVER`] renamed them on the first start. This version only
//! looks for them: an old folder is never read, moved or deleted.
//!
//! An old config or data folder without its new one ([`waiting`]: settings nothing has moved)
//! stops the app and the CLI before they create anything ([`stop_notice`]); only an explicit
//! "start fresh" ([`start_fresh`]) creates the new, empty folders. When both are there the app
//! says it once per folder ([`untold`], [`mark_told`]); `starorg-codex status` and `doctor`
//! always say it.

use crate::appdirs::{AppDirs, Layout, OldFolder};
use std::path::{Path, PathBuf};

/// The last released version that moves the old folders to the new names
/// (`starorg_core::legacy`, removed for 2.1): tag v2.0.0 carries it.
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
    !waiting_now().is_empty()
}

/// [`waiting`] from the process environment.
pub fn waiting_now() -> Vec<OldFolder> {
    Layout::from_env().map(|l| waiting(&l)).unwrap_or_default()
}

/// The old config and data folders of `l` that are there while their new folder is not:
/// settings, blueprints and backups nothing has moved. Starting on the empty new folders
/// would hide them, so the app and the CLI stop first ([`stop_notice`]). Looks only.
pub fn waiting(l: &Layout) -> Vec<OldFolder> {
    l.old
        .iter()
        .filter(|p| (p.new == l.config || p.new == l.data) && exists(&p.old) && !exists(&p.new))
        .cloned()
        .collect()
}

/// Where the stop notice comes from: the way to start fresh differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    /// The app: a Quit and a "Start fresh anyway" button.
    App,
    /// The CLI: exits; `--start-fresh` goes on.
    Cli,
}

/// The release page of [`LAST_MOVER`].
pub fn last_mover_url() -> String {
    format!("https://github.com/voidput/starorg-codex/releases/tag/v{LAST_MOVER}.0")
}

/// What the app and the CLI say, and stop at, while [`waiting`] is not empty: what was
/// found, that this version does not move it, and the ways out. `all` is every old folder
/// there is now ([`present`]): the ones whose new folder is not there are listed to move by
/// hand too.
pub fn stop_notice(waiting: &[OldFolder], all: &[OldFolder], asker: Asker) -> String {
    let found = waiting
        .iter()
        .map(|p| format!("  {}", p.old.display()))
        .collect::<Vec<_>>()
        .join("\n");
    let moves = all
        .iter()
        .chain(waiting)
        .filter(|p| !exists(&p.new))
        .fold(Vec::<&OldFolder>::new(), |mut v, p| {
            if !v.contains(&p) {
                v.push(p);
            }
            v
        })
        .iter()
        .map(|p| format!("     {}\n       -> {}", p.old.display(), p.new.display()))
        .collect::<Vec<_>>()
        .join("\n");
    let fresh = match asker {
        Asker::App => {
            "Or press Start fresh anyway to start with empty settings. The old folders stay as \
             they are; nothing reads, moves or deletes them."
        }
        Asker::Cli => {
            "Or run the command again with --start-fresh to start with empty settings. The old \
             folders stay as they are; nothing reads, moves or deletes them."
        }
    };
    format!(
        "Settings from before version 0.3 (StarOrg Strings) were never moved to the new folders:\n\
         {found}\n\n\
         This version no longer moves old folders. Started now, it would show no settings, \
         blueprints or backups, so it stopped before creating anything.\n\n\
         To keep them, do one of these:\n\
         1. Install StarOrg Codex {LAST_MOVER} ({url}), start it once and quit it. It moves \
         the folders. Then install this version again.\n\
         2. Or, with StarOrg Codex closed, move (rename) each folder yourself, then start \
         this version again:\n\
         {moves}\n\n\
         {fresh}",
        url = last_mover_url()
    )
}

/// "Start fresh anyway": create the new folders of `waiting`, empty, so the next start goes
/// on. The old folders are never read, moved or deleted.
pub fn start_fresh(waiting: &[OldFolder]) -> std::io::Result<()> {
    for p in waiting {
        std::fs::create_dir_all(&p.new)?;
    }
    Ok(())
}

/// One line on `found`, or `None` when there is nothing to say. How to move them is said only for
/// those whose new folder is not there.
pub fn notice(found: &[OldFolder]) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let list = |of: Vec<&PathBuf>| {
        of.iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let missing: Vec<&PathBuf> = found
        .iter()
        .map(|p| &p.new)
        .filter(|p| !exists(p))
        .collect();
    let how = if missing.is_empty() {
        "The new folders are in use: delete the old ones when you no longer need them.".to_string()
    } else {
        format!(
            "StarOrg Codex {LAST_MOVER} is the last version that moves them: start it once while \
             the new folders ({}) are not there. Or delete the old ones when you no longer need them.",
            list(missing)
        )
    };
    Some(format!(
        "Folders from before version 0.3 are still here: {}. This version does not use them. {how}",
        list(found.iter().map(|p| &p.old).collect())
    ))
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

// Every test here builds a Unix home layout.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn layout(home: &Path) -> Layout {
        let home = home.as_os_str().to_os_string();
        Layout::from_vars(|k| (k == "HOME").then(|| home.clone()), false).unwrap()
    }

    #[test]
    fn told_once_per_folder_and_never_touched() {
        let t = tempfile::tempdir().unwrap();
        let l = layout(t.path());
        assert!(present(&l).is_empty());
        assert_eq!(notice(&[]), None);
        assert!(waiting(&l).is_empty());

        let old = t.path().join(".config/starorg-strings");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("config.toml"), "old\n").unwrap();
        assert_eq!(waiting(&l).len(), 1, "settings nothing has moved");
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
        assert!(waiting(&l).is_empty(), "a cache alone is nothing to move");
        assert_eq!(
            std::fs::read_to_string(old.join("config.toml")).unwrap(),
            "old\n"
        );
        assert!(!l.config.join("config.toml").exists(), "nothing copied");
    }

    /// Only old config/data: stop, say what and how, create nothing. Start fresh creates
    /// only the new folders; the old ones keep every byte.
    #[test]
    fn only_old_folders_stop_and_start_fresh_touches_nothing_old() {
        let t = tempfile::tempdir().unwrap();
        let l = layout(t.path());
        let old_cfg = t.path().join(".config/starorg-strings");
        let old_data = t.path().join(".local/share/starorg-strings");
        for d in [&old_cfg, &old_data] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("x"), "old\n").unwrap();
        }
        let w = waiting(&l);
        assert_eq!(w.len(), 2, "{w:?}");
        let all = present(&l);
        for asker in [Asker::App, Asker::Cli] {
            let said = stop_notice(&w, &all, asker);
            for p in &w {
                assert!(said.contains(&p.old.display().to_string()), "{said}");
                assert!(said.contains(&p.new.display().to_string()), "{said}");
            }
            assert!(
                said.contains(&format!("StarOrg Codex {LAST_MOVER}")),
                "{said}"
            );
            assert!(said.contains(&last_mover_url()), "{said}");
            assert!(said.contains("no longer moves"), "{said}");
            assert_eq!(
                said.contains("--start-fresh"),
                asker == Asker::Cli,
                "{said}"
            );
            assert_eq!(
                said.contains("Start fresh anyway"),
                asker == Asker::App,
                "{said}"
            );
        }
        assert!(!l.config.exists() && !l.data.exists(), "nothing created");
        start_fresh(&w).unwrap();
        assert!(l.config.is_dir() && l.data.is_dir());
        assert!(waiting(&l).is_empty(), "the next start goes on");
        for d in [&old_cfg, &old_data] {
            assert_eq!(std::fs::read_to_string(d.join("x")).unwrap(), "old\n");
        }
    }

    /// Both old and new, or neither: nothing stops the start.
    #[test]
    fn both_or_neither_do_not_stop() {
        let t = tempfile::tempdir().unwrap();
        let l = layout(t.path());
        assert!(waiting(&l).is_empty(), "neither");
        std::fs::create_dir_all(t.path().join(".config/starorg-strings")).unwrap();
        std::fs::create_dir_all(&l.config).unwrap();
        assert!(waiting(&l).is_empty(), "both");
        let found = present(&l);
        assert_eq!(found.len(), 1, "still told about");
        // In use: nothing to move any more, so no version to start and no folder to take away.
        let said = notice(&found).unwrap();
        assert!(said.contains(&found[0].old.display().to_string()), "{said}");
        assert!(said.contains("delete the old ones"), "{said}");
        assert!(!said.contains("StarOrg Codex 2"), "{said}");
        assert!(!said.contains("are not there"), "{said}");
    }
}
