//! Settings backup in contract form (`crate::settings_backup`; user guide, "Settings backup"):
//! the copies of the game's settings, keybinds and characters, what a restore would change, and
//! the restore. Self-contained like [`super::plugins`]: types, the [`SettingsBackupBackend`] half
//! of the backend and the commands live here. Mirrored in
//! `app/src/lib/contract/settingsbackup.ts`.
//!
//! - While the plugin is off every command is refused, before anything is read. The copies stay
//!   on disk.
//! - A restore takes the `stamp` of the comparison the player was shown: files that changed since
//!   are never overwritten unseen. It is refused while the game runs.
//! - File names go to the app's own window only (a character's or a controller's name can be one);
//!   Activity lines and errors count files, and name only the game's fixed ones.

use super::types::*;
use super::{BackendState, run};
use crate::joysticks::actionmaps;
use crate::joysticks::order::{Saved, good_copy};
pub use crate::settings_backup::Reason as SettingsCopyReason;
use crate::settings_backup::restore::{Change, Comparison, Refusal};
use crate::settings_backup::store::{self, Copy};
use serde::{Deserialize, Serialize};
use starorg_core::fsutil::rfc3339;

/// The controls file, as a copy names it (any case).
pub const CONTROLS: &str = "user/client/0/Profiles/default/actionmaps.xml";

/// `settings_backup_list`, `settings_backup_joysticks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBackupRequest {
    pub channel: ChannelRef,
}

/// `settings_backup_now`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBackupNowRequest {
    /// `null`: every channel of every install.
    pub channel: Option<ChannelRef>,
}

/// One copy, as every command names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsCopyRef {
    /// The channel whose list the copy is in.
    pub channel: ChannelRef,
    pub set: String,
    pub copy: String,
}

/// `settings_backup_compare`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsCompareRequest {
    pub from: SettingsCopyRef,
    /// The channel to put it into; `null`: the one it is listed under.
    pub into: Option<String>,
}

/// `settings_backup_restore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsRestoreRequest {
    pub from: SettingsCopyRef,
    pub into: Option<String>,
    /// The files to put back; `null`: every file of the copy.
    pub files: Option<Vec<String>>,
    /// [`SettingsComparison::stamp`].
    pub stamp: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsCopy {
    pub id: String,
    pub reason: SettingsCopyReason,
    /// When the files were last as in this copy (RFC 3339).
    pub time: String,
    /// When it was taken; earlier than `time` when later copies found nothing new.
    pub taken_at: String,
    pub build: Option<Build>,
    pub files: u32,
    pub bytes: u64,
    /// The paths that are other than in the copy before it. Empty for the oldest one.
    pub changed: Vec<String>,
    /// Files left out: too large, or held open by the game.
    pub left_out: u32,
    /// The game wrote while the files were read.
    pub while_writing: bool,
    /// The channels whose files it holds. A copy taken before a restore names every channel that
    /// shares the `user/` folder: putting it back changes them all.
    pub channels: Vec<String>,
}

/// The copies of one set of files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsSet {
    pub key: String,
    /// The channels these files belong to; more than one share a `user/` folder.
    pub channels: Vec<String>,
    /// Newest first.
    pub copies: Vec<SettingsCopy>,
}

/// `settings_backup_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBackupList {
    pub channel: ChannelRef,
    pub game_running: bool,
    pub sets: Vec<SettingsSet>,
    /// The install's other channels, for "Put into another channel".
    pub others: Vec<String>,
    pub keep_newest: u32,
    pub keep_days: u32,
    pub keep_before_restore_days: u32,
}

/// The newest copy of one set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsNewest {
    pub install: String,
    /// The install's folder.
    pub root: String,
    pub set: String,
    pub channels: Vec<String>,
    pub copies: u32,
    pub time: String,
}

/// `settings_backup_overview`: what the plugin's page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBackupOverview {
    pub newest: Vec<SettingsNewest>,
    /// Space all copies take in the app's data folder.
    pub bytes: u64,
    /// The folder the player picked for a second copy.
    pub folder: Option<String>,
    /// That folder is there now.
    pub folder_there: bool,
}

/// `settings_backup_now`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBackupMade {
    /// New copies.
    pub made: u32,
    /// Nothing changed since the newest copy.
    pub same: u32,
    /// Copies that could not be written.
    pub failed: u32,
    /// Files left out of the new copies.
    pub left_out: u32,
    /// The player's own folder could not be written.
    pub folder_failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsChange {
    /// The file in place is the same.
    Same,
    /// The file in place is replaced: what changed in it since is lost.
    Replaced,
    /// There is no such file now.
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsFileLine {
    pub path: String,
    pub change: SettingsChange,
    pub bytes: u64,
    /// When the file in place was last written.
    pub now_time: Option<String>,
}

/// `settings_backup_compare`: a copy against the files in place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsComparison {
    pub from: SettingsCopyRef,
    pub copy: SettingsCopy,
    /// The channel it goes into.
    pub into: String,
    /// The other channels that use the same files.
    pub also: Vec<String>,
    pub game_running: bool,
    pub files: Vec<SettingsFileLine>,
    /// Files in place that the copy does not have: a restore leaves them.
    pub extra: u32,
    pub stamp: String,
}

/// `settings_backup_restore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsRestored {
    pub into: String,
    pub written: Vec<String>,
    /// Files that were the same already.
    pub same: u32,
    /// The copy of the files from before, for "Undo"; `null` when there was none to take.
    pub before: Option<SettingsCopyRef>,
    /// What to know after it, in plain words: a restored `USER.cfg` of a set-up channel
    /// without the app's `g_language = english` line (enhanced text loads only after the next
    /// apply). `null` when there is nothing to say.
    pub note: Option<String>,
}

/// `settings_backup_joysticks`: the copy Joystick slots may offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsJoystickCopy {
    pub from: SettingsCopyRef,
    pub taken_at: String,
    /// The controls file in it.
    pub file: String,
}

/// A copy as the window gets it; `before`: the copy taken before it.
pub fn copy_view(c: &Copy, before: Option<&Copy>) -> SettingsCopy {
    let m = &c.manifest;
    SettingsCopy {
        id: c.id.clone(),
        reason: m.reason,
        time: rfc3339(m.time),
        taken_at: rfc3339(m.taken_at),
        build: m.build.clone(),
        files: m.files.len() as u32,
        bytes: c.bytes(),
        changed: store::changed(before, c),
        left_out: m.left_out,
        while_writing: m.while_writing,
        channels: m.channels.clone(),
    }
}

/// The copies of a set, oldest first in, newest first out.
pub fn set_view(key: &str, channels: Vec<String>, copies: &[Copy]) -> SettingsSet {
    let mut out: Vec<SettingsCopy> = copies
        .iter()
        .enumerate()
        .map(|(i, c)| copy_view(c, i.checked_sub(1).and_then(|p| copies.get(p))))
        .collect();
    out.reverse();
    SettingsSet {
        key: key.to_string(),
        channels,
        copies: out,
    }
}

pub fn compare_view(
    from: SettingsCopyRef,
    copy: SettingsCopy,
    into: &str,
    also: Vec<String>,
    game_running: bool,
    c: Comparison,
) -> SettingsComparison {
    SettingsComparison {
        from,
        copy,
        into: into.to_string(),
        also,
        game_running,
        files: c
            .lines
            .into_iter()
            .map(|l| SettingsFileLine {
                path: l.path,
                change: match l.change {
                    Change::Same => SettingsChange::Same,
                    Change::Replaced => SettingsChange::Replaced,
                    Change::Added => SettingsChange::Added,
                },
                bytes: l.size,
                now_time: l.now_time.map(rfc3339),
            })
            .collect(),
        extra: c.extra,
        stamp: c.stamp,
    }
}

/// A refusal in words. No file is named but the game's fixed ones.
pub fn refused(r: &Refusal, channel: &str) -> AppError {
    const NOTHING: &str = "Nothing was changed.";
    let (code, text) = match r {
        Refusal::GameRunning => (
            ErrorCode::Busy,
            format!("The game is running on {channel}: close it first. {NOTHING}"),
        ),
        Refusal::Damaged => (
            ErrorCode::Invalid,
            format!("This copy is damaged. {NOTHING}"),
        ),
        Refusal::NotInCopy => (
            ErrorCode::Invalid,
            format!("A chosen file is not in this copy. {NOTHING}"),
        ),
        Refusal::Path => (
            ErrorCode::Invalid,
            format!("A folder of the game is where a file of this copy goes. {NOTHING}"),
        ),
        Refusal::Spelling => (
            ErrorCode::Invalid,
            format!(
                "{channel} has two files or folders whose names differ only in upper and lower case. {NOTHING}"
            ),
        ),
        Refusal::Link => (
            ErrorCode::Invalid,
            format!(
                "A link in {channel}'s settings folder leads out of the game's folder and its user folder. {NOTHING}"
            ),
        ),
        Refusal::Unreadable => (
            ErrorCode::Internal,
            format!("A file in place cannot be read, so it could not be copied first. {NOTHING}"),
        ),
        Refusal::NoCopyBefore => (
            ErrorCode::Internal,
            format!("The files in place could not be copied first. {NOTHING}"),
        ),
        Refusal::Stale => (
            ErrorCode::Stale,
            format!("The game's files changed since you were shown them. Look again. {NOTHING}"),
        ),
        Refusal::Write(name) => (
            ErrorCode::Internal,
            format!(
                "{} could not be written. Everything is as it was.",
                name.unwrap_or("A file")
            ),
        ),
        Refusal::Half { before: None } => (
            ErrorCode::Internal,
            "Not every file could be written, and not every one taken away again. Some files of this copy are left in the game's folder.".to_string(),
        ),
        Refusal::Half { before: Some(_) } => (
            ErrorCode::Internal,
            "Not every file could be written, and not every one put back. The newest copy, Before a restore, has the files as they were.".to_string(),
        ),
    };
    AppError::new(code, text)
}

/// The newest copy whose controls file is from the good order and that was taken before the
/// game's last start; `copies` is oldest first. A later one may hold the wrong order already.
pub fn good_controls(copies: &[Copy], saved: &Saved, start_ms: i64) -> Option<(Copy, String)> {
    copies.iter().rev().find_map(|c| {
        let taken = i64::try_from(c.manifest.taken_at).ok()?.checked_mul(1000)?;
        if taken >= start_ms {
            return None;
        }
        let path = c.find(CONTROLS)?.path.clone();
        let table = actionmaps::parse(&c.read(&path)?).ok()?;
        good_copy(saved, &table).then(|| (c.clone(), path))
    })
}

/// The Settings backup half of the backend. Everything but the switch is refused while it is off.
pub trait SettingsBackupBackend {
    /// `[experimental] settings_backup`.
    fn settings_backup_switch(&self) -> bool;
    fn settings_backup_set_switch(&self, on: bool) -> CmdResult<()>;

    fn settings_backup_overview(&self) -> CmdResult<SettingsBackupOverview>;
    fn settings_backup_list(&self, req: SettingsBackupRequest) -> CmdResult<SettingsBackupList>;
    fn settings_backup_now(&self, req: SettingsBackupNowRequest) -> CmdResult<SettingsBackupMade>;
    /// Writes nothing.
    fn settings_backup_compare(&self, req: SettingsCompareRequest)
    -> CmdResult<SettingsComparison>;
    fn settings_backup_restore(&self, req: SettingsRestoreRequest) -> CmdResult<SettingsRestored>;
    fn settings_backup_delete(&self, req: SettingsCopyRef) -> CmdResult<SettingsBackupList>;
    /// Shows a copy's folder in the file manager. The window names a copy, never a path.
    fn settings_backup_open(&self, req: SettingsCopyRef) -> CmdResult<()>;
    /// Asks for the folder of "Also copy to a folder" with the system's dialog.
    fn settings_backup_pick_folder(&self) -> CmdResult<SettingsBackupOverview>;
    /// Forgets that folder. What is in it stays.
    fn settings_backup_forget_folder(&self) -> CmdResult<SettingsBackupOverview>;
    /// The copy that puts the player's binds back on the right sticks; `null`: no good one.
    /// Refused while Joystick slots is off too.
    fn settings_backup_joysticks(
        &self,
        req: SettingsBackupRequest,
    ) -> CmdResult<Option<SettingsJoystickCopy>>;

    /// A copy the plugin takes by itself: of the channels named `channel` (`None`: all), and with
    /// `older_than` only where the newest copy is older than so many seconds or there is none.
    fn settings_backup_auto(
        &self,
        reason: SettingsCopyReason,
        channel: Option<&str>,
        older_than: Option<u64>,
    ) -> CmdResult<SettingsBackupMade>;
    /// Whether the game's process runs on a channel of that name (`None`: on any).
    fn settings_backup_game_runs(&self, channel: Option<&str>) -> bool;
}

/// Refuses while the switch is off.
pub fn on(switch: bool) -> CmdResult<()> {
    if switch {
        return Ok(());
    }
    Err(AppError::new(ErrorCode::Invalid, "Settings backup is off."))
}

macro_rules! settings_backup_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty)? ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty,)?
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg)?)).await
            }
        )*
    };
}

settings_backup_commands! {
    settings_backup_overview() -> SettingsBackupOverview;
    settings_backup_list(req: SettingsBackupRequest) -> SettingsBackupList;
    settings_backup_now(req: SettingsBackupNowRequest) -> SettingsBackupMade;
    settings_backup_compare(req: SettingsCompareRequest) -> SettingsComparison;
    settings_backup_restore(req: SettingsRestoreRequest) -> SettingsRestored;
    settings_backup_delete(req: SettingsCopyRef) -> SettingsBackupList;
    settings_backup_open(req: SettingsCopyRef) -> ();
    settings_backup_pick_folder() -> SettingsBackupOverview;
    settings_backup_forget_folder() -> SettingsBackupOverview;
    settings_backup_joysticks(req: SettingsBackupRequest) -> Option<SettingsJoystickCopy>;
}

/// Command names, in handler order (the TS side's `SETTINGS_BACKUP_COMMANDS` matches).
pub const SETTINGS_BACKUP_COMMAND_NAMES: &[&str] = &[
    "settings_backup_overview",
    "settings_backup_list",
    "settings_backup_now",
    "settings_backup_compare",
    "settings_backup_restore",
    "settings_backup_delete",
    "settings_backup_open",
    "settings_backup_pick_folder",
    "settings_backup_forget_folder",
    "settings_backup_joysticks",
];
