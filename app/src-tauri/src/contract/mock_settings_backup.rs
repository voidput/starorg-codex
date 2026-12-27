//! Settings backup on the mock backend: made-up copies in memory, a file being a path, a size
//! and a version number. Off at first, as in a new config. No file is read or written.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use starorg_core::fsutil::{rfc3339, stamp};

use super::joysticks::JoystickBackend;
use super::mock::MockBackend;
use super::settings_backup::*;
use super::types::*;
use crate::settings_backup::restore::Refusal;

/// 2026-11-14T20:10:00Z, the mock's own evening.
const NOW_S: u64 = 1_794_687_000;
const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

#[derive(Debug, Clone, PartialEq, Eq)]
struct File {
    path: &'static str,
    bytes: u64,
    version: u32,
}

const PATHS: [(&str, u64); 9] = [
    ("USER.cfg", 412),
    ("user/client/0/Profiles/default/actionmaps.xml", 74_120),
    ("user/client/0/Profiles/default/attributes.xml", 9_806),
    ("user/client/0/PowerPresets/ExampleShip.xml", 1_214),
    (
        "user/client/0/controls/mappings/layout_example_exported.xml",
        61_377,
    ),
    ("user/client/0/customcharacters/Example.chf", 4_096),
    ("user/client/0/frontend/settings.json", 388),
    ("user/client/0/game.cfg", 2_301),
    ("user/client/0/spawnscreen/lastspawn.json", 96),
];

/// Every file, with the version numbers of `other` where they are not 1.
fn files(other: &[(usize, u32)]) -> Vec<File> {
    PATHS
        .iter()
        .enumerate()
        .map(|(i, (path, bytes))| File {
            path,
            bytes: *bytes,
            version: other.iter().find(|(n, _)| *n == i).map_or(1, |(_, v)| *v),
        })
        .collect()
}

#[derive(Debug, Clone)]
struct MockCopy {
    id: String,
    reason: SettingsCopyReason,
    at: u64,
    files: Vec<File>,
    left_out: u32,
    while_writing: bool,
}

impl MockCopy {
    fn new(reason: SettingsCopyReason, at: u64, files: Vec<File>) -> Self {
        Self {
            id: format!("{}-{}", stamp(at), reason.slug()),
            reason,
            at,
            files,
            left_out: 0,
            while_writing: false,
        }
    }
}

struct Data {
    /// Oldest first, by channel.
    copies: BTreeMap<String, Vec<MockCopy>>,
    now: BTreeMap<String, Vec<File>>,
    folder: Option<String>,
    /// Seconds the mock's clock moved: every copy is a second later.
    clock: u64,
}

impl Default for Data {
    fn default() -> Self {
        use SettingsCopyReason as R;
        let mut writing = MockCopy::new(R::Start, NOW_S - 2 * DAY, files(&[(1, 2), (2, 2)]));
        writing.while_writing = true;
        let mut left = MockCopy::new(R::Exit, NOW_S - DAY, files(&[(1, 2), (2, 3), (8, 2)]));
        left.left_out = 1;
        let live = vec![
            MockCopy::new(R::App, NOW_S - 9 * DAY, files(&[])),
            MockCopy::new(R::Manual, NOW_S - 6 * DAY, files(&[(1, 2)])),
            writing,
            left,
            MockCopy::new(
                R::BeforeRestore,
                NOW_S - 5 * HOUR,
                files(&[(1, 3), (2, 3), (8, 2)]),
            ),
        ];
        let ptu = vec![MockCopy::new(R::App, NOW_S - 3 * DAY, files(&[(1, 9)]))];
        let mut placed = files(&[(1, 4), (2, 3), (8, 3)]);
        // One file of the copies is gone from the game folder.
        placed.retain(|f| f.path != PATHS[3].0);
        Self {
            copies: BTreeMap::from([("LIVE".into(), live), ("PTU".into(), ptu)]),
            now: BTreeMap::from([("LIVE".into(), placed), ("PTU".into(), files(&[(1, 9)]))]),
            folder: None,
            clock: 0,
        }
    }
}

#[derive(Default)]
pub struct MockSettingsBackup {
    on: AtomicBool,
    running: AtomicBool,
    data: Mutex<Data>,
}

fn differ(old: &[File], new: &[File]) -> Vec<String> {
    let mut out: Vec<String> = new
        .iter()
        .filter(|f| !old.contains(f))
        .chain(old.iter().filter(|f| !new.iter().any(|n| n.path == f.path)))
        .map(|f| f.path.to_string())
        .collect();
    out.sort();
    out
}

fn view(channel: &str, copies: &[MockCopy], i: usize) -> SettingsCopy {
    let c = &copies[i];
    SettingsCopy {
        id: c.id.clone(),
        reason: c.reason,
        time: rfc3339(c.at),
        taken_at: rfc3339(c.at),
        build: Some(Build {
            branch: Some("sc-alpha-4.10.0".into()),
            game_version: Some("4.10.0".into()),
            change: Some(13_165_946),
            version: Some("4.10.200.58746".into()),
        }),
        files: c.files.len() as u32,
        bytes: c.files.iter().map(|f| f.bytes).sum(),
        changed: i
            .checked_sub(1)
            .map(|p| differ(&copies[p].files, &c.files))
            .unwrap_or_default(),
        left_out: c.left_out,
        while_writing: c.while_writing,
        channels: vec![channel.into()],
    }
}

impl MockBackend {
    fn sb_data(&self) -> MutexGuard<'_, Data> {
        self.settings_backup
            .data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The game runs from now on, or no longer (tests).
    pub fn set_settings_game_running(&self, on: bool) {
        self.settings_backup.running.store(on, Ordering::Relaxed);
    }

    fn sb_ready(&self, ch: &ChannelRef) -> CmdResult<()> {
        on(self.settings_backup_switch())?;
        if self.has_channel(ch) {
            return Ok(());
        }
        Err(AppError::new(ErrorCode::NotFound, "No such channel."))
    }

    fn sb_index(d: &Data, r: &SettingsCopyRef) -> CmdResult<usize> {
        d.copies
            .get(&r.channel.channel)
            .filter(|_| r.set == r.channel.channel)
            .and_then(|all| all.iter().position(|c| c.id == r.copy))
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "This copy is not there any more."))
    }

    fn sb_take(
        d: &mut Data,
        channel: &str,
        reason: SettingsCopyReason,
        m: &mut SettingsBackupMade,
    ) {
        let Some(now) = d.now.get(channel).cloned() else {
            return;
        };
        d.clock += 1;
        let at = NOW_S + d.clock;
        let all = d.copies.entry(channel.to_string()).or_default();
        match all.last_mut() {
            Some(c) if c.files == now && reason != SettingsCopyReason::BeforeRestore => {
                c.at = at;
                m.same += 1;
            }
            _ => {
                all.push(MockCopy::new(reason, at, now));
                m.made += 1;
            }
        }
    }
}

impl SettingsBackupBackend for MockBackend {
    fn settings_backup_switch(&self) -> bool {
        self.settings_backup.on.load(Ordering::Relaxed)
    }

    fn settings_backup_set_switch(&self, on: bool) -> CmdResult<()> {
        self.settings_backup.on.store(on, Ordering::Relaxed);
        Ok(())
    }

    fn settings_backup_overview(&self) -> CmdResult<SettingsBackupOverview> {
        on(self.settings_backup_switch())?;
        let d = self.sb_data();
        Ok(SettingsBackupOverview {
            newest: d
                .copies
                .iter()
                .filter_map(|(ch, all)| {
                    Some(SettingsNewest {
                        install: "inst-7f3a".into(),
                        root: "/games/StarCitizen".into(),
                        set: ch.clone(),
                        channels: vec![ch.clone()],
                        copies: all.len() as u32,
                        time: rfc3339(all.last()?.at),
                    })
                })
                .collect(),
            bytes: d
                .copies
                .values()
                .flatten()
                .flat_map(|c| &c.files)
                .map(|f| f.bytes)
                .sum(),
            folder: d.folder.clone(),
            folder_there: d.folder.is_some(),
        })
    }

    fn settings_backup_list(&self, req: SettingsBackupRequest) -> CmdResult<SettingsBackupList> {
        self.sb_ready(&req.channel)?;
        let d = self.sb_data();
        let ch = &req.channel.channel;
        let sets = d
            .copies
            .get(ch)
            .filter(|all| !all.is_empty())
            .map(|all| SettingsSet {
                key: ch.clone(),
                channels: vec![ch.clone()],
                copies: (0..all.len()).rev().map(|i| view(ch, all, i)).collect(),
            })
            .into_iter()
            .collect();
        Ok(SettingsBackupList {
            game_running: self.settings_backup_game_runs(Some(ch)),
            sets,
            others: ["LIVE", "HOTFIX", "PTU"]
                .into_iter()
                .filter(|c| c != ch)
                .map(String::from)
                .collect(),
            channel: req.channel,
            keep_newest: 20,
            keep_days: 14,
            keep_before_restore_days: 30,
        })
    }

    fn settings_backup_now(&self, req: SettingsBackupNowRequest) -> CmdResult<SettingsBackupMade> {
        on(self.settings_backup_switch())?;
        if let Some(ch) = &req.channel {
            self.sb_ready(ch)?;
        }
        self.settings_backup_auto(
            SettingsCopyReason::Manual,
            req.channel.as_ref().map(|c| c.channel.as_str()),
            None,
        )
    }

    fn settings_backup_compare(
        &self,
        req: SettingsCompareRequest,
    ) -> CmdResult<SettingsComparison> {
        self.sb_ready(&req.from.channel)?;
        let into = req.into.unwrap_or_else(|| req.from.channel.channel.clone());
        self.sb_ready(&ChannelRef {
            install: req.from.channel.install.clone(),
            channel: into.clone(),
        })?;
        let d = self.sb_data();
        let i = Self::sb_index(&d, &req.from)?;
        let all = &d.copies[&req.from.channel.channel];
        let empty = Vec::new();
        let now = d.now.get(&into).unwrap_or(&empty);
        let mut stamp = 0u64;
        let files: Vec<SettingsFileLine> = all[i]
            .files
            .iter()
            .map(|f| {
                let there = now.iter().find(|n| n.path == f.path);
                stamp = stamp * 11 + there.map_or(0, |n| u64::from(n.version));
                SettingsFileLine {
                    path: f.path.into(),
                    change: match there {
                        None => SettingsChange::Added,
                        Some(n) if n == f => SettingsChange::Same,
                        Some(_) => SettingsChange::Replaced,
                    },
                    bytes: f.bytes,
                    now_time: there
                        .map(|n| rfc3339(NOW_S - if n.version > 3 { HOUR } else { 7 * DAY })),
                }
            })
            .collect();
        Ok(SettingsComparison {
            copy: view(&req.from.channel.channel, all, i),
            extra: now
                .iter()
                .filter(|n| !all[i].files.iter().any(|f| f.path == n.path))
                .count() as u32,
            stamp: format!("{stamp:016x}"),
            game_running: self.settings_backup_game_runs(Some(&into)),
            into,
            also: Vec::new(),
            files,
            from: req.from,
        })
    }

    fn settings_backup_restore(&self, req: SettingsRestoreRequest) -> CmdResult<SettingsRestored> {
        let c = self.settings_backup_compare(SettingsCompareRequest {
            from: req.from.clone(),
            into: req.into,
        })?;
        if c.game_running {
            return Err(refused(&Refusal::GameRunning, &c.into));
        }
        if c.stamp != req.stamp {
            return Err(refused(&Refusal::Stale, &c.into));
        }
        let mut d = self.sb_data();
        let i = Self::sb_index(&d, &req.from)?;
        let copy = d.copies[&req.from.channel.channel][i].files.clone();
        let asked: Vec<File> = match &req.files {
            None => copy,
            Some(some) => {
                let of: Vec<File> = copy
                    .into_iter()
                    .filter(|f| some.iter().any(|s| s == f.path))
                    .collect();
                if of.is_empty() || of.len() != some.len() {
                    return Err(refused(&Refusal::NotInCopy, &c.into));
                }
                of
            }
        };
        let there = d.now.get(&c.into).cloned().unwrap_or_default();
        let write: Vec<File> = asked
            .iter()
            .filter(|f| !there.contains(f))
            .cloned()
            .collect();
        let mut before = None;
        if !write.is_empty() {
            let mut made = SettingsBackupMade::default();
            Self::sb_take(
                &mut d,
                &c.into,
                SettingsCopyReason::BeforeRestore,
                &mut made,
            );
            before = (made.made > 0).then(|| SettingsCopyRef {
                channel: ChannelRef {
                    install: req.from.channel.install.clone(),
                    channel: c.into.clone(),
                },
                set: c.into.clone(),
                copy: d.copies[&c.into]
                    .last()
                    .map(|c| c.id.clone())
                    .unwrap_or_default(),
            });
            let place = d.now.entry(c.into.clone()).or_default();
            place.retain(|f| !write.iter().any(|w| w.path == f.path));
            place.extend(write.iter().cloned());
            place.sort_by_key(|f| f.path);
        }
        Ok(SettingsRestored {
            same: (asked.len() - write.len()) as u32,
            written: write.iter().map(|f| f.path.to_string()).collect(),
            before,
            into: c.into,
            note: None,
        })
    }

    fn settings_backup_delete(&self, req: SettingsCopyRef) -> CmdResult<SettingsBackupList> {
        self.sb_ready(&req.channel)?;
        {
            let mut d = self.sb_data();
            let i = Self::sb_index(&d, &req)?;
            if let Some(all) = d.copies.get_mut(&req.channel.channel) {
                all.remove(i);
            }
        }
        self.settings_backup_list(SettingsBackupRequest {
            channel: req.channel,
        })
    }

    fn settings_backup_open(&self, req: SettingsCopyRef) -> CmdResult<()> {
        self.sb_ready(&req.channel)?;
        Self::sb_index(&self.sb_data(), &req).map(|_| ())
    }

    fn settings_backup_pick_folder(&self) -> CmdResult<SettingsBackupOverview> {
        on(self.settings_backup_switch())?;
        self.sb_data().folder = Some("/home/example/Sync".into());
        self.settings_backup_overview()
    }

    fn settings_backup_forget_folder(&self) -> CmdResult<SettingsBackupOverview> {
        on(self.settings_backup_switch())?;
        self.sb_data().folder = None;
        self.settings_backup_overview()
    }

    fn settings_backup_joysticks(
        &self,
        req: SettingsBackupRequest,
    ) -> CmdResult<Option<SettingsJoystickCopy>> {
        self.sb_ready(&req.channel)?;
        if !self.joysticks_switch() {
            return Err(AppError::new(ErrorCode::Invalid, "Joystick slots is off."));
        }
        let facts = self.joysticks_read(&req.channel)?.facts;
        if facts.saved.is_none() || facts.session.is_none() || facts.running {
            return Ok(None);
        }
        let d = self.sb_data();
        Ok(d.copies
            .get(&req.channel.channel)
            .and_then(|all| all.iter().rfind(|c| c.reason == SettingsCopyReason::Exit))
            .map(|c| SettingsJoystickCopy {
                from: SettingsCopyRef {
                    set: req.channel.channel.clone(),
                    channel: req.channel,
                    copy: c.id.clone(),
                },
                taken_at: rfc3339(c.at),
                file: CONTROLS.into(),
            }))
    }

    fn settings_backup_auto(
        &self,
        reason: SettingsCopyReason,
        channel: Option<&str>,
        _older_than: Option<u64>,
    ) -> CmdResult<SettingsBackupMade> {
        on(self.settings_backup_switch())?;
        let mut made = SettingsBackupMade::default();
        let mut d = self.sb_data();
        let all: Vec<String> = d.now.keys().cloned().collect();
        for ch in all
            .iter()
            .filter(|c| channel.is_none_or(|n| n == c.as_str()))
        {
            Self::sb_take(&mut d, ch, reason, &mut made);
        }
        Ok(made)
    }

    fn settings_backup_game_runs(&self, _channel: Option<&str>) -> bool {
        self.settings_backup.running.load(Ordering::Relaxed)
    }
}
