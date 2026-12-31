//! Settings -> Advanced -> Experimental -> "Live telemetry" (docs/user-guide.md#live-telemetry): the app's
//! side of `starorg-telemetry`, shared by both backends.
//!
//! Star Citizen 5.0 can host a local gRPC service on `127.0.0.1:<port>`. When the user has
//! turned the feature on and opens the Live telemetry screen, a stream runs on Tauri's Tokio
//! runtime ([`starorg_telemetry::live::run`]: reconnect with backoff, frames throttled to
//! [`starorg_telemetry::frames::UI_HZ`]) and every status change and frame goes to a
//! [`Sink`] (the commands turn it into a [`crate::contract::telemetry::TELEMETRY_EVENT`]).
//! One stream at a time; it stops on `telemetry_stop`, when the feature is switched off and
//! when the app exits (`crate::run`).
//!
//! The mock backend runs the same host on the synthetic generator ([`starorg_telemetry::mock`])
//! instead of a game, so the screen works without one. Nothing here talks to anything but
//! loopback ([`starorg_telemetry::client::LoopbackAddr`]).
//!
//! Pressing a game input goes through a [`TriggerGate`]: off unless the user's
//! "Allow game actions" switch is on, only actions the game lists as triggerable, a
//! confirmation for the dangerous ones, one press in flight per action and a 1 s debounce
//! per action counted from the game's answer. The Live telemetry screen and the telemetry
//! bridge's `POST /api/trigger` share the one gate.
//!
//! Around the stream (sc-telemetry `server.py` `history`, `--record`, `--replay`):
//! - every frame handed to the UI also goes into a 10-minute [`History`] (one sample a second)
//!   for the graphs; it is kept across a stop and start of the same channel and cleared for
//!   another channel, a replay or a seek;
//! - with "Record sessions" on ([`TelemetryHost::set_record`]) the frames of a live stream go
//!   to a [`Recorder`] in the recordings folder, a new file per stream, opened at its first
//!   frame. The mock backend has no folder: its recordings are a list in memory;
//! - a replay plays a recording through the same [`Sink`] on a thread of its own, at the
//!   recorded pace times its speed, with pause and seek ([`TelemetryHost::replay_control`]).
//!
//! Alerts ([`starorg_telemetry::alerts`]) are evaluated on the stream's frames only while a
//! stream runs and the user's own Notifications choice is not Off (it is Off by default and
//! independent of Metrics and actions). They ride on the frame event that fired them and are
//! kept in a short list ([`RECENT_MAX`]) for the screen's Alerts panel. The host strips the
//! tone and the speech text unless the user chose sound (and speech), so the webview plays
//! only what was asked for. A replay never fires alerts: they are of the live game only.
//!
//! With "Read Game.log events" on, the same stream session also follows the channel's
//! `Game.log` ([`starorg_telemetry::gamelog`]) on a thread of its own: polled every 500 ms,
//! only new bytes read, the view sent at most twice a second and only when it changed. With
//! "People" on as well, the handles Game.log names are kept in memory for the People panel;
//! they are never logged, and [`TelemetryHost::gamelog_handles`] feeds the diagnostics
//! redaction. The mock backend feeds synthetic lines instead of a file. With "Missions" on
//! as well ([`starorg_telemetry::gamelog::missions`]), a second fold over the same lines
//! follows the contracts accepted and finished; `telemetry_missions` reads it (nothing is sent
//! with the event, nothing reaches the relay; the bridge's `/api/missions` serves only its
//! server health). The runs that end go into the
//! mission run history ([`starorg_telemetry::gamelog::missions::store`], a capped file in the
//! data folder; `telemetry_mission_history` lists it, `telemetry_mission_history_clear` empties
//! it for good, and the fold honours that Clear too), and the channel's `logbackups/` are read
//! into it once each ([`starorg_telemetry::gamelog::missions::backfill`], one chunk per poll,
//! 128 MiB of a file at most). Each frame of a stream (never a replay)
//! hands its wallet balance to the fold for the session's wallet changes and payouts
//! ([`starorg_telemetry::gamelog::missions::wallet`], memory only); the balance goes no
//! further. Every [`READY_EVERY`] the reader also works out the farm
//! ([`starorg_telemetry::gamelog::missions::farm`]) and, through its `ReadyTracker`, fires the
//! `contract_ready` alert once per stage of a farmed contract's cooldown (named by game data's
//! title or the contract's debug name, never the toast's title); the cooldown timers and the
//! titles it uses are the ones the backend last handed over ([`TelemetryHost::set_farm_inputs`]).
//!
//! The telemetry relay (crate::relay) gets its input through a [`RelayTap`]: the link state,
//! the raw frames and the Game.log values of a live stream of the game only. The mock
//! generator, its synthetic Game.log and a replay never reach the tap.

use crate::contract::telemetry::{
    TelemetryActions, TelemetryAlertRule, TelemetryAlerts, TelemetryEvent, TelemetryEventSoundKind,
    TelemetryRecording, TelemetryRefusal, TelemetryReplayState, TelemetrySchemaInfo,
    TelemetryTriggerResult,
};
use crate::contract::types::ChannelRef;
use crate::telemetry_dial::{Conn, DialState, DialView, GameDialer, PortPrefs};
use crate::telemetry_hub::{self, BridgeHub};
use starorg_core::telemetry::sounds::InstalledPacks;
use starorg_core::telemetry::watches::LogWatch;
use starorg_telemetry::alerts::EventInput;
use starorg_telemetry::alerts::{
    self, Alert, AlertEngine, AlertSettings, Notifications, SoundSettings, Trigger,
};
#[cfg(test)]
use starorg_telemetry::client::LoopbackAddr;
use starorg_telemetry::client::TelemetryClient;
use starorg_telemetry::context::{ContextTracker, FrameEvents};
use starorg_telemetry::frames::{Frame, Snapshot, UI_INTERVAL};
use starorg_telemetry::gamelog::missions::backfill::{self as mission_backfill, MissionBackfill};
use starorg_telemetry::gamelog::missions::cooldowns::{self, CooldownTable, MissionCooldowns};
use starorg_telemetry::gamelog::missions::details::MissionsIndex;
use starorg_telemetry::gamelog::missions::farm::{self, ReadyStage, ReadyTracker};
use starorg_telemetry::gamelog::missions::places::PlaceIndex;
use starorg_telemetry::gamelog::missions::store::{self as mission_store, RunStore};
use starorg_telemetry::gamelog::missions::{MissionRun, MissionsView, SharedMissions};
use starorg_telemetry::gamelog::stints::{self, Backfill, Step, Stint, Store};
use starorg_telemetry::gamelog::usage::{self, Store as UsageStore};
use starorg_telemetry::gamelog::{self, GameLog, GameLogView};
use starorg_telemetry::guns::{self, GunNames};
use starorg_telemetry::history::{History, HistoryView};
use starorg_telemetry::live::{self, LinkStatus, LiveEvent, LiveOptions};
use starorg_telemetry::mock::{self, MockGame};
use starorg_telemetry::publish::LogSignals;
use starorg_telemetry::qtfloor::{QtFloors, QtHold};
use starorg_telemetry::record::{self, Caps, Recorder, Stopped};
use starorg_telemetry::replay::{self, FileReplay, ReplaySource, SyntheticReplay};
use starorg_telemetry::schema::{Schema, SchemaOrigin};
use starorg_telemetry::shields::{Recharge, ShieldTable};
use starorg_telemetry::trigger::{DANGEROUS, TriggerGate, TriggerableAction};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Most alerts kept for the Alerts panel (newest first).
pub const RECENT_MAX: usize = 50;

/// Where the events of a stream go (the command emits them to the window).
pub type Sink = Arc<dyn Fn(TelemetryEvent) + Send + Sync>;

/// What a live stream of the game hands to the telemetry relay (crate::relay). Never from the
/// mock generator, its synthetic Game.log or a replay.
#[derive(Clone)]
pub enum RelayFeed {
    /// The game's service is connected (`true`) or not any more (`false`).
    Link(bool),
    /// The stream ended (stopped, or replaced by another stream or a replay).
    Ended,
    /// A live frame's raw JSON (unfiltered; the relay's allowlist runs before sending).
    Frame(Arc<serde_json::Value>),
    /// The Game.log values the relay's filter reads: `(signals, session)`.
    GameLog(serde_json::Value, serde_json::Value),
    /// Game.log says the player just spawned or respawned (nothing of the line).
    Spawned,
}

/// Where [`RelayFeed`]s go, each with the number of the stream session it belongs to
/// (`Running::session`, rising): [`RelayFeed::Ended`] of session `n` ends every session up to
/// `n`, and the relay drops anything of such a session that arrives after it (a stream thread
/// preempted between its session check and its feed).
pub type RelayTap = Arc<dyn Fn(u64, RelayFeed) + Send + Sync>;

/// Hand an event to the window's sink (while one is attached) and to the LAN view's tap
/// (crate::lan; while one is set). The one way an event leaves the host for a screen.
fn deliver_event(lan: &Mutex<Option<crate::lan::LanTap>>, sink: Option<&Sink>, e: TelemetryEvent) {
    let tap = lock(lan).clone();
    if let Some(tap) = tap {
        tap.offer(&e);
    }
    if let Some(sink) = sink {
        sink(e);
    }
}

/// Whether an event would reach anyone but a window: a LAN view device has a stream open
/// (never while LAN view is off or not in the build: its host does not listen).
fn lan_on(lan: &Mutex<Option<crate::lan::LanTap>>) -> bool {
    lock(lan).as_ref().is_some_and(crate::lan::LanTap::wants)
}

/// What the stream reads from.
#[derive(Clone)]
enum Source {
    Game {
        schema: Arc<Schema>,
        /// The address and passphrase the live loop last connected with (`None` until then):
        /// they can change while the stream runs (`crate::telemetry_dial`).
        conn: Conn,
    },
    /// The synthetic generator; trigger presses flip its state.
    Mock {
        schema: Arc<Schema>,
        game: Arc<Mutex<MockGame>>,
    },
}

impl Source {
    fn schema(&self) -> &Arc<Schema> {
        match self {
            Source::Game { schema, .. } | Source::Mock { schema, .. } => schema,
        }
    }
}

enum Task {
    Live(tauri::async_runtime::JoinHandle<()>),
    /// The mock stream or a replay: a thread that ends when the flag is set.
    Thread(Arc<AtomicBool>),
}

impl Task {
    fn stop(self) {
        match self {
            Task::Live(h) => h.abort(),
            Task::Thread(stop) => stop.store(true, Ordering::Relaxed),
        }
    }
}

/// A replay's controls, shared by the player thread and the commands.
#[derive(Debug, Clone)]
struct ReplayCtl {
    name: String,
    start_ms: u64,
    duration_ms: u64,
    position_ms: u64,
    playing: bool,
    speed: f64,
    ended: bool,
    /// A seek asked for, taken by the player.
    seek: Option<u64>,
}

impl ReplayCtl {
    fn state(&self) -> TelemetryReplayState {
        TelemetryReplayState {
            name: self.name.clone(),
            start_ms: self.start_ms,
            position_ms: self.position_ms,
            duration_ms: self.duration_ms,
            playing: self.playing,
            speed: self.speed,
            ended: self.ended,
        }
    }
}

/// Where the Game.log reader reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameLogSource {
    /// The channel folder: its `Game.log`, in the on-disk spelling.
    Channel(PathBuf),
    /// Synthetic lines (`starorg_telemetry::gamelog::mock`), no file.
    Mock,
}

/// Makes the reader's tap ([`TelemetryHost::set_log_tap`]).
#[cfg(feature = "sandbox")]
pub type MakeLogTap = Arc<dyn Fn() -> Box<dyn gamelog::LineTap> + Send + Sync>;

/// The tap that is wanted now, for this reader and the next.
#[cfg(feature = "sandbox")]
#[derive(Default)]
struct LogTapCell {
    make: Mutex<Option<MakeLogTap>>,
    changes: std::sync::atomic::AtomicU64,
}

/// What the reader thread and the commands share.
struct GameLogShared {
    log: GameLog,
    #[cfg(feature = "sandbox")]
    tap: Arc<LogTapCell>,
    /// [`LogTapCell::changes`] when the log's tap was last set.
    #[cfg(feature = "sandbox")]
    tap_seen: u64,
    source: &'static str,
    found: bool,
    /// A long log is still being read in: what it says is the past.
    behind: bool,
    rotations: u32,
    /// Backups still to read into the join history.
    backfill_pending: u32,
    /// Backups still to read into the mission run history ("Missions").
    missions_backfill_pending: u32,
}

impl GameLogShared {
    /// Sets or removes the tap when another one is wanted since the last read.
    #[cfg(feature = "sandbox")]
    fn sync_tap(&mut self) {
        let (changes, make) = {
            let make = lock(&self.tap.make);
            (self.tap.changes.load(Ordering::Acquire), make.clone())
        };
        if self.tap_seen != changes {
            self.tap_seen = changes;
            // Not under the cell's lock: the maker takes locks of its own.
            self.log.set_tap(make.map(|make| make()));
        }
    }

    fn view(&self, sessions_rev: u64, usage_rev: u64) -> GameLogView {
        let mut v = self.log.view(self.source, self.found, self.rotations);
        v.sessions_rev = sessions_rev;
        v.usage_rev = usage_rev;
        v
    }
}

struct GameLogTask {
    source: GameLogSource,
    people: bool,
    /// "Shard history": ended stints go to the file, `logbackups/` is read in.
    sessions: bool,
    /// "Missions": the missions fold, the reader's line hook (memory only).
    missions: Option<SharedMissions>,
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<GameLogShared>>,
}

impl GameLogTask {
    fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The view goes to the window at most this often.
const GAMELOG_EMIT: Duration = Duration::from_millis(500);
/// A mock line this often.
const GAMELOG_MOCK_EVERY: Duration = Duration::from_secs(4);
/// The wait between two reads while a long Game.log is caught up.
const GAMELOG_CATCH_UP: Duration = Duration::from_millis(200);
/// The farm is worked out for the ready alert this often (package B).
pub const READY_EVERY: Duration = Duration::from_secs(2);

/// What the farm needs from the backend ([`TelemetryHost::set_farm_inputs`]): the cooldown
/// timers (packaged, game data, the user's) and game data's titles. Before the first hand-over
/// the packaged timers alone, and no titles.
#[derive(Default)]
struct FarmInputs {
    table: Option<CooldownTable>,
    index: Option<Arc<MissionsIndex>>,
    /// Moves when the timers change (the ready alert stores again then).
    generation: u64,
}

/// The cooldowns and the farm at `now` (wall ms) from the run history `history`, the fold's
/// view `v` (its newest runs, its open contracts, place and visit) and its measured
/// `payouts`: one run per key, the later end winning; titles from game data when `index` is
/// given. Nothing is stored.
pub fn mission_cooldowns_of(
    history: Vec<MissionRun>,
    v: &MissionsView,
    payouts: &std::collections::BTreeMap<String, i64>,
    table: &CooldownTable,
    index: Option<&MissionsIndex>,
    now: i64,
) -> MissionCooldowns {
    let mut runs: std::collections::HashMap<String, MissionRun> = std::collections::HashMap::new();
    for r in history.into_iter().chain(v.recent.iter().cloned()) {
        match runs.get(&r.key) {
            Some(have) if have.ended_ms >= r.ended_ms => {}
            _ => {
                runs.insert(r.key.clone(), r);
            }
        }
    }
    let mut runs: Vec<MissionRun> = runs.into_values().collect();
    if let Some(ix) = index {
        ix.fill_titles(&mut runs);
    }
    let mut c = cooldowns::view(&runs, &v.active, table, now);
    c.farm = farm::farm(
        &runs,
        &v.active,
        &c.items,
        payouts,
        v.place,
        v.session.visit_touched,
        now,
    );
    c
}

/// The `contract_ready` event of one report: `detail` is game data's title of the contract,
/// else its debug name (never the toast's title, which can name a player: recent alerts are
/// served on the local bridge); `text` says how sure it is.
pub fn ready_event(r: &farm::ReadyReport, index: Option<&MissionsIndex>) -> EventInput {
    let detail = index
        .and_then(|ix| ix.title_for(&r.contract))
        .unwrap_or_else(|| r.contract.clone());
    let (stage, text) = match r.stage {
        ReadyStage::Up => ("up", "is back"),
        ReadyStage::Maybe => ("maybe", "may be back (estimate)"),
    };
    let mut fields = serde_json::Map::new();
    fields.insert("detail".into(), detail.into());
    fields.insert("stage".into(), stage.into());
    fields.insert("text".into(), text.into());
    EventInput {
        kind: "contract_ready".into(),
        t_s: None,
        fields,
    }
}

struct Running {
    /// Bumped at every start and stop; events of an older stream are dropped.
    session: u64,
    target: Option<ChannelRef>,
    link: LinkStatus,
    source: Option<Source>,
    task: Option<Task>,
    gate: TriggerGate,
    /// Why the last list request failed, if it did.
    actions_error: Option<String>,
    /// The replay playing instead of a stream.
    replay: Option<Arc<Mutex<ReplayCtl>>>,
    /// What the history holds (`live <install>/<CHANNEL>` or `replay <name>`).
    history_of: Option<String>,
    alerts: AlertHub,
    /// Where the stream's events go (the Game.log reader sends there too); `None` while no
    /// screen is attached (a stream run for the bridge alone, [`TelemetryHost::detach`]).
    sink: Option<Sink>,
    gamelog: Option<GameLogTask>,
    context: LiveContext,
    /// The channel a background consumer (telemetry bridge, stream overlay, a held LAN view
    /// device) wants streamed with the screen closed ([`TelemetryHost::set_background`]);
    /// `None`: no stream without the screen.
    background: Option<ChannelRef>,
    /// The channel a window streamed last: what a background consumer wants once that stream is
    /// gone ([`background_target`]). Memory only.
    last_seen: Option<ChannelRef>,
    /// The app is quitting: nothing starts or stays for the bridge any more.
    closed: bool,
    /// What the running game stream's dialer shows (`None`: no game stream).
    dial_view: Option<Arc<Mutex<DialView>>>,
    /// The running game stream's redial signal (`None`: no game stream).
    redial: Option<Arc<starorg_telemetry::live::Notify>>,
}

/// The live stream's game context ([`starorg_telemetry::context`]) and the frames' own game
/// events (which also go through the event rules).
#[derive(Default)]
struct LiveContext {
    tracker: ContextTracker,
    events: FrameEvents,
    /// When the stream's latest frame came (`None` before its first).
    last_frame: Option<Instant>,
}

/// How often a live stream is checked for going stale (no frame of its own says so).
const STALE_CHECK: Duration = Duration::from_millis(500);

/// The alert engine of the running stream and how alerts are delivered.
struct AlertHub {
    engine: AlertEngine,
    /// The rules about a relay's teammates, apart from `engine`: every reader of its rules (the
    /// signals, the bridge) knows nothing of them.
    team: AlertEngine,
    notifications: Notifications,
    /// The user's sound choices (each alert's [`Alert::plan`]).
    sounds: SoundSettings,
    /// Installed content packs with sounds on (a pack sound or voice they name plays).
    packs: InstalledPacks,
    /// When each Game.log event kind last sounded (engine clock, s): one a second at most.
    event_sounded: HashMap<String, f64>,
    /// Newest first, at most [`RECENT_MAX`].
    recent: VecDeque<Alert>,
    /// The engine's clock.
    epoch: Instant,
}

impl Default for AlertHub {
    fn default() -> Self {
        Self {
            engine: AlertEngine::default(),
            team: AlertEngine::new(alerts::team_rules()),
            notifications: Notifications::Off,
            sounds: SoundSettings::default(),
            packs: InstalledPacks::default(),
            event_sounded: HashMap::new(),
            recent: VecDeque::new(),
            epoch: Instant::now(),
        }
    }
}

/// What the rule's sound choice says ([`SoundSettings::plan_rule`]; the rules file's tone,
/// `a.sound`, says whether its severity's default applies), resolved whenever Notifications is
/// not Off: a paired device with its own sound on plays it. This PC plays only with "In app +
/// sound" ([`Alert::pc_sound`]); `sound` and `speech` mirror the plan then, for the bridge.
fn deliver(
    mut a: Alert,
    notifications: Notifications,
    sounds: &SoundSettings,
    packs: &InstalledPacks,
) -> Alert {
    let rule_plan = |s: &SoundSettings| {
        s.plan_rule_in(
            packs,
            &a.rule,
            severity_name(a.severity),
            a.sound.is_some(),
            a.speech.as_deref(),
            &a.text,
        )
    };
    let pc_sound = notifications == Notifications::InAppSound;
    let (plan, stream_plan) = if notifications == Notifications::Off {
        (None, None)
    } else if a.sound_only {
        // The stream overlay has no card for an event, so no sound either.
        let kind = a.rule.strip_prefix("event:").unwrap_or(&a.rule);
        (sounds.plan_event_in(packs, kind, &a.text), None)
    } else {
        let stream = pc_sound.then(|| rule_plan(&sounds.for_stream())).flatten();
        (rule_plan(sounds), stream)
    };
    a.stream_plan = stream_plan;
    let heard = plan.as_ref().filter(|_| pc_sound);
    a.sound = heard.and_then(|p| p.tone.clone());
    a.speech = heard.and_then(|p| p.speech.clone());
    a.pc_sound = pc_sound;
    a.plan = plan;
    if a.local_only {
        a.stream_plan = None;
    }
    a
}

/// A severity's name as the rules file writes it.
fn severity_name(s: alerts::Severity) -> &'static str {
    match s {
        alerts::Severity::Info => "info",
        alerts::Severity::Warn => "warn",
        alerts::Severity::Critical => "critical",
    }
}

/// The plain name of a Game.log event kind with a sound of its own
/// ([`alerts::EVENT_SOUND_KINDS`]): the Sounds settings row, and what a test or an event
/// without a line speaks.
pub fn event_label(kind: &str) -> String {
    match kind {
        "log_started" => "Game started",
        "session_leave" => "Back at the main menu",
        "session_system" => "Loading screen closed",
        "session_disconnect" => "Disconnected",
        "nearby_ship" => "Ships nearby",
        "qt_route" => "Quantum route set",
        "vehicle_released" => "Left the pilot seat",
        "vehicle_destroyed" => "Vehicle destroyed nearby",
        "spawned" => "Spawned",
        "respawned" => "Respawned",
        other => {
            if let Some(n) = other.strip_prefix("watch") {
                return format!("Game log watch {n}");
            }
            gamelog::marks::Mark::ALL
                .into_iter()
                .find(|m| m.key() == other)
                .map_or(other, |m| m.words())
        }
    }
    .to_string()
}

/// Whether a [`starorg_telemetry::publish::LogFired`] event has no Game.log event kind that
/// already went through the event rules under the same name.
fn own_event(event: &str) -> bool {
    !matches!(
        event,
        "spawned"
            | "respawned"
            | "ship_destroyed"
            | "ship_lost"
            | "quantum_routed"
            | "quantum_arrived"
            | "armistice_left"
            | "refinery_done"
            | "session_joined"
            | "session_left"
            | "disconnected"
    )
}

/// Least seconds between two sounds of one Game.log event kind (a burst plays once).
const EVENT_SOUND_GAP_S: f64 = 1.0;

/// A test alert of `rule` with the user's settings, shaped as a real one would be. Refused
/// while notifications are off.
pub fn alert_test(
    a: &AlertSettings,
    rule: &str,
) -> Result<Alert, (crate::contract::types::ErrorCode, String)> {
    alert_test_with(a, &InstalledPacks::default(), rule)
}

/// [`alert_test`] with the installed content packs (Test plays exactly what the alert would).
pub fn alert_test_with(
    a: &AlertSettings,
    packs: &InstalledPacks,
    rule: &str,
) -> Result<Alert, (crate::contract::types::ErrorCode, String)> {
    use crate::contract::types::ErrorCode;
    // A timer's alert: behind its own switch, not Notifications.
    if let Some(d) = starorg_core::timers::alert_def(rule) {
        let text = format!("TEST: {}", d.label);
        let t = crate::contract::timers::alert(rule, text, now_ms() as i64, true, &a.sounds, packs);
        return t.ok_or_else(|| (ErrorCode::NotFound, format!("No alert {rule}")));
    }
    if a.notifications == Notifications::Off {
        return Err((
            ErrorCode::Invalid,
            "Turn on Notifications under Settings > Add-ons > Live telemetry > Alerts and sounds first."
                .into(),
        ));
    }
    if let Some(kind) = rule.strip_prefix("event:") {
        if !alerts::EVENT_SOUND_KINDS.contains(&kind) {
            return Err((ErrorCode::NotFound, format!("No Game.log event {kind}")));
        }
        let t = alerts::event_sound(kind, &event_label(kind), now_ms(), true);
        return Ok(deliver(t, a.notifications, &a.sounds, packs));
    }
    let (rules, _) = alerts::apply_overrides(&all_rules(), &a.overrides);
    let mut t = AlertEngine::new(rules)
        .test_alert(rule, now_ms())
        .ok_or_else(|| (ErrorCode::NotFound, format!("No alert rule {rule}")))?;
    t.local_only = alerts::is_team_rule(rule);
    Ok(deliver(t, a.notifications, &a.sounds, packs))
}

/// Every rule the user can set: the defaults, then the ones about a relay's teammates.
fn all_rules() -> Vec<alerts::Rule> {
    let mut r = alerts::defaults();
    r.extend(alerts::team_rules());
    r
}

/// What the rules found in one frame or event.
#[derive(Default)]
struct Fired {
    /// Every alert that fired, whatever Notifications says: only for the pulses of the user's own
    /// screens ([`crate::signal_feed::SignalFeed::screens`]).
    seen: Vec<Alert>,
    /// What the user is told and every other reader gets (window, bridge, stream overlay, LAN,
    /// plugins, lights): nothing while Notifications is Off.
    told: Vec<Alert>,
}

impl Fired {
    fn extend(&mut self, more: Fired) {
        self.seen.extend(more.seen);
        self.told.extend(more.told);
    }
}

impl AlertHub {
    /// The alerts of one frame. The rules are read with Notifications Off too: the user's own
    /// screens show what holds.
    fn frame(&mut self, f: &Frame) -> Fired {
        let now = self.epoch.elapsed().as_secs_f64();
        self.frame_at(f, now)
    }

    fn frame_at(&mut self, f: &Frame, now: f64) -> Fired {
        self.engine
            .set_qt_floor(f.qt_floor.as_ref().map(|q| (q.floor_m, q.id.as_str())));
        let seen = self.engine.evaluate(&f.raw, now, f.received_ms);
        self.tell(seen)
    }

    /// The alerts of one Game.log or game event at `now` (Unix seconds).
    fn event(&mut self, ev: &EventInput, now: f64, at_ms: u64) -> Fired {
        let seen = self.engine.evaluate_event(ev, now, at_ms);
        let mut fired = self.tell(seen);
        fired.told.extend(self.event_sound(ev, now, at_ms));
        fired
    }

    /// The alerts of a change of a relay's teammates (`team_down`, `team_dead`, `team_help`), for
    /// this PC's windows only ([`Alert::local_only`]).
    fn team(&mut self, kind: &'static str, now: f64, at_ms: u64) -> Vec<Alert> {
        let mut seen = self
            .team
            .evaluate_event(&EventInput::team(kind), now, at_ms);
        for a in &mut seen {
            a.local_only = true;
        }
        self.tell(seen).told
    }

    /// What of `seen` the user is told, kept in the recent list: all of it with Notifications on,
    /// nothing while it is Off.
    fn tell(&mut self, seen: Vec<Alert>) -> Fired {
        if self.notifications == Notifications::Off {
            return Fired {
                seen,
                told: Vec::new(),
            };
        }
        let told: Vec<Alert> = seen
            .iter()
            .cloned()
            .map(|a| deliver(a, self.notifications, &self.sounds, &self.packs))
            .collect();
        for a in &told {
            self.recent.push_front(a.clone());
        }
        self.recent.truncate(RECENT_MAX);
        Fired { seen, told }
    }

    /// The sound of a Game.log event of a kind no rule watches, when the user gave it one: not
    /// with Notifications Off (this PC plays it only with "In app + sound", a paired device by
    /// its own switch), under the event rules' own guard (an event older than
    /// [`alerts::EVENT_MAX_AGE_S`], of a log read from its start, plays nothing) made stricter:
    /// a line without a time plays nothing either (its age is unknown), one a second per kind.
    /// Never kept in the recent list.
    fn event_sound(&mut self, ev: &EventInput, now: f64, at_ms: u64) -> Option<Alert> {
        if self.notifications == Notifications::Off
            || !alerts::EVENT_SOUND_KINDS.contains(&ev.kind.as_str())
            || !self.sounds.events.contains_key(&ev.kind)
            || ev.t_s.is_none_or(|t| now - t > alerts::EVENT_MAX_AGE_S)
            || self
                .event_sounded
                .get(&ev.kind)
                .is_some_and(|t| (now - t).abs() < EVENT_SOUND_GAP_S)
        {
            return None;
        }
        let text = ev
            .fields
            .get("detail")
            .and_then(|v| v.as_str())
            .filter(|d| !d.trim().is_empty())
            .map_or_else(|| event_label(&ev.kind), str::to_string);
        let a = deliver(
            alerts::event_sound(&ev.kind, &text, at_ms, false),
            self.notifications,
            &self.sounds,
            &self.packs,
        );
        self.event_sounded.insert(ev.kind.clone(), now);
        a.plan.is_some().then_some(a)
    }
}

/// The context after `ev` of the live stream, and the alerts the frame's own game events fire.
/// Only `Connected` is live; a frame reads the game state it carries.
fn live_context(
    r: &mut Running,
    ev: &LiveEvent,
) -> (crate::contract::telemetry::TelemetryContext, Fired) {
    match ev {
        LiveEvent::Frame(f) => {
            let now = f.received_ms as f64 / 1000.0;
            r.context.last_frame = Some(Instant::now());
            let new = r.context.events.push(&f.raw, now);
            let c = &mut r.context;
            let view = c
                .tracker
                .update(Some(&f.raw), true, c.events.events(), now)
                .context;
            let mut alerts = Fired::default();
            for e in &new {
                alerts.extend(
                    r.alerts
                        .event(&EventInput::frame(&e.kind), now, f.received_ms),
                );
            }
            (view, alerts)
        }
        LiveEvent::Status(s) => {
            let live = matches!(s, LinkStatus::Connected);
            if !live {
                r.alerts.engine.clear_active();
            }
            let now = now_ms() as f64 / 1000.0;
            let c = &mut r.context;
            let view = c.tracker.update(None, live, c.events.events(), now).context;
            (view, Fired::default())
        }
    }
}

/// A live stream with no frame for over [`starorg_telemetry::controls::STALE_S`] (or not
/// connected): nothing holds any more (`active_now` empties) and the context tracker is
/// advanced to `now` (Unix s) without a frame, so it goes offline after its hold, as
/// sc-telemetry's `context_view()` / `evaluate_frame(stale=True)` do on every read. Returns
/// the context then, `None` while frames are fresh or with no live stream (a replay has none).
fn stale_context(
    r: &mut Running,
    now: f64,
) -> Option<crate::contract::telemetry::TelemetryContext> {
    if r.target.is_none() || r.replay.is_some() {
        return None;
    }
    let fresh = matches!(r.link, LinkStatus::Connected)
        && r.context
            .last_frame
            .is_some_and(|t| t.elapsed().as_secs_f64() <= starorg_telemetry::controls::STALE_S);
    if fresh {
        return None;
    }
    r.alerts.engine.clear_active();
    let c = &mut r.context;
    Some(
        c.tracker
            .update(None, false, c.events.events(), now)
            .context,
    )
}

impl Default for Running {
    fn default() -> Self {
        Self {
            session: 0,
            target: None,
            link: LinkStatus::Disabled,
            source: None,
            task: None,
            gate: TriggerGate::new(),
            actions_error: None,
            replay: None,
            history_of: None,
            alerts: AlertHub::default(),
            sink: None,
            gamelog: None,
            context: LiveContext::default(),
            background: None,
            last_seen: None,
            closed: false,
            dial_view: None,
            redial: None,
        }
    }
}

/// "Record sessions" and the recording being written.
struct RecSlot {
    on: bool,
    /// The recordings folder; `None` on the mock backend (recordings in memory only).
    dir: Option<PathBuf>,
    caps: Caps,
    /// The file being written and the stream it belongs to.
    current: Option<(u64, Recorder)>,
    /// A stream whose recording could not be opened (not tried again).
    failed: Option<u64>,
    /// Streams up to this one have ended: a late frame of theirs opens nothing.
    closed: u64,
    error: Option<String>,
    /// The mock's recordings, newest last, and the one growing (session, name).
    mock: Vec<TelemetryRecording>,
    mock_current: Option<(u64, String)>,
}

impl RecSlot {
    fn new(dir: Option<PathBuf>) -> Self {
        Self {
            on: false,
            dir,
            caps: Caps::default(),
            current: None,
            failed: None,
            closed: 0,
            error: None,
            mock: Vec::new(),
            mock_current: None,
        }
    }

    /// Streams up to `session` have ended: close their recording.
    fn close(&mut self, session: u64) {
        self.closed = self.closed.max(session);
        self.finish();
    }

    /// Close the file of the current recording (if any); its name.
    fn finish(&mut self) -> Option<String> {
        self.mock_current = None;
        let (_, r) = self.current.take()?;
        match r.finish() {
            Ok(n) => Some(n),
            Err(e) => {
                self.error = Some(format!("the recording could not be finished: {e}"));
                None
            }
        }
    }

    fn recording(&self) -> Option<String> {
        if let Some((_, r)) = &self.current {
            return Some(r.name().to_owned());
        }
        self.mock_current.as_ref().map(|(_, n)| n.clone())
    }
}

/// The latest frame kept for the control states.
#[derive(Clone)]
struct Kept {
    at: Instant,
    raw: serde_json::Value,
    /// The replay session it came from; `None`: a live stream.
    replay: Option<u64>,
    /// What it says of where the player is.
    seen: Whereabouts,
    /// The shard id `game.debug` gave, and when: with this frame, or carried over from
    /// the ones just before it ([`TelemetryHost::keep_latest`]).
    shard: Option<(Instant, String)>,
}

/// The server the player is on, for the player's own screens on this PC alone
/// ([`TelemetryHost::latest_server`]). Nothing may put it in anything served or sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerSeen {
    /// `USE1B · 020`.
    pub shard: Seen,
    /// `US East`.
    pub region: Seen,
    /// `US East · shard 020`.
    pub line: Seen,
    /// `USE1B`.
    pub code: Seen,
    /// `020`, as the game writes it.
    pub number: Seen,
    /// The whole id, as the game writes it.
    pub id: Seen,
    /// `LIVE`, `PTU`: the channel the game's stream is from.
    pub channel: Seen,
    /// Seconds on this shard.
    pub time: Seen,
    /// The login queue's own estimate, seconds.
    pub queue_eta: Seen,
}

impl ServerSeen {
    fn all(v: Seen) -> Self {
        Self {
            shard: v.clone(),
            region: v.clone(),
            line: v.clone(),
            code: v.clone(),
            number: v.clone(),
            id: v.clone(),
            channel: v.clone(),
            time: v.clone(),
            queue_eta: v,
        }
    }

    /// What the id alone says: no region, which waits for the log where only a frame names the id.
    fn name(&mut self, id: &str) -> Option<gamelog::session::ShownShard> {
        let of = |v: Option<String>| v.map_or(Seen::Nothing, Seen::Name);
        let s = gamelog::session::shown_shard(id);
        self.id = of(gamelog::session::shown_id(id).map(str::to_owned));
        self.shard = of(s.as_ref().map(|s| s.short.clone()));
        self.code = of(s.as_ref().map(|s| s.code.clone()));
        self.number = of(s.as_ref().and_then(|s| s.number.clone()));
        s
    }
}

/// One value of [`ServerSeen`], or why there is none.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Seen {
    /// On no server, or nothing says which.
    #[default]
    Nothing,
    /// "Read Game.log events" is off, and only that log would say it.
    NeedsLog,
    /// A recording plays: its server is not the one the player is on.
    Recording,
    Name(String),
    Secs(i64),
}

/// Where the player is and goes, from the latest frame, for this PC's own windows alone
/// ([`TelemetryHost::latest_whereabouts`]). Nothing here may put it in anything served or sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Whereabouts {
    /// The frame's place; `None` without one.
    pub place: Option<starorg_telemetry::frames::Place>,
    /// Game.log's line on it, only where the frame names no place.
    pub log_line: Option<String>,
    /// The quantum destination's name.
    pub destination: Option<String>,
    pub floor: Option<starorg_telemetry::qtfloor::QtFloor>,
    /// The streamed build's game data is read (`!Frame::qt_no_data`); `None` without a frame.
    pub data_read: Option<bool>,
}

impl Whereabouts {
    fn of(f: &Frame) -> Self {
        let ship = f.snapshot.ship.as_ref();
        Self {
            place: f.snapshot.place.clone(),
            log_line: None,
            destination: ship
                .and_then(|s| s.quantum.as_ref())
                .and_then(|q| q.destination.clone()),
            floor: f.qt_floor.clone(),
            data_read: Some(!f.qt_no_data),
        }
    }
}

/// A build's shields for [`TelemetryHost::set_shields`].
pub enum Shields {
    /// At hand.
    Ready(Arc<ShieldTable>),
    /// `read` gets them from the disk: called once, off the caller's thread, when a frame first
    /// has shield faces. `build` names the build, whose shields are kept for the next stream.
    Later {
        build: String,
        read: Box<dyn FnOnce() -> Option<ShieldTable> + Send>,
    },
}

/// What [`TelemetryHost::set_shields`] handed over, and what was read of it.
#[derive(Default)]
struct ShieldSlot {
    /// Counts the calls: a read that ends after the next one is not used.
    turn: u64,
    build: Option<String>,
    table: Option<Arc<ShieldTable>>,
    read: Option<Box<dyn FnOnce() -> Option<ShieldTable> + Send>>,
}

/// The running stream, if any, the trigger gate, the graphs' history and the recorder.
/// Cheap to clone (shared state).
#[derive(Clone)]
pub struct TelemetryHost {
    state: Arc<Mutex<Running>>,
    history: Arc<Mutex<History>>,
    rec: Arc<Mutex<RecSlot>>,
    /// The server and shard join history (a file in the data folder; memory on the mock).
    sessions: Arc<Mutex<Store>>,
    /// The long-term totals beside it (`usage.json`; same switch and Clear, package D).
    usage: Arc<Mutex<UsageStore>>,
    /// The user's Game.log watches, for this reader and the next ([`Self::set_log_watches`]).
    log_watches: Arc<Mutex<Vec<LogWatch>>>,
    /// The sandboxed plugins' tap on Game.log's lines ([`Self::set_log_tap`]).
    #[cfg(feature = "sandbox")]
    log_tap: Arc<LogTapCell>,
    /// The mission run history ("Missions"; a file in the data folder, memory on the mock).
    mission_runs: Arc<Mutex<RunStore>>,
    /// The latest frame (live or replay), when it came and the replay session it came from
    /// (`None`: live), for the control states.
    latest: Arc<Mutex<Option<Kept>>>,
    /// What [`Self::latest_whereabouts`] last said, and how often it changed.
    whereabouts: Arc<Mutex<(u64, Whereabouts)>>,
    /// The same for [`Self::latest_server`].
    server: Arc<Mutex<(u64, ServerSeen)>>,
    /// The telemetry relay's input (live game streams only).
    relay: Arc<Mutex<Option<RelayTap>>>,
    /// The telemetry bridge's latest state: every stream's frames and link changes, and the
    /// Game.log reader's view.
    hub: BridgeHub,
    /// The signal bus's publisher (2.x, P1): told what the hub is told. Nothing reads the bus
    /// yet.
    signals: Arc<crate::signal_feed::SignalFeed>,
    /// The telemetry bridge's loopback server (crate::bridge), serving `hub`.
    bridge: crate::bridge::BridgeHost,
    /// LAN view (crate::lan): its server, devices and sessions.
    lan: crate::lan::LanHost,
    /// LAN view's input: every event a window gets ([`deliver_event`]).
    lan_tap: Arc<Mutex<Option<crate::lan::LanTap>>>,
    /// The stream overlay (crate::overlay): its loopback server, reading `hub`.
    overlay: crate::overlay::OverlayHost,
    /// The game overlay (crate::game_overlay): its window's thread, once the app runs.
    game_overlay: crate::game_overlay::Host,
    /// The cooldown timers and titles the farm's ready alert uses ([`Self::set_farm_inputs`]).
    farm_inputs: Arc<Mutex<FarmInputs>>,
    /// The quantum floors of the streamed build's planets and moons ([`Self::set_qt_floors`]).
    qt_floors: Arc<Mutex<Option<Arc<QtFloors>>>>,
    /// The streamed build's names for ship guns ([`Self::set_gun_names`]).
    gun_names: Arc<Mutex<Option<Arc<GunNames>>>>,
    /// The streamed build's shields ([`Self::set_shields`]).
    shields: Arc<Mutex<ShieldSlot>>,
    /// The streamed build's place names, for the open contracts ([`Self::set_mission_places`]).
    mission_places: Arc<Mutex<Option<Arc<PlaceIndex>>>>,
    /// The last body's floor, held over frames that name none, for one session.
    qt_hold: Arc<Mutex<(u64, QtHold)>>,
    /// The typed passphrase and what worked per channel (memory only).
    dial: DialState,
    /// Held while `TelemetryBackend::telemetry_bridge_sync` runs a pass: two passes (a setting
    /// changed, LAN view's device stream opening or its release) never interleave, so the one
    /// that decides last also acts last. Never waited for: a sync that finds it held leaves
    /// [`Self::sync_pending`] set and returns at once (a slow start, such as reading the game
    /// data for a schema, never freezes the PC's Stop or Settings); the holder, after letting
    /// go of it, looks at [`Self::sync_pending`] again and runs another pass if it is set
    /// ([`Self::release_sync_gate`]).
    sync_gate: Arc<Mutex<()>>,
    /// A sync was asked for since the last pass began.
    sync_pending: Arc<AtomicBool>,
    /// Held while the stream is started for someone: a window's start or replay
    /// ([`Self::start_gate`], waited for), and the sync pass's look at the stream through its
    /// start and its let-go ([`Self::try_start_gate`], never waited for). So a window's start
    /// never lands between the pass's start and its let-go (it would lose its events), and the
    /// pass never starts or stops over a window that just started. Stop, Settings and every
    /// other sync never wait for it: a pass that finds it held leaves the sync asked for and
    /// returns, and the window's start, once it lets go, runs that sync
    /// (`contract::telemetry::start_for`). A window's start may wait for the pass's slow
    /// start (a schema read); it runs off the UI thread (`contract::run`).
    start_gate: Arc<Mutex<()>>,
    /// Tests: run once just before the sync gate is let go (the window in which a sync that
    /// finds the gate held must still be acted on).
    #[cfg(test)]
    sync_release_hook: Arc<Mutex<Option<SyncHook>>>,
    /// Tests: run once by the sync pass between its start of the background stream and its
    /// let-go ([`Self::background_started`]).
    #[cfg(test)]
    background_start_hook: Arc<Mutex<Option<SyncHook>>>,
}

/// Tests: see `TelemetryHost::sync_release_hook`.
#[cfg(test)]
type SyncHook = Box<dyn FnOnce() + Send>;

impl Default for TelemetryHost {
    /// No recordings folder: recordings stay in memory (the mock backend, tests).
    fn default() -> Self {
        Self::with_recordings(None)
    }
}

/// The mock's recordings: a frame of the synthetic stream written is about this big.
const MOCK_FRAME_BYTES: u64 = 1_800;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// One synthetic frame as the UI gets it.
pub fn mock_frame(schema: &Schema, seq: u64, t: f64, state: &mock::MockState) -> Frame {
    let raw = starorg_telemetry::json::to_json(&mock::frame(schema, t, state));
    Frame {
        seq,
        received_ms: now_ms(),
        snapshot: Snapshot::from_json(&raw),
        raw,
        qt_floor: None,
        qt_no_data: false,
        guns: Vec::new(),
    }
}

/// The schema in contract form.
pub fn schema_info(s: &Schema) -> TelemetrySchemaInfo {
    TelemetrySchemaInfo {
        key: s.key().to_owned(),
        origin: match s.origin() {
            SchemaOrigin::Cache => "cache",
            SchemaOrigin::Extracted => "extracted",
            SchemaOrigin::Synthetic => "synthetic",
        }
        .into(),
        files: s.file_names().len() as u32,
    }
}

/// The recordings list of `host` in contract form; `folder` is shown only.
pub fn recordings_view(
    host: &TelemetryHost,
    folder: String,
) -> crate::contract::telemetry::TelemetryRecordings {
    let caps = host.caps();
    crate::contract::telemetry::TelemetryRecordings {
        items: host.recordings(),
        folder,
        recording: host.recording(),
        replaying: host.replay_state().map(|r| r.name),
        max_files: caps.files as u32,
        max_total_bytes: caps.total_bytes,
        max_file_bytes: caps.file_bytes,
        record_hz: starorg_telemetry::record::RECORD_HZ,
    }
}

/// Overrides that match the defaults dropped, then checked against the rules: `Err` names
/// each override that does not fit.
pub fn alerts_normalize(a: &AlertSettings) -> Result<AlertSettings, String> {
    let defaults = all_rules();
    let mut out = a.clone();
    out.overrides.clear();
    let mut errors = Vec::new();
    for (id, o) in &a.overrides {
        let Some(d) = defaults.iter().find(|r| &r.id == id) else {
            errors.push(format!("{id}: no such alert rule"));
            continue;
        };
        if let Err(e) = alerts::apply_override(d, o) {
            errors.push(format!("{id}: {e}"));
            continue;
        }
        let (dv, dr) = threshold(&d.trigger);
        let mut o = *o;
        if o.enabled == Some(d.enabled) {
            o.enabled = None;
        }
        if o.cooldown_s == Some(d.cooldown_s) {
            o.cooldown_s = None;
        }
        // The threshold and its re-arm point go together.
        if o.value.is_some_and(|v| Some(v) == dv) && o.rearm.is_none_or(|x| Some(x) == dr) {
            o.value = None;
            o.rearm = None;
        }
        if o.value.is_none() && o.rearm.is_some() && o.rearm == dr {
            o.rearm = None;
        }
        if !o.is_empty() {
            out.overrides.insert(id.clone(), o);
        }
    }
    let snd = &a.sounds;
    for (what, c) in [
        ("info", &snd.info),
        ("warn", &snd.warn),
        ("critical", &snd.critical),
    ] {
        if !c.is_valid() {
            errors.push(format!("{what}: no such sound"));
        } else if c.pack().is_some() {
            errors.push(format!("{what}: a recorded voice is chosen per rule"));
        }
    }
    // The timers' alerts take a sound choice like a rule's (contract/timers.rs).
    for (id, c) in &snd.rules {
        if !defaults.iter().any(|r| &r.id == id) && starorg_core::timers::alert_def(id).is_none() {
            errors.push(format!("{id}: no such alert rule"));
        } else if !c.is_valid() {
            errors.push(format!("{id}: no such sound"));
        }
    }
    let stream = &snd.stream;
    for (what, c) in [
        ("info", &stream.info),
        ("warn", &stream.warn),
        ("critical", &stream.critical),
    ] {
        if c.as_ref()
            .is_some_and(|c| !c.is_valid() || c.pack().is_some())
        {
            errors.push(format!("stream {what}: no such sound"));
        }
    }
    for (id, c) in &stream.rules {
        if !defaults.iter().any(|r| &r.id == id) {
            errors.push(format!("stream {id}: no such alert rule"));
        } else if c.as_ref().is_some_and(|c| !c.is_valid()) {
            errors.push(format!("stream {id}: no such sound"));
        }
    }
    for (kind, c) in &snd.events {
        if !alerts::EVENT_SOUND_KINDS.contains(&kind.as_str()) {
            errors.push(format!("{kind}: no such Game.log event"));
        } else if !c.is_valid() {
            errors.push(format!("{kind}: no such sound"));
        } else if c.pack().is_some() {
            errors.push(format!("{kind}: a recorded voice is chosen per rule"));
        }
    }
    // An event's silent choice is its default: no entry.
    out.sounds
        .events
        .retain(|_, c| *c != alerts::SoundChoice::Silent);
    // A bundled voice, or a well-formed pack id: an installed voice pack, or one removed since
    // (kept, and spoken by the default voice until it is back).
    if let Some(v) = stream.voice.as_deref()
        && !starorg_core::telemetry::voice::valid_voice(v)
        && !starorg_core::telemetry::sounds::valid_pack_ref(v)
    {
        errors.push(format!("stream: no such voice {v}"));
    }
    if let Some(v) = snd.voice.as_deref()
        && !starorg_core::telemetry::voice::valid_voice(v)
        && !starorg_core::telemetry::sounds::valid_pack_ref(v)
    {
        errors.push(format!("{v}: no such voice"));
    }
    for v in [snd.volume, snd.tone_volume, snd.speech_volume] {
        if v > 100 {
            errors.push(format!("volume {v}: 0 to 100"));
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors.join("; "))
    }
}

fn threshold(t: &Trigger) -> (Option<f64>, Option<f64>) {
    match t {
        Trigger::Threshold { value, rearm, .. } => (Some(*value), *rearm),
        _ => (None, None),
    }
}

/// Settings -> Add-ons -> Live telemetry -> Notifications and the screen's Alerts panel: the rules as
/// the user has them next to their defaults, and the recent alerts.
pub fn alerts_view(host: &TelemetryHost, a: &AlertSettings) -> TelemetryAlerts {
    let relay = crate::relay::RELAY_AVAILABLE || cfg!(feature = "relay-plugin");
    alerts_view_with(host, a, relay)
}

/// [`alerts_view`], with the rules about teammates (`relay`: this build has it) or without.
pub fn alerts_view_with(host: &TelemetryHost, a: &AlertSettings, relay: bool) -> TelemetryAlerts {
    let defaults = all_rules();
    let (rules, warnings) = alerts::apply_overrides(&defaults, &a.overrides);
    let view = rules
        .iter()
        .zip(&defaults)
        // Teammates exist only in a build with the relay.
        .filter(|(r, _)| relay || !alerts::is_team_rule(&r.id))
        .map(|(r, d)| {
            let (value, rearm) = threshold(&r.trigger);
            let (dv, dr) = threshold(&d.trigger);
            let (path, op) = match &r.trigger {
                Trigger::Threshold { path, op, .. } => (Some(path.clone()), Some(op.as_str())),
                Trigger::Transition { path, .. } | Trigger::Edge { path, .. } => {
                    (Some(path.clone()), None)
                }
                Trigger::Composite { .. } | Trigger::Event { .. } => (None, None),
            };
            TelemetryAlertRule {
                id: r.id.clone(),
                description: r.description.clone(),
                kind: r.trigger.kind().into(),
                severity: r.severity,
                scope: r.scope,
                path,
                op: op.map(str::to_owned),
                unit: r.unit.clone(),
                message: r.message.clone(),
                speech: r.speech.clone(),
                sound: r.sound.clone(),
                verified: r.verified,
                debounce_s: r.debounce_s,
                enabled: r.enabled,
                cooldown_s: r.cooldown_s,
                threshold: value,
                rearm,
                default_enabled: d.enabled,
                default_cooldown_s: d.cooldown_s,
                default_threshold: dv,
                default_rearm: dr,
            }
        })
        .collect();
    let mut r = lock(&host.state);
    if r.source.is_some() {
        // A stale stream holds nothing (the watcher sends the context it brings).
        stale_context(&mut r, now_ms() as f64 / 1000.0);
    }
    TelemetryAlerts {
        settings: a.clone(),
        rules: view,
        recent: r.alerts.recent.iter().cloned().collect(),
        recent_max: RECENT_MAX as u32,
        evaluating: r.source.is_some() && r.alerts.notifications != Notifications::Off,
        active: if r.source.is_some() && r.alerts.notifications != Notifications::Off {
            r.alerts.engine.active_now().to_vec()
        } else {
            Vec::new()
        },
        warnings,
        tones: starorg_core::telemetry::sounds::TONE_IDS
            .iter()
            .map(|t| (*t).to_string())
            .collect(),
        event_sounds: alerts::EVENT_SOUND_KINDS
            .iter()
            .map(|k| TelemetryEventSoundKind {
                kind: (*k).to_string(),
                label: event_label(k),
            })
            .collect(),
    }
}

/// The channel streamed with the screen closed (telemetry bridge, stream overlay, held LAN
/// view device): `running` whenever it is an offered channel, whatever its `USER.cfg` line
/// reads (the screen streams it, so it is the one the user wants; a screen's release then
/// keeps it), else the first of `prefer`, else the first in the list, that is offered and whose
/// `USER.cfg` carries the telemetry line. More than one channel can carry it (a line the user
/// wrote is never taken out), so the list's order alone says nothing: `prefer` names the game
/// that runs, the channel streamed last and the app's default
/// (`TelemetryBackend::telemetry_background_pick`). A channel that was never set up is never
/// started from here.
pub fn background_target(
    channels: &[crate::contract::telemetry::TelemetryChannel],
    running: Option<&ChannelRef>,
    prefer: &[ChannelRef],
) -> Option<ChannelRef> {
    let is = |c: &crate::contract::telemetry::TelemetryChannel, r: &ChannelRef| {
        c.install == r.install && c.channel == r.channel
    };
    running
        .filter(|r| channels.iter().any(|c| c.offered && is(c, r)))
        .cloned()
        .or_else(|| {
            let set = set_up_channels(channels);
            prefer
                .iter()
                .find(|p| set.contains(p))
                .or(set.first())
                .cloned()
        })
}

/// The offered channels whose `USER.cfg` carries the telemetry line, in the list's order.
pub fn set_up_channels(
    channels: &[crate::contract::telemetry::TelemetryChannel],
) -> Vec<ChannelRef> {
    use crate::contract::telemetry::CvarState;
    channels
        .iter()
        .filter(|c| c.offered && c.telemetry_line.state == CvarState::Set)
        .map(|c| ChannelRef {
            install: c.install.clone(),
            channel: c.channel.clone(),
        })
        .collect()
}

/// The dangerous actions, sorted (they always need a confirmation).
pub fn dangerous() -> Vec<String> {
    let mut v: Vec<String> = DANGEROUS.iter().map(|s| (*s).to_owned()).collect();
    v.sort();
    v
}

impl TelemetryHost {
    /// Recordings in `dir` (the real backend: `<data>/telemetry/recordings`), or in memory.
    pub fn with_recordings(dir: Option<PathBuf>) -> Self {
        Self::with_dirs(dir, None, None)
    }

    /// Recordings in `recordings`, the join history in `sessions`, the mission run history in
    /// `missions` (`None`: memory only).
    pub fn with_dirs(
        recordings: Option<PathBuf>,
        sessions: Option<PathBuf>,
        missions: Option<PathBuf>,
    ) -> Self {
        let hub = BridgeHub::default();
        let lan = crate::lan::LanHost::default();
        Self {
            state: Arc::default(),
            history: Arc::default(),
            rec: Arc::new(Mutex::new(RecSlot::new(recordings))),
            usage: Arc::new(Mutex::new(UsageStore::new(sessions.clone()))),
            sessions: Arc::new(Mutex::new(Store::new(sessions))),
            log_watches: Arc::default(),
            #[cfg(feature = "sandbox")]
            log_tap: Arc::default(),
            mission_runs: Arc::new(Mutex::new(RunStore::new(missions))),
            latest: Arc::default(),
            whereabouts: Arc::default(),
            server: Arc::default(),
            relay: Arc::default(),
            signals: Arc::default(),
            bridge: crate::bridge::BridgeHost::new(hub.clone()),
            overlay: crate::overlay::OverlayHost::new(hub.clone()),
            game_overlay: Default::default(),
            hub,
            lan_tap: Arc::new(Mutex::new(Some(lan.tap()))),
            lan,
            farm_inputs: Arc::default(),
            qt_floors: Arc::default(),
            gun_names: Arc::default(),
            shields: Arc::default(),
            mission_places: Arc::default(),
            qt_hold: Arc::default(),
            dial: DialState::default(),
            sync_gate: Arc::default(),
            sync_pending: Arc::default(),
            start_gate: Arc::default(),
            #[cfg(test)]
            sync_release_hook: Arc::default(),
            #[cfg(test)]
            background_start_hook: Arc::default(),
        }
    }

    /// The quantum floors of the streamed channel's build (cached game data only; `None`: not
    /// read yet). Each live frame then carries the floor of the body it is at
    /// (`Frame::qt_floor`) and the `qt_available` rule reads it.
    pub fn set_qt_floors(&self, floors: Option<Arc<QtFloors>>) {
        *lock(&self.qt_floors) = floors;
    }

    /// The floors [`Self::set_qt_floors`] last handed over.
    pub fn qt_floors(&self) -> Option<Arc<QtFloors>> {
        lock(&self.qt_floors).clone()
    }

    /// The build's own names for ship guns (cached game data only; `None`: not read yet, the
    /// frames then carry the tidied class name). See [`starorg_telemetry::guns`].
    pub fn set_gun_names(&self, names: Option<Arc<GunNames>>) {
        *lock(&self.gun_names) = names;
    }

    /// The build's shields and which of them each ship has when bought (loaded or cached game data
    /// only; `None`: not read yet, a shield face then has no countdown until its ship's first
    /// recharge was measured). See [`starorg_telemetry::shields`].
    pub fn set_shields(&self, shields: Option<Shields>) {
        let mut slot = lock(&self.shields);
        let (build, table, read) = match shields {
            // Read before: the same build has the same shields.
            Some(Shields::Later { build, .. })
                if slot.table.is_some() && slot.build.as_ref() == Some(&build) =>
            {
                return;
            }
            Some(Shields::Later { build, read }) => (Some(build), None, Some(read)),
            Some(Shields::Ready(t)) => (None, Some(t), None),
            None => (None, None, None),
        };
        *slot = ShieldSlot {
            turn: slot.turn + 1,
            build,
            table,
            read,
        };
    }

    /// The build's shields. The first frame with shield faces has them read, on a thread of its
    /// own ([`Shields::Later`]); `None` until that is done.
    fn shields_for(&self, f: &Frame) -> Option<Arc<ShieldTable>> {
        let mut slot = lock(&self.shields);
        if slot.table.is_none()
            && f.snapshot
                .ship
                .as_ref()
                .is_some_and(|s| !s.shield_faces.is_empty())
            && let Some(read) = slot.read.take()
        {
            let (turn, shared) = (slot.turn, self.shields.clone());
            // Not started: as without game data.
            let _ = std::thread::Builder::new()
                .name("starorg-telemetry-shields".into())
                .spawn(move || {
                    let table = read().map(Arc::new);
                    let mut slot = lock(&shared);
                    // Another channel's or build's were asked for meanwhile.
                    if slot.turn == turn {
                        slot.table = table;
                    }
                });
        }
        slot.table.clone()
    }

    /// When the shield faces recharge, after this frame of `session`.
    fn recharge(&self, session: u64, f: &Frame) -> Vec<Recharge> {
        let table = self.shields_for(f);
        self.signals.recharge(session, f, table.as_deref())
    }

    /// The build's star map places (cached game data only; `None`: not read yet, contracts then
    /// have no place). `telemetry_missions` lays them over the open contracts on each read;
    /// nothing on disk, in a frame, or for a stream has them.
    pub fn set_mission_places(&self, places: Option<Arc<PlaceIndex>>) {
        *lock(&self.mission_places) = places;
    }

    /// The places [`Self::set_mission_places`] last handed over.
    pub fn mission_places(&self) -> Option<Arc<PlaceIndex>> {
        lock(&self.mission_places).clone()
    }

    /// What this build's game data adds to a frame of `session`: the body's quantum floor and
    /// the guns' names.
    fn put_game_data(&self, session: u64, f: &mut Frame) {
        self.put_qt_floor(session, f);
        let names = lock(&self.gun_names).clone();
        if names.is_some() {
            f.guns = guns::of(&f.raw, names.as_deref());
        }
    }

    /// Fill `f.qt_floor` (the body's floor, held over frames that name no body for
    /// `qtfloor::HOLD_MS`) and `f.qt_no_data` for a frame of `session`.
    fn put_qt_floor(&self, session: u64, f: &mut Frame) {
        let floors = self.qt_floors();
        f.qt_no_data = floors.is_none();
        let floor = {
            let mut h = lock(&self.qt_hold);
            if h.0 != session {
                *h = (session, QtHold::default());
            }
            h.1.floor(floors.as_deref(), f)
        };
        f.qt_floor = floor;
    }

    /// The cooldown timers and game data's titles for the Game.log reader's ready alert
    /// (the backend hands them over whenever it builds them; nothing is stored on disk).
    pub fn set_farm_inputs(&self, table: CooldownTable, index: Option<Arc<MissionsIndex>>) {
        let mut f = lock(&self.farm_inputs);
        if f.table.as_ref() != Some(&table) {
            f.generation += 1;
            f.table = Some(table);
        }
        f.index = index;
    }

    /// `telemetry_mission_cooldowns` (`None` while the reader does not run or "Missions" is
    /// off): the cooldowns and the farm with `table`'s timers and `index`'s titles.
    pub fn mission_cooldowns(
        &self,
        table: &CooldownTable,
        index: Option<&MissionsIndex>,
    ) -> Option<MissionCooldowns> {
        let v = self.missions_view()?;
        let payouts = self.mission_fold()?.payouts();
        Some(mission_cooldowns_of(
            self.mission_runs(),
            &v,
            &payouts,
            table,
            index,
            now_ms() as i64,
        ))
    }

    /// The running missions fold, if any.
    fn mission_fold(&self) -> Option<SharedMissions> {
        let r = lock(&self.state);
        r.gamelog.as_ref().and_then(|g| g.missions.clone())
    }

    /// The telemetry bridge's view of the streams (shared: a clone reads the same state).
    pub fn hub(&self) -> BridgeHub {
        self.hub.clone()
    }

    /// The telemetry bridge's server (shared: a clone drives the same one).
    pub fn bridge(&self) -> &crate::bridge::BridgeHost {
        &self.bridge
    }

    /// The stream overlay's host (shared: a clone drives the same one).
    pub fn overlay(&self) -> &crate::overlay::OverlayHost {
        &self.overlay
    }

    /// The game overlay's host (shared: a clone drives the same one).
    pub fn game_overlay(&self) -> &crate::game_overlay::Host {
        &self.game_overlay
    }

    /// Swap the stream overlay's host (tests: an available one).
    pub fn set_overlay(&mut self, o: crate::overlay::OverlayHost) {
        self.overlay = o;
    }

    /// LAN view's host (shared: a clone drives the same one).
    pub fn lan(&self) -> &crate::lan::LanHost {
        &self.lan
    }

    /// Ask for a pass of the background stream's sync (see `sync_gate`).
    pub fn sync_wanted(&self) {
        self.sync_pending.store(true, Ordering::SeqCst);
    }

    /// The sync gate if it is free, never waiting (see `sync_gate`), and whether a pass is
    /// still wanted (taken: the holder runs it). `None` while another sync holds it: that one
    /// runs the pass asked for (it checks again once it lets go, [`Self::release_sync_gate`]).
    pub fn try_sync_gate(&self) -> Option<(MutexGuard<'_, ()>, bool)> {
        let g = match self.sync_gate.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        let wanted = self.sync_pending.swap(false, Ordering::SeqCst);
        Some((g, wanted))
    }

    /// Let go of the sync gate, then say whether a sync was asked for meanwhile (the caller
    /// then tries the gate again). A sync that found the gate held set the flag before its
    /// try, so before this release: either the flag is still set here, or a later holder took
    /// it and runs that pass. Either way the last request is acted on.
    pub fn release_sync_gate(&self, gate: MutexGuard<'_, ()>) -> bool {
        #[cfg(test)]
        {
            let hook = lock(&self.sync_release_hook).take();
            if let Some(hook) = hook {
                hook();
            }
        }
        drop(gate);
        self.sync_pending.load(Ordering::SeqCst)
    }

    /// Tests: run `hook` once, the next time a sync is about to let go of its gate.
    #[cfg(test)]
    pub fn on_sync_release(&self, hook: impl FnOnce() + Send + 'static) {
        *lock(&self.sync_release_hook) = Some(Box::new(hook));
    }

    /// The start gate (see `start_gate`), waited for: a window's start or replay only. Taken
    /// before any other lock of the host's or the backend's and never while holding one;
    /// nothing that runs under it takes it again or waits for a sync.
    pub fn start_gate(&self) -> MutexGuard<'_, ()> {
        lock(&self.start_gate)
    }

    /// The start gate if it is free, never waiting: the sync pass (see `start_gate`).
    pub fn try_start_gate(&self) -> Option<MutexGuard<'_, ()>> {
        match self.start_gate.try_lock() {
            Ok(g) => Some(g),
            Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }

    /// No window's start or replay holds the start gate now.
    pub fn start_gate_free(&self) -> bool {
        self.try_start_gate().is_some()
    }

    /// A sync was asked for and no pass has taken it up yet (see `sync_gate`).
    pub fn sync_is_pending(&self) -> bool {
        self.sync_pending.load(Ordering::SeqCst)
    }

    /// Tests: run `hook` once, the next time a sync pass has started the background stream
    /// and is about to let go of it.
    #[cfg(test)]
    pub fn on_background_started(&self, hook: impl FnOnce() + Send + 'static) {
        *lock(&self.background_start_hook) = Some(Box::new(hook));
    }

    /// The sync pass started the background stream (tests: runs the hook of
    /// [`Self::on_background_started`]).
    pub fn background_started(&self) {
        #[cfg(test)]
        {
            let hook = lock(&self.background_start_hook).take();
            if let Some(hook) = hook {
                hook();
            }
        }
    }

    /// Swap LAN view's host (tests: an available one on loopback); its tap replaces the old.
    pub fn set_lan(&mut self, lan: crate::lan::LanHost) {
        *lock(&self.lan_tap) = Some(lan.tap());
        self.lan = lan;
    }

    /// What a screen gets when it joins the running stream (the link, the context and the
    /// Game.log view now); `None` with no live stream (a replay sends its own events).
    pub fn current_event(&self) -> Option<TelemetryEvent> {
        let mut r = lock(&self.state);
        if r.closed || r.replay.is_some() || r.source.is_none() {
            return None;
        }
        Some(self.now_event(&mut r))
    }

    /// Where a live game stream's link state, frames and Game.log values go for the
    /// telemetry relay (crate::relay).
    pub fn set_relay_tap(&self, tap: RelayTap) {
        *lock(&self.relay) = Some(tap);
    }

    /// Something changed with a relay's teammates (`team_down`, `team_dead`, `team_help`;
    /// crate::relay): the alert goes to this PC's window and its Alerts list, and nowhere
    /// else. Not through [`deliver_event`] (a paired device), the bridge hub or the signals.
    pub fn team_alert(&self, kind: &'static str) {
        let (alerts, session, sink) = {
            let mut r = lock(&self.state);
            let at = now_ms();
            let told = r.alerts.team(kind, at as f64 / 1000.0, at);
            (told, r.session, r.sink.clone())
        };
        if let Some(sink) = sink.filter(|_| !alerts.is_empty()) {
            let mut e = TelemetryEvent::of_alerts(session);
            e.alerts = alerts;
            sink(e);
        }
    }

    fn relay_feed(&self, session: u64, feed: RelayFeed) {
        let tap = lock(&self.relay).clone();
        if let Some(tap) = tap {
            tap(session, feed);
        }
    }

    /// Keep a frame for [`Self::control_states`]; `replay`: the replay session it is from.
    fn keep_latest(&self, f: &Frame, replay: Option<u64>) {
        let now = Instant::now();
        let mut latest = lock(&self.latest);
        let shard = match &f.snapshot.perf {
            Some(p) => p
                .shard_id
                .as_deref()
                .and_then(gamelog::session::shown_id)
                .map(|id| (now, id.to_owned())),
            // The game sends `game.debug` in a few frames only: what it said last holds for as
            // long as the server card holds it, and no longer than the frames keep coming (a
            // loading screen to another server is a gap in them).
            None => latest
                .take()
                .filter(|k| {
                    k.replay == replay
                        && k.at.elapsed().as_secs_f64() <= starorg_telemetry::controls::STALE_S
                })
                .and_then(|k| k.shard)
                .filter(|(at, _)| {
                    at.elapsed().as_millis() as i64 <= gamelog::missions::NET_FRESH_MS
                }),
        };
        *latest = Some(Kept {
            at: now,
            raw: f.raw.clone(),
            replay,
            seen: Whereabouts::of(f),
            shard,
        });
    }

    /// Tests: a frame as if it had come `age` ago.
    #[cfg(test)]
    pub(crate) fn keep_for_tests(&self, f: &Frame, age: Duration, replay: Option<u64>) {
        self.keep_latest(f, replay);
        if let Some(k) = lock(&self.latest).as_mut() {
            k.at = k.at.checked_sub(age).unwrap();
        }
    }

    /// Whether the kept frame came from the replay that still runs: it never goes stale.
    fn still_playing(&self, replay: Option<u64>) -> bool {
        replay.is_some_and(|s| {
            let r = lock(&self.state);
            r.session == s && r.replay.is_some()
        })
    }

    /// Where the player is and goes, and a number that only grows, with every change of it. Empty
    /// without a frame and once a live one is older than
    /// [`starorg_telemetry::controls::STALE_S`]; the frame of a replay still running never is. For
    /// this PC's own windows alone (the one caller: `TelemetryBackend::telemetry_signals`).
    pub fn latest_whereabouts(&self) -> (u64, Whereabouts) {
        let kept = lock(&self.latest)
            .as_ref()
            .map(|k| (k.at, k.replay, k.seen.clone()));
        let mut now = kept
            .filter(|(at, replay, _)| {
                self.still_playing(*replay)
                    || at.elapsed().as_secs_f64() <= starorg_telemetry::controls::STALE_S
            })
            .map(|(_, replay, mut w)| {
                // A recording has no Game.log: the log being read is of another time.
                if w.place.is_none() && replay.is_none() {
                    w.log_line = self.gamelog_where();
                }
                w
            })
            .unwrap_or_default();
        let mut last = lock(&self.whereabouts);
        if last.1 != now {
            std::mem::swap(&mut last.1, &mut now);
            last.0 += 1;
        }
        last.clone()
    }

    /// The server the player is on, and a number that only grows, with every change of it. For
    /// this PC's own screens alone: the app's own windows and the overlay over the game.
    ///
    /// Game.log wins wherever it is read, also when it names no server: it says when the player
    /// joins and leaves, the frames only what they last held. Without it the short name is the
    /// fresh frames' own (`game.debug`), and the region waits for the log. Nothing at all once the
    /// game's stream is gone (the game closed), whatever the log's last line says.
    pub fn latest_server(&self) -> (u64, ServerSeen) {
        let mut now = self.server_now();
        let mut last = lock(&self.server);
        if last.1 != now {
            std::mem::swap(&mut last.1, &mut now);
            last.0 += 1;
        }
        last.clone()
    }

    fn server_now(&self) -> ServerSeen {
        // A fresh live frame, with the shard it names.
        let frame = lock(&self.latest)
            .as_ref()
            .filter(|k| {
                k.replay.is_none()
                    && k.at.elapsed().as_secs_f64() <= starorg_telemetry::controls::STALE_S
            })
            .map(|k| k.shard.as_ref().map(|(_, id)| id.clone()));
        let now = now_ms() as i64;
        let secs = |v: Option<i64>| v.map_or(Seen::Nothing, |s| Seen::Secs(s.max(0)));
        let r = lock(&self.state);
        if r.replay.is_some() {
            return ServerSeen::all(Seen::Recording);
        }
        if r.source.is_none() || !matches!(r.link, LinkStatus::Connected) {
            return ServerSeen::default();
        }
        let channel = r.target.as_ref().map(|t| Seen::Name(t.channel.clone()));
        let mut out = ServerSeen::default();
        let mut read = false;
        if let Some(g) = &r.gamelog {
            let g = lock(&g.shared);
            read = g.found && !g.behind;
            if read {
                // The stream of a game that hangs can stay open.
                if gamelog::missions::game_closed(g.log.written_ms(), frame.is_some(), now) {
                    return out;
                }
                out.queue_eta = secs(g.log.queue_eta_s());
                if let Some((id, since)) = g.log.server_now() {
                    if let Some(s) = out.name(id) {
                        out.line = Seen::Name(match &s.number {
                            Some(n) => format!("{} · shard {n}", s.region),
                            None => s.region.clone(),
                        });
                        out.region = Seen::Name(s.region);
                    }
                    out.time = secs(since.map(|t| (now - t) / 1000));
                }
            }
        } else if frame.is_some() {
            // As the other parts of the log: its switch is named only while the game sends.
            out = ServerSeen::all(Seen::NeedsLog);
        }
        if !read && let Some(id) = frame.flatten() {
            out.name(&id);
        }
        out.channel = channel.unwrap_or_default();
        out
    }

    fn gamelog_where(&self) -> Option<String> {
        let r = lock(&self.state);
        r.gamelog
            .as_ref()
            .and_then(|g| lock(&g.shared).log.where_line())
    }

    /// Every mapped action resolved against the latest frame (`NO DATA` once a live one is
    /// older than [`starorg_telemetry::controls::STALE_S`]), with the ship's capabilities
    /// from game data when `caps` knows its class. Pure reading: no action is sent. The frame
    /// of the replay still running never goes stale (paused, ended or in a long recorded gap,
    /// it is still what the replay shows; its age reads 0); once the replay stops the age
    /// rule applies to it.
    pub fn control_states(
        &self,
        caps: impl FnOnce(&str) -> Option<starorg_telemetry::shipcaps::ShipCaps>,
    ) -> starorg_telemetry::controls::ControlStatesView {
        use starorg_telemetry::controls;
        let latest = lock(&self.latest).clone();
        let playing = self.still_playing(latest.as_ref().and_then(|k| k.replay));
        let latest = latest.map(|k| {
            let age = if playing {
                0.0
            } else {
                k.at.elapsed().as_secs_f64()
            };
            (k.raw, age)
        });
        let ship = latest
            .as_ref()
            .and_then(|(raw, _)| controls::class_name(raw))
            .and_then(caps);
        controls::view(
            controls::embedded(),
            latest.as_ref().map(|(raw, age)| (raw, *age)),
            ship.as_ref().map(|c| c as &dyn controls::CapLookup),
        )
    }

    /// Replace the recordings' bounds (tests).
    pub fn set_caps(&self, caps: Caps) {
        lock(&self.rec).caps = caps;
    }

    pub fn session(&self) -> u64 {
        lock(&self.state).session
    }

    pub fn link(&self) -> LinkStatus {
        lock(&self.state).link.clone()
    }

    /// A live stream (the game's or the synthetic one, not a replay) runs and is connected:
    /// a press has a game to reach. LAN view's actions read it before each press.
    pub fn game_running(&self) -> bool {
        let r = lock(&self.state);
        !r.closed
            && r.replay.is_none()
            && r.source.is_some()
            && matches!(r.link, LinkStatus::Connected)
    }

    /// The channel the stream runs for.
    pub fn target(&self) -> Option<ChannelRef> {
        lock(&self.state).target.clone()
    }

    pub fn schema(&self) -> Option<TelemetrySchemaInfo> {
        lock(&self.state)
            .source
            .as_ref()
            .map(|s| schema_info(s.schema()))
    }

    /// The replay playing, if any.
    pub fn replay_state(&self) -> Option<TelemetryReplayState> {
        let ctl = lock(&self.state).replay.clone()?;
        Some(lock(&ctl).state())
    }

    /// The user's alert settings (rules with their overrides, delivery); a bad override is
    /// skipped and named in the result. Every rule takes the next frame as its baseline.
    pub fn set_alerts(&self, a: &AlertSettings) -> Vec<String> {
        let (rules, warnings) = alerts::apply_overrides(&all_rules(), &a.overrides);
        let (team, rules) = rules.into_iter().partition(|r| alerts::is_team_rule(&r.id));
        let mut r = lock(&self.state);
        let h = &mut r.alerts;
        if h.notifications == Notifications::Off && a.notifications != Notifications::Off {
            // Turned on mid-stream: what holds now is the baseline, and what fired unheard
            // while it was Off starts no cooldown.
            h.engine.rearm();
        }
        h.engine.set_rules(rules);
        h.team.set_rules(team);
        h.notifications = a.notifications;
        h.sounds = a.sounds.clone();
        warnings
    }

    /// The installed content packs with sounds on, for the plans of the alerts to come
    /// (`crate::packs`; set at start, and after every install, remove or kind switch).
    pub fn set_installed_packs(&self, packs: InstalledPacks) {
        lock(&self.state).alerts.packs = packs;
    }

    /// Stop any stream or replay and start a new session for `target` (`None`: a replay);
    /// returns its number. The history goes unless it is of the same thing (`history_of`).
    fn begin(
        &self,
        r: &mut Running,
        target: Option<ChannelRef>,
        history_of: String,
        sink: &Sink,
        hub_source: &str,
    ) -> u64 {
        if let Some(t) = r.task.take() {
            t.stop();
        }
        // The old session's end, before the new number exists: nothing of it is fed after.
        self.relay_feed(r.session, RelayFeed::Ended);
        lock(&self.rec).close(r.session);
        // A new stream starts with a baseline, never with what the last one saw.
        r.alerts.engine.reset();
        r.context = LiveContext::default();
        // The old stream's seat time is written; the next one starts its own clock.
        lock(&self.usage).end_stream();
        if let Some(g) = r.gamelog.take() {
            g.stop();
        }
        r.sink = Some(sink.clone());
        r.session += 1;
        self.hub.begin(hub_source, telemetry_hub::status::STARTING);
        self.signals.begin(
            r.session,
            match (&target, hub_source) {
                (None, _) => starorg_signals::Source::Replay,
                (Some(_), "mock") => starorg_signals::Source::Mock,
                (Some(_), _) => starorg_signals::Source::Game,
            },
            target.as_ref().map(|t| t.channel.as_str()),
            now_ms(),
        );
        r.target = target;
        r.source = None;
        r.dial_view = None;
        r.redial = None;
        r.replay = None;
        r.actions_error = None;
        // The allowlist belongs to the old stream's build: a new one starts empty, as on stop.
        r.gate.clear_actions();
        if r.history_of.as_deref() != Some(history_of.as_str()) {
            lock(&self.history).clear();
            r.history_of = Some(history_of);
        }
        r.session
    }

    fn live_key(target: &ChannelRef) -> String {
        format!("live {}/{}", target.install, target.channel)
    }

    /// Hand an event of `session` on (dropped when a newer stream started; then false) to the
    /// bridge hub and to the window's sink while one is attached. A frame of a live stream
    /// also goes into the history, with "Record sessions" on and the screen attached the
    /// recording, and through the alert rules.
    fn forward(&self, session: u64, mut ev: LiveEvent) -> bool {
        if let LiveEvent::Frame(f) = &mut ev {
            self.put_game_data(session, f);
        }
        let meta = {
            let mut r = lock(&self.state);
            if r.session != session {
                return false;
            }
            match &ev {
                LiveEvent::Status(s) => self.hub.set_link(s),
                LiveEvent::Frame(f) => self.hub.push_frame(&f.raw),
            }
            // The game itself, not the mock generator (a replay never comes through here).
            let live_game = matches!(r.source, Some(Source::Game { .. }));
            let mut alerts = match &ev {
                LiveEvent::Status(s) => {
                    r.link = s.clone();
                    Fired::default()
                }
                LiveEvent::Frame(f) => r.alerts.frame(f),
            };
            let (context, more) = live_context(&mut r, &ev);
            alerts.extend(more);
            // The bridge serves the same alerts (none while Notifications is Off).
            self.hub.push_alerts(&alerts.told);
            // The frame's vehicle is an own-ship source for the Game.log reader (a no-op unless
            // it changed; its name stays inside the reader).
            if let LiveEvent::Frame(f) = &ev
                && let (Some(g), Some(ship)) = (&r.gamelog, &f.snapshot.ship)
            {
                lock(&g.shared)
                    .log
                    .set_telemetry_vehicle(ship.name.as_deref(), ship.class_name.as_deref());
            }
            // The wallet changes for the missions fold ("Missions" on, step M7): the balance
            // goes in as the next change's baseline and nowhere else (never logged, kept or
            // served).
            if let LiveEvent::Frame(f) = &ev
                && let Some(m) = r.gamelog.as_ref().and_then(|g| g.missions.as_ref())
                && let Some(balance) =
                    starorg_telemetry::gamelog::missions::wallet::balance_of(&f.raw)
            {
                m.on_balance(balance, now_ms() as i64);
            }
            // The frame's `game.debug` values (UNVERIFIED) for the session card and the health
            // score; a frame without that block changes nothing.
            if let LiveEvent::Frame(f) = &ev
                && let Some(m) = r.gamelog.as_ref().and_then(|g| g.missions.as_ref())
                && let Some(net) =
                    starorg_telemetry::gamelog::missions::health::ServerNet::of(&f.raw)
            {
                m.on_net(net, now_ms() as i64);
            }
            // The frame's signals, built here from the same alert and context state the
            // window gets; published after the lock.
            let signals = match &ev {
                LiveEvent::Frame(f) => Some(self.signal_batch(&r, session, f, &context, &alerts)),
                LiveEvent::Status(_) => None,
            };
            let channel = r.target.as_ref().map(|t| t.channel.clone());
            let key = r.source.as_ref().map(|s| s.schema().key().to_owned());
            // Seat time (package D): frames of the game itself with "Shard history" on; never
            // the mock generator, never a replay (it does not come through here).
            let seat = match &ev {
                LiveEvent::Frame(f)
                    if live_game && r.gamelog.as_ref().is_some_and(|g| g.sessions) =>
                {
                    Some((
                        f.received_ms as i64,
                        usage::seat_key(
                            context.ship.as_deref(),
                            context.mode.as_str(),
                            f.snapshot.actor.seat.as_deref(),
                        ),
                    ))
                }
                _ => None,
            };
            (
                (channel, key),
                alerts.told,
                context,
                live_game,
                r.sink.clone(),
                seat,
                signals,
            )
        };
        let (meta, alerts, context, live_game, sink, seat, signals) = meta;
        // Outside the state lock (the reader thread takes the usage lock on its own).
        if let Some((at, key)) = seat {
            let mut u = lock(&self.usage);
            u.frame(at, key);
            u.tick(now_ms() as i64);
        }
        // Outside the state lock: a stop or a new stream may land before this feed; the relay
        // then drops it ([`RelayTap`]).
        // One copy of the raw frame for the relay and the signal bus.
        let raw = match &ev {
            LiveEvent::Frame(f) => Some(Arc::new(f.raw.clone())),
            LiveEvent::Status(_) => None,
        };
        if live_game {
            self.relay_feed(
                session,
                match (&ev, &raw) {
                    (LiveEvent::Frame(_), Some(raw)) => RelayFeed::Frame(raw.clone()),
                    (LiveEvent::Status(s), _) => {
                        RelayFeed::Link(matches!(s, LinkStatus::Connected))
                    }
                    (LiveEvent::Frame(f), None) => RelayFeed::Frame(Arc::new(f.raw.clone())),
                },
            );
        }
        match (&ev, raw, signals) {
            (LiveEvent::Frame(f), Some(raw), Some((batch, screens))) => self.signals.frame(
                session,
                raw,
                crate::bridge::mask_frame,
                batch,
                Some(screens),
                f.received_ms,
            ),
            (LiveEvent::Status(s), _, _) => self.signals.link(session, s, now_ms()),
            _ => {}
        }
        if let LiveEvent::Frame(f) = &ev {
            lock(&self.history).push(f.received_ms, &f.snapshot);
            self.keep_latest(f, None);
            // Recordings are of what the screen shows: none while the stream runs for the
            // bridge alone.
            if let (Some(channel), Some(key), true) = (meta.0, meta.1, sink.is_some()) {
                self.record_frame(session, &channel, &key, f);
            }
        }
        if sink.is_some() || lan_on(&self.lan_tap) {
            let mut e = TelemetryEvent::of(session, ev);
            e.alerts = alerts;
            e.context = Some(context);
            deliver_event(&self.lan_tap, sink.as_ref(), e);
        }
        true
    }

    /// The signal batches of a live frame: the bus's, with the alerts `N/A` while Notifications
    /// is Off (plugins, lights and the stream overlay get nothing the user did not switch on), and
    /// the alerts of the user's own screens, which always say what the rules see.
    fn signal_batch(
        &self,
        r: &Running,
        session: u64,
        f: &Frame,
        context: &crate::contract::telemetry::TelemetryContext,
        fired: &Fired,
    ) -> (starorg_signals::Batch, starorg_signals::Batch) {
        use starorg_telemetry::publish::{AlertInput, FrameInput, alert_batch, frame_batch};
        let input = |fired| AlertInput {
            rules: r.alerts.engine.rules(),
            holding: r.alerts.engine.active_now(),
            fired,
        };
        let alerts = (r.alerts.notifications != Notifications::Off).then(|| input(&fired.told));
        let recharge = self.recharge(session, f);
        let bus = frame_batch(
            starorg_telemetry::controls::embedded(),
            FrameInput {
                frame: f,
                context,
                alerts,
                log_armistice: self.signals.log_armistice(session),
                jump: self.signals.jump(session, f.snapshot.ship.as_ref()),
                recharge: &recharge,
            },
        );
        (bus, alert_batch(input(&fired.seen)))
    }

    /// The `alert.*` signals of the user's own screens
    /// ([`crate::signal_feed::SignalFeed::screens`]).
    pub fn screen_alerts(&self) -> &starorg_signals::Bus {
        self.signals.screens()
    }

    /// The signal bus this host publishes to.
    pub fn signal_bus(&self) -> &starorg_signals::Bus {
        self.signals.bus()
    }

    /// Tests: the feed that fills the bus (a test publishes a synthetic cut through it).
    #[cfg(test)]
    pub(crate) fn signal_feed(&self) -> &crate::signal_feed::SignalFeed {
        &self.signals
    }

    /// Write a live frame to the stream's recording (opened at its first frame).
    fn record_frame(&self, session: u64, channel: &str, schema_key: &str, f: &Frame) {
        let mut rec = lock(&self.rec);
        if !rec.on || rec.failed == Some(session) || session <= rec.closed {
            return;
        }
        if rec.current.as_ref().is_some_and(|(s, _)| *s != session)
            || rec
                .mock_current
                .as_ref()
                .is_some_and(|(s, _)| *s != session)
        {
            rec.finish();
        }
        let Some(dir) = rec.dir.clone() else {
            Self::record_mock(&mut rec, session, channel, schema_key, f);
            return;
        };
        if rec.current.is_none() {
            match Recorder::create(&dir, channel, schema_key, f.received_ms, rec.caps) {
                Ok(r) => {
                    rec.error = None;
                    rec.current = Some((session, r));
                }
                Err(e) => {
                    rec.failed = Some(session);
                    rec.error = Some(format!(
                        "cannot start a recording in {}: {e}",
                        dir.display()
                    ));
                    return;
                }
            }
        }
        if let Some((_, r)) = rec.current.as_mut() {
            r.frame(f.received_ms, &f.raw);
            let why = r.stopped();
            match why {
                Some(Stopped::Full) => {
                    rec.error = Some(
                        "the recording reached its size cap and stopped; the next stream starts a new one"
                            .into(),
                    );
                    rec.failed = Some(session);
                    rec.finish();
                }
                Some(Stopped::Failed) => {
                    rec.error = Some("writing the recording failed; it stopped".into());
                    rec.failed = Some(session);
                    rec.finish();
                }
                None => {}
            }
        }
    }

    /// The mock backend's recording: an entry in memory that grows with the stream.
    fn record_mock(rec: &mut RecSlot, session: u64, channel: &str, schema: &str, f: &Frame) {
        let name = match &rec.mock_current {
            Some((_, n)) => n.clone(),
            None => {
                let max = rec.caps.files.max(1);
                while rec.mock.len() >= max {
                    rec.mock.remove(0);
                }
                let mut name = format!("{}-{channel}.jsonl", record::stamp(f.received_ms));
                let mut n = 2;
                while rec.mock.iter().any(|m| m.name == name) {
                    name = format!("{}-{channel}-{n}.jsonl", record::stamp(f.received_ms));
                    n += 1;
                }
                rec.mock.push(TelemetryRecording {
                    name: name.clone(),
                    bytes: 0,
                    started_ms: Some(f.received_ms),
                    duration_ms: Some(0),
                    channel: Some(channel.to_owned()),
                    schema: Some(schema.to_owned()),
                });
                rec.mock_current = Some((session, name.clone()));
                name
            }
        };
        let step = rec.caps.interval.as_millis().max(1) as u64;
        if let Some(m) = rec.mock.iter_mut().find(|m| m.name == name) {
            let d = f
                .received_ms
                .saturating_sub(m.started_ms.unwrap_or(f.received_ms));
            m.duration_ms = Some(d);
            m.bytes = 200 + (d / step + 1) * MOCK_FRAME_BYTES;
        }
    }

    /// "Record sessions" on or off. Off ends the recording in progress at once.
    pub fn set_record(&self, on: bool) {
        let mut rec = lock(&self.rec);
        rec.on = on;
        if !on {
            rec.finish();
            rec.failed = None;
        }
    }

    pub fn record_on(&self) -> bool {
        lock(&self.rec).on
    }

    /// The recording being written now.
    pub fn recording(&self) -> Option<String> {
        lock(&self.rec).recording()
    }

    pub fn record_error(&self) -> Option<String> {
        lock(&self.rec).error.clone()
    }

    pub fn recordings_dir(&self) -> Option<PathBuf> {
        lock(&self.rec).dir.clone()
    }

    pub fn caps(&self) -> Caps {
        lock(&self.rec).caps
    }

    /// Every recording, newest first. The folder is listed without the lock, so a frame being
    /// recorded never waits on it.
    pub fn recordings(&self) -> Vec<TelemetryRecording> {
        let dir = {
            let rec = lock(&self.rec);
            match &rec.dir {
                Some(d) => d.clone(),
                None => {
                    let mut v = rec.mock.clone();
                    v.reverse();
                    return v;
                }
            }
        };
        record::list(&dir)
    }

    /// Remove a recording; refused for the one being written or played.
    pub fn delete_recording(&self, name: &str) -> Result<(), String> {
        if !record::valid_name(name) {
            return Err(format!("{name} is not a recording"));
        }
        if self.replay_state().is_some_and(|r| r.name == name) {
            return Err("This recording is playing; stop the replay first.".into());
        }
        let mut rec = lock(&self.rec);
        if rec.recording().as_deref() == Some(name) {
            return Err("This recording is being written; stop the stream first.".into());
        }
        match rec.dir.clone() {
            Some(d) => {
                drop(rec);
                // A replay just stopped may still hold the file for a moment (Windows).
                let mut tries = 0;
                loop {
                    match record::delete(&d, name) {
                        Ok(()) => return Ok(()),
                        Err(e)
                            if e.kind() == std::io::ErrorKind::PermissionDenied && tries < 10 =>
                        {
                            tries += 1;
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        Err(e) => return Err(format!("{name} not deleted: {e}")),
                    }
                }
            }
            None => {
                let before = rec.mock.len();
                rec.mock.retain(|m| m.name != name);
                if rec.mock.len() == before {
                    return Err(format!("No recording {name}"));
                }
                Ok(())
            }
        }
    }

    /// Seed the mock's list (synthetic recordings, so the screen has some to show).
    pub fn seed_mock_recordings(&self, items: Vec<TelemetryRecording>) {
        let mut rec = lock(&self.rec);
        if rec.dir.is_none() {
            rec.mock = items;
            rec.mock_current = None;
        }
    }

    /// Synthetic join history rows (the mock backend; ignored with a folder).
    pub fn seed_mock_sessions(&self, rows: Vec<Stint>) {
        let mut s = lock(&self.sessions);
        if s.path().is_none() {
            s.add(rows, None);
        }
    }

    /// The join history, newest first, with the backups still to read.
    pub fn sessions_view(&self) -> crate::contract::telemetry::TelemetrySessions {
        let pending = {
            let r = lock(&self.state);
            r.gamelog
                .as_ref()
                .map_or(0, |g| lock(&g.shared).backfill_pending)
        };
        let mut s = lock(&self.sessions);
        let items = s.rows();
        crate::contract::telemetry::TelemetrySessions {
            items,
            max_items: stints::MAX_ROWS as u32,
            path: s.path().map(|p| p.display().to_string()),
            revision: s.revision,
            backfill_pending: pending,
            error: s.error.clone(),
        }
    }

    /// Forget the whole join history for good: no stint that joined before now comes back
    /// when a log is read again (backups read stay read). The long-term totals beside it go
    /// too (they count again from now).
    pub fn clear_sessions(&self) -> crate::contract::telemetry::TelemetrySessions {
        let now = now_ms() as i64;
        lock(&self.sessions).clear(now);
        lock(&self.usage).clear(now);
        self.sessions_view()
    }

    /// Synthetic long-term totals (the mock backend; ignored with a folder).
    pub fn seed_mock_usage(&self, u: usage::Usage) {
        lock(&self.usage).seed(u);
    }

    /// The long-term totals (`telemetry_usage`; works with the reader off too).
    pub fn usage_view(&self) -> crate::contract::telemetry::TelemetryUsage {
        let mut u = lock(&self.usage);
        crate::contract::telemetry::TelemetryUsage {
            usage: u.usage(),
            path: u.path().map(|p| p.display().to_string()),
            revision: u.revision,
            error: u.error.clone(),
        }
    }

    /// The mission run history, newest end first (works with the reader off too).
    pub fn mission_history(&self) -> crate::contract::telemetry::TelemetryMissionHistory {
        let mut s = lock(&self.mission_runs);
        crate::contract::telemetry::TelemetryMissionHistory {
            items: s.rows(),
            max_items: mission_store::MAX_ROWS as u32,
            path: s.path().map(|p| p.display().to_string()),
            revision: s.revision,
            cleared_ms: s.cleared_ms(),
            error: s.error.clone(),
        }
    }

    /// The finished runs kept, newest end first (the cooldown timers' input).
    pub fn mission_runs(&self) -> Vec<MissionRun> {
        lock(&self.mission_runs).rows()
    }

    /// Forget the whole mission run history for good: no run that ended before now comes
    /// back when a log is read again, and the running fold drops its finished runs too. `Err`
    /// (nothing cleared, not even memory) when the file cannot be changed: one of a newer
    /// format, or one that could not be read this app run.
    pub fn clear_mission_history(
        &self,
    ) -> Result<crate::contract::telemetry::TelemetryMissionHistory, String> {
        let now = now_ms() as i64;
        lock(&self.mission_runs).clear(now)?;
        let fold = {
            let r = lock(&self.state);
            r.gamelog.as_ref().and_then(|g| g.missions.clone())
        };
        if let Some(f) = fold {
            f.set_cleared(now);
        }
        Ok(self.mission_history())
    }

    /// The mission history file and its size (the mock's Storage row).
    pub fn missions_usage(&self) -> (u64, u64) {
        lock(&self.mission_runs).usage()
    }

    /// The history file and the totals file beside it, and their size (the mock's Storage row).
    pub fn sessions_usage(&self) -> (u64, u64) {
        let rows = lock(&self.sessions).rows();
        let totals = lock(&self.usage).bytes();
        let (mut bytes, mut files) = (totals, u64::from(totals > 0));
        if !rows.is_empty() {
            bytes += serde_json::to_vec(&rows).map_or(0, |v| v.len() as u64);
            files += 1;
        }
        (bytes, files)
    }

    /// The graphs' history since the caller's last answer.
    pub fn history(&self, epoch: Option<u64>, since_ms: Option<u64>) -> HistoryView {
        lock(&self.history).since(epoch, since_ms)
    }

    /// No stream: the schema could not be had (`reason` shown on the screen).
    pub fn no_schema(&self, target: ChannelRef, reason: String, sink: &Sink) {
        let session = {
            let mut r = lock(&self.state);
            let key = Self::live_key(&target);
            self.begin(&mut r, Some(target), key, sink, "game")
        };
        let ev = LiveEvent::Status(LinkStatus::NoSchema { reason });
        self.forward(session, ev);
    }

    /// Stream the game's service of `target` (Tauri's runtime). Where to dial and with which
    /// passphrase is asked again on every attempt ([`GameDialer`]).
    pub fn start_game(
        &self,
        target: ChannelRef,
        schema: Arc<Schema>,
        channel_dir: PathBuf,
        prefs: PortPrefs,
        sink: Sink,
    ) {
        let mut r = lock(&self.state);
        let key = Self::live_key(&target);
        // A typed passphrase belongs to its channel only.
        self.dial.keep_typed_for(&key);
        self.dial.set_prefs(prefs);
        let session = self.begin(
            &mut r,
            Some(target.clone()),
            key.clone(),
            &sink,
            "grpc 127.0.0.1",
        );
        let conn: Conn = Arc::default();
        let view: Arc<Mutex<DialView>> = Arc::default();
        r.source = Some(Source::Game {
            schema: schema.clone(),
            conn: conn.clone(),
        });
        r.dial_view = Some(view.clone());
        let redial: Arc<starorg_telemetry::live::Notify> = Arc::default();
        r.redial = Some(redial.clone());
        r.link = LinkStatus::Connecting;
        let host = self.clone();
        let dialer = Arc::new(GameDialer {
            channel_key: key,
            channel_name: target.channel.clone(),
            channel_dir,
            state: self.dial.clone(),
            view,
            conn,
            game_since: Mutex::default(),
            redial,
        });
        let fut = live::run_dial(schema, dialer, LiveOptions::default(), move |ev| {
            host.forward(session, ev)
        });
        r.task = Some(Task::Live(tauri::async_runtime::spawn(fut)));
        drop(r);
        self.watch_stale(session);
    }

    /// The typed passphrase and the per-channel memory of what worked.
    pub fn dial(&self) -> &DialState {
        &self.dial
    }

    /// What Settings says about the port changed (a port choice, a configure): the running
    /// game stream, if any, follows it at once (a connection to another port is dropped and
    /// the new choice dialled; never a loop: one signal, one redial).
    pub fn set_port_prefs(&self, prefs: PortPrefs) {
        let changed = self.dial.prefs() != prefs;
        self.dial.set_prefs(prefs);
        if changed && let Some(n) = lock(&self.state).redial.clone() {
            n.notify_one();
        }
    }

    /// The running game stream's dialling, for the page (`None`: no game stream).
    pub fn dial_view(&self) -> Option<DialView> {
        let v = lock(&self.state).dial_view.clone()?;
        let out = lock(&v).clone();
        Some(out)
    }

    /// Hold a typed passphrase for the streamed channel (memory only, this app session), or
    /// forget it (`None`). The live loop uses it from its next attempt. Refused without a
    /// stream target, or for a value the game's service cannot take (the reason names no part
    /// of the value).
    pub fn set_typed_passphrase(&self, value: Option<&str>) -> Result<(), String> {
        let Some(t) = self.target() else {
            return Err(
                "Start Live telemetry for a channel first, then type the passphrase.".into(),
            );
        };
        match value {
            None => self.dial.clear_typed(),
            Some(v) => {
                let p = starorg_telemetry::client::Passphrase::parse(v)
                    .map_err(|e| format!("Not used: {e}."))?;
                self.dial.set_typed(&Self::live_key(&t), Some(p));
            }
        }
        Ok(())
    }

    /// The page's view of the running game stream's dialling (`None`: no game stream).
    pub fn discovery(&self) -> Option<crate::contract::telemetry::TelemetryDiscovery> {
        let key = self.target().map(|t| Self::live_key(&t));
        let typed = key.as_deref().is_some_and(|k| self.dial.has_typed(k));
        let remembered = key.as_deref().is_some_and(|k| self.dial.has_remembered(k));
        self.dial_view()
            .map(|v| crate::contract::telemetry::TelemetryDiscovery::of(v, typed, remembered))
    }

    /// The channel key of a target, as the dial memory keys it.
    pub fn channel_key(target: &ChannelRef) -> String {
        Self::live_key(target)
    }

    /// While stream `session` runs: every [`STALE_CHECK`], a stream with no recent frame
    /// empties `active_now` and advances the context without a frame ([`stale_context`]),
    /// sending the context when it differs from the last one sent from here. Ends with the
    /// session.
    fn watch_stale(&self, session: u64) {
        let state = self.state.clone();
        let lan = self.lan_tap.clone();
        let signals = self.signals.clone();
        // Without the thread, reads (`alerts_view`) still empty `active_now`.
        let _ = std::thread::Builder::new()
            .name("starorg-telemetry-stale".into())
            .spawn(move || {
                let mut sent = None;
                loop {
                    std::thread::sleep(STALE_CHECK);
                    let (ctx, sink) = {
                        let mut r = lock(&state);
                        if r.session != session {
                            return;
                        }
                        (
                            stale_context(&mut r, now_ms() as f64 / 1000.0),
                            r.sink.clone(),
                        )
                    };
                    let Some(ctx) = ctx else {
                        // Fresh frames carry the context; after them it is sent again.
                        sent = None;
                        continue;
                    };
                    signals.stale(session, now_ms());
                    if sent.as_ref() == Some(&ctx) {
                        continue;
                    }
                    sent = Some(ctx.clone());
                    // No screen attached: nothing to send (it gets the context on attach).
                    if sink.is_none() && !lan_on(&lan) {
                        continue;
                    }
                    deliver_event(
                        &lan,
                        sink.as_ref(),
                        TelemetryEvent {
                            session,
                            status: None,
                            frame: None,
                            replay: None,
                            alerts: Vec::new(),
                            gamelog: None,
                            context: Some(ctx),
                        },
                    );
                }
            });
    }

    /// Stream the synthetic generator: about 20 frames a second like the game, throttled to
    /// the UI rate like a real stream (a thread of its own; no game, no socket).
    pub fn start_mock(&self, target: ChannelRef, sink: Sink) {
        let schema = Arc::new(mock::schema());
        let game = Arc::new(Mutex::new(MockGame::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let session = {
            let mut r = lock(&self.state);
            let key = Self::live_key(&target);
            let session = self.begin(&mut r, Some(target), key, &sink, "mock");
            r.source = Some(Source::Mock {
                schema: schema.clone(),
                game: game.clone(),
            });
            r.link = LinkStatus::Connecting;
            r.task = Some(Task::Thread(stop.clone()));
            session
        };
        let host = self.clone();
        let started = std::thread::Builder::new()
            .name("starorg-telemetry-mock".into())
            .spawn(move || {
                let t0 = Instant::now();
                let send = |ev| !stop.load(Ordering::Relaxed) && host.forward(session, ev);
                if !send(LiveEvent::Status(LinkStatus::Connecting))
                    || !send(LiveEvent::Status(LinkStatus::Connected))
                {
                    return;
                }
                let mut seq = 0u64;
                loop {
                    // The game sends about 20 a second; every second one reaches the UI.
                    std::thread::sleep(UI_INTERVAL);
                    seq += 2;
                    let st = lock(&game).state;
                    let f = mock_frame(&schema, seq, t0.elapsed().as_secs_f64(), &st);
                    if !send(LiveEvent::Frame(Box::new(f))) {
                        return;
                    }
                }
            });
        if let Err(e) = started {
            let mut r = lock(&self.state);
            if r.session == session {
                r.link = LinkStatus::Unreachable {
                    reason: format!("cannot start the mock stream: {e}"),
                };
            }
        }
    }

    /// Tests: a session of the game's own stream without a socket; its events go in through
    /// [`Self::test_forward`].
    #[cfg(test)]
    pub(crate) fn test_live_game(&self, target: ChannelRef, sink: &Sink) -> u64 {
        let mut r = lock(&self.state);
        let key = Self::live_key(&target);
        let session = self.begin(&mut r, Some(target), key, sink, "grpc 127.0.0.1:2942");
        r.source = Some(Source::Game {
            schema: Arc::new(mock::schema()),
            conn: Arc::new(Mutex::new(Some((
                LoopbackAddr::new("127.0.0.1", 2942).expect("loopback"),
                None,
            )))),
        });
        r.link = LinkStatus::Connecting;
        session
    }

    /// Tests: one event of stream `session`, as the live task hands it on.
    #[cfg(test)]
    pub(crate) fn test_forward(&self, _sink: &Sink, session: u64, ev: LiveEvent) -> bool {
        self.forward(session, ev)
    }

    /// Stop the stream or replay (if any). The gate keeps its switch; its action list goes.
    /// The history stays for the same channel; a replay's goes. A typed passphrase is
    /// forgotten whenever the stream ends, whoever stops it.
    pub fn stop(&self) {
        self.dial.clear_typed();
        let mut r = lock(&self.state);
        if r.sink.is_some() && r.target.is_some() {
            r.last_seen = r.target.clone();
        }
        if let Some(t) = r.task.take() {
            t.stop();
        }
        self.relay_feed(r.session, RelayFeed::Ended);
        lock(&self.rec).close(r.session);
        lock(&self.usage).end_stream();
        if let Some(g) = r.gamelog.take() {
            g.stop();
        }
        r.sink = None;
        if r.target.is_some() || r.source.is_some() || r.replay.is_some() {
            r.session += 1;
        }
        if r.replay.take().is_some() {
            lock(&self.history).clear();
            r.history_of = None;
        }
        r.target = None;
        r.source = None;
        r.dial_view = None;
        r.redial = None;
        r.link = LinkStatus::Disabled;
        r.actions_error = None;
        r.gate.clear_actions();
        r.alerts.engine.reset();
        r.context = LiveContext::default();
        // Under the state lock, like `begin`: no frame of the stopped stream gets in after.
        self.signals.stop(now_ms());
        drop(r);
        self.hub.set_gamelog(None, &[]);
        self.hub.end();
    }

    /// The channel a background consumer (telemetry bridge, stream overlay, a held LAN view
    /// device) wants streamed with the screen closed (`None`: none).
    /// Only records the wish: the backend starts or stops the stream
    /// (`TelemetryBackend::telemetry_bridge_sync`). Ignored once the app is quitting.
    pub fn set_background(&self, target: Option<ChannelRef>) {
        let mut r = lock(&self.state);
        if !r.closed {
            r.background = target;
        }
    }

    /// The channel a background consumer wants streamed with the screen closed.
    pub fn background(&self) -> Option<ChannelRef> {
        lock(&self.state).background.clone()
    }

    /// The channel a window streamed last (`None`: none since the app started).
    pub fn last_seen(&self) -> Option<ChannelRef> {
        lock(&self.state).last_seen.clone()
    }

    /// The running stream is one to keep: a window shows it, or it is connected to its game. One
    /// that only waits for its game gives way when another channel's game runs.
    pub fn settled(&self) -> bool {
        let r = lock(&self.state);
        r.target.is_some() && (r.sink.is_some() || matches!(r.link, LinkStatus::Connected))
    }

    /// A screen is attached to the running stream or replay (its sink gets the events).
    pub fn attached(&self) -> bool {
        lock(&self.state).sink.is_some()
    }

    /// Tests: the stream of `target` runs for a background consumer alone and its start is
    /// over. The sync pass that starts it (`bridge_sync_pass`) starts it with a sink of its own
    /// and detaches that sink after, so the channel alone, seen from another thread, does not
    /// say the start is over (a window would still seem attached).
    #[cfg(test)]
    pub(crate) fn runs_detached(&self, target: &ChannelRef) -> bool {
        let r = lock(&self.state);
        r.target.as_ref() == Some(target) && r.sink.is_none()
    }

    /// The channel streamed to the screen (`None` while none is attached).
    pub fn screen_target(&self) -> Option<ChannelRef> {
        let r = lock(&self.state);
        r.sink.as_ref().and(r.target.clone())
    }

    /// The link state as the screen sees it (`Disabled` while none is attached).
    pub fn screen_link(&self) -> LinkStatus {
        let r = lock(&self.state);
        if r.sink.is_some() {
            r.link.clone()
        } else {
            LinkStatus::Disabled
        }
    }

    /// The screen lets go of the stream, which goes on for the bridge: only when the live
    /// stream of the bridge's channel ([`Self::set_background`]) runs, not a replay. Its
    /// events then reach the hub (and the history, alerts and relay) but no window, and its
    /// recording, if any, ends. False (nothing changed) otherwise; the caller stops it then.
    pub fn detach(&self) -> bool {
        self.detach_if(None)
    }

    /// The sync pass lets go of the stream it started for a background consumer with its own
    /// sink `own`, as [`Self::detach`] does; a window's sink (a window that took the stream over
    /// meanwhile) is never let go: then nothing changes and the stream is kept (true).
    pub fn detach_own(&self, own: &Sink) -> bool {
        self.detach_if(Some(own))
    }

    fn detach_if(&self, own: Option<&Sink>) -> bool {
        let mut r = lock(&self.state);
        if let Some(own) = own
            && r.sink.as_ref().is_some_and(|s| !Arc::ptr_eq(s, own))
        {
            return true;
        }
        let keep = !r.closed
            && r.replay.is_none()
            && r.source.is_some()
            && r.target.is_some()
            && r.target == r.background;
        if !keep {
            return false;
        }
        r.sink = None;
        if own.is_none() {
            r.last_seen = r.target.clone();
        }
        lock(&self.rec).finish();
        true
    }

    /// The screen takes over the stream of `target` already running for the bridge alone,
    /// instead of starting it again (the bridge's clients see no gap). The sink gets the link
    /// state, the context and the Game.log view at once. False when no such stream runs (a
    /// stream without a schema is started again: the schema may be there now).
    pub fn attach(&self, target: &ChannelRef, sink: Sink) -> bool {
        let ev = {
            let mut r = lock(&self.state);
            let ok = !r.closed
                && r.sink.is_none()
                && r.replay.is_none()
                && r.source.is_some()
                && r.target.as_ref() == Some(target);
            if !ok {
                return false;
            }
            r.sink = Some(sink.clone());
            self.now_event(&mut r)
        };
        deliver_event(&self.lan_tap, Some(&sink), ev);
        true
    }

    /// Send the attached screen's sink the link state, the context and the Game.log view now,
    /// as [`Self::attach`] does: a second window joined the running stream and gets what the
    /// first one already has (both send only changes after that). False with no live stream
    /// attached (a replay sends its own events).
    pub fn resend(&self) -> bool {
        let (ev, sink) = {
            let mut r = lock(&self.state);
            let ok = !r.closed && r.replay.is_none() && r.source.is_some();
            let Some(sink) = r.sink.clone().filter(|_| ok) else {
                return false;
            };
            (self.now_event(&mut r), sink)
        };
        deliver_event(&self.lan_tap, Some(&sink), ev);
        true
    }

    /// The link state, context and Game.log view of the running stream, as one event.
    fn now_event(&self, r: &mut Running) -> TelemetryEvent {
        let now = now_ms() as f64 / 1000.0;
        let context = stale_context(r, now).unwrap_or_else(|| r.context.tracker.view());
        let rev = lock(&self.sessions).revision;
        let urev = lock(&self.usage).revision;
        let gamelog = r.gamelog.as_ref().map(|g| lock(&g.shared).view(rev, urev));
        TelemetryEvent {
            session: r.session,
            status: Some(r.link.clone()),
            frame: None,
            replay: None,
            alerts: Vec::new(),
            gamelog: gamelog.map(Box::new),
            context: Some(context),
        }
    }

    /// The app quits: everything stops for good, the bridge's wish and its server included.
    pub fn shutdown(&self) {
        {
            let mut r = lock(&self.state);
            r.closed = true;
            r.background = None;
        }
        self.bridge.shutdown();
        self.lan.shutdown();
        self.overlay.shutdown();
        self.stop();
    }

    /// The app is quitting ([`Self::shutdown`]).
    pub fn closed(&self) -> bool {
        lock(&self.state).closed
    }

    /// Play recording `name` into `sink` in place of a stream (from the start, playing, at
    /// speed 1). Fails when it cannot be read or holds no frame; a running stream then goes
    /// on.
    pub fn start_replay(&self, name: &str, sink: Sink) -> Result<TelemetryReplayState, String> {
        if !record::valid_name(name) {
            return Err(format!("{name} is not a recording"));
        }
        // A replay replaces the game stream: its typed passphrase goes with it.
        self.dial.clear_typed();
        let (dir, mock) = {
            let mut rec = lock(&self.rec);
            // The file being written is closed first, so the replay reads all of it.
            if rec.recording().as_deref() == Some(name) {
                rec.finish();
            }
            let m = rec.mock.iter().find(|m| m.name == name).cloned();
            (rec.dir.clone(), m)
        };
        let src: Box<dyn ReplaySource> = match dir {
            Some(d) => {
                let p = record::path_of(&d, name).map_err(|e| e.to_string())?;
                Box::new(FileReplay::open(&p).map_err(|e| format!("{name} cannot be read: {e}"))?)
            }
            None => {
                let m = mock.ok_or_else(|| format!("No recording {name}"))?;
                Box::new(SyntheticReplay::new(
                    m.started_ms.unwrap_or(0),
                    m.duration_ms.unwrap_or(0),
                ))
            }
        };
        if src.is_empty() {
            return Err(format!("{name} holds no frame to replay"));
        }
        let ctl = Arc::new(Mutex::new(ReplayCtl {
            name: name.to_owned(),
            start_ms: src.start_ms(),
            duration_ms: src.duration_ms(),
            position_ms: 0,
            playing: true,
            speed: 1.0,
            ended: false,
            seek: Some(0),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let session = {
            let mut r = lock(&self.state);
            let session = self.begin(
                &mut r,
                None,
                format!("replay {name}"),
                &sink,
                &format!("replay {name}"),
            );
            // A replay always starts on an empty history (its own times).
            lock(&self.history).clear();
            r.link = LinkStatus::Disabled;
            r.replay = Some(ctl.clone());
            r.task = Some(Task::Thread(stop.clone()));
            session
        };
        let state = lock(&ctl).state();
        let host = self.clone();
        let started = std::thread::Builder::new()
            .name("starorg-telemetry-replay".into())
            .spawn(move || host.play(src, &ctl, &stop, &sink, session));
        if let Err(e) = started {
            self.stop();
            return Err(format!("cannot start the replay: {e}"));
        }
        Ok(state)
    }

    /// Pause, play, seek or change the speed of the replay.
    pub fn replay_control(
        &self,
        playing: Option<bool>,
        seek_ms: Option<u64>,
        speed: Option<f64>,
    ) -> Result<TelemetryReplayState, String> {
        let ctl = lock(&self.state)
            .replay
            .clone()
            .ok_or_else(|| "No replay is playing.".to_owned())?;
        let mut c = lock(&ctl);
        if let Some(s) = speed {
            c.speed = replay::clamp_speed(s);
        }
        if let Some(ms) = seek_ms {
            let ms = ms.min(c.duration_ms);
            c.seek = Some(ms);
            c.position_ms = ms;
            c.ended = false;
        }
        if let Some(p) = playing {
            if p && c.ended {
                // Play at the end starts over.
                c.seek = Some(0);
                c.position_ms = 0;
                c.ended = false;
            }
            c.playing = p;
        }
        Ok(c.state())
    }

    /// Fill the history with up to its length of samples before frame `upto` (after a seek,
    /// so the graphs show what led there). Reads at most one frame a history interval.
    fn prefill(&self, src: &mut dyn ReplaySource, upto: usize) {
        let mut h = lock(&self.history);
        h.clear();
        let span = starorg_telemetry::history::HISTORY_LEN as u64
            * starorg_telemetry::history::HISTORY_INTERVAL.as_millis() as u64;
        let t_end = src.t_ms(upto);
        let from = src.index_at(t_end.saturating_sub(span).saturating_sub(src.start_ms()));
        let step = starorg_telemetry::history::HISTORY_INTERVAL.as_millis() as u64;
        let mut next = 0u64;
        for i in from..upto {
            let t = src.t_ms(i);
            if t < next {
                continue;
            }
            if let Some(raw) = src.frame(i) {
                h.push(t, &Snapshot::from_json(&raw));
                next = t + step;
            }
        }
    }

    /// The replay's event (dropped when a newer session started; then false).
    fn emit_replay(
        &self,
        sink: &Sink,
        session: u64,
        mut frame: Option<Frame>,
        state: TelemetryReplayState,
    ) -> bool {
        if lock(&self.state).session != session {
            return false;
        }
        // A recording keeps no floor: the current build's game data gives it.
        if let Some(f) = &mut frame {
            self.put_game_data(session, f);
        }
        // The bridge serves a replay as the source does (`replay <name>`, streaming).
        if let Some(f) = &frame {
            self.hub.push_frame(&f.raw);
            // A replay has no alerts and no context tracker: the mode is the frame's own.
            use starorg_telemetry::context::{Memo, context_of};
            use starorg_telemetry::publish::{FrameInput, frame_batch};
            let ctx = context_of(Some(&f.raw), true, &Memo::default()).ctx;
            let context = crate::contract::telemetry::TelemetryContext {
                mode: ctx.mode,
                vehicle_type: ctx.vehicle_type,
                ship: ctx.ship,
                master: ctx.master,
                since: None,
            };
            let recharge = self.recharge(session, f);
            let batch = frame_batch(
                starorg_telemetry::controls::embedded(),
                FrameInput {
                    frame: f,
                    context: &context,
                    alerts: None,
                    log_armistice: None,
                    jump: self.signals.jump(session, f.snapshot.ship.as_ref()),
                    recharge: &recharge,
                },
            );
            self.signals.frame(
                session,
                Arc::new(f.raw.clone()),
                crate::bridge::mask_frame,
                batch,
                // The rules do not read a recording: the screens' alerts have no data.
                None,
                f.received_ms,
            );
        }
        deliver_event(
            &self.lan_tap,
            Some(sink),
            TelemetryEvent {
                session,
                status: None,
                frame: frame.map(Box::new),
                replay: Some(state),
                alerts: Vec::new(),
                gamelog: None,
                context: None,
            },
        );
        true
    }

    /// The player: frames at their recorded pace (gaps cut to [`replay::MAX_GAP_MS`]) divided
    /// by the speed; at most [`UI_INTERVAL`] apart to the UI, every frame into the history.
    fn play(
        &self,
        mut src: Box<dyn ReplaySource>,
        ctl: &Mutex<ReplayCtl>,
        stop: &AtomicBool,
        sink: &Sink,
        session: u64,
    ) {
        const TICK: Duration = Duration::from_millis(40);
        let n = src.len();
        let mut i = 0usize;
        let mut next_at = Instant::now();
        let mut last_emit: Option<Instant> = None;
        let mut seen = (true, 1.0f64);
        while !stop.load(Ordering::Relaxed) {
            let (playing, speed, seek) = {
                let mut c = lock(ctl);
                (c.playing, c.speed, c.seek.take())
            };
            if let Some(ms) = seek {
                i = src.index_at(ms);
                self.prefill(src.as_mut(), i);
                let f = src.ui_frame(i);
                let state = {
                    let mut c = lock(ctl);
                    c.position_ms = src.t_ms(i).saturating_sub(src.start_ms());
                    c.state()
                };
                if let Some(f) = &f {
                    lock(&self.history).push(f.received_ms, &f.snapshot);
                    self.keep_latest(f, Some(session));
                }
                if !self.emit_replay(sink, session, f, state) {
                    return;
                }
                last_emit = Some(Instant::now());
                seen = (playing, speed);
                i += 1;
                next_at = Instant::now() + Self::gap(src.as_ref(), i, speed);
                continue;
            }
            if (playing, speed) != seen {
                seen = (playing, speed);
                let state = lock(ctl).state();
                if !self.emit_replay(sink, session, None, state) {
                    return;
                }
                next_at = Instant::now();
            }
            if !playing {
                std::thread::sleep(TICK);
                continue;
            }
            if i >= n {
                let state = {
                    let mut c = lock(ctl);
                    c.playing = false;
                    c.ended = true;
                    c.position_ms = c.duration_ms;
                    c.state()
                };
                seen = (false, speed);
                if !self.emit_replay(sink, session, None, state) {
                    return;
                }
                continue;
            }
            let now = Instant::now();
            if now < next_at {
                std::thread::sleep((next_at - now).min(TICK));
                continue;
            }
            let f = src.ui_frame(i);
            let state = {
                let mut c = lock(ctl);
                c.position_ms = src.t_ms(i).saturating_sub(src.start_ms());
                c.state()
            };
            if let Some(f) = &f {
                lock(&self.history).push(f.received_ms, &f.snapshot);
                self.keep_latest(f, Some(session));
            }
            let due = last_emit.is_none_or(|l| l.elapsed() >= UI_INTERVAL) || i + 1 == n;
            if due && f.is_some() {
                if !self.emit_replay(sink, session, f, state) {
                    return;
                }
                last_emit = Some(now);
            } else if let Some(f) = &f {
                // A hit between two frames that are shown counts too.
                self.recharge(session, f);
            }
            i += 1;
            next_at = now + Self::gap(src.as_ref(), i, speed);
        }
    }

    /// How long to wait before frame `i` (0 for the first and past the end).
    fn gap(src: &dyn ReplaySource, i: usize, speed: f64) -> Duration {
        if i == 0 || i >= src.len() {
            return Duration::ZERO;
        }
        let ms = src
            .t_ms(i)
            .saturating_sub(src.t_ms(i - 1))
            .min(replay::MAX_GAP_MS);
        Duration::from_secs_f64(ms as f64 / 1000.0 / replay::clamp_speed(speed))
    }

    /// The user's Game.log watches ("Game log watches" in Settings): the running reader takes
    /// them from its next line on, and so does the next one.
    pub fn set_log_watches(&self, watches: Vec<LogWatch>) {
        let r = lock(&self.state);
        if let Some(g) = &r.gamelog {
            lock(&g.shared).log.set_watches(&watches);
        }
        *lock(&self.log_watches) = watches;
    }

    /// Every line of the channel's own Game.log also goes to a tap `make` makes (`None`: to no
    /// one), from the next read on, and so with every later reader. The synthetic lines never
    /// do. Does not wait for a running read, and does not turn the reader on.
    #[cfg(feature = "sandbox")]
    pub fn set_log_tap(&self, make: Option<MakeLogTap>) {
        let mut wanted = lock(&self.log_tap.make);
        *wanted = make;
        self.log_tap.changes.fetch_add(1, Ordering::Release);
    }

    /// A sandboxed plugin that runs takes the log's lines: with Game.log reading on it wants the
    /// stream in the background, which is what reads the log (`background_choice`).
    pub fn log_is_wanted(&self) -> bool {
        #[cfg(feature = "sandbox")]
        return lock(&self.log_tap.make).is_some();
        #[cfg(not(feature = "sandbox"))]
        false
    }

    /// Follow `source` for the current stream (`None` stops the reader). `people`: keep the
    /// handles Game.log names; `sessions`: "Shard history", ended stints go to the history file
    /// and `logbackups/` is read in; `missions`: follow the contracts in memory
    /// ([`Self::missions_view`]). The same source and choices keep the running reader; a
    /// change starts over from the file's start (everything held is dropped). Without a stream
    /// (`telemetry_start` not called) nothing starts.
    pub fn set_gamelog(
        &self,
        source: Option<GameLogSource>,
        people: bool,
        sessions: bool,
        missions: bool,
    ) {
        let mut r = lock(&self.state);
        if let (Some(g), Some(s)) = (&r.gamelog, &source)
            && g.source == *s
            && g.people == people
            && g.sessions == sessions
            && g.missions.is_some() == missions
        {
            return;
        }
        if let Some(g) = r.gamelog.take() {
            g.stop();
            self.hub.set_gamelog(None, &[]);
            self.signals.log_off(r.session, now_ms());
        }
        let Some(source) = source else {
            return;
        };
        if r.target.is_none() {
            return;
        }
        let fold = missions.then(|| {
            let f = SharedMissions::default();
            // A Clear made before (this run or an earlier one) holds for the log read again.
            if let Some(c) = lock(&self.mission_runs).cleared_ms() {
                f.set_cleared(c);
            }
            f
        });
        let mut log = GameLog::new(people);
        log.set_watches(&lock(&self.log_watches));
        if let Some(m) = &fold {
            log.set_hook(Box::new(m.clone()));
        }
        // The backups to read in are listed before the reader starts, so the views count them
        // from the start: never "none left" (and a history revision taken as final) before
        // the reader has looked. A listing only; the reader opens them.
        let backfill = match &source {
            GameLogSource::Channel(dir) if sessions => Backfill::plan(
                stints::backups_dir(dir).as_deref(),
                &mut lock(&self.sessions),
            ),
            _ => Backfill::default(),
        };
        // "Missions": the same backups into the mission run history (its own marks and Clear).
        let mission_backfill = match &source {
            GameLogSource::Channel(dir) if missions => MissionBackfill::plan(
                stints::backups_dir(dir).as_deref(),
                &mut lock(&self.mission_runs),
            ),
            _ => MissionBackfill::default(),
        };
        let shared = Arc::new(Mutex::new(GameLogShared {
            log,
            #[cfg(feature = "sandbox")]
            tap: self.log_tap.clone(),
            #[cfg(feature = "sandbox")]
            tap_seen: 0,
            source: match source {
                GameLogSource::Channel(_) => "game_log",
                GameLogSource::Mock => "mock",
            },
            found: false,
            behind: false,
            rotations: 0,
            backfill_pending: backfill.pending() as u32,
            missions_backfill_pending: mission_backfill.pending() as u32,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let session = r.session;
        let state = self.state.clone();
        let store = self.sessions.clone();
        let use_store = self.usage.clone();
        let runs = self.mission_runs.clone();
        let relay = self.relay.clone();
        let lan = self.lan_tap.clone();
        let hub = self.hub.clone();
        let signals = self.signals.clone();
        let inputs = self.farm_inputs.clone();
        let (sh, st, src, fl) = (shared.clone(), stop.clone(), source.clone(), fold.clone());
        let started = std::thread::Builder::new()
            .name("starorg-telemetry-gamelog".into())
            .spawn(move || {
                Self::run_gamelog(
                    &state,
                    &sh,
                    &st,
                    session,
                    src,
                    people,
                    sessions,
                    fl,
                    (backfill, mission_backfill),
                    &store,
                    &use_store,
                    &runs,
                    &relay,
                    &lan,
                    &hub,
                    &signals,
                    &inputs,
                )
            });
        if started.is_ok() {
            r.gamelog = Some(GameLogTask {
                source,
                people,
                sessions,
                missions: fold,
                stop,
                shared,
            });
        }
    }

    /// The reader thread: poll, fold, send the view when it changed (at most every
    /// [`GAMELOG_EMIT`]) to the screen's sink while one is attached and to the bridge hub;
    /// ends when stopped or when a newer stream started. With `sessions`
    /// ("Shard history" on), shard stints that end go to the join history, and one chunk of a
    /// `logbackups/` file is read in per poll until the newest backups are all in; without it
    /// nothing is written and no backup is opened. With `missions` (the fold, "Missions" on),
    /// the runs that ended go to the mission run history `runs` once per poll. With
    /// `sessions` and the channel's own Game.log (never the synthetic lines), menu and arena
    /// time, launches, matches and flights go to the long-term totals `usage` (written at most
    /// once a minute, and when the reader stops). The two backup plans (join history, mission
    /// run history) are listed by the caller before the thread starts.
    #[allow(clippy::too_many_arguments)]
    fn run_gamelog(
        state: &Mutex<Running>,
        shared: &Mutex<GameLogShared>,
        stop: &AtomicBool,
        session: u64,
        source: GameLogSource,
        people: bool,
        sessions: bool,
        missions: Option<SharedMissions>,
        (mut backfill, mut mission_backfill): (Backfill, MissionBackfill),
        store: &Mutex<Store>,
        usage: &Mutex<UsageStore>,
        runs: &Mutex<RunStore>,
        relay: &Mutex<Option<RelayTap>>,
        lan: &Mutex<Option<crate::lan::LanTap>>,
        hub: &BridgeHub,
        signals: &crate::signal_feed::SignalFeed,
        inputs: &Mutex<FarmInputs>,
    ) {
        let now = || now_ms() as i64;
        // However the reader ends, what the totals gained is written.
        struct FlushUsage<'a>(&'a Mutex<UsageStore>);
        impl Drop for FlushUsage<'_> {
            fn drop(&mut self) {
                lock(self.0).flush();
            }
        }
        let _flush = FlushUsage(usage);
        let mut tail = match &source {
            GameLogSource::Channel(dir) => Some(gamelog::tail::Tail::for_channel(dir)),
            GameLogSource::Mock => None,
        };
        if tail.is_none() {
            let mut g = lock(shared);
            for l in gamelog::mock::session_lines(now(), people) {
                g.log.fold_line(&l);
            }
            if missions.is_some() {
                for l in gamelog::mock::mission_lines(now())
                    .into_iter()
                    .chain(gamelog::mock::summary_lines(now()))
                {
                    g.log.fold_line(&l);
                }
            }
            g.log.end_poll(now());
            g.found = true;
        }
        let mut sent: Option<(u64, u64, u64)> = None;
        // The newest event seen by the event rules.
        let mut last_seq = 0u64;
        let mut last_emit: Option<Instant> = None;
        let mut last_mock = Instant::now();
        let mut mock_i = 0u64;
        // The farm's ready alert: each stage of each farmed cooldown once (the first check
        // only stores what it sees).
        let mut ready = ReadyTracker::default();
        let mut last_ready: Option<Instant> = None;
        // `mission.*` on the signal bus, from the same fold and cooldowns the panels read.
        let mut last_mission_signals: Option<Instant> = None;
        // `game.log.*` on the signal bus: counts, times and states only.
        let mut log_signals = LogSignals::default();
        while !stop.load(Ordering::Relaxed) {
            let more = match &mut tail {
                Some(t) => {
                    // File IO first, without the lock; then fold under it.
                    let r = t.read();
                    let mut g = lock(shared);
                    #[cfg(feature = "sandbox")]
                    g.sync_tap();
                    gamelog::tail::apply(&r, &mut g.log, now());
                    g.found = t.found;
                    g.behind = r.more;
                    g.rotations = t.rotations;
                    r.more
                }
                None => {
                    let mut g = lock(shared);
                    if last_mock.elapsed() >= GAMELOG_MOCK_EVERY {
                        last_mock = Instant::now();
                        mock_i += 1;
                        let l = gamelog::mock::ambient_line(mock_i, now());
                        g.log.fold_line(&l);
                    }
                    g.log.end_poll(now());
                    false
                }
            };
            // The long-term totals (dropped with Shard history off, and for the mock's lines).
            let pieces = lock(shared).log.drain_usage();
            if sessions && matches!(source, GameLogSource::Channel(_)) {
                let mut u = lock(usage);
                u.apply(pieces, now());
                u.tick(now());
            }
            // Ended stints into the history (dropped with Shard history off); then one chunk of
            // a backup (file IO unlocked).
            let ended = lock(shared).log.drain_stints();
            if sessions {
                if !ended.is_empty() {
                    lock(store).add(ended, None);
                }
                if !backfill.is_done() {
                    match backfill.step() {
                        Some(Step::Read(rows, mark)) => {
                            lock(store).add(rows, Some(mark));
                        }
                        Some(Step::Failed(mark)) => lock(store).failed(mark),
                        None => {}
                    }
                    lock(shared).backfill_pending = backfill.pending() as u32;
                }
            }
            // Runs that ended into the mission run history (the fold's lock, then the file's).
            // Then one chunk of a backup into it (file IO unlocked); a Clear meanwhile holds.
            if let Some(m) = &missions {
                // Stale open contracts go while no panel reads the view too.
                m.prune(now());
                let done = m.drain_finished();
                if !done.is_empty() {
                    lock(runs).add(done);
                }
                if !mission_backfill.is_done() {
                    if let Some(c) = lock(runs).cleared_ms() {
                        mission_backfill.set_cleared(c);
                    }
                    match mission_backfill.step() {
                        Some(mission_backfill::Step::Read(rows, mark)) => {
                            lock(runs).add_read(rows, mark);
                        }
                        Some(mission_backfill::Step::Failed(mark)) => lock(runs).failed(mark),
                        None => {}
                    }
                    lock(shared).missions_backfill_pending = mission_backfill.pending() as u32;
                }
                // A new Game.log (rotation) or new timers: the tracker stores again before it
                // reports; nothing is checked while a long log or the backups are still read
                // (rows that show up then are not "just back"). Every poll, so no catch-up
                // step between two checks is missed.
                let rotations = u64::from(lock(shared).rotations);
                let generation = lock(inputs).generation;
                let settled =
                    ready.settle(rotations, generation, more || !mission_backfill.is_done());
                if settled && last_ready.is_none_or(|t| t.elapsed() >= READY_EVERY) {
                    last_ready = Some(Instant::now());
                    let alerts = Self::ready_alerts(m, runs, inputs, &mut ready, state, session);
                    signals.alerts(session, &alerts.told, &alerts.seen, now_ms());
                    let alerts = alerts.told;
                    if !alerts.is_empty() {
                        hub.push_alerts(&alerts);
                        let sink = lock(state).sink.clone();
                        if sink.is_some() || lan_on(lan) {
                            let mut e = TelemetryEvent::of_alerts(session);
                            e.alerts = alerts;
                            deliver_event(lan, sink.as_ref(), e);
                        }
                    }
                }
                // The mission signals (docs/plans/specs/v2-signals.md): what the fold already
                // holds, at most every READY_EVERY; no lock is held while publishing.
                if last_mission_signals.is_none_or(|t| t.elapsed() >= READY_EVERY) {
                    last_mission_signals = Some(Instant::now());
                    let now = now_ms() as i64;
                    let (v, c, _) = Self::farm(m, runs, inputs, now);
                    signals.missions(session, Some(&v), Some(&c), now_ms());
                }
            }
            // Not while a long log is still read in: what it says then is the past.
            if !more {
                let (log_now, written, found) = {
                    let g = lock(shared);
                    (g.log.log_now(), g.log.written_ms(), g.found)
                };
                let live = lock(state).context.last_frame.is_some_and(|t| {
                    t.elapsed().as_secs_f64() <= starorg_telemetry::controls::STALE_S
                });
                let closed = !found || gamelog::missions::game_closed(written, live, now());
                let contracts = missions.as_ref().map(SharedMissions::marks);
                let (batch, fired) = log_signals.step(&log_now, contracts.as_ref(), closed, now());
                if let Some(b) = batch {
                    signals.log(session, stop, b, now_ms());
                }
                let alerts: Vec<Alert> = if fired.is_empty() {
                    Vec::new()
                } else {
                    let mut r = lock(state);
                    if stop.load(Ordering::Relaxed) || r.session != session {
                        return;
                    }
                    let at = now_ms();
                    fired
                        .iter()
                        // The others have an event of their own, which sounds below.
                        .filter(|f| own_event(&f.event))
                        .flat_map(|f| {
                            r.alerts
                                .event(&EventInput::from_mark(f), at as f64 / 1000.0, at)
                                .told
                        })
                        .collect()
                };
                if !alerts.is_empty() {
                    let sink = lock(state).sink.clone();
                    if sink.is_some() || lan_on(lan) {
                        let mut e = TelemetryEvent::of_alerts(session);
                        e.alerts = alerts;
                        deliver_event(lan, sink.as_ref(), e);
                    }
                }
            }
            let rev = lock(store).revision;
            let urev = lock(usage).revision;
            let due = last_emit.is_none_or(|t| t.elapsed() >= GAMELOG_EMIT);
            let view = {
                let g = lock(shared);
                let v = (g.log.version(), rev, urev);
                (due && sent != Some(v)).then(|| (v, g.view(rev, urev)))
            };
            if let Some((v, view)) = view {
                // New events through the event rules (an old one, of a log read from its
                // start, fires nothing; nobody is told while Notifications is Off).
                let newest = view.events.last().map_or(0, |e| e.seq);
                let fresh: Vec<&gamelog::LogEvent> = if newest < last_seq {
                    Vec::new()
                } else {
                    view.events.iter().filter(|e| e.seq > last_seq).collect()
                };
                last_seq = newest;
                let (Fired { seen, told: alerts }, live_game, sink) = {
                    let mut r = lock(state);
                    if stop.load(Ordering::Relaxed) || r.session != session {
                        return;
                    }
                    let at = now_ms();
                    hub.set_gamelog(
                        Some(&view),
                        &fresh.iter().map(|e| (*e).clone()).collect::<Vec<_>>(),
                    );
                    let mut alerts = Fired::default();
                    for e in &fresh {
                        let e = EventInput::from_log(e);
                        alerts.extend(r.alerts.event(&e, at as f64 / 1000.0, at));
                    }
                    hub.push_alerts(&alerts.told);
                    (
                        alerts,
                        // The channel's own Game.log beside a stream of the game: never the
                        // synthetic lines, never a session without the game's stream.
                        matches!(source, GameLogSource::Channel(_))
                            && matches!(r.source, Some(Source::Game { .. })),
                        r.sink.clone(),
                    )
                };
                // The relay gets only the few values its filter reads, built here.
                // A line of a log read from its start is the past.
                let spawned = live_game
                    && fresh.iter().any(|e| {
                        matches!(
                            e.kind,
                            gamelog::EventKind::Spawned | gamelog::EventKind::Respawned
                        ) && e.t_ms.is_some_and(|t| {
                            now_ms() as f64 / 1000.0 - t as f64 / 1000.0 <= alerts::EVENT_MAX_AGE_S
                        })
                    });
                let feed = live_game.then(|| {
                    let (signals, session) = crate::relay::gamelog_feed(&view);
                    RelayFeed::GameLog(signals, session)
                });
                sent = Some(v);
                last_emit = Some(Instant::now());
                // After the lock block: the armistice flag for frames with no location block,
                // and a pulse for each event alert.
                signals.set_log_armistice(session, Some(view.signals.armistice));
                signals.alerts(session, &alerts, &seen, now_ms());
                if sink.is_some() || lan_on(lan) {
                    let mut e = TelemetryEvent::gamelog(session, view);
                    e.alerts = alerts;
                    deliver_event(lan, sink.as_ref(), e);
                }
                if let Some(feed) = feed {
                    let tap = lock(relay).clone();
                    if let Some(tap) = tap {
                        if spawned {
                            tap(session, RelayFeed::Spawned);
                        }
                        tap(session, feed);
                    }
                }
            }
            // A big log is caught up in steps (4 MiB each, 200 ms apart, so a long Game.log at
            // the screen's open never holds a core while the game runs); otherwise one poll
            // every 500 ms.
            let wait = if more {
                GAMELOG_CATCH_UP
            } else {
                gamelog::tail::POLL
            };
            let until = Instant::now() + wait;
            while Instant::now() < until && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    /// The farm now and the `contract_ready` alerts it fires (none while
    /// the farm is quiet, or on the tracker's first check), each kept in the recent list.
    fn ready_alerts(
        m: &SharedMissions,
        runs: &Mutex<RunStore>,
        inputs: &Mutex<FarmInputs>,
        tracker: &mut ReadyTracker,
        state: &Mutex<Running>,
        session: u64,
    ) -> Fired {
        let now = now_ms() as i64;
        let (_, c, index) = Self::farm(m, runs, inputs, now);
        let reports = tracker.check(&c.farm, now);
        let mut fired = Fired::default();
        if reports.is_empty() {
            return fired;
        }
        let mut r = lock(state);
        if r.session != session {
            return fired;
        }
        let at = now_ms();
        for rep in &reports {
            let e = ready_event(rep, index.as_deref());
            fired.extend(r.alerts.event(&e, at as f64 / 1000.0, at));
        }
        fired
    }

    /// The missions view at `now` and the cooldowns and farm built from it with the saved
    /// timers (the packaged ones until the app hands its own), and the missions index.
    fn farm(
        m: &SharedMissions,
        runs: &Mutex<RunStore>,
        inputs: &Mutex<FarmInputs>,
        now: i64,
    ) -> (MissionsView, MissionCooldowns, Option<Arc<MissionsIndex>>) {
        let v = m.view(now);
        let history = lock(runs).rows();
        let (c, index) = {
            let f = lock(inputs);
            let packaged;
            let table = match &f.table {
                Some(t) => t,
                None => {
                    packaged = CooldownTable::build(
                        &cooldowns::packaged(),
                        &Default::default(),
                        &Default::default(),
                    );
                    &packaged
                }
            };
            let c = mission_cooldowns_of(history, &v, &m.payouts(), table, f.index.as_deref(), now);
            (c, f.index.clone())
        };
        (v, c, index)
    }

    /// What the Game.log reader holds now (`None` while it does not run).
    pub fn gamelog_view(&self) -> Option<GameLogView> {
        let rev = lock(&self.sessions).revision;
        let urev = lock(&self.usage).revision;
        let r = lock(&self.state);
        r.gamelog.as_ref().map(|g| lock(&g.shared).view(rev, urev))
    }

    /// What the missions fold holds now, its stale open contracts dropped first (`None` while
    /// the reader does not run or "Missions" is off), with the run history's revision and the
    /// backups still to read into it. Memory only.
    pub fn missions_view(&self) -> Option<MissionsView> {
        let (m, pending, written) = {
            let r = lock(&self.state);
            let g = r.gamelog.as_ref();
            let (pending, written) = g.map_or((0, None), |g| {
                let s = lock(&g.shared);
                (s.missions_backfill_pending, s.log.written_ms())
            });
            (g.and_then(|g| g.missions.clone()), pending, written)
        };
        let m = m?;
        self.missions_closed_check(&m, written);
        let mut v = m.view(now_ms() as i64);
        v.history_rev = lock(&self.mission_runs).revision;
        v.backfill_pending = pending;
        Some(v)
    }

    /// Only the missions fold's server health (`None` while the reader does not run or
    /// "Missions" is off): the bridge's `/api/missions`.
    pub fn missions_health(
        &self,
    ) -> Option<starorg_telemetry::gamelog::missions::health::ServerHealth> {
        let (m, written) = {
            let r = lock(&self.state);
            let g = r.gamelog.as_ref();
            (
                g.and_then(|g| g.missions.clone()),
                g.and_then(|g| lock(&g.shared).log.written_ms()),
            )
        };
        let m = m?;
        self.missions_closed_check(&m, written);
        Some(m.health(now_ms() as i64))
    }

    /// The game closed or crashed without a leave line (the source's `public()` rule): Game.log
    /// not written for [`starorg_telemetry::gamelog::missions::CLOSED_LOG_AGE_MS`] and no
    /// fresh frame of the game's own stream. Then the fold leaves: open contracts dropped, the
    /// place the menu, the health `unknown`. `written`: Game.log's modification time.
    fn missions_closed_check(&self, m: &SharedMissions, written: Option<i64>) {
        let live = {
            let latest = lock(&self.latest);
            latest.as_ref().is_some_and(|k| {
                k.replay.is_none()
                    && k.at.elapsed().as_secs_f64() <= starorg_telemetry::controls::STALE_S
            })
        };
        let closed =
            starorg_telemetry::gamelog::missions::game_closed(written, live, now_ms() as i64);
        m.game_closed_if(closed);
    }

    /// `actor.state.tracked_contract` of the latest live frame (the missions' tracked
    /// contract overlay): `None` with no frame, a replay's frame (another time than the
    /// Game.log being read), a frame older than [`starorg_telemetry::controls::STALE_S`], or
    /// none in it. A copy of that part only; nothing is kept.
    pub fn tracked_contract(&self) -> Option<serde_json::Value> {
        let latest = lock(&self.latest);
        let k = latest.as_ref().filter(|k| k.replay.is_none())?;
        if k.at.elapsed().as_secs_f64() > starorg_telemetry::controls::STALE_S {
            return None;
        }
        starorg_telemetry::gamelog::missions::tracked::tracked_of(&k.raw).cloned()
    }

    /// The People panel's Clear: every person held goes (your own handle stays, so later
    /// lines naming you are still not listed).
    pub fn clear_people(&self) -> Option<GameLogView> {
        let rev = lock(&self.sessions).revision;
        let urev = lock(&self.usage).revision;
        let r = lock(&self.state);
        r.gamelog.as_ref().map(|g| {
            let mut s = lock(&g.shared);
            s.log.clear_people();
            s.view(rev, urev)
        })
    }

    /// Every handle the reader holds (yours and others'): the diagnostics text replaces them.
    pub fn gamelog_handles(&self) -> Vec<String> {
        let r = lock(&self.state);
        r.gamelog
            .as_ref()
            .map(|g| lock(&g.shared).log.handles())
            .unwrap_or_default()
    }

    /// Run `f` against the game with a fresh client (blocking; called on the blocking pool).
    fn with_client<T>(
        schema: Arc<Schema>,
        conn: &Conn,
        f: impl AsyncFnOnce(&mut TelemetryClient) -> Result<T, starorg_telemetry::client::ClientError>,
    ) -> Result<T, String> {
        let Some((addr, pass)) = conn.lock().unwrap_or_else(PoisonError::into_inner).clone() else {
            return Err("not connected to the game yet".into());
        };
        tauri::async_runtime::block_on(async move {
            let mut c = TelemetryClient::connect(schema, addr)
                .await
                .map_err(|e| e.to_string())?
                .with_passphrase(pass.as_ref());
            f(&mut c).await.map_err(|e| e.to_string())
        })
    }

    /// The game's triggerable actions (`ListTriggerableActions`), kept in the gate. The game
    /// answers an empty list until the player has spawned; the last non-empty one stays.
    pub fn actions(&self, triggers_active: bool) -> TelemetryActions {
        let source = lock(&self.state).source.clone();
        let (fresh, error, from) = match &source {
            None => (Vec::new(), None, "none"),
            Some(Source::Mock { game, .. }) => (lock(game).actions().to_vec(), None, "mock"),
            Some(Source::Game { schema, conn }) => {
                match Self::with_client(schema.clone(), conn, async |c| c.list_actions().await) {
                    Ok(a) => (a, None, "game"),
                    Err(e) => (Vec::new(), Some(e), "game"),
                }
            }
        };
        let mut r = lock(&self.state);
        r.gate.set_enabled(triggers_active);
        // Kept even while triggers are off: the list is shown either way.
        let mut list = fresh.clone();
        if triggers_active {
            r.gate.set_actions(&fresh);
            if fresh.is_empty() {
                list = r.gate.actions().into_iter().cloned().collect();
            }
        }
        r.actions_error = error.clone();
        list.sort_by(|a: &TriggerableAction, b| {
            (a.category.as_str(), a.action_name.as_str())
                .cmp(&(b.category.as_str(), b.action_name.as_str()))
        });
        TelemetryActions {
            actions: list,
            triggers_active,
            dangerous: dangerous(),
            source: from.into(),
            error,
        }
    }

    /// One press, through the gate. `triggers_active`: the user's switches (telemetry and
    /// "Allow game actions" both on). Callers: the Live telemetry screen (`telemetry_trigger`)
    /// and the telemetry bridge (`telemetry_bridge_press`); a press of an action still in
    /// flight from either is refused (`in_flight`).
    pub fn trigger(
        &self,
        action: &str,
        hold_ms: Option<u32>,
        confirmed: bool,
        triggers_active: bool,
    ) -> TelemetryTriggerResult {
        let refused = |r: starorg_telemetry::trigger::Refusal| TelemetryTriggerResult {
            action: action.to_owned(),
            outcome: None,
            refused: Some(TelemetryRefusal::of(&r)),
            error: None,
        };
        let failed = |e: String| TelemetryTriggerResult {
            action: action.to_owned(),
            outcome: None,
            refused: None,
            error: Some(e),
        };
        if triggers_active && lock(&self.state).source.is_none() {
            return failed("live telemetry is not running; open the Live telemetry page".into());
        }
        let need_list = {
            let mut r = lock(&self.state);
            r.gate.set_enabled(triggers_active);
            triggers_active && r.gate.actions().is_empty()
        };
        if need_list {
            self.actions(triggers_active);
        }
        let source = {
            let mut r = lock(&self.state);
            if let Err(e) = r.gate.check(action, hold_ms, confirmed, Instant::now()) {
                return refused(e);
            }
            r.source.clone()
        };
        // In flight until answered (from any client: the webview and the bridge share this
        // gate); the debounce then counts from the answer. Released on every path out.
        struct Release<'a>(&'a Mutex<Running>, &'a str);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                lock(self.0).gate.finish(self.1, Instant::now());
            }
        }
        let _release = Release(&self.state, action);
        let sent = match source {
            None => Err("live telemetry is not running; open the Live telemetry page".to_owned()),
            Some(Source::Mock { game, .. }) => {
                Ok(lock(&game).trigger(action, hold_ms, Instant::now()))
            }
            Some(Source::Game { schema, conn }) => {
                let name = action.to_owned();
                Self::with_client(schema, &conn, async move |c| {
                    c.trigger(&name, hold_ms).await
                })
            }
        };
        match sent {
            Ok(o) => TelemetryTriggerResult {
                action: action.to_owned(),
                outcome: Some(o),
                refused: None,
                error: None,
            },
            Err(e) => failed(e),
        }
    }
}

/// The golden harness of the live-telemetry path (v2-signals S1): `src/telemetry/golden.rs`.
#[cfg(test)]
mod golden;

/// The signal bus against the bridge hub, the alert engine and the sink, on the golden
/// harness's frames (docs/plans/specs/v2-signals.md tasks S8 and S9).
#[cfg(test)]
mod signal_parity;

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_telemetry::context::{Mode, OFFLINE_HOLD_S};

    fn target(ch: &str) -> ChannelRef {
        ChannelRef {
            install: "inst".into(),
            channel: ch.into(),
        }
    }

    fn quiet() -> Sink {
        Arc::new(|_| {})
    }

    #[test]
    fn no_event_is_built_for_lan_view_without_a_device_stream() {
        // LAN view off, or a build without it: a host that never listens.
        let host = TelemetryHost::default();
        assert!(!lan_on(&host.lan_tap));
        // One that could listen, with no stream open.
        let mut host = TelemetryHost::default();
        host.set_lan(crate::lan::LanHost::loopback_for_tests());
        assert!(!lan_on(&host.lan_tap));
    }

    #[test]
    fn any_stop_forgets_a_typed_passphrase() {
        // Not only the page's Stop: a host stop from elsewhere (the bridge sync) too.
        let host = TelemetryHost::default();
        host.start_mock(target("PTU"), quiet());
        assert!(host.set_typed_passphrase(Some("typed-secret")).is_ok());
        let k = TelemetryHost::channel_key(&target("PTU"));
        assert!(host.dial().has_typed(&k));
        host.stop();
        assert!(!host.dial().has_typed(&k));
    }

    #[test]
    fn a_new_stream_starts_with_an_empty_allowlist() {
        let host = TelemetryHost::default();
        host.start_mock(target("PTU"), quiet());
        assert!(!host.actions(true).actions.is_empty());
        assert!(!lock(&host.state).gate.actions().is_empty());
        // Another channel without stopping first: the old build's list is gone.
        host.no_schema(target("LIVE"), "test".into(), &quiet());
        assert!(lock(&host.state).gate.actions().is_empty());
        assert!(host.actions(true).actions.is_empty());
        host.stop();
    }

    #[test]
    fn the_farm_inputs_generation_moves_only_with_new_timers() {
        let host = TelemetryHost::default();
        let table = |o: &cooldowns::Overrides| {
            CooldownTable::build(&cooldowns::packaged(), &Default::default(), o)
        };
        let gen_ = || lock(&host.farm_inputs).generation;
        host.set_farm_inputs(table(&Default::default()), None);
        assert_eq!(gen_(), 1, "the first timers");
        // The same timers again (every cooldowns read hands them over): no move.
        host.set_farm_inputs(table(&Default::default()), None);
        assert_eq!(gen_(), 1);
        let mut o = cooldowns::Overrides::default();
        o.insert(
            "Mock_Contract".into(),
            cooldowns::Override {
                earliest_min: 10.0,
                latest_min: None,
            },
        );
        host.set_farm_inputs(table(&o), None);
        assert_eq!(gen_(), 2, "new timers");
    }

    /// A sink into a channel.
    fn channel() -> (Sink, std::sync::mpsc::Receiver<TelemetryEvent>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        (
            Arc::new(move |ev| {
                let _ = lock(&tx).send(ev);
            }),
            rx,
        )
    }

    /// Where `v` carries one of `figures` (dotted paths): a number equal to one (either sign),
    /// or a key or string with a run of digits equal to one, plain or grouped ("7919393",
    /// "7,919,393", "7.919.393"). Compared whole, so an epoch-ms time that only contains the
    /// digits (`1797704250002` holds "2500") is no match.
    fn figures_in(v: &serde_json::Value, figures: &[i64], path: &str, out: &mut Vec<String>) {
        let in_text = |t: &str| {
            t.split(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
                .flat_map(|run| {
                    // "2,500" and "2.500" group; "2500.0" is a decimal.
                    let whole = run.split_once(".0").map_or(run, |(w, _)| w);
                    [whole.replace([',', '.'], ""), run.replace([',', '.'], "")]
                })
                .any(|d| {
                    figures
                        .iter()
                        .any(|f| d.trim_start_matches('0') == f.unsigned_abs().to_string())
                })
        };
        match v {
            serde_json::Value::Number(n) => {
                let hit = figures.iter().any(|f| {
                    let a = f.unsigned_abs();
                    n.as_u64() == Some(a)
                        || n.as_i64() == Some(-(a as i64))
                        || n.as_f64().is_some_and(|x| x.abs() == a as f64)
                });
                if hit {
                    out.push(format!("{path} = {n}"));
                }
            }
            serde_json::Value::String(s) if in_text(s) => out.push(format!("{path} = {s:?}")),
            serde_json::Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    figures_in(x, figures, &format!("{path}[{i}]"), out);
                }
            }
            serde_json::Value::Object(o) => {
                for (k, x) in o {
                    let p = format!("{path}.{k}");
                    if in_text(k) {
                        out.push(format!("key {p}"));
                    }
                    figures_in(x, figures, &p, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn figures_are_found_whole_never_inside_a_longer_number() {
        let v = serde_json::json!({
            "t_ms": 1_797_704_250_002u64, "ok": "at 1797704250002", "n": [2500, -2500, 2500.0],
            "s": "paid 2,500 aUEC", "b": "7919393", "2500": null
        });
        let mut out = Vec::new();
        figures_in(&v, &[2500, 7_919_393], "", &mut out);
        out.sort();
        assert_eq!(
            out,
            [
                ".b = \"7919393\"",
                ".n[0] = 2500",
                ".n[1] = -2500",
                ".n[2] = 2500.0",
                ".s = \"paid 2,500 aUEC\"",
                "key .2500"
            ]
        );
    }

    /// Wait up to 5 s for `f`.
    fn until(what: &str, mut f: impl FnMut() -> bool) {
        let t0 = Instant::now();
        while !f() {
            assert!(t0.elapsed() < Duration::from_secs(5), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn fast_caps() -> Caps {
        Caps {
            interval: Duration::from_millis(50),
            ..Caps::default()
        }
    }

    #[test]
    fn frames_fill_the_history_kept_for_the_same_channel_only() {
        let host = TelemetryHost::default();
        host.start_mock(target("PTU"), quiet());
        until("a history sample", || {
            !host.history(None, None).t_ms.is_empty()
        });
        let h = host.history(None, None);
        assert!(h.reset && h.capacity == 600 && h.interval_ms == 1000);
        assert!(h.series.speed[0].is_some() && h.series.health[0].is_some());
        host.stop();
        // Same channel again: the history stays (its epoch too).
        host.start_mock(target("PTU"), quiet());
        assert!(!host.history(Some(h.epoch), None).reset);
        // Another channel: it starts over.
        host.start_mock(target("LIVE"), quiet());
        let again = host.history(Some(h.epoch), None);
        assert!(again.reset);
        host.stop();
    }

    #[test]
    fn mock_recordings_are_in_memory_and_off_by_default() {
        let host = TelemetryHost::default();
        host.set_caps(fast_caps());
        host.start_mock(target("PTU"), quiet());
        std::thread::sleep(Duration::from_millis(250));
        assert!(host.recordings().is_empty(), "off by default");
        assert_eq!(host.recording(), None);
        host.set_record(true);
        until("a recording", || host.recording().is_some());
        let name = host.recording().unwrap();
        assert!(name.ends_with("-PTU.jsonl"), "{name}");
        until("it grows", || host.recordings()[0].bytes > 2_000);
        assert!(host.delete_recording(&name).is_err(), "being written");
        // Deleting an older one leaves the growing one growing.
        let mut seeded = host.recordings();
        seeded.reverse();
        seeded.push(TelemetryRecording {
            name: "19700101-000000-PTU.jsonl".into(),
            ..seeded[0].clone()
        });
        seeded.rotate_right(1);
        host.seed_mock_recordings(Vec::new());
        {
            let mut rec = lock(&host.rec);
            rec.mock = seeded;
            rec.mock_current = Some((host.session(), name.clone()));
        }
        host.delete_recording("19700101-000000-PTU.jsonl").unwrap();
        let before = host.recordings()[0].bytes;
        until("still grows", || host.recordings()[0].bytes > before);
        assert_eq!(host.recording().as_deref(), Some(name.as_str()));
        host.stop();
        assert_eq!(host.recording(), None);
        assert_eq!(host.recordings().len(), 1);
        host.delete_recording(&name).unwrap();
        assert!(host.recordings().is_empty());
    }

    #[test]
    fn a_recorded_stream_replays_with_pause_seek_and_speed() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("recordings");
        let host = TelemetryHost::with_recordings(Some(dir.clone()));
        host.set_caps(fast_caps());
        host.set_record(true);
        host.start_mock(target("PTU"), quiet());
        until("frames written", || {
            host.recordings().first().and_then(|r| r.duration_ms) >= Some(600)
        });
        host.stop();
        let list = host.recordings();
        assert_eq!(list.len(), 1);
        let rec = &list[0];
        assert_eq!(rec.channel.as_deref(), Some("PTU"));
        assert_eq!(rec.schema.as_deref(), Some("mock"));
        assert!(dir.join(&rec.name).is_file());
        // No recording without the switch.
        host.set_record(false);
        host.start_mock(target("PTU"), quiet());
        std::thread::sleep(Duration::from_millis(250));
        host.stop();
        assert_eq!(host.recordings().len(), 1);

        assert!(host.start_replay("../x.jsonl", quiet()).is_err());
        assert!(host.start_replay("nope.jsonl", quiet()).is_err());
        let (sink, rx) = channel();
        let st = host.start_replay(&rec.name, sink).unwrap();
        assert!(st.playing && st.speed == 1.0 && st.position_ms == 0);
        assert!(host.target().is_none());
        assert_eq!(host.replay_state().unwrap().name, rec.name);
        let ev = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let f = ev.frame.expect("the first frame at once");
        assert_eq!(f.seq, 1);
        assert_eq!(ev.replay.unwrap().name, rec.name);
        assert!(host.delete_recording(&rec.name).is_err(), "playing");
        // Pause, then a seek shows that frame while paused.
        host.replay_control(Some(false), None, Some(100.0)).unwrap();
        until("paused", || {
            rx.try_iter()
                .any(|e| e.replay.is_some_and(|r| !r.playing) && e.frame.is_none())
        });
        let s = host.replay_control(None, Some(300), None).unwrap();
        assert_eq!(s.speed, replay::MAX_SPEED);
        let seek = loop {
            let e = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if e.frame.is_some() {
                break e;
            }
        };
        let r = seek.replay.unwrap();
        assert!(!r.playing && r.position_ms >= 300, "{r:?}");
        // Played to the end at top speed: ended, stopped.
        host.replay_control(Some(true), None, None).unwrap();
        until("ended", || host.replay_state().is_some_and(|r| r.ended));
        let end = host.replay_state().unwrap();
        assert!(!end.playing && end.position_ms == end.duration_ms);
        // Play at the end starts over.
        let again = host.replay_control(Some(true), None, None).unwrap();
        assert!(again.playing && again.position_ms == 0 && !again.ended);
        host.stop();
        assert!(host.replay_state().is_none());
        assert!(host.replay_control(Some(true), None, None).is_err());
        host.delete_recording(&rec.name).unwrap();
        assert!(host.recordings().is_empty());
    }

    /// The synthetic lines go to no tap; the channel's own log does, from the next read on, and
    /// setting one starts no reader.
    #[cfg(feature = "sandbox")]
    #[test]
    fn only_the_games_own_log_feeds_a_tap() {
        #[derive(Debug)]
        struct Tap(Arc<Mutex<Vec<usize>>>);
        impl gamelog::LineTap for Tap {
            fn line(&mut self, l: &gamelog::RawLine, _: Option<i64>, _: &[gamelog::LogEvent]) {
                lock(&self.0).push(l.as_str().len());
            }
            fn end(&mut self, _: &[gamelog::LogEvent]) {}
            fn reset(&mut self) {}
        }
        let host = TelemetryHost::default();
        let channel = ChannelRef {
            install: "a".into(),
            channel: "PTU".into(),
        };
        let (made, lines) = (Arc::new(AtomicBool::new(false)), Arc::<Mutex<_>>::default());
        let (m, l) = (made.clone(), lines.clone());
        host.set_log_tap(Some(Arc::new(move || {
            m.store(true, Ordering::SeqCst);
            Box::new(Tap(l.clone()))
        })));
        assert!(host.gamelog_view().is_none(), "no reader was started");
        host.start_mock(channel, Arc::new(|_| {}));
        host.set_gamelog(Some(GameLogSource::Mock), false, false, false);
        std::thread::sleep(Duration::from_millis(1200));
        assert!(!made.load(Ordering::SeqCst));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Game.log");
        std::fs::write(&file, "a made-up line\n").unwrap();
        host.set_gamelog(
            Some(GameLogSource::Channel(dir.path().into())),
            false,
            false,
            false,
        );
        let t = Instant::now();
        while lock(&lines).is_empty() {
            assert!(t.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(*lock(&lines), [14]);
        // Taken away again: the reader goes on without it.
        host.set_log_tap(None);
        std::fs::write(&file, "a made-up line\nand one more\n").unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(lock(&lines).len(), 1);
        host.stop();
    }

    /// The reader thread fills `game.log.*`; a watch set while it runs counts from the next line;
    /// nothing of it is in what the bridge, the LAN view or a window's Game.log view gets.
    #[test]
    fn the_reader_fills_the_log_signals_and_a_watch_only_counts() {
        let host = TelemetryHost::default();
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let out = seen.clone();
        host.start_mock(
            ChannelRef {
                install: "a".into(),
                channel: "PTU".into(),
            },
            Arc::new(move |e| {
                lock(&out).push(serde_json::to_string(&e).unwrap());
            }),
        );
        let get = |id: &str| {
            host.signal_bus()
                .latest(
                    starorg_signals::SignalId::of(id).unwrap(),
                    starorg_signals::Sources::ALL,
                )
                .value
        };
        let until = |what: &str, f: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !f() {
                assert!(t.elapsed() < Duration::from_secs(20), "timed out: {what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let watch = |slot| LogWatch {
            slot,
            name: "SECRET-NAME".into(),
            pattern: "|CSCItemNavigation".into(),
            active_s: 60,
        };
        host.set_log_watches(vec![watch(2)]);
        host.set_gamelog(Some(GameLogSource::Mock), false, false, true);
        use starorg_signals::Value as V;
        until("in game", &|| get("game.log.in_session") == V::Bool(true));
        assert!(matches!(get("game.log.session_joined.since"), V::Number(_)));
        assert!(matches!(
            get("game.log.contract_accepted.since"),
            V::Number(_)
        ));
        assert!(matches!(get("game.log.watch2.count"), V::Count(_)));
        assert_eq!(get("game.log.watch3.count"), V::NotAvailable);
        host.set_log_watches(vec![watch(3)]);
        until("the other slot", &|| {
            get("game.log.watch3.count") == V::Count(0)
        });
        assert_eq!(get("game.log.watch2.count"), V::NotAvailable);
        assert_eq!(host.signal_bus().rejected(), 0);
        let all = lock(&seen).join("\n") + &serde_json::to_string(&host.gamelog_view()).unwrap();
        assert!(!all.contains("SECRET-NAME") && !all.contains("watch3"));
        // The reader stops: no data, and nothing late.
        host.set_gamelog(None, false, false, false);
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(get("game.log.watch3.count"), V::NoData);
        assert_eq!(get("game.log.in_session"), V::NoData);
        host.stop();
    }

    /// A watch and a contract have a sound of their own, through the same choice, guard and gap
    /// as the other Game.log events; the text holds the watch's number only.
    #[test]
    fn a_watch_and_a_contract_can_sound() {
        use starorg_core::telemetry::sounds::SoundChoice;
        use starorg_telemetry::publish::LogFired;
        let mut a = AlertHub {
            notifications: Notifications::InAppSound,
            ..AlertHub::default()
        };
        for k in ["watch3", "contract_completed"] {
            a.sounds.events.insert(
                k.into(),
                SoundChoice::Tone {
                    tone: "rise".into(),
                },
            );
        }
        let ev = |k: &str, w: &str, t_ms| {
            EventInput::from_mark(&LogFired {
                event: k.into(),
                words: w.into(),
                t_ms,
            })
        };
        let r = a
            .event(&ev("watch3", "Game log watch 3", 100_000), 101.0, 101_000)
            .told;
        assert_eq!(r.len(), 1);
        assert!(r[0].sound_only && r[0].plan.is_some());
        assert_eq!(
            (r[0].rule.as_str(), r[0].text.as_str()),
            ("event:watch3", "Game log watch 3")
        );
        let c = ev("contract_completed", "Contract completed", 100_000);
        assert_eq!(a.event(&c, 101.0, 101_000).told.len(), 1);
        // Not chosen, or old: silent.
        assert!(
            a.event(&ev("watch4", "x", 100_000), 101.0, 1)
                .told
                .is_empty()
        );
        assert!(
            a.event(&ev("watch3", "x", 100_000), 200.0, 1)
                .told
                .is_empty()
        );
        for k in alerts::EVENT_SOUND_KINDS {
            assert_ne!(event_label(k), k, "{k} has a plain name");
        }
    }

    #[test]
    fn a_paused_or_ended_replay_keeps_its_control_states() {
        let host = TelemetryHost::default();
        host.set_caps(fast_caps());
        host.set_record(true);
        host.start_mock(target("PTU"), quiet());
        until("frames recorded", || {
            host.recordings().first().and_then(|r| r.duration_ms) >= Some(300)
        });
        host.stop();
        let name = host.recordings()[0].name.clone();
        let (sink, rx) = channel();
        host.start_replay(&name, sink).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        host.replay_control(Some(false), None, None).unwrap();
        until("paused", || {
            rx.try_iter()
                .any(|e| e.replay.is_some_and(|r| !r.playing) && e.frame.is_none())
        });
        // Long after its frame, the paused replay still shows it.
        let backdate = |h: &TelemetryHost| {
            let mut k = lock(&h.latest);
            let k = k.as_mut().expect("a replay frame kept");
            k.at = Instant::now().checked_sub(Duration::from_secs(10)).unwrap();
        };
        backdate(&host);
        let v = host.control_states(|_| None);
        assert!(
            !v.stale && v.frame_age_s == Some(0.0),
            "{:?}",
            v.frame_age_s
        );
        assert!(v.controls.iter().any(|c| c.text != "NO DATA"));
        // Played to the end: the last frame stays.
        host.replay_control(Some(true), None, Some(replay::MAX_SPEED))
            .unwrap();
        until("ended", || host.replay_state().is_some_and(|r| r.ended));
        backdate(&host);
        assert!(!host.control_states(|_| None).stale, "ended");
        // Stopped: the age rule is back.
        host.stop();
        let v = host.control_states(|_| None);
        assert!(v.stale && v.controls.iter().all(|c| c.text == "NO DATA"));
        host.delete_recording(&name).unwrap();
    }

    /// `game.debug` comes in a few frames only: the shard it named holds over the frames between,
    /// not over a gap in them nor for longer than the server card's values; and a recording's server
    /// is not the player's.
    #[test]
    fn a_frames_shard_holds_only_while_frames_keep_coming() {
        let host = TelemetryHost::default();
        let s = host.test_live_game(target("LIVE"), &quiet());
        host.forward(s, LiveEvent::Status(LinkStatus::Connected));
        let named = Seen::Name("USE1B · 020".into());
        let frame = |raw: serde_json::Value| Frame {
            seq: 1,
            received_ms: 1,
            snapshot: Snapshot::from_json(&raw),
            raw,
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
        };
        let with = frame(serde_json::json!({"game": {"debug": {"shard_id": "mock_use1b_1_020"}}}));
        let without = frame(serde_json::json!({}));
        let empty = frame(serde_json::json!({"game": {"debug": {"fps": 60.0}}}));
        let shard = || host.server_now().shard;
        host.keep_latest(&with, None);
        host.keep_latest(&without, None);
        assert_eq!(shard(), named);
        host.keep_latest(&empty, None);
        assert_eq!(shard(), Seen::NeedsLog, "the block came, and names none");
        // A gap in the frames, as a loading screen to another server.
        host.keep_for_tests(&with, Duration::from_secs(10), None);
        host.keep_latest(&without, None);
        assert_eq!(shard(), Seen::NeedsLog);
        // Named too long ago.
        host.keep_latest(&with, None);
        if let Some((at, _)) = &mut lock(&host.latest).as_mut().unwrap().shard {
            *at = at.checked_sub(Duration::from_secs(31)).unwrap();
        }
        host.keep_latest(&without, None);
        assert_eq!(shard(), Seen::NeedsLog);
        // From a recording's frame to a live one and back: neither takes the other's.
        host.keep_latest(&with, Some(7));
        host.keep_latest(&without, None);
        assert_eq!(shard(), Seen::NeedsLog);
        host.keep_latest(&with, None);
        assert_eq!(shard(), named);
        lock(&host.state).replay = Some(Arc::new(Mutex::new(ReplayCtl {
            name: "x".into(),
            start_ms: 0,
            duration_ms: 0,
            position_ms: 0,
            playing: true,
            speed: 1.0,
            ended: false,
            seek: None,
        })));
        let v = host.server_now();
        assert_eq!((v.shard, v.region), (Seen::Recording, Seen::Recording));
        host.stop();
    }

    #[test]
    fn the_tracked_contract_comes_from_a_fresh_live_frame_only() {
        let host = TelemetryHost::default();
        assert_eq!(host.tracked_contract(), None, "no frame");
        let tc = serde_json::json!({"details": {"title": "Test Job"}});
        let keep = |replay: Option<u64>, age_s: u64| {
            *lock(&host.latest) = Some(Kept {
                at: Instant::now()
                    .checked_sub(Duration::from_secs(age_s))
                    .unwrap(),
                raw: serde_json::json!({"actor": {"state": {"tracked_contract": tc,
                    "player_name": "TestPilot_1"}}}),
                replay,
                seen: Whereabouts::default(),
                shard: None,
            });
        };
        keep(None, 0);
        assert_eq!(host.tracked_contract(), Some(tc.clone()));
        keep(Some(1), 0);
        assert_eq!(host.tracked_contract(), None, "a replay's frame");
        keep(None, 10);
        assert_eq!(host.tracked_contract(), None, "stale");
        *lock(&host.latest) = Some(Kept {
            at: Instant::now(),
            raw: serde_json::json!({"actor": {"state": {}}}),
            replay: None,
            seen: Whereabouts::default(),
            shard: None,
        });
        assert_eq!(host.tracked_contract(), None, "none in the frame");
    }

    #[test]
    fn wallet_changes_reach_the_missions_fold_only_and_never_the_balance() {
        // Synthetic balances only.
        const SECRET: i64 = 7_919_393;
        let wallet = |b: i64, seq: u64| {
            let raw = serde_json::json!({"actor": {"state": {"uec_balance": b.to_string()}}});
            LiveEvent::Frame(Box::new(Frame {
                seq,
                received_ms: 1_000 + seq,
                snapshot: Snapshot::from_json(&raw),
                raw,
                qt_floor: None,
                qt_no_data: false,
                guns: Vec::new(),
            }))
        };
        let host = TelemetryHost::default();
        let sink = quiet();
        let s = host.test_live_game(target("LIVE"), &sink);
        // "Missions" off: no fold, nothing summed.
        host.set_gamelog(Some(GameLogSource::Mock), false, false, false);
        assert!(host.test_forward(&sink, s, wallet(SECRET, 1)));
        assert!(host.missions_view().is_none());
        host.set_gamelog(Some(GameLogSource::Mock), false, false, true);
        // The synthetic lines are in (their new Game.log would start the sums over).
        until("the mock missions", || {
            host.missions_view().is_some_and(|v| !v.recent.is_empty())
        });
        assert!(host.test_forward(&sink, s, wallet(SECRET, 2)));
        assert!(host.test_forward(&sink, s, wallet(SECRET + 2500, 3)));
        assert!(host.test_forward(&sink, s, wallet(0, 4)), "unset: ignored");
        let v = host.missions_view().expect("missions on");
        assert_eq!(
            (v.wallet.income, v.wallet.spent, v.wallet.net),
            (Some(2500), Some(0), Some(2500))
        );
        // The mock's runs ended minutes ago: plain income, no payout.
        assert!(v.wallet.payouts.is_empty() && v.wallet.mission_income.is_none());
        // Neither balance anywhere in the missions view, and no wallet figure at all in the
        // Game.log view (which can be shared). Values are compared whole: the views carry
        // epoch-ms times, and one such as 1797704250002 holds the digits "2500" about once in
        // a hundred runs.
        let mut found = Vec::new();
        figures_in(
            &serde_json::to_value(&v).unwrap(),
            &[SECRET, SECRET + 2500],
            "missions",
            &mut found,
        );
        figures_in(
            &serde_json::to_value(host.gamelog_view().expect("the reader runs")).unwrap(),
            &[2500, SECRET, SECRET + 2500],
            "gamelog",
            &mut found,
        );
        assert!(found.is_empty(), "{found:?}");
        host.stop();
    }

    /// A frame of a fake ship with you in its pilot seat, `received_ms` as given.
    fn seated(seq: u64, received_ms: u64) -> LiveEvent {
        let raw = serde_json::json!({
            "vehicle": {"state": {"class_name": "MOCK_Fighter", "type": "VEHICLE_TYPE_SPACESHIP"}},
            "actor": {"state": {"crew_role": "ACTOR_CREW_ROLE_PILOT",
                "seat_name": "MOCK_Fighter_Seat_Pilot_000000000001"}}
        });
        LiveEvent::Frame(Box::new(Frame {
            seq,
            received_ms,
            snapshot: Snapshot::from_json(&raw),
            raw,
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
        }))
    }

    fn seat_seconds(host: &TelemetryHost) -> f64 {
        host.usage_view()
            .usage
            .ships
            .iter()
            .map(|s| s.seconds)
            .sum()
    }

    #[test]
    fn seat_time_comes_from_the_games_own_frames_with_shard_history_on_only() {
        let t0 = now_ms();
        let host = TelemetryHost::default();
        let sink = quiet();
        let s = host.test_live_game(target("LIVE"), &sink);
        // "Shard history" off: nothing is counted.
        host.set_gamelog(Some(GameLogSource::Mock), false, false, false);
        for i in 0..4 {
            assert!(host.test_forward(&sink, s, seated(i, t0 + i * 1000)));
        }
        host.stop();
        assert_eq!(seat_seconds(&host), 0.0);
        // On: each gap of a second goes to the pilot seat's row.
        let s = host.test_live_game(target("LIVE"), &sink);
        host.set_gamelog(Some(GameLogSource::Mock), false, true, false);
        for i in 0..4 {
            assert!(host.test_forward(&sink, s, seated(i, t0 + i * 1000)));
        }
        host.stop();
        let u = host.usage_view().usage;
        assert_eq!(u.ships.len(), 1, "{:?}", u.ships);
        let row = &u.ships[0];
        assert_eq!(
            (row.class.as_str(), row.role.as_str(), row.seat.as_deref()),
            ("MOCK_Fighter", "pilot", Some("Pilot"))
        );
        assert_eq!(row.seconds, 3.0);
        assert!(host.usage_view().revision > 0, "the stream's end writes");
        // The mock's synthetic Game.log adds no menu or arena time and no launch.
        assert_eq!((u.launches, u.menu_s, u.arena_s), (0, 0.0, 0.0));
        // A Clear empties it with the join history.
        host.clear_sessions();
        assert_eq!(seat_seconds(&host), 0.0);
    }

    #[test]
    fn the_mock_stream_and_a_replay_add_no_seat_time() {
        let host = TelemetryHost::default();
        host.set_caps(fast_caps());
        host.set_record(true);
        host.start_mock(target("PTU"), quiet());
        host.set_gamelog(Some(GameLogSource::Mock), false, true, false);
        until("frames recorded", || {
            host.recordings().first().and_then(|r| r.duration_ms) >= Some(300)
        });
        host.stop();
        assert_eq!(seat_seconds(&host), 0.0, "the mock generator's time");
        // A replay's frames never go through the live path.
        let name = host.recordings()[0].name.clone();
        let (sink, rx) = channel();
        host.start_replay(&name, sink).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        host.stop();
        assert_eq!(seat_seconds(&host), 0.0, "a replay's time");
    }

    /// `mission.*` on the bus comes from the missions fold the panels read (it read `NoData`
    /// before: v2-signals.md "Built so far"), and goes with the stream.
    #[test]
    fn the_missions_fold_fills_the_mission_signals() {
        use starorg_signals::{SignalId, Sources, Value};
        let host = TelemetryHost::default();
        let sink = quiet();
        host.test_live_game(target("LIVE"), &sink);
        let active = SignalId::of("mission.active.count").unwrap();
        assert_eq!(
            host.signal_bus().latest(active, Sources::ALL).value,
            Value::NoData
        );
        host.set_gamelog(Some(GameLogSource::Mock), false, false, true);
        until("the mock missions", || {
            host.missions_view().is_some_and(|v| !v.active.is_empty())
        });
        until("mission.active.count", || {
            let n = host.missions_view().map_or(0, |v| v.active.len()) as u32;
            host.signal_bus().latest(active, Sources::ALL).value == Value::Count(n)
        });
        host.stop();
        assert_eq!(
            host.signal_bus().latest(active, Sources::ALL).value,
            Value::NoData
        );
    }

    #[test]
    fn a_game_closed_without_a_leave_line_drops_the_open_contracts() {
        use starorg_telemetry::gamelog::missions::health::HealthLevel;
        let host = TelemetryHost::default();
        let sink = quiet();
        host.test_live_game(target("LIVE"), &sink);
        host.set_gamelog(Some(GameLogSource::Mock), false, false, true);
        until("the mock missions", || {
            host.missions_view().is_some_and(|v| !v.active.is_empty())
        });
        let quiet_since = |ms: Option<i64>| {
            let r = lock(&host.state);
            let g = r.gamelog.as_ref().expect("the reader runs");
            lock(&g.shared).log.set_written(ms);
        };
        let old =
            now_ms() as i64 - starorg_telemetry::gamelog::missions::CLOSED_LOG_AGE_MS - 60_000;
        // The log quiet, but a fresh frame of the game's own stream: still in game.
        quiet_since(Some(old));
        *lock(&host.latest) = Some(Kept {
            at: Instant::now(),
            raw: serde_json::json!({"actor": {"state": {}}}),
            replay: None,
            seen: Whereabouts::default(),
            shard: None,
        });
        let v = host.missions_view().unwrap();
        assert!(!v.active.is_empty());
        assert_ne!(v.health.level, HealthLevel::Unknown);
        // The log written just now: in game, with no frame either.
        *lock(&host.latest) = None;
        quiet_since(Some(now_ms() as i64));
        assert!(!host.missions_view().unwrap().active.is_empty());
        // Quiet and no frame: the game is gone. The bridge's health reads unknown too.
        quiet_since(Some(old));
        assert_eq!(host.missions_health().unwrap().level, HealthLevel::Unknown);
        let v = host.missions_view().unwrap();
        assert!(v.active.is_empty(), "{:?}", v.active);
        assert_eq!(
            v.place,
            starorg_telemetry::gamelog::missions::MissionPlace::Menu
        );
        host.stop();
    }

    #[test]
    fn a_stream_without_frames_goes_offline_and_holds_nothing() {
        let mut r = Running {
            target: Some(target("PTU")),
            link: LinkStatus::Connected,
            alerts: hub(Notifications::InApp, false),
            ..Running::default()
        };
        // 3 s of low boost: boost_low holds.
        let mut ctx = None;
        for i in 0..30u64 {
            let mut f = boost(0.2, i);
            f.received_ms = 1_000_000 + i * 100;
            r.alerts.frame_at(&f, i as f64 * 0.1);
            ctx = Some(live_context(&mut r, &LiveEvent::Frame(Box::new(f))).0);
        }
        let ctx = ctx.unwrap();
        assert_ne!(ctx.mode, Mode::Offline);
        assert!(!r.alerts.engine.active_now().is_empty());
        let t = 1_003.0;
        // Fresh frames: nothing to do.
        assert!(stale_context(&mut r, t).is_none());
        assert!(!r.alerts.engine.active_now().is_empty());
        // Connected but no frame for 10 s: nothing holds; offline after its hold.
        r.context.last_frame = Instant::now().checked_sub(Duration::from_secs(10));
        let c = stale_context(&mut r, t + 1.0).unwrap();
        assert!(r.alerts.engine.active_now().is_empty());
        assert_eq!(c.mode, ctx.mode, "a short gap does not bounce the context");
        let c = stale_context(&mut r, t + 1.0 + OFFLINE_HOLD_S).unwrap();
        assert_eq!(c.mode, Mode::Offline);
        // A replay has no live context.
        r.replay = Some(Arc::new(Mutex::new(ReplayCtl {
            name: "x".into(),
            start_ms: 0,
            duration_ms: 0,
            position_ms: 0,
            playing: false,
            speed: 1.0,
            ended: false,
            seek: None,
        })));
        assert!(stale_context(&mut r, t + 20.0).is_none());
    }

    #[test]
    fn a_stream_kept_for_the_bridge_records_nothing_until_the_screen_takes_it_back() {
        let host = TelemetryHost::default();
        host.set_caps(fast_caps());
        host.set_record(true);
        host.start_mock(target("PTU"), quiet());
        until("a recording", || host.recording().is_some());
        assert!(
            !host.detach(),
            "not the bridge's channel: the caller stops it"
        );
        host.set_background(Some(target("PTU")));
        assert!(host.detach());
        assert!(!host.attached() && host.screen_target().is_none());
        assert_eq!(host.screen_link(), LinkStatus::Disabled);
        assert_eq!(host.recording(), None, "its recording ended");
        let n = host.hub().snapshot(|_| None).frames_total;
        until("frames still reach the hub", || {
            host.hub().snapshot(|_| None).frames_total > n + 2
        });
        assert_eq!(host.recording(), None, "none while detached");
        assert!(!host.attach(&target("LIVE"), quiet()), "another channel");
        let (sink, rx) = channel();
        let session = host.session();
        assert!(host.attach(&target("PTU"), sink));
        assert_eq!(host.session(), session);
        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first.status, Some(LinkStatus::Connected));
        until("recorded again", || host.recording().is_some());
        assert_eq!(host.screen_target(), Some(target("PTU")));
        host.shutdown();
        assert!(host.target().is_none() && host.background().is_none());
        host.set_background(Some(target("PTU")));
        assert!(host.background().is_none(), "closed");
    }

    #[test]
    fn triggers_off_refuses_before_any_request() {
        let host = TelemetryHost::default();
        // A game source on a closed loopback port: any request would come back as an error.
        lock(&host.state).source = Some(Source::Game {
            schema: Arc::new(mock::schema()),
            conn: Arc::new(Mutex::new(Some((
                LoopbackAddr::localhost(1).unwrap(),
                None,
            )))),
        });
        let r = host.trigger("v_toggle_lights", None, true, false);
        assert!(r.refused.is_some(), "{:?}", r.error);
        assert!(r.error.is_none() && r.outcome.is_none());
    }

    fn boost(b: f64, seq: u64) -> Frame {
        let raw = serde_json::json!({"vehicle": {"state": {"name": "Test Ship",
            "power": {"engines": true},
            "flight": {"instruments": {"boost": {"reserves": b}}}}}});
        Frame {
            seq,
            received_ms: 1_000 + seq,
            snapshot: Snapshot::from_json(&raw),
            raw,
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
        }
    }

    /// 2 s of full boost, then 1 s at 20 %: one `boost_low` crossing at 2.0 s.
    fn crossing(h: &mut AlertHub) -> Vec<Alert> {
        let mut out = Vec::new();
        for i in 0..30u64 {
            let b = if i < 20 { 0.9 } else { 0.2 };
            out.extend(h.frame_at(&boost(b, i), i as f64 * 0.1).told);
        }
        out
    }

    fn hub(n: Notifications, speech: bool) -> AlertHub {
        AlertHub {
            notifications: n,
            sounds: SoundSettings::migrated(speech),
            ..AlertHub::default()
        }
    }

    #[test]
    fn alerts_only_with_notifications_on_and_only_what_was_chosen() {
        let mut h = hub(Notifications::Off, true);
        assert!(crossing(&mut h).is_empty(), "off: nobody is told");
        assert!(h.recent.is_empty());

        let mut h = hub(Notifications::InApp, true);
        let a = crossing(&mut h);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].rule, "boost_low");
        assert!(
            a[0].sound.is_none() && a[0].speech.is_none(),
            "in app: silent"
        );
        assert_eq!(h.recent.len(), 1);
        // The plan travels all the same: a paired device goes by its own switch.
        assert!(!a[0].pc_sound);
        assert_eq!(a[0].plan.as_ref().unwrap().tone.as_deref(), Some("warn"));

        let mut h = hub(Notifications::InAppSound, false);
        let a = crossing(&mut h);
        assert!(a[0].pc_sound);
        assert_eq!(a[0].sound.as_deref(), Some("warn"));
        assert!(a[0].speech.is_none(), "speech is its own switch");

        let mut h = hub(Notifications::InAppSound, true);
        let a = crossing(&mut h);
        assert_eq!(a[0].speech.as_deref(), Some("Boost twenty percent"));
        let p = a[0].plan.as_ref().unwrap();
        assert_eq!(p.tone.as_deref(), Some("warn"));
        assert_eq!(p.speech.as_deref(), Some("Boost twenty percent"));

        // A rule's own choice wins over its severity's; silent means no plan at all.
        let mut h = hub(Notifications::InAppSound, false);
        h.sounds
            .rules
            .insert("boost_low".into(), alerts::SoundChoice::tone("siren"));
        let a = crossing(&mut h);
        assert_eq!(a[0].plan.as_ref().unwrap().tone.as_deref(), Some("siren"));
        h.sounds
            .rules
            .insert("boost_low".into(), alerts::SoundChoice::Silent);
        let mut h2 = AlertHub {
            notifications: Notifications::InAppSound,
            sounds: h.sounds.clone(),
            ..AlertHub::default()
        };
        let a = crossing(&mut h2);
        assert!(a[0].plan.is_none() && a[0].sound.is_none(), "{a:?}");
        assert_eq!(h2.recent.len(), 1, "silent still lists it");
    }

    /// A sound set apart for the stream changes the stream's plan only, and the other way round.
    #[test]
    fn the_stream_has_its_own_plan() {
        let mut h = hub(Notifications::InAppSound, false);
        h.sounds
            .stream
            .rules
            .insert("boost_low".into(), Some(alerts::SoundChoice::tone("siren")));
        let a = crossing(&mut h);
        let tone = |p: &Option<alerts::SoundPlan>| p.as_ref().and_then(|p| p.tone.clone());
        assert_eq!(tone(&a[0].plan).as_deref(), Some("warn"));
        assert_eq!(tone(&a[0].stream_plan).as_deref(), Some("siren"));
        let mut h = hub(Notifications::InAppSound, false);
        h.sounds
            .rules
            .insert("boost_low".into(), alerts::SoundChoice::Silent);
        h.sounds.stream.rules.insert("boost_low".into(), None);
        let a = crossing(&mut h);
        assert!(a[0].plan.is_none());
        assert_eq!(tone(&a[0].stream_plan).as_deref(), Some("warn"));
        let mut h = hub(Notifications::InApp, false);
        assert!(crossing(&mut h)[0].stream_plan.is_none());
    }

    /// A Game.log event of a kind no rule watches sounds only when chosen, only with sound on,
    /// never from an old line (a log read from its start), once a second, and never joins the
    /// recent list or the bridge.
    #[test]
    fn event_sounds_follow_their_choice_and_the_event_guard() {
        let ev = |kind: &str, t_s: Option<f64>| EventInput {
            kind: kind.into(),
            t_s,
            fields: serde_json::Map::from_iter([(
                "detail".to_string(),
                serde_json::Value::from("Route to Mock Point"),
            )]),
        };
        let mut h = hub(Notifications::InAppSound, false);
        assert!(
            h.event(&ev("qt_route", Some(1000.0)), 1000.0, 0)
                .told
                .is_empty(),
            "silent by default"
        );
        h.sounds.events.insert(
            "qt_route".into(),
            alerts::SoundChoice::ToneSpeech {
                tone: "rise".into(),
            },
        );
        let a = h.event(&ev("qt_route", Some(1000.0)), 1000.0, 7).told;
        let [a] = a.as_slice() else { panic!("{a:?}") };
        assert!(a.sound_only && a.rule == "event:qt_route");
        let p = a.plan.as_ref().unwrap();
        assert_eq!(p.tone.as_deref(), Some("rise"));
        assert_eq!(p.speech.as_deref(), Some("Route to Mock Point"));
        assert!(h.recent.is_empty(), "never in the Alerts panel");
        assert!(
            h.event(&ev("qt_route", Some(1000.5)), 1000.5, 0)
                .told
                .is_empty(),
            "one a second"
        );
        assert_eq!(
            h.event(&ev("qt_route", Some(1002.0)), 1002.0, 0).told.len(),
            1
        );
        assert!(
            h.event(&ev("qt_route", Some(900.0)), 1010.0, 0)
                .told
                .is_empty(),
            "an old line (a log read from its start) plays nothing"
        );
        assert!(
            h.event(&ev("qt_route", None), 1030.0, 0).told.is_empty(),
            "a line without a time (age unknown) plays nothing"
        );
        // A kind an alert rule watches sounds through the rule only.
        h.sounds
            .events
            .insert("refinery_done".into(), alerts::SoundChoice::tone("siren"));
        let r = h.event(&ev("refinery_done", Some(1020.0)), 1020.0, 0).told;
        assert!(r.iter().all(|a| !a.sound_only), "{r:?}");
        let quiet = |notifications| {
            AlertHub {
                notifications,
                sounds: h.sounds.clone(),
                ..AlertHub::default()
            }
            .event(&ev("qt_route", Some(1.0)), 1.0, 0)
            .told
        };
        assert!(quiet(Notifications::Off).is_empty());
        let q = quiet(Notifications::InApp);
        assert!(
            q.len() == 1 && q[0].plan.is_some() && !q[0].pc_sound && q[0].sound.is_none(),
            "In app only: a paired device's sound, never this PC's: {q:?}"
        );
        let bridge = BridgeHub::default();
        let mut h = hub(Notifications::InAppSound, false);
        h.sounds
            .events
            .insert("spawned".into(), alerts::SoundChoice::Speech);
        bridge.push_alerts(&h.event(&ev("spawned", None), 5.0, 0).told);
        assert_eq!(bridge.alert_last_id(), 0, "the bridge serves alerts only");
    }

    #[test]
    fn game_events_alert_only_with_notifications_on_and_frames_carry_the_context() {
        // A frame's own death event goes through the event rules, once although it repeats.
        let dead = |seq: u64| {
            let mut f = boost(0.9, seq);
            f.raw["events"] =
                serde_json::json!({"events": [{"type": "GAME_EVENT_TYPE_ACTOR_DEAD"}]});
            f
        };
        let mut r = Running::default();
        let mut fired = Vec::new();
        for i in 1..4 {
            fired.extend(
                live_context(&mut r, &LiveEvent::Frame(Box::new(dead(i))))
                    .1
                    .told,
            );
        }
        assert!(fired.is_empty(), "Notifications off: nobody is told");
        let mut r = Running {
            alerts: hub(Notifications::InApp, false),
            ..Running::default()
        };
        let mut fired = Vec::new();
        let mut ctx = None;
        for i in 1..4 {
            let (c, a) = live_context(&mut r, &LiveEvent::Frame(Box::new(dead(i))));
            fired.extend(a.told);
            ctx = Some(c);
        }
        assert_eq!(
            fired.iter().map(|a| a.rule.as_str()).collect::<Vec<_>>(),
            ["you_died"]
        );
        assert_eq!(r.alerts.recent.len(), 1);
        // The first frame of a stream applies at once (offline -> anything).
        assert!(ctx.is_some_and(|c| c.since.is_some()));
        // A Game.log event: old ones (a log read from its start) fire nothing.
        let mut h = hub(Notifications::InApp, false);
        let ev = EventInput {
            kind: "session_dropped".into(),
            t_s: Some(1000.0),
            fields: serde_json::json!({"detail": "test"})
                .as_object()
                .cloned()
                .unwrap(),
        };
        assert!(h.event(&ev, 2000.0, 0).told.is_empty());
        assert_eq!(h.event(&ev, 1001.0, 0).told[0].text, "Disconnected: test");
    }

    #[test]
    fn a_contract_ready_alert_names_the_contract_never_the_toast_and_obeys_notifications() {
        use starorg_telemetry::gamelog::missions::farm::ReadyReport;
        let rep = ReadyReport {
            contract: "Mock_Courier_Run".into(),
            stage: ReadyStage::Up,
        };
        // No game data: the debug name, whatever the toast said.
        let ev = ready_event(&rep, None);
        assert_eq!(ev.fields["detail"], "Mock_Courier_Run");
        assert_eq!(ev.fields["stage"], "up");
        let mut off = hub(Notifications::Off, false);
        assert!(off.event(&ev, 1.0, 0).told.is_empty(), "Notifications off");
        let mut h = hub(Notifications::InAppSound, false);
        let a = h.event(&ev, 1.0, 0).told;
        assert_eq!(a[0].text, "Contract is back: Mock_Courier_Run");
        assert_eq!(a[0].sound.as_deref(), Some("info"));
        assert_eq!(h.recent.len(), 1, "kept in the recent list");
        let maybe = ready_event(
            &ReadyReport {
                stage: ReadyStage::Maybe,
                ..rep
            },
            None,
        );
        assert_eq!(
            h.event(&maybe, 2.0, 0).told[0].text,
            "Contract may be back (estimate): Mock_Courier_Run"
        );
        // Switched off in the rule list.
        let mut o = std::collections::BTreeMap::new();
        o.insert(
            "contract_ready".to_owned(),
            alerts::RuleOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
        let (rules, _) = alerts::apply_overrides(&alerts::defaults(), &o);
        let mut h = AlertHub {
            engine: AlertEngine::new(rules),
            ..hub(Notifications::InApp, false)
        };
        assert!(h.event(&ev, 1.0, 0).told.is_empty(), "its switch off");
    }

    #[test]
    fn the_recent_list_is_bounded() {
        let mut h = hub(Notifications::InApp, false);
        for _ in 0..RECENT_MAX + 5 {
            h.recent
                .push_front(h.engine.test_alert("hull_half", 0).unwrap());
        }
        h.frame_at(&boost(0.9, 0), 0.0);
        assert_eq!(h.recent.len(), RECENT_MAX);
    }

    #[test]
    fn stale_events_carry_no_alerts_and_a_restart_rebaselines() {
        let host = TelemetryHost::default();
        host.set_alerts(&AlertSettings {
            notifications: Notifications::InApp,
            ..AlertSettings::default()
        });
        let session = host.session();
        let got: Arc<Mutex<Vec<TelemetryEvent>>> = Arc::default();
        let sink: Sink = {
            let got = got.clone();
            Arc::new(move |e| got.lock().unwrap().push(e))
        };
        let ev = || LiveEvent::Frame(Box::new(boost(0.2, 1)));
        lock(&host.state).sink = Some(sink);
        assert!(!host.forward(session + 1, ev()));
        assert!(host.forward(session, ev()));
        let got = got.lock().unwrap();
        assert_eq!(got.len(), 1, "the stale event is dropped");
        assert!(got[0].alerts.is_empty(), "the first frame is a baseline");
        drop(got);
        host.no_schema(target("PTU"), "test".into(), &quiet());
        assert!(lock(&host.state).alerts.engine.rules().len() > 10);
    }

    /// A made-up ship of the mock's class at `ms`; `hit`: one of its four faces was hit.
    fn shielded(ms: u64, hit: bool) -> Frame {
        let raw = serde_json::json!({"vehicle": {"state": {
            "name": "Test", "class_name": "MOCK_Gladius",
            "shields": {"level": if hit { 0.875 } else { 1.0 }, "faces": [if hit { 0.5 } else { 1.0 }, 1.0, 1.0, 1.0]},
            "power": {"shield_generators": true, "shield_emitters": true},
            "annunciators": {
                "hit": if hit { "ANNUNCIATOR_STATE_MAJOR_FLASHING" } else { "ANNUNCIATOR_STATE_NOMINAL" }}}}});
        Frame {
            seq: 1,
            received_ms: ms,
            snapshot: Snapshot::from_json(&raw),
            raw,
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
        }
    }

    #[test]
    fn a_stream_says_when_a_shield_face_recharges() {
        use starorg_signals::{SignalId, Source as From, Sources, Value};
        let host = TelemetryHost::default();
        let session = host.session();
        host.set_shields(Some(Shields::Ready(Arc::new(
            crate::contract::mock_telemetry::mock_shields(),
        ))));
        host.signals.begin(session, From::Game, Some("LIVE"), 0);
        let left = || {
            host.signal_bus()
                .latest(
                    SignalId::of("ship.face1.recharge_in").unwrap(),
                    Sources::ALL,
                )
                .value
        };
        let run = |from: u64, hit: bool| {
            for i in 0..20 {
                let f = shielded(from + i * 100, hit);
                assert!(host.forward(session, LiveEvent::Frame(Box::new(f))));
            }
        };
        run(10_000, false);
        assert_eq!(left(), Value::NotAvailable);
        run(12_000, true);
        // 8 s for the mock's shield, 1.9 s of them gone.
        assert_eq!(left(), Value::Number(7.0));
        // Another stream starts without the old one's countdowns.
        host.signals.begin(session, From::Game, Some("LIVE"), 0);
        host.forward(session, LiveEvent::Frame(Box::new(shielded(14_000, true))));
        assert_eq!(left(), Value::NotAvailable);
    }

    #[test]
    fn a_builds_shields_are_read_once_and_only_for_a_ship_with_faces() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::mpsc;
        let host = TelemetryHost::default();
        let reads = Arc::new(AtomicUsize::new(0));
        let later = |build: &str, gate: Option<mpsc::Receiver<()>>| {
            let reads = reads.clone();
            Some(Shields::Later {
                build: build.into(),
                read: Box::new(move || {
                    if let Some(g) = gate {
                        let _ = g.recv_timeout(Duration::from_secs(10));
                    }
                    reads.fetch_add(1, Ordering::SeqCst);
                    Some(crate::contract::mock_telemetry::mock_shields())
                }),
            })
        };
        let wait = |ok: &dyn Fn() -> bool| {
            for _ in 0..1_000 {
                if ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("not within 10 s");
        };
        let ship = shielded(10_000, false);
        let mut on_foot = shielded(10_000, false);
        on_foot.snapshot.ship = None;

        host.set_shields(later("a", None));
        assert!(host.shields_for(&on_foot).is_none());
        assert!(lock(&host.shields).read.is_some(), "not asked for yet");
        // The frame does not wait for it.
        let (go, gate) = mpsc::channel();
        host.set_shields(later("a", Some(gate)));
        assert!(host.shields_for(&ship).is_none());
        assert!(host.shields_for(&ship).is_none());
        assert_eq!(reads.load(Ordering::SeqCst), 0);
        go.send(()).unwrap();
        wait(&|| host.shields_for(&ship).is_some());
        // The next stream of the build uses it.
        host.set_shields(later("a", None));
        assert!(host.shields_for(&ship).is_some());
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        // One that is done after another channel was chosen is not used.
        let (go, gate) = mpsc::channel();
        host.set_shields(later("b", Some(gate)));
        assert!(host.shields_for(&ship).is_none());
        host.set_shields(None);
        go.send(()).unwrap();
        wait(&|| reads.load(Ordering::SeqCst) == 2 && Arc::strong_count(&host.shields) == 1);
        assert!(host.shields_for(&ship).is_none());
    }

    #[test]
    fn frames_carry_the_quantum_floor_of_their_body() {
        let host = TelemetryHost::default();
        let session = host.session();
        let got: Arc<Mutex<Vec<TelemetryEvent>>> = Arc::default();
        let sink: Sink = {
            let got = got.clone();
            Arc::new(move |e| got.lock().unwrap().push(e))
        };
        lock(&host.state).sink = Some(sink);
        let at = |seq: u64, id: &str| {
            let raw = serde_json::json!({"actor": {"state": {"location": {"hierarchy": [
                {"id": "MockSystem", "display_name": "Mock System"},
                {"id": id, "display_name": "Mock Planet"}]}}}});
            LiveEvent::Frame(Box::new(Frame {
                seq,
                received_ms: 1_000 + seq,
                snapshot: Snapshot::from_json(&raw),
                raw,
                qt_floor: None,
                qt_no_data: false,
                guns: Vec::new(),
            }))
        };
        // No game data read: no floor.
        assert!(host.forward(session, at(1, "MockPlanet")));
        host.set_qt_floors(Some(Arc::new(
            crate::contract::mock_telemetry::mock_qt_floors(),
        )));
        host.set_gun_names(Some(Arc::new(
            crate::contract::mock_telemetry::mock_gun_names(),
        )));
        assert!(host.forward(session, at(2, "MockPlanet")));
        let got = got.lock().unwrap();
        let floor = |i: usize| got[i].frame.as_ref().and_then(|f| f.qt_floor.clone());
        let no_data = |i: usize| got[i].frame.as_ref().is_some_and(|f| f.qt_no_data);
        assert_eq!(floor(0), None);
        assert!(
            no_data(0) && !no_data(1),
            "the hint only while nothing is read"
        );
        let f = floor(1).expect("the mock body has a floor");
        assert_eq!((f.body.as_str(), f.floor_m), ("Mock Planet", 3200.0));
    }

    /// A ship climbing in NAV at the mock planet; every 10th frame has no location block.
    #[test]
    fn the_host_holds_the_floor_over_frames_without_a_body_and_the_alert_fires_once() {
        let host = TelemetryHost::default();
        let session = host.session();
        let got: Arc<Mutex<Vec<TelemetryEvent>>> = Arc::default();
        let sink: Sink = {
            let got = got.clone();
            Arc::new(move |e| got.lock().unwrap().push(e))
        };
        lock(&host.state).sink = Some(sink);
        host.set_qt_floors(Some(Arc::new(
            crate::contract::mock_telemetry::mock_qt_floors(),
        )));
        let frame = |i: u64, alt: f64, place: bool| {
            let mut raw = serde_json::json!({"vehicle": {"state": {"name": "Test Ship",
                "master_mode": {"mode": "VEHICLE_MASTER_MODE_NAVIGATION"},
                "flight": {"instruments": {"altitude": alt, "quantum_fuel": 0.8}}}}});
            if place {
                raw["actor"] = serde_json::json!({"state": {"location": {"hierarchy": [
                    {"id": "MockPlanet", "display_name": "Mock Planet"}]}}});
            }
            Frame {
                seq: i,
                received_ms: 1_000 + i * 100,
                snapshot: Snapshot::from_json(&raw),
                raw,
                qt_floor: None,
                qt_no_data: false,
                guns: Vec::new(),
            }
        };
        // 3 s low, then a climb through the 3,200 m mock floor.
        for i in 0..90u64 {
            let alt = if i < 30 {
                1000.0
            } else {
                1000.0 + (i - 30) as f64 * 100.0
            };
            assert!(host.forward(
                session,
                LiveEvent::Frame(Box::new(frame(i, alt, i % 10 != 9)))
            ));
        }
        let frames: Vec<Frame> = got
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| e.frame.as_deref().cloned())
            .collect();
        assert_eq!(frames.len(), 90);
        assert!(
            frames.iter().all(|f| f.qt_floor.is_some()),
            "held over the gaps"
        );
        let mut h = hub(Notifications::InApp, false);
        let fired: Vec<String> = frames
            .iter()
            .enumerate()
            .flat_map(|(i, f)| h.frame_at(f, i as f64 * 0.1).told)
            .map(|a| a.rule)
            .filter(|r| r == "qt_available")
            .collect();
        assert_eq!(fired.len(), 1, "{fired:?}");
        // More than the hold without a body: gone.
        assert!(host.forward(
            session,
            LiveEvent::Frame(Box::new(frame(200, 9000.0, false)))
        ));
        let last = got.lock().unwrap().last().and_then(|e| e.frame.clone());
        assert!(last.is_some_and(|f| f.qt_floor.is_none()));
    }

    #[test]
    fn normalize_drops_defaults_and_refuses_misfits() {
        let mut a = AlertSettings::default();
        a.overrides.insert(
            "boost_low".into(),
            alerts::RuleOverride {
                enabled: Some(true),
                cooldown_s: Some(15.0),
                value: Some(0.25),
                rearm: None,
            },
        );
        a.overrides.insert(
            "hull_half".into(),
            alerts::RuleOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
        let n = alerts_normalize(&a).unwrap();
        assert_eq!(n.overrides.len(), 1, "{:?}", n.overrides);
        assert_eq!(n.overrides["hull_half"].enabled, Some(false));
        a.overrides.insert("nope".into(), Default::default());
        assert!(alerts_normalize(&a).unwrap_err().contains("nope"));
        a.overrides.remove("nope");
        // The callout voice: this computer's or a bundled pack, nothing else.
        for ok in ["system", "sedona", "butler"] {
            a.sounds.voice = Some(ok.into());
            assert!(alerts_normalize(&a).is_ok(), "{ok}");
        }
        a.sounds.voice = Some("../x".into());
        assert!(alerts_normalize(&a).unwrap_err().contains("no such voice"));
        a.sounds.voice = None;

        let host = TelemetryHost::default();
        let v = alerts_view(&host, &n);
        let hull = v.rules.iter().find(|r| r.id == "hull_half").unwrap();
        assert!(!hull.enabled && hull.default_enabled);
        assert_eq!(hull.threshold, Some(0.5));
        assert_eq!(hull.unit.as_deref(), Some("fraction"));
        assert!(!v.evaluating && v.recent.is_empty() && v.warnings.is_empty());
    }

    /// The alerts about a relay's teammates reach the window and its list, and no other reader.
    #[test]
    fn team_alerts_stay_local() {
        let host = TelemetryHost::default();
        let got: Arc<Mutex<Vec<TelemetryEvent>>> = Arc::default();
        let g = got.clone();
        lock(&host.state).sink = Some(Arc::new(move |e| lock(&g).push(e)));
        let mut a = AlertSettings::default();
        host.set_alerts(&a);
        host.team_alert("team_down");
        assert!(lock(&got).is_empty(), "nothing while Notifications is Off");
        a.notifications = Notifications::InAppSound;
        host.set_alerts(&a);
        lock(&host.state).alerts.team = AlertEngine::new(alerts::team_rules());
        for kind in ["team_down", "team_dead", "team_help", "team_other"] {
            host.team_alert(kind);
        }
        let fired: Vec<Alert> = lock(&got).iter().flat_map(|e| e.alerts.clone()).collect();
        let words: Vec<(&str, Option<&str>)> = fired
            .iter()
            .map(|a| (a.text.as_str(), a.sound.as_deref()))
            .collect();
        assert_eq!(
            words,
            [
                ("Teammate down", Some("critical")),
                ("Teammate dead", None),
                ("A teammate needs help", Some("warn"))
            ]
        );
        assert!(
            fired
                .iter()
                .all(|a| a.local_only && a.stream_plan.is_none())
        );
        let teamless = alerts_view_with(&host, &a, false);
        assert!(!teamless.rules.iter().any(|r| alerts::is_team_rule(&r.id)));
        let v = alerts_view_with(&host, &a, true);
        assert_eq!(v.recent.len(), 3);
        assert_eq!(
            v.rules
                .iter()
                .filter(|r| alerts::is_team_rule(&r.id))
                .count(),
            3
        );
        // The bridge hub, the bridge's rules, the signals and a paired device: nothing.
        assert!(host.hub().alerts().is_empty());
        host.hub().push_alerts(&fired);
        assert!(host.hub().alerts().is_empty());
        let served = serde_json::to_string(&crate::bridge::rules_summary(&a)).unwrap();
        assert!(!served.contains("team_"), "{served}");
        let mut batch = starorg_signals::Batch::new();
        starorg_telemetry::publish::alert_pulses(&mut batch, &fired);
        assert!(batch.is_empty());
        assert!(
            lock(&host.state)
                .alerts
                .engine
                .rules()
                .iter()
                .all(|r| !alerts::is_team_rule(&r.id))
        );
        for e in lock(&got).iter() {
            let sent = crate::lan::project::remote_event(e, true);
            assert_eq!(sent["alerts"], serde_json::json!([]));
        }
        // The stream overlay has no words for them, so it serves none.
        for a in &fired {
            assert!(crate::overlay::alert_text::entry(&a.rule).is_none());
        }
        // Test plays one, for this PC only too.
        assert!(alert_test(&a, "team_help").unwrap().local_only);
        // Their switches are saved like every other rule's.
        a.overrides.insert(
            "team_dead".into(),
            alerts::RuleOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
        a = alerts_normalize(&a).unwrap();
        assert_eq!(a.overrides.len(), 1);
        assert!(host.set_alerts(&a).is_empty(), "no warning");
        lock(&got).clear();
        host.team_alert("team_dead");
        assert!(lock(&got).is_empty());
    }

    #[test]
    fn a_test_alert_follows_the_delivery_choice() {
        let mut a = AlertSettings::default();
        assert!(alert_test(&a, "hull_half").is_err(), "refused while off");
        a.notifications = Notifications::InApp;
        let t = alert_test(&a, "hull_half").unwrap();
        assert!(t.test && t.sound.is_none() && !t.pc_sound);
        a.notifications = Notifications::InAppSound;
        assert_eq!(
            alert_test(&a, "hull_half").unwrap().sound.as_deref(),
            Some("warn")
        );
        assert!(alert_test(&a, "nope").is_err());
        // An event's test plays its choice (nothing while silent).
        assert!(alert_test(&a, "event:qt_route").unwrap().plan.is_none());
        a.sounds
            .events
            .insert("qt_route".into(), alerts::SoundChoice::Speech);
        let t = alert_test(&a, "event:qt_route").unwrap();
        assert!(t.sound_only && t.test);
        assert_eq!(
            t.plan.unwrap().speech.as_deref(),
            Some("TEST: Quantum route set")
        );
        assert!(alert_test(&a, "event:zone").is_err(), "a rule watches it");
    }
}
