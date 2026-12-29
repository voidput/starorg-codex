//! Settings backup on the real backend: the channels' `user/` folders and `USER.cfg`, the copies
//! under `<data>/backups/settings/<install>/<set>/`, and the folder the player picked.
//!
//! The rules are in [`crate::settings_backup`]; this file finds the folders, holds one lock for
//! everything that reads or writes a copy, and writes Activity. An Activity line counts files
//! and names only the game's fixed ones: a report includes these lines.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use starorg_core::config::Config;
use starorg_core::discovery::Channel;
use starorg_core::{fsutil, running};
use starorg_plugin_host::OptionStore;

use super::joysticks::{set_switch, switch_of};
use super::{Found, RealBackend, convert, err, io, path_text};
use crate::contract::joysticks::JoystickBackend;
use crate::contract::settings_backup::*;
use crate::contract::types::{
    AppError, Build, ChannelRef, CmdResult, ErrorCode, Language, LogLevel,
};
use crate::plugins::SETTINGS_BACKUP_ID;
use crate::plugins::settingsbackup::COPY_TO_FOLDER;
use crate::settings_backup::files::{self, Patience};
use crate::settings_backup::restore::{self, Refusal, Restore, Target};
use crate::settings_backup::store::{self, About, Copy, Saved};
use crate::settings_backup::{
    ChannelDir, Reason, SHARED, Set, key_of, names_for_log, sets, valid_key,
};

const KEY: &str = "settings_backup";
const FOLDER_JSON: &str = "folder.json";

/// What the backend keeps for the plugin.
#[derive(Default)]
pub struct SettingsBackupHost {
    /// One copy, restore or deletion at a time.
    one: Mutex<()>,
    /// Activity said once that the player's folder cannot be written.
    folder_told: AtomicBool,
}

/// `folder.json`: the folder "Also copy to a folder" writes to.
#[derive(Serialize, Deserialize)]
struct Folder {
    path: PathBuf,
}

/// This PC's name as one plain folder name.
fn pc_name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .ok();
    let name: String = name
        .unwrap_or_default()
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(63)
        .collect();
    if name.is_empty() { "PC".into() } else { name }
}

fn dirs_of(f: &Found) -> Vec<ChannelDir> {
    f.install
        .channels
        .iter()
        .map(|c| ChannelDir {
            name: c.name.clone(),
            dir: c.dir.clone(),
        })
        .collect()
}

fn build_of(ch: &Channel) -> Option<Build> {
    ch.build.as_ref().map(|b| convert::build(Some(b)))
}

/// The build of a set's channels, when they all have the same one.
fn set_build(f: &Found, set: &Set) -> Option<Build> {
    let mut builds = set
        .channels
        .iter()
        .map(|n| f.install.channel(n).and_then(build_of));
    let first = builds.next()??;
    builds.all(|b| b.as_ref() == Some(&first)).then_some(first)
}

fn runs(f: &Found, channels: &[ChannelDir]) -> bool {
    let seen = running::scan();
    channels.iter().any(|c| {
        seen.iter()
            .any(|s| running::blocks(s, f.install.prefix.as_deref(), &c.name, &c.dir))
    })
}

fn no_copy() -> AppError {
    err(ErrorCode::NotFound, "This copy is not there any more.")
}

fn why(reason: Reason) -> &'static str {
    match reason {
        Reason::Start => "the game started",
        Reason::Exit => "the game closed",
        Reason::App => "the app started or Settings backup was switched on",
        Reason::Manual => "Back up now",
        Reason::BeforeRestore => "before a restore",
    }
}

impl RealBackend {
    fn sb_lock(&self) -> MutexGuard<'_, ()> {
        self.settings_backup
            .one
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn sb_home(&self) -> PathBuf {
        self.dirs().data.join("backups").join("settings")
    }

    /// The copies of an install the app knows; `None` before its first copy.
    fn sb_root(&self, f: &Found) -> Option<PathBuf> {
        f.id.as_ref().map(|id| self.sb_home().join(id))
    }

    fn sb_folder(&self) -> Option<PathBuf> {
        fsutil::read_json::<Folder>(&self.sb_home().join(FOLDER_JSON))
            .ok()
            .flatten()
            .map(|f| f.path)
    }

    /// Where the second copy goes: the option is on and a folder is picked.
    fn sb_second(&self, id: &str) -> Option<(PathBuf, PathBuf)> {
        let on = self
            .plugin_options
            .get(SETTINGS_BACKUP_ID, COPY_TO_FOLDER)
            .unwrap_or(false);
        let picked = self.sb_folder().filter(|_| on)?;
        let root = picked.join(pc_name()).join(id);
        Some((picked, root))
    }

    /// Writes a copy into the player's folder too; false when that did not work, said once in
    /// Activity.
    fn sb_mirror(&self, id: &str, copy: &Copy, now: u64) -> bool {
        let Some((picked, root)) = self.sb_second(id) else {
            return true;
        };
        // A folder that is gone (a drive not plugged in) is not made again.
        let done = picked.is_dir()
            && store::mirror(&root, copy).is_ok()
            && store::prune(&root, &copy.manifest.set, now).is_ok();
        if !done
            && !self
                .settings_backup
                .folder_told
                .swap(true, Ordering::Relaxed)
        {
            self.log(
                LogLevel::Warn,
                None,
                None,
                "Settings backup: your folder for the second copy is missing or cannot be written. The copies in the app are not affected.",
            );
        }
        done
    }

    /// One copy of one set. Held: the lock.
    fn sb_copy(
        &self,
        f: &Found,
        id: &str,
        set: &Set,
        read: files::Read,
        reason: Reason,
        made: &mut SettingsBackupMade,
    ) {
        let root = self.sb_home().join(id);
        let now = fsutil::unix_now();
        let channel = (set.channels.len() == 1).then(|| set.channels[0].as_str());
        let of = set.channels.join(" and ");
        store::clean(&root, &set.key);
        let about = About {
            set: set.key.clone(),
            channels: set.channels.clone(),
            reason,
            now,
            app_version: self.ctx().app_version.clone(),
            build: set_build(f, set),
        };
        let copy = match store::save(&root, &about, &read) {
            Ok(Saved::New(c)) => {
                made.made += 1;
                made.left_out += c.manifest.left_out;
                self.log(
                    LogLevel::Info,
                    None,
                    channel,
                    &format!(
                        "Settings backup: copied the settings of {of} ({} files; {})",
                        c.manifest.files.len(),
                        why(reason)
                    ),
                );
                if c.manifest.left_out > 0 {
                    self.log(
                        LogLevel::Warn,
                        None,
                        channel,
                        &format!(
                            "Settings backup: {} files of {of} were left out ({} too large, {} not readable then)",
                            c.manifest.left_out, read.too_large, read.unread
                        ),
                    );
                }
                c
            }
            Ok(Saved::Same(c)) => {
                made.same += 1;
                c
            }
            Ok(Saved::Nothing) => return,
            Err(_) => {
                made.failed += 1;
                self.log(
                    LogLevel::Error,
                    None,
                    channel,
                    &format!("Settings backup: the settings of {of} could not be copied (disk full, or no right to write in the app's data folder)"),
                );
                return;
            }
        };
        // Old copies go only now that the new one is there.
        if store::prune(&root, &set.key, now).is_err() {
            self.log(
                LogLevel::Warn,
                None,
                channel,
                "Settings backup: an old copy could not be deleted",
            );
        }
        made.folder_failed |= !self.sb_mirror(id, &copy, now);
    }

    /// Copies the `wanted` sets (`root`: the install's copies, `None` before it has an id).
    /// An install gets an id in config.toml only when a wanted set has a file to copy: a
    /// background copy never registers an install the player did not set up and that has
    /// nothing to keep.
    fn sb_run(
        &self,
        reason: Reason,
        wanted: impl Fn(&Found, &Set, Option<&Path>) -> bool,
    ) -> SettingsBackupMade {
        let mut made = SettingsBackupMade::default();
        let _one = self.sb_lock();
        // Files the game holds open: one wait for the whole run, then one more try each.
        let mut wait = files::Wait::new(Patience::default());
        for mut f in self.installs() {
            let all = sets(&dirs_of(&f));
            let root = self.sb_root(&f);
            let todo: Vec<(&Set, files::Read)> = all
                .iter()
                .filter(|s| wanted(&f, s, root.as_deref()))
                .map(|s| (s, files::read_in(s, &mut wait)))
                .filter(|(_, r)| !r.files.is_empty())
                .collect();
            if todo.is_empty() {
                continue;
            }
            let Ok(id) = self.register(&mut f) else {
                made.failed += 1;
                continue;
            };
            for (set, read) in todo {
                self.sb_copy(&f, &id, set, read, reason, &mut made);
            }
        }
        self.sizes_changed();
        made
    }

    /// The sets whose copies a channel's list shows, with their channels.
    fn sb_sets(&self, f: &Found, channel: &str) -> Vec<(String, Vec<String>)> {
        let is = |n: &String| n.eq_ignore_ascii_case(channel);
        let mut out: Vec<(String, Vec<String>)> = sets(&dirs_of(f))
            .into_iter()
            .filter(|s| s.channels.iter().any(is))
            .map(|s| (s.key, s.channels))
            .collect();
        let Some(root) = self.sb_root(f) else {
            return out;
        };
        for key in store::set_keys(&root) {
            if out.iter().any(|(k, _)| *k == key) {
                continue;
            }
            // Copies from when the channels were linked otherwise.
            if let Some(c) = store::list(&root, &key).pop()
                && (key == key_of(channel)
                    || (key.starts_with(SHARED) && c.manifest.channels.iter().any(is)))
            {
                out.push((key, c.manifest.channels));
            }
        }
        out
    }

    fn sb_view(&self, req: &ChannelRef) -> CmdResult<SettingsBackupList> {
        let f = self.resolve(req)?;
        let c = f.channel(&req.channel)?;
        let root = self.sb_root(&f);
        let sets = self
            .sb_sets(&f, &c.name)
            .into_iter()
            .map(|(key, channels)| {
                let copies = root
                    .as_deref()
                    .map(|r| store::list(r, &key))
                    .unwrap_or_default();
                set_view(&key, channels, &copies)
            })
            .filter(|s| !s.copies.is_empty())
            .collect();
        let here = [ChannelDir {
            name: c.name.clone(),
            dir: c.dir.clone(),
        }];
        Ok(SettingsBackupList {
            channel: req.clone(),
            game_running: runs(&f, &here),
            sets,
            others: f
                .install
                .channels
                .iter()
                .filter(|x| x.name != c.name)
                .map(|x| x.name.clone())
                .collect(),
            keep_newest: store::KEEP_NEWEST as u32,
            keep_days: store::KEEP_DAYS as u32,
            keep_before_restore_days: store::KEEP_BEFORE_RESTORE_DAYS as u32,
        })
    }

    /// A copy a request names, with its install and the folder of that install's copies.
    fn sb_find(&self, r: &SettingsCopyRef) -> CmdResult<(Found, PathBuf, Copy)> {
        let f = self.resolve(&r.channel)?;
        if !valid_key(&r.set) || !store::valid_id(&r.copy) {
            return Err(no_copy());
        }
        let root = self.sb_root(&f).ok_or_else(no_copy)?;
        if !self
            .sb_sets(&f, &r.channel.channel)
            .iter()
            .any(|(k, _)| *k == r.set)
        {
            return Err(no_copy());
        }
        let copy = store::find(&root, &r.set, &r.copy).ok_or_else(no_copy)?;
        Ok((f, root, copy))
    }

    fn sb_target(f: &Found, from: &SettingsCopyRef, into: Option<&str>) -> CmdResult<Target> {
        let into = into.unwrap_or(&from.channel.channel);
        Target::new(&f.install.root, &dirs_of(f), into).ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                format!("channel {into} is not in this install"),
            )
        })
    }

    fn sb_set_folder(&self, folder: Option<PathBuf>) -> CmdResult<()> {
        let at = self.sb_home().join(FOLDER_JSON);
        self.settings_backup
            .folder_told
            .store(false, Ordering::Relaxed);
        match folder {
            Some(path) => fsutil::write_json(&at, &Folder { path }).map_err(io),
            None => match fsutil::remove_retry(&at) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
                _ => Ok(()),
            },
        }
    }
}

impl SettingsBackupBackend for RealBackend {
    fn settings_backup_switch(&self) -> bool {
        switch_of(&self.config(), KEY)
    }

    fn settings_backup_set_switch(&self, on: bool) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        set_switch(&mut cfg, KEY, on);
        cfg.save(self.dirs()).map_err(io)
    }

    fn settings_backup_overview(&self) -> CmdResult<SettingsBackupOverview> {
        on(self.settings_backup_switch())?;
        let mut newest = Vec::new();
        let mut bytes = 0;
        for f in self.installs() {
            let Some(root) = self.sb_root(&f) else {
                continue;
            };
            for key in store::set_keys(&root) {
                let copies = store::list(&root, &key);
                bytes += copies.iter().map(Copy::bytes).sum::<u64>();
                if let Some(c) = copies.last() {
                    newest.push(SettingsNewest {
                        install: f.ui_id(),
                        root: path_text(&f.install.root),
                        // A channel's own set is that channel's, also when its newest copy was
                        // taken before a restore and names the channels sharing `user/` too.
                        channels: c
                            .manifest
                            .channels
                            .iter()
                            .filter(|n| key.starts_with(SHARED) || key_of(n) == key)
                            .cloned()
                            .collect(),
                        set: key,
                        copies: copies.len() as u32,
                        time: fsutil::rfc3339(c.manifest.time),
                    });
                }
            }
        }
        let folder = self.sb_folder();
        Ok(SettingsBackupOverview {
            newest,
            bytes,
            folder_there: folder.as_deref().is_some_and(Path::is_dir),
            folder: folder.as_deref().map(path_text),
        })
    }

    fn settings_backup_list(&self, req: SettingsBackupRequest) -> CmdResult<SettingsBackupList> {
        on(self.settings_backup_switch())?;
        self.sb_view(&req.channel)
    }

    fn settings_backup_now(&self, req: SettingsBackupNowRequest) -> CmdResult<SettingsBackupMade> {
        on(self.settings_backup_switch())?;
        let Some(ch) = req.channel else {
            return Ok(self.sb_run(Reason::Manual, |_, _, _| true));
        };
        let f = self.resolve(&ch)?;
        let name = f.channel(&ch.channel)?.name.clone();
        let install = f.install.root.clone();
        Ok(self.sb_run(Reason::Manual, |f, s, _| {
            f.install.root == install && s.channels.contains(&name)
        }))
    }

    fn settings_backup_compare(
        &self,
        req: SettingsCompareRequest,
    ) -> CmdResult<SettingsComparison> {
        on(self.settings_backup_switch())?;
        let (f, root, copy) = self.sb_find(&req.from)?;
        let target = Self::sb_target(&f, &req.from, req.into.as_deref())?;
        let c = restore::compare(&target, &copy, Patience::default())
            .map_err(|r| refused(&r, target.name()))?;
        let all = store::list(&root, &req.from.set);
        let at = all.iter().position(|x| x.id == copy.id);
        let earlier = at.and_then(|i| i.checked_sub(1)).and_then(|i| all.get(i));
        let also = target
            .with
            .iter()
            .filter(|c| c.name != target.name())
            .map(|c| c.name.clone())
            .collect();
        Ok(compare_view(
            req.from,
            copy_view(&copy, earlier),
            target.name(),
            also,
            runs(&f, &target.with),
            c,
        ))
    }

    fn settings_backup_restore(&self, req: SettingsRestoreRequest) -> CmdResult<SettingsRestored> {
        on(self.settings_backup_switch())?;
        fsutil::refuse_elevated().map_err(|e| err(ErrorCode::Invalid, e))?;
        let _one = self.sb_lock();
        let (f, root, copy) = self.sb_find(&req.from)?;
        let target = Self::sb_target(&f, &req.from, req.into.as_deref())?;
        let id = f.id.clone().ok_or_else(no_copy)?;
        let ch = f.channel(target.name())?;
        // An apply writes USER.cfg too: one of the two at a time.
        let _l = self.channel_lock(&id, ch)?;
        let now = fsutil::unix_now();
        let done = Restore {
            target: &target,
            copy: &copy,
            files: req.files.as_deref(),
            stamp: &req.stamp,
            root: &root,
            now,
            app_version: &self.ctx().app_version,
            build: build_of(ch),
            patience: Patience::default(),
            running: &|| runs(&f, &target.with),
        }
        .run();
        let of = target.name().to_string();
        let done = done.map_err(|r| {
            let e = refused(&r, &of);
            let level = match r {
                Refusal::Half { .. } | Refusal::Write(_) => LogLevel::Error,
                _ => LogLevel::Warn,
            };
            self.log(
                level,
                None,
                Some(&of),
                &format!("Settings backup: not put back. {}", e.message),
            );
            e
        })?;
        self.sizes_changed();
        if let Some(b) = &done.before {
            let _ = store::prune(&root, &b.manifest.set, now);
            self.sb_mirror(&id, b, now);
        }
        if !done.written.is_empty() {
            let kept = match &done.before {
                Some(b) => format!(
                    "the files from before are in the copy of {}",
                    fsutil::rfc3339(b.manifest.time)
                ),
                None => "there were no files before".into(),
            };
            self.log(
                LogLevel::Info,
                None,
                Some(&of),
                &format!(
                    "Settings backup: put back {} on {of} from the copy of {}; {kept}",
                    names_for_log(&done.written),
                    fsutil::rfc3339(copy.manifest.time)
                ),
            );
        }
        // The restored USER.cfg is the player's: never rewritten here. Without our language line
        // enhanced text waits for the next apply, which writes the line again (usercfg ledger).
        let note = (done.written.iter().any(|p| p == files::USER_CFG)
            && self.is_set_up(&f, ch)
            && Self::language(ch).0 != Language::English)
            .then(|| {
                let line = format!(
                    "The USER.cfg put back on {of} has no g_language = english line, so the \
                     enhanced text does not load until the next apply (Apply, or the launch \
                     hook at the next game start), which writes the line again."
                );
                self.log(LogLevel::Warn, None, Some(&of), &line);
                line
            });
        Ok(SettingsRestored {
            note,
            written: done.written,
            same: done.same,
            before: done.before.map(|b| SettingsCopyRef {
                channel: ChannelRef {
                    install: req.from.channel.install.clone(),
                    channel: of.clone(),
                },
                set: b.manifest.set,
                copy: b.id,
            }),
            into: of,
        })
    }

    fn settings_backup_delete(&self, req: SettingsCopyRef) -> CmdResult<SettingsBackupList> {
        on(self.settings_backup_switch())?;
        {
            let _one = self.sb_lock();
            let (_, _, copy) = self.sb_find(&req)?;
            store::remove(&copy)
                .map_err(|_| err(ErrorCode::Internal, "The copy could not be deleted."))?;
            self.sizes_changed();
            self.log(
                LogLevel::Info,
                None,
                Some(&req.channel.channel),
                &format!(
                    "Settings backup: deleted the copy of {}",
                    fsutil::rfc3339(copy.manifest.time)
                ),
            );
        }
        self.sb_view(&req.channel)
    }

    fn settings_backup_open(&self, req: SettingsCopyRef) -> CmdResult<()> {
        on(self.settings_backup_switch())?;
        let (_, _, copy) = self.sb_find(&req)?;
        open::that_detached(&copy.dir)
            .map_err(|_| err(ErrorCode::Internal, "The folder could not be opened."))
    }

    fn settings_backup_pick_folder(&self) -> CmdResult<SettingsBackupOverview> {
        on(self.settings_backup_switch())?;
        let picked =
            self.cfg.dialogs.get().and_then(|d| {
                d.pick_folder("Where should the second copy of your game settings go?")
            });
        if let Some(p) = picked {
            let real = fsutil::canonicalize(&p).map_err(io)?;
            // Every folder of the app: data, config, cache (pruned without asking) and the
            // asset cache wherever it was put.
            let d = self.dirs();
            let ours: Vec<PathBuf> = [&d.data, &d.config, &d.cache]
                .into_iter()
                .cloned()
                .chain(self.asset_cache().ok().map(|c| c.root().to_path_buf()))
                .map(|p| fsutil::canonical_lenient(&p))
                .collect();
            let in_game = self
                .installs()
                .iter()
                .any(|f| fsutil::canonicalize(&f.install.root).is_ok_and(|r| real.starts_with(r)));
            if in_game || ours.iter().any(|o| real.starts_with(o)) {
                return Err(err(
                    ErrorCode::Invalid,
                    "Pick a folder outside of the game and of the app's own folders (its data, settings and caches).",
                ));
            }
            self.sb_set_folder(Some(real))?;
        }
        self.settings_backup_overview()
    }

    fn settings_backup_forget_folder(&self) -> CmdResult<SettingsBackupOverview> {
        on(self.settings_backup_switch())?;
        self.sb_set_folder(None)?;
        self.settings_backup_overview()
    }

    fn settings_backup_joysticks(
        &self,
        req: SettingsBackupRequest,
    ) -> CmdResult<Option<SettingsJoystickCopy>> {
        on(self.settings_backup_switch())?;
        if !self.joysticks_switch() {
            return Err(err(ErrorCode::Invalid, "Joystick slots is off."));
        }
        // Both plugins ask Joystick slots' own reader; neither opens the other's files.
        let facts = self.joysticks_read(&req.channel)?.facts;
        let (Some(saved), Some(session), false) = (&facts.saved, &facts.session, facts.running)
        else {
            return Ok(None);
        };
        let f = self.resolve(&req.channel)?;
        let Some(root) = self.sb_root(&f) else {
            return Ok(None);
        };
        let mut copies: Vec<Copy> = self
            .sb_sets(&f, &req.channel.channel)
            .into_iter()
            .flat_map(|(key, _)| store::list(&root, &key))
            .collect();
        copies.sort_by_key(|c| c.manifest.taken_at);
        Ok(
            good_controls(&copies, saved, session.start_ms).map(|(c, file)| SettingsJoystickCopy {
                from: SettingsCopyRef {
                    channel: req.channel,
                    set: c.manifest.set.clone(),
                    copy: c.id.clone(),
                },
                taken_at: fsutil::rfc3339(c.manifest.taken_at),
                file,
            }),
        )
    }

    fn settings_backup_auto(
        &self,
        reason: SettingsCopyReason,
        channel: Option<&str>,
        older_than: Option<u64>,
    ) -> CmdResult<SettingsBackupMade> {
        on(self.settings_backup_switch())?;
        let now = fsutil::unix_now();
        Ok(self.sb_run(reason, |_, set, root| {
            channel.is_none_or(|c| set.channels.iter().any(|n| n.eq_ignore_ascii_case(c)))
                && older_than.is_none_or(|age| {
                    root.map(|r| store::list(r, &set.key))
                        .unwrap_or_default()
                        .last()
                        .is_none_or(|c| c.manifest.time.saturating_add(age) < now)
                })
        }))
    }

    fn settings_backup_game_runs(&self, channel: Option<&str>) -> bool {
        self.installs().iter().any(|f| {
            let on: Vec<ChannelDir> = dirs_of(f)
                .into_iter()
                .filter(|c| channel.is_none_or(|n| c.name.eq_ignore_ascii_case(n)))
                .collect();
            runs(f, &on)
        })
    }
}
