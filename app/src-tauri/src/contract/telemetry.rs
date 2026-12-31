//! Live telemetry in contract form (experimental; docs/plans/specs/live-telemetry.md): the
//! game's own local gRPC service, read on `127.0.0.1` while the user has turned it on.
//! Self-contained like [`super::assets`]: types, the [`TelemetryBackend`] half of the backend
//! and the commands live here; `real/telemetry.rs` and `mock_telemetry.rs` implement it over
//! [`crate::telemetry::TelemetryHost`]. Mirrored in `app/src/lib/contract/telemetry.ts`.
//!
//! - Off by default (`[experimental] telemetry` in `config.toml`), and offered only for a
//!   channel whose build is 5.0 or newer (`starorg_core::telemetry::eligible`).
//! - `telemetry_configure` saves the switches and brings the channel's `USER.cfg` in line
//!   (the telemetry line, and the triggers line only with "Allow game actions" on); switching
//!   off releases the lines everywhere and stops the stream.
//! - `telemetry_start` streams one channel and sends [`TELEMETRY_EVENT`]s (status changes, and
//!   frames at most [`starorg_telemetry::frames::UI_HZ`] a second); `telemetry_stop` ends it.
//!   Events go to every window. Windows hold the stream ([`ScreenHolds`]): a second window
//!   joins a running stream of the same channel, `telemetry_release` lets go and the last
//!   window out stops it; [`TELEMETRY_STATUS_EVENT`] tells the other windows a command changed
//!   the state (docs/plans/specs/telemetry-display-window.md).
//! - `telemetry_trigger` presses an action the game lists as triggerable, refused unless
//!   "Allow game actions" is on; dangerous ones need `confirmed`, and the UI asks before the
//!   first press of each session.
//! - `telemetry_history` answers the 10-minute ring of headline values (1 a second) for the
//!   graphs, only what is new since the caller's last answer.
//! - "Record sessions" (`telemetry_record`, its own switch, off) writes the live stream to
//!   JSONL in the app's data folder, capped (`starorg_telemetry::record::Caps`);
//!   `telemetry_recordings` lists them, `telemetry_recording_delete` removes one, and
//!   `telemetry_replay_start` / `telemetry_replay_control` play one into the same screen
//!   (events carry [`TelemetryReplayState`]); `telemetry_stop` ends a replay too.
//! - `telemetry_alerts`, `telemetry_alerts_configure` and `telemetry_alert_test`: alerts over
//!   the frames (`starorg_telemetry::alerts`), behind their own Notifications choice (Off by
//!   default, independent of Metrics and actions). Alerts come with the frame event, each with
//!   its sound plan (docs/plans/specs/alert-sounds.md); a Game.log event's own sound comes as a
//!   `sound_only` alert. `telemetry_sounds`, `telemetry_sound_import`, `telemetry_sound_rename`,
//!   `telemetry_sound_delete` and `telemetry_sound_data` keep the user's own sound files: copies
//!   in the data folder, read back by id only. `telemetry_alerts_mute` is the quick Mute (that
//!   one switch, nothing else). A change of the alert settings (configure, mute, a deleted
//!   sound) tells every window ([`TELEMETRY_ALERTS_EVENT`]), so the main and display windows
//!   agree on who plays and on Mute at once.
//! - "Read Game.log events" (its own switch, off) follows the channel's `Game.log` while the
//!   stream runs: the view goes out in the same event ([`TelemetryEvent::gamelog`]), at most
//!   twice a second. "People" (another switch, off) adds the handles Game.log names, memory
//!   only; `telemetry_people_clear` forgets them. "Shard history" (another switch, off) keeps
//!   the shards joined in a file in the data folder and reads `logbackups/` in;
//!   `telemetry_sessions` lists it, `telemetry_sessions_clear` empties it for good. Beside it,
//!   `telemetry_usage` serves the long-term totals (menu and arena time, launches, seat time
//!   and flights per ship; package D), kept with the same switch and emptied by the same Clear.
//!   "Missions" (another switch, off) follows the contracts Game.log names;
//!   `telemetry_missions` reads them (no mission id, handle or wallet balance in it; with a
//!   live stream it carries the session's wallet changes and contract payouts, memory only).
//!   The runs that end are kept in a file in the data folder; `telemetry_mission_history` lists it,
//!   `telemetry_mission_history_clear` empties it for good. `telemetry_mission_cooldowns` says
//!   when the contracts you finished come back (computed on each call, nothing stored).
//!   The missions view also carries the server health (step M8) and the run history's
//!   revision; with "Missions" on, the channel's `logbackups/` are read into the run history.
//!   Nothing about any of them goes to the network (the loopback bridge's `/api/missions`
//!   serves only the server health).

pub use super::signals::TelemetrySignals;
use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};
pub use starorg_telemetry::controls::{
    ControlState as TelemetryControlState, ControlStatesView as TelemetryControlStates,
    GroupInfo as TelemetryControlGroup,
};
use starorg_telemetry::frames::Frame;
pub use starorg_telemetry::gamelog::missions::cooldowns::{
    CooldownBasis, MissionCooldown, MissionCooldowns,
};
pub use starorg_telemetry::gamelog::missions::details::{
    ContractDetails, ContractRewards, CrimeStatRange, MinutesRange, MissionJoin, MissionsIndex,
    ReputationGain, StandingNeed,
};
pub use starorg_telemetry::gamelog::missions::health::{HealthLevel, ServerHealth};
pub use starorg_telemetry::gamelog::missions::tracked::{TrackedContract, TrackedMatch};
pub use starorg_telemetry::gamelog::missions::wallet::MissionWallet;
pub use starorg_telemetry::gamelog::missions::{
    ActiveMission, MissionCounts, MissionLimitBasis, MissionPlace, MissionResult, MissionRun,
    MissionSession, MissionsView,
};
pub use starorg_telemetry::gamelog::{GameLogView, LeftReason, Stint as TelemetryStint};
pub use starorg_telemetry::history::{HistoryView as TelemetryHistory, Series as TelemetrySeries};
use starorg_telemetry::live::{LinkStatus, LiveEvent};
pub use starorg_telemetry::record::RecordingInfo as TelemetryRecording;
pub use starorg_telemetry::shipcaps::ShipCaps as TelemetryShipCaps;
use starorg_telemetry::trigger::{Refusal, TriggerOutcome, TriggerableAction};
use tauri::Emitter;

pub use crate::telemetry::Sink;
pub use starorg_core::telemetry::HelpOs;

/// Event name of [`TelemetryEvent`].
pub const TELEMETRY_EVENT: &str = "telemetry";

/// `[experimental]` telemetry settings (`starorg_core::telemetry::Settings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySettings {
    /// Read the game's live stream.
    pub enabled: bool,
    /// The port given to the game (`GRPC_CLIENT_SERVER_PORT`), 1024 to 65535.
    pub port: u16,
    /// "Allow game actions": press allowlisted inputs. Counts only with `enabled` on.
    pub triggers: bool,
    /// "Record sessions": write the live stream to a recording. Counts only with `enabled`
    /// on; independent of `triggers`. Changed alone by `telemetry_record`.
    #[serde(default)]
    pub record: bool,
    /// "Read Game.log events": follow the channel's Game.log while the stream runs.
    #[serde(default)]
    pub gamelog: bool,
    /// "People": keep the handles Game.log names (memory only). Counts only with `gamelog`.
    #[serde(default)]
    pub people: bool,
    /// "Shard history": keep the shards joined in the data folder and read `logbackups/` in.
    /// Counts only with `gamelog`.
    #[serde(default)]
    pub sessions: bool,
    /// "Missions": follow the contracts Game.log names (`telemetry_missions`); the runs that
    /// end go into the mission run history file. Counts only with `gamelog`.
    #[serde(default)]
    pub missions: bool,
}

impl From<starorg_core::telemetry::Settings> for TelemetrySettings {
    fn from(s: starorg_core::telemetry::Settings) -> Self {
        Self {
            enabled: s.enabled,
            port: s.port,
            triggers: s.triggers,
            record: s.record,
            gamelog: s.gamelog,
            people: s.people,
            sessions: s.sessions,
            missions: s.missions,
        }
    }
}

impl From<TelemetrySettings> for starorg_core::telemetry::Settings {
    fn from(s: TelemetrySettings) -> Self {
        Self {
            enabled: s.enabled,
            port: s.port,
            triggers: s.triggers,
            record: s.record,
            gamelog: s.gamelog,
            people: s.people,
            sessions: s.sessions,
            missions: s.missions,
        }
    }
}

impl TelemetrySettings {
    pub fn triggers_active(&self) -> bool {
        self.enabled && self.triggers
    }

    pub fn record_active(&self) -> bool {
        self.enabled && self.record
    }

    pub fn gamelog_active(&self) -> bool {
        self.enabled && self.gamelog
    }

    pub fn people_active(&self) -> bool {
        self.gamelog_active() && self.people
    }

    pub fn sessions_active(&self) -> bool {
        self.gamelog_active() && self.sessions
    }

    pub fn missions_active(&self) -> bool {
        self.gamelog_active() && self.missions
    }
}

/// A managed `USER.cfg` line as found in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CvarState {
    /// No `USER.cfg` yet (one is created when needed).
    NoFile,
    Missing,
    /// Set to `1` (ours or the user's own).
    Set,
    /// Set to another value (`0`): replaced only after asking.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryCfgLine {
    /// The exact line the app writes.
    pub line: String,
    pub state: CvarState,
    /// The other value, for `other`.
    pub value: Option<String>,
}

impl TelemetryCfgLine {
    pub fn of(text: Option<&str>, m: &starorg_core::usercfg::ManagedLine) -> Self {
        use starorg_core::usercfg::CvarLine;
        let (state, value) = match starorg_core::usercfg::inspect_line(text, m) {
            CvarLine::NoFile => (CvarState::NoFile, None),
            CvarLine::Missing => (CvarState::Missing, None),
            CvarLine::Set { .. } => (CvarState::Set, None),
            CvarLine::Other { value, .. } => (CvarState::Other, Some(value)),
        };
        Self {
            line: m.line.into(),
            state,
            value,
        }
    }
}

/// One channel as Settings shows it: offered or why not, and its `USER.cfg` lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryChannel {
    pub install: String,
    pub channel: String,
    pub game_version: Option<String>,
    /// The build is 5.0 or newer.
    pub offered: bool,
    /// Why not, when not offered.
    pub reason: Option<String>,
    /// `USER.cfg` (shown; the webview never sends a path).
    pub user_cfg: String,
    pub telemetry_line: TelemetryCfgLine,
    pub triggers_line: TelemetryCfgLine,
    /// `server.game.telemetry.debug.displayinfo = 1`: written with the telemetry line (never
    /// over the user's own value); the game reads it at start.
    pub displayinfo_line: TelemetryCfgLine,
    /// `Bin64/StarCitizen.exe` is there to read the schema from.
    pub exe_found: bool,
}

/// The schema the stream uses (read from the user's `StarCitizen.exe`; never shipped).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySchemaInfo {
    /// `<Branch>-<change>` (the cache file name).
    pub key: String,
    /// `cache`, `extracted` (scanned just now) or `synthetic` (the mock).
    pub origin: String,
    pub files: u32,
}

/// Settings -> Advanced -> Experimental -> Live telemetry, and the screen's header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryStatus {
    pub settings: TelemetrySettings,
    /// Every channel of every install, offered or not.
    pub channels: Vec<TelemetryChannel>,
    pub help_os: HelpOs,
    /// The optional "fix the port" note: how to give the RSI Launcher
    /// `GRPC_CLIENT_SERVER_PORT` (`starorg_core::telemetry::env_help`). Not a requirement.
    pub env_help: String,
    /// Where the game's service is read: the address being dialled, else
    /// `127.0.0.1:<the game's default port>`. Always loopback.
    pub endpoint: String,
    /// How the running game stream finds the game (`None`: no game stream).
    pub discovery: Option<TelemetryDiscovery>,
    /// `{"state": "disabled" | "no_schema" | "connecting" | "connected" | "game_not_running" |
    /// "passphrase_refused" | "unreachable", "reason"?, "tried"?}`.
    pub link: LinkStatus,
    /// The channel the stream runs for.
    pub streaming: Option<ChannelRef>,
    /// Number of the current stream; events of another session are stale.
    pub session: u64,
    pub schema: Option<TelemetrySchemaInfo>,
    /// Frames a second at most.
    pub ui_hz: u32,
    /// Actions that always ask first (self destruct, eject, power off...).
    pub dangerous: Vec<String>,
    /// The mock backend: frames come from the synthetic generator.
    pub mock: bool,
    /// A recording plays instead of the game (the screen's "Replay" mode).
    pub replay: Option<TelemetryReplayState>,
    /// The recording being written now ("Record sessions" on and frames arriving).
    pub recording: Option<String>,
    /// Why the last recording could not be started or stopped early, if it did.
    pub record_error: Option<String>,
    /// "Remember passphrase on this PC" (opt-in; never a value).
    pub passphrase_memory: TelemetryPassphraseMemory,
    /// "Keep <Settings port>" was answered for this log port: the Settings port wins over the
    /// game's log while the log names it (`telemetry_port_pinned`). `None`: not chosen.
    pub port_kept_over: Option<u16>,
}

/// "Remember passphrase on this PC" (Live telemetry, off by default): a typed passphrase is
/// kept in the OS keyring, or in an owner-only file in the app's config folder when there is
/// no keyring, and tried right after a typed one. Never a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryPassphraseMemory {
    /// The switch.
    pub remember: bool,
    /// A passphrase is remembered for at least one channel.
    pub saved: bool,
    /// Where (`None`: nothing saved).
    pub store: Option<TokenStoreKind>,
}

/// The game's log names a port other than the one chosen in Settings: the page asks which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryPortNotice {
    pub log_port: u16,
    pub settings_port: u16,
}

/// The answer to [`TelemetryPortNotice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryPortChoice {
    /// "Use <log port>": saved to Settings, dialled at once.
    UseLog,
    /// "Keep <Settings port>": the Settings port wins over the log while it names this port.
    KeepSettings,
}

/// `telemetry_port_choice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct TelemetryPortChoiceRequest {
    pub choice: TelemetryPortChoice,
    /// The log port the notice showed.
    pub log_port: u16,
}

/// `telemetry_passphrase_remember`: the switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct TelemetryPassphraseRememberRequest {
    pub on: bool,
}

/// How the running game stream finds the game: the address dialled and where it came from,
/// the launcher port variable, what Game.log says, and the passphrase sources a refusal tried
/// (`docs/plans/specs/telemetry-port-discovery.md`). Never a passphrase value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryDiscovery {
    /// The address being dialled, `127.0.0.1:<port>` (`None` before the first attempt).
    pub dialling: Option<String>,
    /// Where it came from, in plain words ("from the game's log", "the game's default"...).
    pub dialling_from: Option<String>,
    /// One plain line about `GRPC_CLIENT_SERVER_PORT` ("Launcher port variable: ...").
    pub launcher_var: String,
    /// `GRPC_CLIENT_SERVER_EXTERNAL` is on somewhere: the warning.
    pub external_warning: Option<String>,
    /// What the head of the current Game.log says that needs acting on.
    pub notes: Vec<String>,
    /// The passphrase sources the last refusal tried, by name ("typed", "USER.cfg", "game
    /// profile"); `None`: no refusal since the last connection.
    pub refused_tried: Option<Vec<String>>,
    /// Sources that hold a passphrase that cannot be sent ("USER.cfg: <reason>").
    pub unusable: Vec<String>,
    /// A typed passphrase is held for this channel (memory only; never its value).
    pub typed: bool,
    /// The source whose passphrase the game took on the last connection, by name ("game
    /// profile", "USER.cfg", "typed", "none needed"); `None`: not connected since a refusal.
    pub worked_with: Option<String>,
    /// A passphrase remembered on this PC is held for this channel (never its value).
    pub remembered: bool,
    /// The game's log names a port other than the one chosen in Settings, unanswered: the
    /// notice (until answered, the log's port is the one dialled).
    pub port_notice: Option<TelemetryPortNotice>,
}

impl TelemetryDiscovery {
    pub fn of(v: crate::telemetry_dial::DialView, typed: bool, remembered: bool) -> Self {
        let (dialling, from) = v
            .dialling
            .map_or((None, None), |(a, o)| (Some(a), Some(o.label().to_owned())));
        Self {
            dialling,
            dialling_from: from,
            launcher_var: v.launcher_var,
            external_warning: v.external_warning,
            notes: v.notes,
            refused_tried: v.refused_tried,
            unusable: v.unusable,
            typed,
            worked_with: v.worked_with,
            remembered,
            port_notice: v
                .port_notice
                .map(|(log_port, settings_port)| TelemetryPortNotice {
                    log_port,
                    settings_port,
                }),
        }
    }
}

/// `telemetry_passphrase`: a passphrase typed on the page, for the streamed channel, held in
/// memory for this app session only (`None`: forget it). Never stored, logged or echoed.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct TelemetryPassphraseRequest {
    pub value: Option<String>,
}

impl std::fmt::Debug for TelemetryPassphraseRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TelemetryPassphraseRequest(..)")
    }
}

/// A replay as the screen shows it (in status and on every replayed event).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryReplayState {
    /// The recording's file name.
    pub name: String,
    /// Unix ms of its first frame.
    pub start_ms: u64,
    /// From the first frame to the one shown.
    pub position_ms: u64,
    pub duration_ms: u64,
    pub playing: bool,
    /// 0.25 to 16.
    pub speed: f64,
    /// It reached the last frame (Play starts over).
    pub ended: bool,
}

/// `telemetry_history`: what the caller already has (both `None` for everything).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TelemetryHistoryRequest {
    /// The epoch of the caller's last answer; another one means start over.
    pub epoch: Option<u64>,
    /// The time of the caller's newest sample.
    pub since_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryRecordRequest {
    pub on: bool,
}

/// One recording, named by its file name (the webview never sends a path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryRecordingRef {
    pub name: String,
}

/// The server and shard join history ("Shard history"), newest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetrySessions {
    pub items: Vec<TelemetryStint>,
    pub max_items: u32,
    /// The history file (shown only; `None` on the mock: memory only).
    pub path: Option<String>,
    /// Bumped at every change (the Game.log view carries it as `sessions_rev`).
    pub revision: u64,
    /// `logbackups/` files still to read in while the reader runs.
    pub backfill_pending: u32,
    /// The file could not be read or written.
    pub error: Option<String>,
}

/// The long-term totals ("Shard history"; `usage.json` beside the join history): no player
/// name, balance, amount or shard id.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryUsage {
    pub usage: starorg_telemetry::gamelog::usage::Usage,
    /// The file (shown only; `None` on the mock: memory only).
    pub path: Option<String>,
    /// Bumped at every write and Clear (the Game.log view carries it as `usage_rev`).
    pub revision: u64,
    /// The file could not be read or written.
    pub error: Option<String>,
}

/// The mission run history ("Missions"), newest end first. No mission id, handle, giver,
/// shard or amount: [`MissionRun`] rows only.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryMissionHistory {
    pub items: Vec<MissionRun>,
    pub max_items: u32,
    /// The history file (shown only; `None` on the mock: memory only).
    pub path: Option<String>,
    /// Bumped at every change.
    pub revision: u64,
    /// The last Clear (wall time, Unix ms): no run that ended before it comes back.
    pub cleared_ms: Option<i64>,
    /// The file could not be read or written.
    pub error: Option<String>,
}

/// Recordings, newest first, and their bounds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryRecordings {
    pub items: Vec<TelemetryRecording>,
    /// The folder (shown only).
    pub folder: String,
    /// Being written now (not deletable until the stream stops).
    pub recording: Option<String>,
    /// Playing now.
    pub replaying: Option<String>,
    pub max_files: u32,
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
    /// Frames a second written at most.
    pub record_hz: u32,
}

/// `telemetry_replay_control`: each field left out stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TelemetryReplayControl {
    pub playing: Option<bool>,
    /// Jump to this far from the first frame.
    pub seek_ms: Option<u64>,
    /// 0.25 to 16 (clamped).
    pub speed: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryConfigureRequest {
    /// The channel whose `USER.cfg` gets the lines (needed to switch on; `None` when off).
    pub target: Option<ChannelRef>,
    pub settings: TelemetrySettings,
    /// Replace an explicit other value (`= 0`) after the user agreed; undo restores it.
    pub replace_other: bool,
}

/// What happened to one `USER.cfg` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineOutcome {
    AlreadySet,
    Written,
    /// Set to another value; nothing written (resend with `replace_other`).
    NeedsDecision,
    NotOurs,
    /// Other channels still rely on it; the file was not touched.
    StillUsed,
    Reverted,
    /// Changed by someone since we wrote it; left alone.
    ChangedSince,
    /// An optional line (displayinfo) could not be written or taken out; the reason is in
    /// `warnings`, the other lines went on.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryLineChange {
    pub line: String,
    pub outcome: LineOutcome,
    /// The other value, for `needs-decision`.
    pub value: Option<String>,
}

impl TelemetryLineChange {
    pub fn of(line: &str, c: &starorg_core::telemetry::LineChange) -> Self {
        use starorg_core::telemetry::LineChange as L;
        use starorg_core::usercfg::{AdoptOutcome as A, UndoOutcome as U};
        let (outcome, value) = match c {
            L::Adopted {
                outcome: A::AlreadySet,
            } => (LineOutcome::AlreadySet, None),
            L::Adopted {
                outcome: A::Written,
            } => (LineOutcome::Written, None),
            L::Adopted {
                outcome: A::NeedsDecision { value },
            } => (LineOutcome::NeedsDecision, Some(value.clone())),
            L::Released {
                outcome: U::NotOurs,
            } => (LineOutcome::NotOurs, None),
            L::Released {
                outcome: U::StillUsed { .. },
            } => (LineOutcome::StillUsed, None),
            L::Released {
                outcome: U::Reverted,
            } => (LineOutcome::Reverted, None),
            L::Released {
                outcome: U::ChangedSince,
            } => (LineOutcome::ChangedSince, None),
            L::Failed { .. } => (LineOutcome::Failed, None),
        };
        Self {
            line: line.into(),
            outcome,
            value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryConfigureResult {
    pub status: TelemetryStatus,
    /// The target channel's lines (none without a target).
    pub telemetry_line: Option<TelemetryLineChange>,
    pub triggers_line: Option<TelemetryLineChange>,
    pub displayinfo_line: Option<TelemetryLineChange>,
    /// Channels whose `USER.cfg` could not be changed while switching off, with the reason.
    pub warnings: Vec<String>,
}

/// `ListTriggerableActions` (the last non-empty answer while triggers are on).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryActions {
    /// By category, then name.
    pub actions: Vec<TriggerableAction>,
    pub triggers_active: bool,
    pub dangerous: Vec<String>,
    /// `game`, `mock`, or `none` while no stream runs.
    pub source: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryTriggerRequest {
    pub action: String,
    /// Hold for this long (holdable actions only), 1 to 10000 ms.
    pub hold_ms: Option<u32>,
    /// The user confirmed (dangerous actions; the UI also asks before a session's first press).
    pub confirmed: bool,
}

/// Why the app refused a press before it reached the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryRefusal {
    /// `disabled`, `invalid_name`, `invalid_hold`, `not_listed`, `hold_not_allowed`,
    /// `needs_confirm`, `debounced`.
    pub reason: String,
    pub message: String,
}

impl TelemetryRefusal {
    pub fn of(r: &Refusal) -> Self {
        let reason = serde_json::to_value(r)
            .ok()
            .and_then(|v| v["reason"].as_str().map(str::to_owned))
            .unwrap_or_default();
        Self {
            reason,
            message: r.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryTriggerResult {
    pub action: String,
    /// The game's answer (`OK`, `UNKNOWN_ACTION`, `RATE_LIMITED`, ...).
    pub outcome: Option<TriggerOutcome>,
    /// Refused by the app; nothing was sent.
    pub refused: Option<TelemetryRefusal>,
    /// The call failed (game gone, timeout).
    pub error: Option<String>,
}

/// Payload of [`TELEMETRY_EVENT`]: a status change, a frame or the Game.log view of stream
/// `session`, with the alerts that frame fired (none while Notifications is Off), and in a
/// replay its position (a replay's own events may carry only that).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryEvent {
    pub session: u64,
    pub status: Option<LinkStatus>,
    pub frame: Option<Box<Frame>>,
    pub replay: Option<TelemetryReplayState>,
    pub alerts: Vec<TelemetryAlert>,
    /// The Game.log reader's whole view, sent when it changed (at most twice a second).
    pub gamelog: Option<Box<GameLogView>>,
    /// The debounced game context of a live stream (`starorg_telemetry::context`), on its
    /// frames and status changes, and while it has no recent frame; none in a replay.
    pub context: Option<TelemetryContext>,
}

/// What the player is doing (`offline`, `loading`, `menu`, `onfoot`, `eva`, `pilot`,
/// `gunner`, `crew`), the vehicle type, ship class and master mode, and since when (Unix s).
pub type TelemetryContext = starorg_telemetry::context::ContextView;

impl TelemetryEvent {
    pub fn of(session: u64, ev: LiveEvent) -> Self {
        match ev {
            LiveEvent::Status(s) => Self {
                session,
                status: Some(s),
                frame: None,
                replay: None,
                alerts: Vec::new(),
                gamelog: None,
                context: None,
            },
            LiveEvent::Frame(f) => Self {
                session,
                status: None,
                frame: Some(f),
                replay: None,
                alerts: Vec::new(),
                gamelog: None,
                context: None,
            },
        }
    }

    /// Alerts only (the farm's `contract_ready`, fired by the Game.log reader between views).
    pub fn of_alerts(session: u64) -> Self {
        Self {
            session,
            status: None,
            frame: None,
            replay: None,
            alerts: Vec::new(),
            gamelog: None,
            context: None,
        }
    }

    pub fn gamelog(session: u64, view: GameLogView) -> Self {
        Self {
            session,
            status: None,
            frame: None,
            replay: None,
            alerts: Vec::new(),
            gamelog: Some(Box::new(view)),
            context: None,
        }
    }
}

/// One alert (`starorg_telemetry::alerts::Alert`). `sound` and `speech` are set only when the
/// user chose "In app + sound" (and speech).
pub type TelemetryAlert = starorg_telemetry::alerts::Alert;

/// `[experimental]` alert settings: `notifications` (`off`, the default; `in_app`;
/// `in_app_sound`), `speech` (off by default) and per-rule `overrides` by rule id.
pub type TelemetryAlertSettings = starorg_core::telemetry::AlertSettings;

pub use starorg_telemetry::alerts::{
    Notifications as TelemetryNotifications, RuleOverride as TelemetryRuleOverride,
    Scope as AlertScope, Severity as AlertSeverity, SoundChoice as TelemetrySoundChoice,
    SoundPlan as TelemetrySoundPlan, SoundSettings as TelemetrySoundSettings,
};

/// One alert rule as the user has it, with its defaults.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryAlertRule {
    pub id: String,
    pub description: String,
    /// `threshold`, `transition`, `edge`, `composite` or `event` (a Game.log or game event).
    pub kind: String,
    pub severity: AlertSeverity,
    pub scope: AlertScope,
    /// The frame path or `$derived` value it watches (none for a composite).
    pub path: Option<String>,
    /// A threshold's comparison (`<=`, `>`...).
    pub op: Option<String>,
    /// `fraction` (0..1, shown as a percentage), `count` or `value`.
    pub unit: Option<String>,
    pub message: String,
    /// Its spoken callout, or none (the Sounds settings tell which alerts speak).
    pub speech: Option<String>,
    /// Tone id, or none.
    pub sound: Option<String>,
    /// Its data source was seen changing in a recording.
    pub verified: bool,
    pub debounce_s: f64,
    pub enabled: bool,
    pub cooldown_s: f64,
    /// A threshold rule's threshold and re-arm point.
    pub threshold: Option<f64>,
    pub rearm: Option<f64>,
    pub default_enabled: bool,
    pub default_cooldown_s: f64,
    pub default_threshold: Option<f64>,
    pub default_rearm: Option<f64>,
}

/// Settings -> Add-ons -> Live telemetry -> Notifications, and the screen's Alerts panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelemetryAlerts {
    pub settings: TelemetryAlertSettings,
    /// Every rule, in the defaults' order.
    pub rules: Vec<TelemetryAlertRule>,
    /// Newest first.
    pub recent: Vec<TelemetryAlert>,
    pub recent_max: u32,
    /// A stream runs and notifications are on: frames are being checked.
    pub evaluating: bool,
    /// Rules whose condition holds in the latest frame, fired or not (empty while nothing is
    /// evaluated).
    pub active: Vec<String>,
    /// Saved overrides that no longer fit a rule (skipped).
    pub warnings: Vec<String>,
    /// The built-in tone ids, in menu order (`starorg_core::telemetry::sounds::TONE_IDS`).
    pub tones: Vec<String>,
    /// The Game.log events that can have a sound of their own (silent unless chosen).
    pub event_sounds: Vec<TelemetryEventSoundKind>,
}

/// A Game.log event kind with a sound of its own (`starorg_telemetry::alerts::EVENT_SOUND_KINDS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelemetryEventSoundKind {
    pub kind: String,
    pub label: String,
}

/// `telemetry_alert_test`: a rule id, or `event:<kind>` for a Game.log event's sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryAlertTestRequest {
    pub rule: String,
}

/// One of the user's own alert sounds (`starorg_core::telemetry::sound_library`).
pub type TelemetrySoundFile = starorg_core::telemetry::sound_library::SoundFile;
pub use starorg_core::telemetry::sound_library::SoundFormat as TelemetrySoundFormat;

/// The user's own alert sounds: copies in the app's data folder, and the caps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelemetrySoundLibrary {
    /// In import order.
    pub files: Vec<TelemetrySoundFile>,
    pub max_files: u32,
    pub max_bytes: u64,
    pub max_duration_ms: u64,
    /// The folder they are kept in (shown, never sent back).
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySoundRef {
    pub id: String,
}

/// One of the user's Game.log watches (`starorg_core::telemetry::watches`).
pub type TelemetryLogWatch = starorg_core::telemetry::watches::LogWatch;

/// The user's Game.log watches (`config.toml` on this computer; no design, pack, page or
/// diagnostics text holds them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelemetryLogWatches {
    /// By slot.
    pub watches: Vec<TelemetryLogWatch>,
    pub max: u32,
    pub pattern_min: u32,
    pub pattern_max: u32,
    pub active_max_s: u32,
}

impl TelemetryLogWatches {
    pub fn of(watches: Vec<TelemetryLogWatch>) -> Self {
        use starorg_core::telemetry::watches as w;
        Self {
            watches,
            max: w::WATCHES as u32,
            pattern_min: w::PATTERN_MIN as u32,
            pattern_max: w::PATTERN_MAX as u32,
            active_max_s: w::ACTIVE_MAX_S,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryLogWatchRef {
    pub slot: u8,
}

/// `telemetry_log_watch_test`: a pattern against the Game.log there is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryLogWatchTest {
    pub pattern: String,
}

/// The one place where matching lines are handed out: this window, on request, never kept.
pub type TelemetryLogWatchResult = starorg_telemetry::gamelog::watch::Scan;

/// `telemetry_alerts_mute`: the quick Mute's new state, or a panel's sound mode (On, Critical
/// only, Off).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryAlertsMute {
    pub muted: bool,
    /// Sound on, for every alert (`false`) or the critical ones (`true`): also chooses "In app +
    /// sound", so what the player picked is heard. Absent (Mute, Off): stays as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical_only: Option<bool>,
}

impl TelemetryAlertsMute {
    pub fn apply(self, s: &mut TelemetryAlertSettings) {
        s.sounds.muted = self.muted;
        if let Some(only) = self.critical_only {
            s.sounds.critical_only = only;
            if !self.muted {
                s.notifications = TelemetryNotifications::InAppSound;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySoundRename {
    pub id: String,
    pub name: String,
}

/// A library sound's bytes, for the webview to decode and play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelemetrySoundData {
    pub id: String,
    pub mime: String,
    /// Base64.
    pub data: String,
}

/// `telemetry_bridge_configure`: the telemetry bridge's switch and port (`[bridge]` in
/// `config.toml`; saved). "Allow key presses from the bridge" is not part of it
/// ([`TelemetryBridgeTriggers`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryBridgeSettings {
    /// Serve the telemetry to programs on this PC (off by default).
    pub enabled: bool,
    /// The loopback port, 1024 to 65535 (not Live telemetry's own port).
    pub port: u16,
}

/// `telemetry_bridge_triggers`: key presses from programs using the bridge
/// (`POST /api/trigger`; `[bridge] allow_triggers` and `approved`, saved). Off and empty by
/// default; counts only with "Allow game actions" on as well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryBridgeTriggers {
    /// "Allow key presses from the bridge".
    pub allow_triggers: bool,
    /// Dangerous actions a bridge client may press (with its own confirmation), sorted.
    /// Every other dangerous action is refused over the bridge (`409`).
    pub approved: Vec<String>,
}

/// Where the telemetry bridge stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryBridgeState {
    /// The switch is off.
    Off,
    /// The switch is on, but Live telemetry is off or no channel carries the telemetry line.
    Waiting,
    /// Listening on `127.0.0.1:<port>`.
    Listening,
    /// Another program holds the port; the bridge stays off (never another port).
    PortInUse,
    /// The start failed for another reason (`error` says which).
    Failed,
}

/// `telemetry_bridge_status`: the telemetry bridge for Settings -> Advanced -> Experimental.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryBridgeStatus {
    pub settings: TelemetryBridgeSettings,
    /// The port the bridge uses unless set otherwise (the one its clients expect).
    pub default_port: u16,
    pub state: TelemetryBridgeState,
    /// Listening on this port (`state` is `listening`).
    pub listening_port: Option<u16>,
    /// Why it waits or failed, in plain words.
    pub detail: Option<String>,
    /// Programs reading the live event stream now.
    pub streams: u32,
    /// Key presses from the bridge (saved).
    pub triggers: TelemetryBridgeTriggers,
    /// "Allow game actions" in Live telemetry (key presses from the bridge need it too).
    pub game_actions_on: bool,
    /// The dangerous actions, sorted (the ones that can be approved).
    pub dangerous: Vec<String>,
}

/// The Settings view of the bridge from its saved switches, the server's state and whether
/// Live telemetry is on.
pub fn bridge_status_view(
    prefs: &starorg_core::config::BridgePrefs,
    st: &crate::bridge::BridgeStatus,
    telemetry_on: bool,
    game_actions_on: bool,
) -> TelemetryBridgeStatus {
    let (state, detail) = if !prefs.enabled {
        (TelemetryBridgeState::Off, None)
    } else if st.port.is_some() {
        (TelemetryBridgeState::Listening, None)
    } else if let Some(e) = &st.error {
        let state = if st.port_in_use {
            TelemetryBridgeState::PortInUse
        } else {
            TelemetryBridgeState::Failed
        };
        (state, Some(e.clone()))
    } else if !telemetry_on {
        (
            TelemetryBridgeState::Waiting,
            Some("Waiting for Live telemetry to be turned on.".to_owned()),
        )
    } else {
        (
            TelemetryBridgeState::Waiting,
            Some("Waiting for a game channel set up for Live telemetry.".to_owned()),
        )
    };
    TelemetryBridgeStatus {
        settings: TelemetryBridgeSettings {
            enabled: prefs.enabled,
            port: prefs.port,
        },
        default_port: starorg_core::config::BRIDGE_PORT,
        state,
        listening_port: st.port,
        detail,
        streams: u32::try_from(st.streams).unwrap_or(u32::MAX),
        triggers: TelemetryBridgeTriggers {
            allow_triggers: prefs.allow_triggers,
            approved: approved_dangerous(&prefs.approved),
        },
        game_actions_on,
        dangerous: crate::telemetry::dangerous(),
    }
}

/// The saved approvals that name a dangerous action (anything else in the file is ignored).
pub fn approved_dangerous(approved: &[String]) -> Vec<String> {
    approved
        .iter()
        .filter(|a| starorg_telemetry::trigger::is_dangerous(a))
        .cloned()
        .collect()
}

/// Where a remembered passphrase went, in the user's words.
pub fn store_words(kind: TokenStoreKind) -> &'static str {
    match kind {
        TokenStoreKind::Keyring => "in the system keyring",
        TokenStoreKind::File => {
            "in a private file in the app's folder: this system has no keyring the app can use"
        }
    }
}

/// The end of a forget: logged, and an error when the store kept a copy. With the switch off
/// (`remember: false`) a kept copy is never read again; with it on, it is read again at the
/// next stream start, and the message says so (Forget stays offered: `saved` follows what the
/// store still holds).
fn forgot<B: TelemetryBackend + ?Sized>(
    b: &B,
    gone: Result<(), crate::tokens::DeleteError>,
    remember: bool,
) -> CmdResult<()> {
    match gone {
        Ok(()) => {
            b.telemetry_bridge_activity("Live telemetry: remembered passphrase forgotten", false);
            Ok(())
        }
        Err(e) => {
            let msg = forget_failed(&e, remember);
            b.telemetry_bridge_activity(&msg, true);
            Err(AppError::new(ErrorCode::Internal, msg))
        }
    }
}

/// What a forget the store refused says, with the switch as it stays (never a value: `e` is
/// the store's own words).
pub fn forget_failed(e: &crate::tokens::DeleteError, remember: bool) -> String {
    let place = e.kept_in.place();
    if remember {
        format!(
            "The remembered passphrase could not be removed from {place} ({e}). While Remember \
             passphrase on this PC is on it is read from there again at the next start: press \
             Forget again, turn the switch off, or remove it there by hand"
        )
    } else {
        format!(
            "Remembered passphrase no longer used, but it could not be removed from {place} \
             ({e}); remove it there by hand"
        )
    }
}

/// Where the remembered passphrases are now, as read back (`None`: nothing left, or nothing
/// that can be read).
fn still_stored(tokens: &dyn crate::tokens::TokenStore) -> Option<TokenStoreKind> {
    crate::telemetry_dial::remember::load(tokens)
        .ok()
        .and_then(|(all, k)| k.filter(|_| !all.is_empty()))
}

/// `ok` when the build of `version` is offered, else the reason.
pub fn offer(version: Option<starorg_core::build::GameVersion>) -> Result<(), String> {
    starorg_core::telemetry::eligible_version(version).map_err(|e| e.to_string())
}

/// The live telemetry half of the backend.
pub trait TelemetryBackend {
    /// Switches, channels, help text and the stream's state (reads `USER.cfg` files only).
    fn telemetry_status(&self) -> CmdResult<TelemetryStatus>;
    /// Save the switches; with telemetry on, the target must be offered and gets the
    /// `USER.cfg` lines. Off: every line is released and the stream stops.
    fn telemetry_configure(
        &self,
        req: TelemetryConfigureRequest,
    ) -> CmdResult<TelemetryConfigureResult>;
    /// Stream one channel (replacing a running stream). Refused while off or not offered. A
    /// schema that cannot be read is a `no_schema` status, not an error.
    fn telemetry_start(&self, req: ChannelRef, sink: Sink) -> CmdResult<TelemetryStatus>;
    fn telemetry_stop(&self) -> CmdResult<TelemetryStatus>;
    fn telemetry_actions(&self) -> CmdResult<TelemetryActions>;
    fn telemetry_trigger(&self, req: TelemetryTriggerRequest) -> CmdResult<TelemetryTriggerResult>;
    /// The graphs' history since the caller's last answer.
    fn telemetry_history(&self, req: TelemetryHistoryRequest) -> CmdResult<TelemetryHistory>;
    /// "Record sessions" on or off (saved; a recording in progress ends when off).
    fn telemetry_record(&self, req: TelemetryRecordRequest) -> CmdResult<TelemetryStatus>;
    /// Hold a typed passphrase for the streamed channel (memory only), or forget it. Refused
    /// (`invalid`) without a game stream, or for a value the game's service cannot take. With
    /// "Remember passphrase on this PC" on, it is kept in the token store too ([`Self::telemetry_remember_typed`]);
    /// forgetting it forgets that channel's remembered one too.
    fn telemetry_passphrase(&self, req: TelemetryPassphraseRequest) -> CmdResult<TelemetryStatus>;
    /// Where "Remember passphrase on this PC" keeps its passphrases (the app's token store).
    fn telemetry_tokens(&self) -> std::sync::Arc<dyn crate::tokens::TokenStore>;
    /// The switch and where the passphrases were put, as saved.
    fn telemetry_remember_prefs(&self) -> TelemetryPassphraseMemory;
    /// Save the switch and where the passphrases are (`store: None`: none kept).
    fn telemetry_remember_put(
        &self,
        remember: bool,
        store: Option<TokenStoreKind>,
    ) -> CmdResult<()>;
    /// Save `telemetry_port` and the pin (`kept_over`; `None` drops it).
    fn telemetry_port_put(&self, port: u16, kept_over: Option<u16>) -> CmdResult<()>;
    /// The saved pin (`starorg_core::telemetry::port_pin`).
    fn telemetry_port_kept_over(&self) -> Option<u16>;

    /// The answer to the port notice. "Use <log port>": saved to Settings (the pin dropped).
    /// "Keep <Settings port>": pinned for this log port. The running stream follows at once
    /// (a connection to the other port is dropped and the choice dialled), and Activity notes
    /// it (ports only).
    fn telemetry_port_choice(&self, req: TelemetryPortChoiceRequest) -> CmdResult<TelemetryStatus> {
        use starorg_core::telemetry::{MIN_PORT, port_is_choice};
        if req.log_port < MIN_PORT {
            return Err(AppError::new(
                ErrorCode::Invalid,
                format!(
                    "Port {} is not one the game can use (1024 to 65535).",
                    req.log_port
                ),
            ));
        }
        let settings_port = self.telemetry_status()?.settings.port;
        let (port, kept_over, line) = match req.choice {
            TelemetryPortChoice::UseLog => (
                req.log_port,
                None,
                format!(
                    "Live telemetry: port {} from the game's log saved to Settings (was {settings_port})",
                    req.log_port
                ),
            ),
            TelemetryPortChoice::KeepSettings => {
                if !port_is_choice(settings_port) || settings_port == req.log_port {
                    return Err(AppError::new(
                        ErrorCode::Invalid,
                        "Settings holds no port of your own to keep; the game's log port is used.",
                    ));
                }
                (
                    settings_port,
                    Some(req.log_port),
                    format!(
                        "Live telemetry: keeping port {settings_port} from Settings over port {} from the game's log",
                        req.log_port
                    ),
                )
            }
        };
        self.telemetry_port_put(port, kept_over)?;
        self.telemetry_host()
            .set_port_prefs(crate::telemetry_dial::PortPrefs {
                settings_port: port,
                kept_over,
            });
        self.telemetry_bridge_activity(&line, false);
        self.telemetry_status()
    }

    /// The passphrases remembered on this PC into memory, when the switch is on (once per
    /// stream start: one read of the keyring, never one per attempt). A store that cannot be
    /// read is a warning in Activity (no value in it).
    fn telemetry_load_remembered(&self) {
        let dial = self.telemetry_host().dial();
        if !self.telemetry_remember_prefs().remember {
            dial.forget_remembered(None);
            return;
        }
        match crate::telemetry_dial::remember::load(&*self.telemetry_tokens()) {
            Ok((all, _)) => dial.set_remembered(all),
            Err(e) => self.telemetry_bridge_activity(
                &format!("Live telemetry: the remembered passphrase could not be read ({e})"),
                true,
            ),
        }
    }

    /// After [`Self::telemetry_passphrase`]: a typed one is kept too when the switch is on and
    /// the game has taken it (a typo is never kept: until the game takes it this does nothing,
    /// and [`Self::telemetry_dial_log`] calls it again once it does); a forgotten one
    /// (`typed: false`) takes the channel's remembered one with it.
    fn telemetry_remember_typed(&self, typed: bool) -> CmdResult<()> {
        let host = self.telemetry_host();
        let Some(t) = host.target() else {
            return Ok(());
        };
        let key = crate::telemetry::TelemetryHost::channel_key(&t);
        let prefs = self.telemetry_remember_prefs();
        let tokens = self.telemetry_tokens();
        if typed {
            let Some(p) = host.dial().typed_taken_for(&key).filter(|_| prefs.remember) else {
                return Ok(());
            };
            let kind = crate::telemetry_dial::remember::save(&*tokens, &key, &p).map_err(|e| {
                AppError::new(
                    ErrorCode::Internal,
                    format!("Used for this session, but not remembered: {e}"),
                )
            })?;
            host.dial().put_remembered(&key, p);
            self.telemetry_remember_put(true, Some(kind))?;
            self.telemetry_bridge_activity(
                &format!(
                    "Live telemetry: passphrase remembered on this PC ({})",
                    store_words(kind)
                ),
                false,
            );
            return Ok(());
        }
        if !host.dial().has_remembered(&key) && prefs.store.is_none() {
            return Ok(());
        }
        host.dial().forget_remembered(Some(&key));
        let gone = crate::telemetry_dial::remember::forget(&*tokens, Some(&key));
        self.telemetry_remember_put(prefs.remember, still_stored(&*tokens))?;
        forgot(self, gone, prefs.remember)
    }

    /// "Remember passphrase on this PC" on (a passphrase typed for the streamed channel now is
    /// kept at once) or off (every remembered one is forgotten, from memory and the store).
    fn telemetry_passphrase_remember(
        &self,
        req: TelemetryPassphraseRememberRequest,
    ) -> CmdResult<TelemetryStatus> {
        if !req.on {
            return self.telemetry_forget_remembered(false);
        }
        let prefs = self.telemetry_remember_prefs();
        self.telemetry_remember_put(true, prefs.store)?;
        if !prefs.remember {
            self.telemetry_bridge_activity(
                "Live telemetry: Remember passphrase on this PC turned on",
                false,
            );
        }
        self.telemetry_load_remembered();
        self.telemetry_remember_typed(true)?;
        self.telemetry_status()
    }

    /// Forget every remembered passphrase; the switch stays as it is.
    fn telemetry_passphrase_forget(&self) -> CmdResult<TelemetryStatus> {
        let on = self.telemetry_remember_prefs().remember;
        self.telemetry_forget_remembered(on)
    }

    /// Every remembered passphrase gone (memory, keyring, file); `remember` saved as given.
    /// When the store refuses the delete: an error naming where it may still be (like the UEX
    /// token's removal), and `saved` stays on while the store still holds it, so Forget can be
    /// pressed again; with the switch on it is read again at the next start (said so).
    fn telemetry_forget_remembered(&self, remember: bool) -> CmdResult<TelemetryStatus> {
        let was = self.telemetry_remember_prefs();
        self.telemetry_host().dial().forget_remembered(None);
        let tokens = self.telemetry_tokens();
        let gone = crate::telemetry_dial::remember::forget(&*tokens, None);
        let left = if gone.is_ok() {
            None
        } else {
            still_stored(&*tokens)
        };
        self.telemetry_remember_put(remember, left)?;
        if was.remember && !remember {
            self.telemetry_bridge_activity(
                "Live telemetry: Remember passphrase on this PC turned off",
                false,
            );
        }
        forgot(self, gone, remember)?;
        self.telemetry_status()
    }

    /// The port mismatches the dialer noted, into Activity (ports only); a typed passphrase
    /// the game just took is remembered now when the switch is on (a failure is a warning in
    /// Activity, never a value).
    fn telemetry_dial_log(&self) {
        let dial = self.telemetry_host().dial();
        for line in dial.take_log() {
            self.telemetry_bridge_activity(&line, false);
        }
        if dial.take_typed_taken()
            && let Err(e) = self.telemetry_remember_typed(true)
        {
            self.telemetry_bridge_activity(&format!("Live telemetry: {}", e.message), true);
        }
    }
    fn telemetry_recordings(&self) -> CmdResult<TelemetryRecordings>;
    /// Refused (`busy`) for the recording being written or played.
    fn telemetry_recording_delete(
        &self,
        req: TelemetryRecordingRef,
    ) -> CmdResult<TelemetryRecordings>;
    /// Play a recording into the screen (replacing a running stream or replay).
    fn telemetry_replay_start(
        &self,
        req: TelemetryRecordingRef,
        sink: Sink,
    ) -> CmdResult<TelemetryStatus>;
    fn telemetry_replay_control(&self, req: TelemetryReplayControl) -> CmdResult<TelemetryStatus>;
    /// The alert rules, the user's choices and the recent alerts.
    fn telemetry_alerts(&self) -> CmdResult<TelemetryAlerts>;
    /// Save the Notifications choice, the sounds and the rule overrides (all of them; an override
    /// that does not fit its rule refuses the whole request). Works with telemetry off too.
    fn telemetry_alerts_configure(&self, req: TelemetryAlertSettings)
    -> CmdResult<TelemetryAlerts>;
    /// The quick Mute and the sound mode: only what [`TelemetryAlertsMute`] names changes, read from what is saved now (a window's
    /// older copy of the other settings never goes back over a newer change).
    fn telemetry_alerts_mute(&self, req: TelemetryAlertsMute) -> CmdResult<TelemetryAlerts> {
        let mut s = self.telemetry_alerts()?.settings;
        req.apply(&mut s);
        self.telemetry_alerts_configure(s)
    }
    /// A test alert of one rule, shaped as a real one would be. Refused while notifications
    /// are off.
    fn telemetry_alert_test(&self, req: TelemetryAlertTestRequest) -> CmdResult<TelemetryAlert>;
    /// The user's own alert sounds.
    fn telemetry_sounds(&self) -> CmdResult<TelemetrySoundLibrary>;
    /// Pick a sound file (the native dialog, on the Rust side) and copy it into the library.
    /// `cancelled` when nothing was picked; `invalid` with the reason when it is refused.
    fn telemetry_sound_import(&self) -> CmdResult<TelemetrySoundLibrary>;
    fn telemetry_sound_rename(&self, req: TelemetrySoundRename)
    -> CmdResult<TelemetrySoundLibrary>;
    /// Delete a sound; every choice naming it falls back (a severity to its tone, a rule or
    /// an event to its default) and is saved.
    fn telemetry_sound_delete(&self, req: TelemetrySoundRef) -> CmdResult<TelemetrySoundLibrary>;
    /// A library sound's bytes by id (never a path).
    fn telemetry_sound_data(&self, req: TelemetrySoundRef) -> CmdResult<TelemetrySoundData>;
    /// The user's Game.log watches.
    fn telemetry_log_watches(&self) -> CmdResult<TelemetryLogWatches>;
    /// Add the watch of a slot, or replace it. The running reader takes it from its next line on.
    fn telemetry_log_watch_save(&self, req: TelemetryLogWatch) -> CmdResult<TelemetryLogWatches>;
    fn telemetry_log_watch_remove(
        &self,
        req: TelemetryLogWatchRef,
    ) -> CmdResult<TelemetryLogWatches>;
    /// Reads the Game.log there is now once, read-only; nothing of the answer is kept.
    fn telemetry_log_watch_test(
        &self,
        req: TelemetryLogWatchTest,
    ) -> CmdResult<TelemetryLogWatchResult>;
    /// The Game.log view now (`None` while the reader does not run).
    fn telemetry_gamelog(&self) -> CmdResult<Option<GameLogView>> {
        Ok(self.telemetry_host().gamelog_view())
    }
    /// The People panel's Clear: forget every person seen (your own handle stays known).
    fn telemetry_people_clear(&self) -> CmdResult<Option<GameLogView>> {
        Ok(self.telemetry_host().clear_people())
    }
    /// The server and shard join history, newest first (works with the reader off too).
    fn telemetry_sessions(&self) -> CmdResult<TelemetrySessions> {
        Ok(self.telemetry_host().sessions_view())
    }
    /// Forget the whole join history (Settings > Storage and help counts the file).
    fn telemetry_sessions_clear(&self) -> CmdResult<TelemetrySessions> {
        let v = self.telemetry_host().clear_sessions();
        self.telemetry_sessions_cleared();
        Ok(v)
    }
    /// After a Clear: Settings > Storage and help measures again, Activity notes it (real backend).
    fn telemetry_sessions_cleared(&self) {}
    /// The long-term totals (works with the reader off too; counted only with "Shard history"
    /// on, from the game's own Game.log and live frames).
    fn telemetry_usage(&self) -> CmdResult<TelemetryUsage> {
        Ok(self.telemetry_host().usage_view())
    }
    /// The contracts Game.log names, open and finished (`None` while the reader does not run
    /// or "Missions" is off). The view is memory only; open contracts with no end line for 12 hours are
    /// dropped on read. Its `wallet` holds the session's wallet changes and payouts from live
    /// frames (step M7), never the balance. Laid over on each call, nothing kept (step M6): the tracked contract
    /// of the latest live frame, then details and blueprint rewards from the streamed
    /// channel's game data and owned blueprints ([`Self::telemetry_mission_join`]), then the
    /// star map place each contract's words name.
    fn telemetry_missions(&self) -> CmdResult<Option<MissionsView>> {
        use starorg_telemetry::gamelog::missions::tracked;
        let host = self.telemetry_host();
        let Some(mut v) = host.missions_view() else {
            return Ok(None);
        };
        tracked::overlay(&mut v, host.tracked_contract().as_ref());
        // Only rows with a contract name can be joined: none, no game data read at all.
        if v.active.iter().any(|m| m.contract.is_some())
            && let Some(j) = self.telemetry_mission_join()
        {
            j.index.annotate(&mut v, j.owned.as_ref());
        }
        if let Some(p) = host.mission_places() {
            p.annotate(&mut v);
        }
        Ok(Some(v))
    }
    /// Game data and the owned blueprints of the streamed channel for the missions view, in
    /// process; `None` while its game data is not loaded or cached (never an extraction).
    fn telemetry_mission_join(&self) -> Option<MissionJoin> {
        None
    }
    /// Only the streamed channel's game data index (no owned blueprints), for the titles of
    /// history rows; `None` while its game data is not loaded or cached.
    fn telemetry_missions_index(&self) -> Option<std::sync::Arc<MissionsIndex>> {
        None
    }
    /// The mission run history, newest end first (works with the reader off too). The file
    /// keeps no title (a toast's title can name a player): each row's title is the contract's
    /// in-game title from the streamed channel's game data, when that is loaded.
    fn telemetry_mission_history(&self) -> CmdResult<TelemetryMissionHistory> {
        let mut h = self.telemetry_host().mission_history();
        if let Some(ix) = self.telemetry_missions_index() {
            ix.fill_titles(&mut h.items);
        }
        Ok(h)
    }
    /// Forget the whole mission run history (Settings > Storage and help counts the file).
    /// Fails (nothing cleared) when the file cannot be changed: a newer format, or unreadable.
    fn telemetry_mission_history_clear(&self) -> CmdResult<TelemetryMissionHistory> {
        let v = self.telemetry_host().clear_mission_history().map_err(|e| {
            AppError::new(ErrorCode::Busy, format!("Mission history not cleared: {e}"))
        })?;
        self.telemetry_mission_history_cleared();
        Ok(v)
    }
    /// After a Clear: Settings > Storage and help measures again, Activity notes it (real backend).
    fn telemetry_mission_history_cleared(&self) {}
    /// When the contracts you finished come back on the board, from your last own run of each
    /// (docs/plans/specs/sc-telemetry-port.md, M5; `None` while the reader does not run or
    /// "Missions" is off). Computed on each call from the run history, the open contracts, the
    /// streamed channel's game data, the packaged timers and `[mission_cooldowns]` in
    /// `config.toml`; nothing is stored or sent anywhere. Its `farm` (package B): the contracts
    /// you farm, the farm session and the quiet flag, from the same runs and the payouts the
    /// fold measured this app run (memory only).
    fn telemetry_mission_cooldowns(&self) -> CmdResult<Option<MissionCooldowns>> {
        let host = self.telemetry_host();
        if host.missions_view().is_none() {
            return Ok(None);
        }
        let (table, index) = self.telemetry_farm_inputs();
        Ok(host.mission_cooldowns(&table, index.as_deref()))
    }
    /// The cooldown table (packaged, game data, `[mission_cooldowns]`) and game data's titles,
    /// built now and handed to the host too, so the Game.log reader's ready alert uses the same
    /// timers and names ([`crate::telemetry::TelemetryHost::set_farm_inputs`]).
    fn telemetry_farm_inputs(
        &self,
    ) -> (
        starorg_telemetry::gamelog::missions::cooldowns::CooldownTable,
        Option<std::sync::Arc<MissionsIndex>>,
    ) {
        use starorg_telemetry::gamelog::missions::cooldowns;
        let table = cooldowns::CooldownTable::build(
            &cooldowns::packaged(),
            &self.telemetry_contract_timers(),
            &self.telemetry_cooldown_overrides(),
        );
        let index = self.telemetry_missions_index();
        self.telemetry_host()
            .set_farm_inputs(table.clone(), index.clone());
        (table, index)
    }
    /// Contract timers from the streamed channel's game data, in process (empty while none
    /// is loaded).
    fn telemetry_contract_timers(
        &self,
    ) -> std::collections::BTreeMap<String, starorg_telemetry::gamelog::missions::cooldowns::Timer>
    {
        std::collections::BTreeMap::new()
    }
    /// The user's cooldown overrides, `[mission_cooldowns]` in `config.toml`.
    fn telemetry_cooldown_overrides(
        &self,
    ) -> starorg_telemetry::gamelog::missions::cooldowns::Overrides {
        starorg_telemetry::gamelog::missions::cooldowns::Overrides::new()
    }
    /// Every mapped action's state on the latest frame (the Actions panel polls it about once
    /// a second while visible; it never rides on the frame event, being several times its
    /// size). Reading only: nothing is sent to the game.
    fn telemetry_control_states(&self) -> CmdResult<TelemetryControlStates> {
        Ok(self
            .telemetry_host()
            .control_states(|class| self.telemetry_ship_caps(class)))
    }
    /// One of the user's own alert sounds for a paired device (LAN view,
    /// `crate::lan::sounds`): its format and bytes, only while Notifications is not Off and one
    /// of this PC's sound choices names `id`. Not a command; never a path or a name.
    fn telemetry_device_sound(&self, _id: &str) -> Option<(TelemetrySoundFormat, Vec<u8>)> {
        None
    }
    /// The cockpit layouts document as saved (the stream overlay's panel sources, their panels
    /// and looks; crate::overlay::panels). `None`: this backend keeps none.
    fn telemetry_cockpit_doc(&self) -> Option<crate::contract::cockpit::CockpitDoc> {
        None
    }
    /// Every plain signal's latest value (`super::signals`; the panel designer's renderer polls
    /// it while a custom panel is on screen), the alerts as the rules see them with Notifications
    /// Off too. For the user's own screens; any other reader takes
    /// [`Self::telemetry_signals_served`]. Identity-class signals are never in it, except
    /// `nav.*` while Navigation is shown on the cockpit. Reading only.
    fn telemetry_signals(&self) -> CmdResult<TelemetrySignals> {
        let mut s = self.telemetry_signals_own(crate::navlive::Show::Screens)?;
        // The only answer with plugins' own values and this PC's own. The numbers only grow.
        let (revision, values) = self.telemetry_plugin_values();
        s.seq += revision;
        s.plugin_values = Some(values);
        let (revision, seen) = self.telemetry_host().latest_whereabouts();
        s.seq += revision;
        s.pc_values = Some(super::pc_values::block(&seen));
        let (revision, server) = self.telemetry_host().latest_server();
        s.seq += revision;
        s.server_values = Some(super::server_values::block(&server));
        Ok(s)
    }
    /// The server the player is on (`pc.shard`, `pc.region` and the rest of them), for the overlay over the game: the
    /// player's own screen, as its team parts are. Its one caller is the game overlay's
    /// `AppSource::values`; a stream, a device, the bridge and the relay have no way to it (tested).
    /// Not a command.
    fn telemetry_server_over_game(&self) -> std::collections::BTreeMap<String, serde_json::Value> {
        super::server_values::block(&self.telemetry_host().latest_server().1)
    }
    /// The live values of the sandboxed plugins that run, and a number that grows with every
    /// change. For [`Self::telemetry_signals`] alone: never a device, an overlay, the bridge, the
    /// MCP server or the relay. Not a command.
    fn telemetry_plugin_values(
        &self,
    ) -> (u64, std::collections::BTreeMap<String, serde_json::Value>) {
        Default::default()
    }
    /// [`Self::telemetry_signals`] for one of the user's paired devices: `nav.*` has its own
    /// switch there. Not a command.
    fn telemetry_signals_device(&self) -> CmdResult<TelemetrySignals> {
        self.telemetry_signals_own(crate::navlive::Show::Devices)
    }
    /// What both share. `show`: where the answer goes. Not a command.
    fn telemetry_signals_own(&self, show: crate::navlive::Show) -> CmdResult<TelemetrySignals> {
        let host = self.telemetry_host();
        Ok(super::signals::view(
            host.signal_bus(),
            Some(super::signals::OwnScreens {
                alerts: host.screen_alerts(),
                replay: host.replay_state().is_some(),
                position: self.telemetry_position(show),
            }),
            crate::telemetry::now_ms(),
        ))
    }
    /// Whether Navigation's position may be shown there: the plugin is on and so is the switch
    /// for that place.
    fn telemetry_position(&self, _show: crate::navlive::Show) -> bool {
        false
    }
    /// Only the `nav.*` values, and only while [`Self::telemetry_position`] allows `show`; else
    /// empty. For a reader that takes [`Self::telemetry_signals_served`] and adds the position
    /// where the player shows it (the game overlay). Not a command.
    fn telemetry_position_values(
        &self,
        show: crate::navlive::Show,
    ) -> std::collections::BTreeMap<String, serde_json::Value> {
        if !self.telemetry_position(show) {
            return std::collections::BTreeMap::new();
        }
        self.telemetry_signals_own(show)
            .map(|s| {
                s.values
                    .into_iter()
                    .filter(|(k, _)| k.starts_with("nav."))
                    .collect()
            })
            .unwrap_or_default()
    }
    /// [`Self::telemetry_signals`] as the bus has them: never `nav.*`, and the alerts read `N/A`
    /// while Notifications is Off (the stream overlay's panel sources, `crate::overlay::panels`). Not a command.
    fn telemetry_signals_served(&self) -> CmdResult<TelemetrySignals> {
        Ok(super::signals::view(
            self.telemetry_host().signal_bus(),
            None,
            crate::telemetry::now_ms(),
        ))
    }
    /// What game data says a ship class can do (`None`: unknown, so nothing is gated).
    fn telemetry_ship_caps(&self, _class_name: &str) -> Option<TelemetryShipCaps> {
        None
    }
    /// Every ship class the streamed channel's game data knows, sorted (the telemetry
    /// bridge's `/api/ships`); empty while none is loaded.
    fn telemetry_ship_classes(&self) -> Vec<String> {
        Vec::new()
    }
    /// The player's refinery orders (the telemetry bridge's `/api/refinery`); `None` when they
    /// cannot be read.
    fn telemetry_refinery_orders(&self) -> Option<Vec<super::refinery::RefineryOrder>> {
        None
    }
    /// The hangar and zone timers (the telemetry bridge's `/api/timers`); `None` when they cannot
    /// be read.
    fn telemetry_timers(&self) -> Option<starorg_core::timers::Timers> {
        None
    }
    /// The stream host of this backend.
    fn telemetry_host(&self) -> &crate::telemetry::TelemetryHost;
    /// `[bridge]`: the telemetry bridge's switches (off by default).
    fn telemetry_bridge_prefs(&self) -> starorg_core::config::BridgePrefs;
    /// Start, keep or stop the stream the telemetry bridge, LAN view while a paired device
    /// has its event stream open, or the stream overlay wants with the Live telemetry screen
    /// closed (docs/plans/specs/sc-telemetry-port.md, D3; telemetry-lan-view.md;
    /// obs-overlay.md): only while Live telemetry and the bridge switch (or LAN view's device,
    /// or the overlay's connected page) are both on ([`background_wanted`]), for the offered
    /// channel that carries the telemetry line (the one streaming now first). Passes run one
    /// at a time and never wait for each other
    /// ([`crate::telemetry::TelemetryHost::try_sync_gate`]): while one runs (a start can be
    /// slow), another call only marks a pass as wanted and returns `Ok` at once; the running
    /// one, after letting go of the gate, finds the mark
    /// ([`crate::telemetry::TelemetryHost::release_sync_gate`]) and makes another pass, so the
    /// last change is always acted on and the PC's Stop or Settings never freezes behind it. A stream the screen holds is left alone: its stop
    /// hands it over ([`crate::telemetry::TelemetryHost::detach`]). The bridge's loopback
    /// server ([`crate::bridge`]) listens on the `[bridge]` port under the same conditions
    /// and stops otherwise. Called after every change of either switch, after a stop and at
    /// start-up.
    fn telemetry_bridge_sync(&self) -> CmdResult<()> {
        let host = self.telemetry_host();
        if host.closed() {
            return Ok(());
        }
        host.sync_wanted();
        let mut out = Ok(());
        // A sync that finds the gate held has marked its pass as wanted before trying, so
        // before the holder lets go: the holder looks again after letting go and, finding the
        // mark, tries again (a `None` then means yet another holder took the gate after the
        // mark and runs that pass).
        while let Some((gate, wanted)) = host.try_sync_gate() {
            let mut deferred = false;
            if wanted {
                out = match bridge_sync_pass(self) {
                    Ok(Pass::Done) => Ok(()),
                    // A window's start holds the start gate: the pass is asked for again, and
                    // that start runs it once it lets go (`start_for`).
                    Ok(Pass::Deferred) => {
                        deferred = true;
                        host.sync_wanted();
                        Ok(())
                    }
                    Err(e) => Err(e),
                };
            }
            if !host.release_sync_gate(gate) {
                break;
            }
            // Deferred: while the start still holds its gate, trying again would only find it
            // held (a spin); the start runs the sync after letting go. A start that let go
            // before the mark above may have found nothing asked for: then the pass is run here.
            if deferred && !host.start_gate_free() {
                break;
            }
        }
        // The Plugins list reads the switches and the server's state again.
        self.telemetry_plugins_changed();
        out
    }
    /// Live telemetry's or the bridge's switch, channel or server changed: the plugin host
    /// runs a pass so the Plugins list agrees (the real and the mock backend; a no-op on the
    /// host's own thread). Never called under a lock the host's built-ins read through.
    fn telemetry_plugins_changed(&self) {}
    /// Work out again which channel a background consumer wants (the stream overlay, the
    /// telemetry bridge, a held LAN view device) from the switches and the channel streaming now, without starting or
    /// stopping anything. Both backends' `telemetry_stop` run it before
    /// [`crate::telemetry::TelemetryHost::detach`], so a screen's release keeps the channel
    /// it streams whenever a consumer wants a stream (it was recorded only at start-up and on
    /// a switch change before, and a page on another channel than that lost its stream).
    fn telemetry_background_refresh(&self) {
        let host = self.telemetry_host();
        if host.closed() {
            return;
        }
        let Ok(st) = self.telemetry_status() else {
            return;
        };
        let prefs = self.telemetry_bridge_prefs();
        host.set_background(background_choice(self, &st, &prefs).target);
    }
    /// LAN view's server follows the switches (`crate::contract::lan::LanBackend::lan_sync`).
    fn telemetry_lan_sync(&self) {}
    /// The stream overlay's server follows the switches
    /// (`crate::contract::overlay::OverlayBackend::overlay_sync`).
    fn telemetry_overlay_sync(&self) {}
    /// The stream overlay wants the stream with the Live page closed (its switch is on in a
    /// build with it, and an OBS page is connected:
    /// `crate::contract::overlay::overlay_wants_background`), or the game overlay waits for the
    /// game or shows (`crate::game_overlay::Host::wants_stream`).
    fn telemetry_overlay_wants(&self) -> bool {
        false
    }
    /// The device lights' binding engine holds the stream with the Live page closed (a
    /// binding sits on an open device: `crate::devices::DevicesRuntime::wants_stream`).
    fn telemetry_devices_wants(&self) -> bool {
        false
    }
    /// The channel among `channels` whose game process runs now, looked at only when it decides
    /// something (`None`: none, or this backend does not know).
    fn telemetry_game_channel(&self, _channels: &[ChannelRef]) -> Option<ChannelRef> {
        None
    }
    /// The app's default channel among `channels`.
    fn telemetry_default_channel(&self, _channels: &[ChannelRef]) -> Option<ChannelRef> {
        None
    }
    /// The channel to stream (or look at) with no window saying which: a stream that is settled
    /// ([`crate::telemetry::TelemetryHost::settled`]), else the channel whose game runs, the
    /// stream there is, the channel a window streamed last, the app's default, the first one that
    /// is set up ([`crate::telemetry::background_target`]).
    fn telemetry_background_pick(&self, st: &TelemetryStatus) -> Option<ChannelRef> {
        let host = self.telemetry_host();
        let running = host.target();
        let set = crate::telemetry::set_up_channels(&st.channels);
        // One channel set up (nearly everyone): there is nothing to choose.
        let choice = set.len() > 1 && !(running.is_some() && host.settled());
        let game = choice.then(|| self.telemetry_game_channel(&set)).flatten();
        if game.is_some() {
            return game;
        }
        let prefer: Vec<ChannelRef> = host
            .last_seen()
            .into_iter()
            .chain(self.telemetry_default_channel(&set))
            .collect();
        crate::telemetry::background_target(&st.channels, running.as_ref(), &prefer)
    }
    /// Run every few seconds (lib.rs): a stream run for a background consumer alone that waits for
    /// its game, while another set-up channel's game runs, moves to that one. Cheap otherwise.
    fn telemetry_background_follow(&self) {
        let host = self.telemetry_host();
        if host.closed() || host.attached() || host.settled() {
            return;
        }
        let Some(running) = host.target() else {
            return;
        };
        let Ok(st) = self.telemetry_status() else {
            return;
        };
        if self
            .telemetry_background_pick(&st)
            .is_some_and(|t| t != running)
        {
            let _ = self.telemetry_bridge_sync();
        }
    }
    /// A ship class's display name from the streamed channel's game data (`None`: not
    /// loaded, or not a known class). The stream overlay shows it instead of the ship's own
    /// name.
    fn telemetry_ship_display_name(&self, _class_name: &str) -> Option<String> {
        None
    }
    /// Place names from game data, for the stream overlay's redaction of mission text with
    /// Location off. `None`: no list (the overlay then serves no mission text that could
    /// name a place: it fails closed).
    fn telemetry_place_names(&self) -> Option<Vec<String>> {
        None
    }
    /// The bridge server started, stopped or failed to start (the real backend notes it in
    /// Activity; nothing per request or stream tick).
    fn telemetry_bridge_changed(&self, _changes: &[crate::bridge::BridgeChange]) {}
    /// Save `[bridge]` (the whole section; the caller keeps the fields it does not change).
    fn telemetry_bridge_save(&self, prefs: starorg_core::config::BridgePrefs) -> CmdResult<()>;
    /// The telemetry bridge's switch, port and state for Settings (polled while shown).
    fn telemetry_bridge_status(&self) -> CmdResult<TelemetryBridgeStatus> {
        let prefs = self.telemetry_bridge_prefs();
        let st = self.telemetry_host().bridge().status();
        let settings = self.telemetry_status()?.settings;
        Ok(bridge_status_view(
            &prefs,
            &st,
            settings.enabled,
            settings.triggers_active(),
        ))
    }
    /// "Allow game actions" with Live telemetry on (the gate's switch). The real backend
    /// reads its saved settings without looking at any `USER.cfg`.
    fn telemetry_triggers_active(&self) -> bool {
        self.telemetry_status()
            .is_ok_and(|s| s.settings.triggers_active())
    }
    /// Save "Allow key presses from the bridge" and the approved dangerous actions (the
    /// bridge's switch and port stay as saved). An approval that is not a dangerous action
    /// refuses the whole request. Activity notes what changed (action names only).
    fn telemetry_bridge_triggers(
        &self,
        req: TelemetryBridgeTriggers,
    ) -> CmdResult<TelemetryBridgeStatus> {
        if let Some(bad) = req
            .approved
            .iter()
            .find(|a| !starorg_telemetry::trigger::is_dangerous(a))
        {
            return Err(AppError::new(
                ErrorCode::Invalid,
                format!(
                    "Only dangerous actions need approving; \"{}\" is not one of them.",
                    bad.chars().take(64).collect::<String>()
                ),
            ));
        }
        let mut approved = req.approved;
        approved.sort_unstable();
        approved.dedup();
        let old = self.telemetry_bridge_prefs();
        let prefs = starorg_core::config::BridgePrefs {
            allow_triggers: req.allow_triggers,
            approved: approved.clone(),
            ..old.clone()
        };
        self.telemetry_bridge_save(prefs)?;
        if old.allow_triggers != req.allow_triggers {
            self.telemetry_bridge_activity(
                if req.allow_triggers {
                    "Telemetry bridge: key presses from programs on this PC allowed"
                } else {
                    "Telemetry bridge: key presses from programs on this PC turned off"
                },
                false,
            );
        }
        let before = approved_dangerous(&old.approved);
        if before != approved {
            let list = if approved.is_empty() {
                "none".to_owned()
            } else {
                approved.join(", ")
            };
            self.telemetry_bridge_activity(
                &format!("Telemetry bridge: dangerous actions approved: {list}"),
                false,
            );
        }
        self.telemetry_bridge_status()
    }
    /// One line for Activity from the telemetry bridge (a key press request, refusals
    /// included; a change of its key-press settings). `warn` for a refusal. The real and
    /// the mock backend log it; nothing per GET or stream tick.
    fn telemetry_bridge_activity(&self, _line: &str, _warn: bool) {}
    /// A key press from a bridge client, through the same gate as the Live telemetry
    /// screen's (switch, allowlist, hold, in flight, debounce). `confirmed` only for a
    /// dangerous action the user approved and the client confirmed. Mock and replay never
    /// reach the game (the synthetic stream answers itself; a replay has no game).
    fn telemetry_bridge_press(
        &self,
        action: &str,
        hold_ms: Option<u32>,
        confirmed: bool,
    ) -> TelemetryTriggerResult {
        let on = self.telemetry_triggers_active();
        self.telemetry_host()
            .trigger(action, hold_ms, confirmed, on)
    }
    /// One press from a paired LAN view device whose "Allow actions" is on
    /// (`crate::lan::actions`), through the same gate as the Live telemetry screen's Actions
    /// tab (switch, allowlist, in flight, debounce). Never a hold and never confirmed: a
    /// dangerous action is refused here too (LAN view refuses it before this, `pc_only`).
    fn telemetry_lan_press(&self, action: &str) -> TelemetryTriggerResult {
        let on = self.telemetry_triggers_active();
        self.telemetry_host().trigger(action, None, false, on)
    }
    /// One Activity line from LAN view's actions (a device's press, refusals included). The
    /// device's name and the action only: never a key, session or address.
    fn telemetry_lan_activity(&self, line: &str, warn: bool) {
        self.telemetry_bridge_activity(line, warn);
    }
    /// Save the bridge's switch and port, then start, move or stop the server to match.
    /// "Allow key presses from the bridge" stays as saved.
    fn telemetry_bridge_configure(
        &self,
        req: TelemetryBridgeSettings,
    ) -> CmdResult<TelemetryBridgeStatus> {
        let st = self.telemetry_status()?;
        if let Some(problem) = bridge_port_problem(req.port, st.settings.port) {
            return Err(AppError::new(ErrorCode::Invalid, problem));
        }
        let prefs = starorg_core::config::BridgePrefs {
            enabled: req.enabled,
            port: req.port,
            ..self.telemetry_bridge_prefs()
        };
        self.telemetry_bridge_save(prefs)?;
        self.telemetry_bridge_sync()?;
        self.telemetry_bridge_status()
    }
    /// The app quits: the stream stops for good and the bridge starts nothing any more.
    fn telemetry_shutdown(&self) {
        self.telemetry_host().shutdown();
    }
}

/// Whether a stream should run with the Live telemetry screen closed: Live telemetry is on
/// and at least one consumer that serves it in the background wants it (the telemetry
/// bridge, LAN view, the stream overlay). One function for every sync path.
pub fn background_wanted(telemetry_on: bool, bridge: bool, lan: bool, overlay: bool) -> bool {
    telemetry_on && (bridge || lan || overlay)
}

/// A game channel streams now, or an offered one carries the telemetry line, so a background
/// consumer has something to stream with the Live page closed (the stream overlay's card says
/// so when not, `OverlayStatus::no_channel`).
pub fn has_stream_channel<B: TelemetryBackend + ?Sized>(b: &B) -> bool {
    b.telemetry_host().target().is_some()
        || b.telemetry_status()
            .is_ok_and(|st| crate::telemetry::background_target(&st.channels, None, &[]).is_some())
}

/// What a [`bridge_sync_pass`] did.
enum Pass {
    Done,
    /// Nothing: a window's start held the start gate (it runs the sync once it lets go).
    Deferred,
}

/// One pass of `TelemetryBackend::telemetry_bridge_sync`, under the sync gate: what it reads is
/// what it acts on.
fn bridge_sync_pass<B: TelemetryBackend + ?Sized>(b: &B) -> CmdResult<Pass> {
    let host = b.telemetry_host();
    // LAN view and the stream overlay follow the same switches (crate::lan, crate::overlay;
    // nothing in a build without them).
    b.telemetry_lan_sync();
    b.telemetry_overlay_sync();
    // From the look at the stream (what runs, for whom) through the start and the let-go, no
    // window starts: it waits for the gate, then takes the stream over. A decision read before
    // a window's start and acted on after it would stop or replace that window's stream. Never
    // waited for here (Stop and Settings sync): see `TelemetryHost::start_gate`.
    let Some(starting) = host.try_start_gate() else {
        return Ok(Pass::Deferred);
    };
    let st = b.telemetry_status()?;
    let prefs = b.telemetry_bridge_prefs();
    let BackgroundChoice {
        bad_port,
        want,
        bridge_ok,
        lan_want,
        target,
    } = background_choice(b, &st, &prefs);
    host.set_background(target.clone());
    // What the paired page says when the PC cannot stream for it by itself.
    let note = |n: Option<&'static str>| host.lan().set_stream_note(n.filter(|_| lan_want));
    note(target.is_none().then_some(LAN_NOTE_NO_LINE));
    let started = background_stream(b, target.clone(), &note);
    drop(starting);
    // The bridge's server by the same decision, after the start gate: stopping one waits for
    // its open connections (up to 2 s), which a window's start must not wait for. A window that
    // starts in between changes nothing the bridge goes by but the channel (which the next
    // sync, a switch change or a stop, reads again).
    let changes = match &bad_port {
        Some(reason) if want => host.bridge().refuse(reason),
        _ => host
            .bridge()
            .sync(target.as_ref().filter(|_| bridge_ok).map(|_| prefs.port)),
    };
    if !changes.is_empty() {
        b.telemetry_bridge_changed(&changes);
    }
    started.map(|()| Pass::Done)
}

/// The background stream's part of [`bridge_sync_pass`], under the start gate: start, keep or
/// stop the stream run for a background consumer alone. A stream a window holds is left alone.
fn background_stream<B: TelemetryBackend + ?Sized>(
    b: &B,
    target: Option<ChannelRef>,
    note: &dyn Fn(Option<&'static str>),
) -> CmdResult<()> {
    let host = b.telemetry_host();
    if host.attached() {
        return Ok(());
    }
    let running = host.target();
    match target {
        // A stream run for the bridge, LAN view or the stream overlay alone goes once none of
        // them wants it.
        None if running.is_some() => host.stop(),
        None => {}
        // The wanted channel already streams (with a schema): kept, no gap.
        Some(t) if running.as_ref() == Some(&t) && host.schema().is_some() => {}
        Some(t) => {
            // A sink of its own: the let-go below lets go of this one only, never of a window's.
            let own: Sink = std::sync::Arc::new(|_| {});
            if let Err(e) = b.telemetry_start(t, own.clone()) {
                note(Some(LAN_NOTE_START_FAILED));
                return Err(e);
            }
            host.background_started();
            if !host.detach_own(&own) {
                // Not the stream wanted after all (a switch changed meanwhile).
                host.stop();
            }
        }
    }
    Ok(())
}

/// What the background stream should be now ([`background_choice`]).
struct BackgroundChoice {
    /// Why the bridge's port cannot be used (a hand-edited `config.toml`).
    bad_port: Option<String>,
    /// Live telemetry and the bridge switch are both on.
    want: bool,
    /// ... and the bridge's port is usable.
    bridge_ok: bool,
    /// Live telemetry is on and LAN view holds the stream for a paired device
    /// (crate::lan::LanHost::wants_stream).
    lan_want: bool,
    /// The channel to stream with the screen closed (`None`: no stream without it).
    target: Option<crate::contract::telemetry::ChannelRef>,
}

/// One rule for the background stream's channel, for the sync and for a screen's release
/// (`TelemetryBackend::telemetry_background_refresh`): only while Live telemetry is on and a
/// consumer (the bridge, a held LAN view device, the stream overlay, a sandboxed plugin that
/// reads the log) wants it, the channel
/// `TelemetryBackend::telemetry_background_pick` names.
fn background_choice<B: TelemetryBackend + ?Sized>(
    b: &B,
    st: &TelemetryStatus,
    prefs: &starorg_core::config::BridgePrefs,
) -> BackgroundChoice {
    // A port Settings would refuse (only a hand-edited `config.toml` has one): the bridge
    // shows as failed with the reason, and no stream runs for it. `0` never comes from
    // `config.toml` (it reads as the default port); tests pass it so the system picks a free
    // port.
    let bad_port = (prefs.port != 0)
        .then(|| bridge_port_problem(prefs.port, st.settings.port))
        .flatten();
    let want = st.settings.enabled && prefs.enabled;
    let bridge_ok = want && bad_port.is_none();
    let host = b.telemetry_host();
    // LAN view holds the stream by the same rule while a paired device has its event stream
    // open (crate::lan::LanHost::wants_stream); never with Live telemetry off.
    let lan_want = st.settings.enabled && host.lan().wants_stream();
    let target = background_wanted(
        st.settings.enabled,
        bridge_ok,
        lan_want,
        b.telemetry_overlay_wants()
            || b.telemetry_devices_wants()
            || (st.settings.gamelog && host.log_is_wanted()),
    )
    .then(|| b.telemetry_background_pick(st))
    .flatten();
    BackgroundChoice {
        bad_port,
        want,
        bridge_ok,
        lan_want,
        target,
    }
}

/// Why `port` cannot be the bridge's (`None`: it can): below 1024, or Live telemetry's own
/// port (`live_port`, the one the game listens on). Checked when Settings saves the port and
/// again whenever the bridge would start, for a port typed into `config.toml` by hand.
pub fn bridge_port_problem(port: u16, live_port: u16) -> Option<String> {
    if port < 1024 {
        return Some(format!(
            "Port {port} cannot be used for the bridge. Choose a bridge port from 1024 to 65535."
        ));
    }
    (port == live_port).then(|| {
        format!(
            "Port {port} is the one Live telemetry gives the game. Choose another port for the \
             bridge."
        )
    })
}

macro_rules! telemetry_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

telemetry_commands! {
    telemetry_status() -> TelemetryStatus;
    telemetry_actions() -> TelemetryActions;
    telemetry_trigger(req: TelemetryTriggerRequest) -> TelemetryTriggerResult;
    telemetry_history(req: TelemetryHistoryRequest) -> TelemetryHistory;
    telemetry_recordings() -> TelemetryRecordings;
    telemetry_recording_delete(req: TelemetryRecordingRef) -> TelemetryRecordings;
    telemetry_alerts() -> TelemetryAlerts;
    telemetry_alert_test(req: TelemetryAlertTestRequest) -> TelemetryAlert;
    telemetry_sounds() -> TelemetrySoundLibrary;
    telemetry_sound_import() -> TelemetrySoundLibrary;
    telemetry_sound_rename(req: TelemetrySoundRename) -> TelemetrySoundLibrary;
    telemetry_sound_data(req: TelemetrySoundRef) -> TelemetrySoundData;
    telemetry_log_watches() -> TelemetryLogWatches;
    telemetry_log_watch_save(req: TelemetryLogWatch) -> TelemetryLogWatches;
    telemetry_log_watch_remove(req: TelemetryLogWatchRef) -> TelemetryLogWatches;
    telemetry_log_watch_test(req: TelemetryLogWatchTest) -> TelemetryLogWatchResult;
    telemetry_gamelog() -> Option<GameLogView>;
    telemetry_people_clear() -> Option<GameLogView>;
    telemetry_sessions() -> TelemetrySessions;
    telemetry_sessions_clear() -> TelemetrySessions;
    telemetry_usage() -> TelemetryUsage;
    telemetry_missions() -> Option<MissionsView>;
    telemetry_mission_history() -> TelemetryMissionHistory;
    telemetry_mission_history_clear() -> TelemetryMissionHistory;
    telemetry_mission_cooldowns() -> Option<MissionCooldowns>;
    telemetry_control_states() -> TelemetryControlStates;
    telemetry_signals() -> TelemetrySignals;
    telemetry_bridge_status() -> TelemetryBridgeStatus;
    telemetry_bridge_configure(req: TelemetryBridgeSettings) -> TelemetryBridgeStatus;
    telemetry_bridge_triggers(req: TelemetryBridgeTriggers) -> TelemetryBridgeStatus;
}

/// LAN view's note to a paired device (`lan_note` in its `telemetry_status`): no offered game
/// channel has the telemetry line in `USER.cfg`, so the PC has nothing to stream by itself.
pub const LAN_NOTE_NO_LINE: &str = "no_line";
/// LAN view's note: the PC tried to start the stream for the device and could not.
pub const LAN_NOTE_START_FAILED: &str = "start_failed";

/// Event name of [`TelemetryStatusEvent`]: the stream's state changed through a command of
/// one window (start, stop, release, replay, configure, record); the other windows read the
/// status again.
pub const TELEMETRY_STATUS_EVENT: &str = "telemetry-status";

/// [`TELEMETRY_STATUS_EVENT`]'s payload: the label of the window whose command changed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryStatusEvent {
    pub from: String,
}

/// The windows that want the live stream (managed state, labels): the main window's Live
/// screen and the telemetry display (`crate::display`). The stream is shared: a window that
/// joins a stream another window already runs for the same channel does not restart it, and
/// the stream stops only when the last of them lets go ([`release_for`]). `telemetry_stop`
/// stays the explicit stop for every window.
#[derive(Debug, Clone, Default)]
pub struct ScreenHolds(std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>);

impl ScreenHolds {
    fn set(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<String>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn hold(&self, label: &str) {
        self.set().insert(label.to_owned());
    }

    /// Lets go for `label`; true when no window holds the stream any more.
    pub fn release(&self, label: &str) -> bool {
        let mut s = self.set();
        s.remove(label);
        s.is_empty()
    }

    /// `label` alone holds it (a replay: the window that plays it).
    pub fn only(&self, label: &str) {
        let mut s = self.set();
        s.clear();
        s.insert(label.to_owned());
    }

    /// Another window than `label` holds the stream.
    pub fn others(&self, label: &str) -> bool {
        self.set().iter().any(|l| l != label)
    }

    /// The labels holding the stream, sorted.
    pub fn labels(&self) -> Vec<String> {
        self.set().iter().cloned().collect()
    }
}

/// A window's start or replay holding the start gate (`TelemetryHost::start_gate`). A sync
/// that ran meanwhile found the gate held and did nothing but ask for itself again: once the
/// gate is let go (whatever the start's outcome), that sync runs here.
struct WindowStart<'a> {
    b: &'a dyn super::Backend,
    gate: Option<std::sync::MutexGuard<'a, ()>>,
}

impl<'a> WindowStart<'a> {
    fn new(b: &'a dyn super::Backend) -> Self {
        Self {
            b,
            gate: Some(b.telemetry_host().start_gate()),
        }
    }
}

impl Drop for WindowStart<'_> {
    fn drop(&mut self) {
        drop(self.gate.take());
        if self.b.telemetry_host().sync_is_pending() && !std::thread::panicking() {
            let _ = self.b.telemetry_bridge_sync();
        }
    }
}

/// `telemetry_start` for the window `label`: joins the stream when another window already
/// streams that channel (same session, no second reader), otherwise starts it as before. A
/// replay is never joined: its status has no `streaming`. The joiner gets the link state,
/// context and Game.log view at once ([`crate::telemetry::TelemetryHost::resend`]): the stream
/// sends only their changes, and the first window already has them.
pub fn start_for(
    b: &dyn super::Backend,
    holds: &ScreenHolds,
    label: &str,
    req: ChannelRef,
    sink: Sink,
) -> CmdResult<TelemetryStatus> {
    // Never between a sync pass's start of the background stream and its let-go.
    let _starting = WindowStart::new(b);
    if holds.others(label) {
        let st = b.telemetry_status()?;
        if st.streaming.as_ref() == Some(&req) {
            holds.hold(label);
            b.telemetry_host().resend();
            return Ok(st);
        }
    }
    let st = b.telemetry_start(req, sink)?;
    holds.hold(label);
    Ok(st)
}

/// `telemetry_release` for the window `label`: the last window out stops the stream (or
/// replay) as the screen's close did before; with another window still holding it, nothing
/// changes. Also run for a telemetry display window that was closed (`crate::display`).
pub fn release_for(
    b: &dyn super::Backend,
    holds: &ScreenHolds,
    label: &str,
) -> CmdResult<TelemetryStatus> {
    if !holds.release(label) {
        return b.telemetry_status();
    }
    let st = b.telemetry_status()?;
    if st.streaming.is_some() || st.replay.is_some() {
        b.telemetry_stop()
    } else {
        Ok(st)
    }
}

/// `telemetry_replay_start` for the window `label`: the replay replaces the stream for every
/// window, and only the window that plays it holds it, so its close (or leaving the Live page)
/// stops the replay as before. The display joins no replay (spec: two windows).
pub fn replay_for(
    b: &dyn super::Backend,
    holds: &ScreenHolds,
    label: &str,
    req: TelemetryRecordingRef,
    sink: Sink,
) -> CmdResult<TelemetryStatus> {
    // Not over a sync pass's start of the background stream either (see `start_for`).
    let _starting = WindowStart::new(b);
    let st = b.telemetry_replay_start(req, sink)?;
    holds.only(label);
    Ok(st)
}

/// Tell every window that the stream's state changed through `from`'s command.
pub fn status_changed<R: tauri::Runtime>(app: &tauri::AppHandle<R>, from: &str) {
    let _ = app.emit(
        TELEMETRY_STATUS_EVENT,
        TelemetryStatusEvent {
            from: from.to_owned(),
        },
    );
}

/// Event name of [`TelemetryStatusEvent`] for the alert settings: one window's command changed
/// them (configure, mute, a deleted sound); the other windows read them again.
pub const TELEMETRY_ALERTS_EVENT: &str = "telemetry-alerts";

/// A command that changes the alert settings: run it, then tell every window.
async fn alerts_changing<R: tauri::Runtime, T: Send + 'static>(
    app: &tauri::AppHandle<R>,
    window: &tauri::Window<R>,
    state: &BackendState,
    f: impl FnOnce(&dyn super::Backend) -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    let r = run(state, f).await;
    if r.is_ok() {
        let _ = app.emit(
            TELEMETRY_ALERTS_EVENT,
            TelemetryStatusEvent {
                from: window.label().to_owned(),
            },
        );
    }
    r
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_alerts_configure<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryAlertSettings,
) -> CmdResult<TelemetryAlerts> {
    alerts_changing(&app, &window, &state, move |b| {
        b.telemetry_alerts_configure(req)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_alerts_mute<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryAlertsMute,
) -> CmdResult<TelemetryAlerts> {
    alerts_changing(&app, &window, &state, move |b| b.telemetry_alerts_mute(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_sound_delete<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetrySoundRef,
) -> CmdResult<TelemetrySoundLibrary> {
    alerts_changing(&app, &window, &state, move |b| {
        b.telemetry_sound_delete(req)
    })
    .await
}

/// A command that changes the stream's state for every window: run it, then tell the others.
async fn changing<R: tauri::Runtime, T: Send + 'static>(
    app: &tauri::AppHandle<R>,
    window: &tauri::Window<R>,
    state: &BackendState,
    f: impl FnOnce(&dyn super::Backend) -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    let r = run(state, f).await;
    if r.is_ok() {
        status_changed(app, window.label());
    }
    r
}

/// The stream's events go to every window as [`TELEMETRY_EVENT`]; the caller holds the stream.
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    holds: tauri::State<'_, ScreenHolds>,
    req: ChannelRef,
) -> CmdResult<TelemetryStatus> {
    let holds = holds.inner().clone();
    let label = window.label().to_owned();
    let to = app.clone();
    changing(&app, &window, &state, move |b| {
        let sink: Sink = std::sync::Arc::new(move |ev: TelemetryEvent| {
            let _ = to.emit(TELEMETRY_EVENT, ev);
        });
        start_for(b, &holds, &label, req, sink)
    })
    .await
}

/// The explicit stop (Stop, Back to live, the cockpit's Start): for every window.
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_stop<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, |b| b.telemetry_stop()).await
}

/// The caller's view closed: it lets go of the stream ([`release_for`]).
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_release<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    holds: tauri::State<'_, ScreenHolds>,
) -> CmdResult<TelemetryStatus> {
    let holds = holds.inner().clone();
    let label = window.label().to_owned();
    changing(&app, &window, &state, move |b| {
        release_for(b, &holds, &label)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_configure<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryConfigureRequest,
) -> CmdResult<TelemetryConfigureResult> {
    changing(&app, &window, &state, move |b| b.telemetry_configure(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_record<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryRecordRequest,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, move |b| b.telemetry_record(req)).await
}

/// A typed passphrase changes the status every window shows (`discovery.typed`).
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_passphrase<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryPassphraseRequest,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, move |b| b.telemetry_passphrase(req)).await
}

/// "Remember passphrase on this PC" changes the status every window shows.
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_passphrase_remember<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryPassphraseRememberRequest,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, move |b| {
        b.telemetry_passphrase_remember(req)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_passphrase_forget<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, move |b| {
        b.telemetry_passphrase_forget()
    })
    .await
}

/// The answer to the port notice: saved, and the stream follows it at once.
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_port_choice<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryPortChoiceRequest,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, move |b| b.telemetry_port_choice(req)).await
}

/// A replay's events go to every window as [`TELEMETRY_EVENT`], like a stream's; the caller
/// holds it.
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_replay_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    holds: tauri::State<'_, ScreenHolds>,
    req: TelemetryRecordingRef,
) -> CmdResult<TelemetryStatus> {
    let holds = holds.inner().clone();
    let label = window.label().to_owned();
    let to = app.clone();
    changing(&app, &window, &state, move |b| {
        let sink: Sink = std::sync::Arc::new(move |ev: TelemetryEvent| {
            let _ = to.emit(TELEMETRY_EVENT, ev);
        });
        replay_for(b, &holds, &label, req, sink)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_replay_control<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: TelemetryReplayControl,
) -> CmdResult<TelemetryStatus> {
    changing(&app, &window, &state, move |b| {
        b.telemetry_replay_control(req)
    })
    .await
}

/// Open a telemetry display window, or bring it to the front (`crate::display`). Async:
/// a window built from a sync command deadlocks on Windows. `focus` false (left out: true):
/// opened without taking the focus, for the open when the game starts. `slot` (left out: 1):
/// which display. `place` (left out: false): an open one is moved to where `req` says, by
/// opening it again there (a display set).
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_display_open<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    req: crate::display::DisplayOpenRequest,
    focus: Option<bool>,
    slot: Option<crate::display::Slot>,
    place: Option<bool>,
) -> CmdResult<crate::display::DisplayStatus> {
    let (slot, focus) = (slot.unwrap_or_default(), focus.unwrap_or(true));
    let failed = |e: String| {
        AppError::new(
            ErrorCode::Internal,
            format!("The telemetry display did not open: {e}"),
        )
    };
    if place.unwrap_or(false) {
        // It may wait for an earlier reopen: off the async threads.
        return tauri::async_runtime::spawn_blocking(move || {
            crate::display::place(&app, slot, &req, focus)
        })
        .await
        .map_err(|e| failed(e.to_string()))?
        .map_err(|e| failed(e.to_string()));
    }
    crate::display::open(&app, slot, &req, focus).map_err(|e| failed(e.to_string()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_display_close<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    slot: Option<crate::display::Slot>,
) -> CmdResult<crate::display::DisplayStatus> {
    Ok(crate::display::close(&app, slot.unwrap_or_default()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_display_status<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    slot: Option<crate::display::Slot>,
) -> CmdResult<crate::display::DisplayStatus> {
    Ok(crate::display::status(&app, slot.unwrap_or_default()))
}

/// The open displays with the monitor each is on (`crate::display::windows`), for the main
/// window's list and "Save what is open now".
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_display_windows<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> CmdResult<Vec<crate::display::DisplayWindow>> {
    Ok(crate::display::windows(&app))
}

/// Windowed, borderless or fullscreen, for the open display `slot` (its bar, or Settings in the
/// main window); closed, nothing (`crate::display::set_mode`). A display switches only itself.
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_display_mode<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    req: crate::display::DisplayModeRequest,
    slot: Option<crate::display::Slot>,
) -> CmdResult<crate::display::DisplayStatus> {
    let own = crate::display::slot_of(window.label());
    let slot = slot.or(own).unwrap_or_default();
    if own.is_some_and(|o| o != slot) {
        return Err(AppError::new(
            ErrorCode::Invalid,
            "A display window changes only its own mode.",
        ));
    }
    Ok(crate::display::set_mode(&app, slot, req.mode, &req.saved))
}

/// The monitors there are now, for the display window's monitor choice (Cockpits > Display
/// settings); `can_place` false under Wayland (`crate::display::monitors_now`).
#[tauri::command(rename_all = "snake_case")]
pub async fn telemetry_display_monitors<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> CmdResult<crate::display::DisplayMonitors> {
    Ok(crate::display::monitors_now(&app))
}

/// Command names, in handler order (the TS client's `TELEMETRY_COMMANDS` matches).
pub const TELEMETRY_COMMAND_NAMES: &[&str] = &[
    "telemetry_status",
    "telemetry_configure",
    "telemetry_start",
    "telemetry_stop",
    "telemetry_actions",
    "telemetry_trigger",
    "telemetry_history",
    "telemetry_record",
    "telemetry_passphrase",
    "telemetry_passphrase_remember",
    "telemetry_passphrase_forget",
    "telemetry_port_choice",
    "telemetry_recordings",
    "telemetry_recording_delete",
    "telemetry_replay_start",
    "telemetry_replay_control",
    "telemetry_alerts",
    "telemetry_alerts_configure",
    "telemetry_alerts_mute",
    "telemetry_alert_test",
    "telemetry_sounds",
    "telemetry_sound_import",
    "telemetry_sound_rename",
    "telemetry_sound_delete",
    "telemetry_sound_data",
    "telemetry_log_watches",
    "telemetry_log_watch_save",
    "telemetry_log_watch_remove",
    "telemetry_log_watch_test",
    "telemetry_gamelog",
    "telemetry_people_clear",
    "telemetry_sessions",
    "telemetry_sessions_clear",
    "telemetry_usage",
    "telemetry_missions",
    "telemetry_mission_history",
    "telemetry_mission_history_clear",
    "telemetry_mission_cooldowns",
    "telemetry_control_states",
    "telemetry_signals",
    "telemetry_bridge_status",
    "telemetry_bridge_configure",
    "telemetry_bridge_triggers",
    "telemetry_release",
    "telemetry_display_open",
    "telemetry_display_close",
    "telemetry_display_status",
    "telemetry_display_windows",
    "telemetry_display_mode",
    "telemetry_display_monitors",
];
