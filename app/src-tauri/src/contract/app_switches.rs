//! App switches (docs/plans/specs/cockpit-controls.md, 1): the few parts of the app a cockpit's
//! `app_switch` element turns on and off, for the main window and the display windows.
//!
//! - A closed list ([`AppSwitch`]): one read and one write over it, so that a display needs none
//!   of the commands behind it (`set_relay_settings` carries an address and a room password,
//!   `plugin_set_enabled` takes any id). An id that is not in the list is refused.
//! - The name of a switch, its state and why it cannot be used come from here, never from a
//!   design. The answer holds nothing else: no address, no room, no account, no error text of the
//!   part behind it ([`AppSwitchState`]).
//! - Off is done at once. On is decided per switch ([`AppSwitch::turning_on`]): what sends data
//!   from this PC, serves it or takes key presses only asks, always; another plugin asks unless
//!   it already ran since the app started. [`AppSwitchOutcome::Asked`] brings the main window to
//!   the front with that question ([`APP_SWITCH_ASK_EVENT`]), and nothing has changed.
//! - `on` is the player's switch, so that what is on can always be switched off; whether it also
//!   works is its [`AppSwitchPhase`].
//! - Not here: "Pages follow the game" (the window's own, `page_follow` in TypeScript).
//!
//! Mirrored in `app/src/lib/contract/appSwitches.ts`.

use super::game_overlay::GameOverlayState;
use super::overlay::OverlayState;
use super::plugins::{
    PLUGINS_EVENT, PluginInfo, PluginParty, PluginSetOutcome, PluginSetRequest, PluginStateInfo,
};
use super::relay::RelayPublisher;
use super::telemetry::{
    ScreenHolds, Sink, TELEMETRY_ALERTS_EVENT, TELEMETRY_EVENT, TelemetryAlertsMute,
    TelemetryEvent, TelemetryStatusEvent,
};
use super::types::*;
use super::{Backend, BackendState, run};
use crate::game_overlay::plan::NotShown;
use crate::plugins as ids;
use serde::{Deserialize, Serialize};
use serde_json::{Map, json};
use starorg_core::telemetry::Notifications;
use tauri::Emitter;

/// Event name of an [`AppSwitchAsk`], to the main window only: open the question of that switch.
pub const APP_SWITCH_ASK_EVENT: &str = "app-switch-ask";

/// `from` of the events a switch sends: no window's label, so that every window reads again.
const FROM: &str = "app-switch";

/// Every switch a cockpit can have, in the order the editor lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppSwitch {
    Telemetry,
    AlertSounds,
    GameOverlay,
    StreamOverlay,
    Relay,
    PluginBridge,
    PluginJoysticks,
    PluginNav,
    PluginTrades,
    PluginSettingsBackup,
    PluginDumpers,
}

/// What a press that switches something on does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurningOn {
    /// It stays on this PC and was set up in the app: at once.
    AtOnce,
    /// At once when it already ran since the app started; asks else.
    IfItRan,
    /// It sends data from this PC, serves it or lets a program press keys: always asks.
    Asks,
}

impl AppSwitch {
    /// Each switch has its decision here; a new one does not build without.
    pub fn turning_on(self) -> TurningOn {
        match self {
            AppSwitch::Telemetry | AppSwitch::AlertSounds | AppSwitch::GameOverlay => {
                TurningOn::AtOnce
            }
            AppSwitch::PluginJoysticks
            | AppSwitch::PluginNav
            | AppSwitch::PluginTrades
            | AppSwitch::PluginSettingsBackup => TurningOn::IfItRan,
            AppSwitch::StreamOverlay
            | AppSwitch::Relay
            | AppSwitch::PluginBridge
            | AppSwitch::PluginDumpers => TurningOn::Asks,
        }
    }

    pub const ALL: [AppSwitch; 11] = [
        AppSwitch::Telemetry,
        AppSwitch::AlertSounds,
        AppSwitch::GameOverlay,
        AppSwitch::StreamOverlay,
        AppSwitch::Relay,
        AppSwitch::PluginBridge,
        AppSwitch::PluginJoysticks,
        AppSwitch::PluginNav,
        AppSwitch::PluginTrades,
        AppSwitch::PluginSettingsBackup,
        AppSwitch::PluginDumpers,
    ];

    pub fn id(self) -> &'static str {
        match self {
            AppSwitch::Telemetry => "telemetry",
            AppSwitch::AlertSounds => "alert_sounds",
            AppSwitch::GameOverlay => "game_overlay",
            AppSwitch::StreamOverlay => "stream_overlay",
            AppSwitch::Relay => "relay",
            AppSwitch::PluginBridge => "plugin_bridge",
            AppSwitch::PluginJoysticks => "plugin_joysticks",
            AppSwitch::PluginNav => "plugin_nav",
            AppSwitch::PluginTrades => "plugin_trades",
            AppSwitch::PluginSettingsBackup => "plugin_settings_backup",
            AppSwitch::PluginDumpers => "plugin_dumpers",
        }
    }

    pub fn parse(id: &str) -> Option<AppSwitch> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The plugin behind it. Fixed ids of the app's own plugins: never one from a file, and not
    /// the two that let another program or a developer in (MCP server, Developer tools).
    pub fn plugin(self) -> Option<&'static str> {
        Some(match self {
            AppSwitch::PluginBridge => ids::BRIDGE_ID,
            AppSwitch::PluginJoysticks => ids::JOYSTICKS_ID,
            AppSwitch::PluginNav => ids::NAV_ID,
            AppSwitch::PluginTrades => ids::TRADE_LOG_ID,
            AppSwitch::PluginSettingsBackup => ids::SETTINGS_BACKUP_ID,
            AppSwitch::PluginDumpers => ids::DUMPERS_ID,
            AppSwitch::Telemetry
            | AppSwitch::AlertSounds
            | AppSwitch::GameOverlay
            | AppSwitch::StreamOverlay
            | AppSwitch::Relay => return None,
        })
    }

    /// The name of one that is no plugin (a plugin says its own).
    fn name(self) -> &'static str {
        match self {
            AppSwitch::Telemetry => "Live telemetry",
            AppSwitch::AlertSounds => "Alert sounds",
            AppSwitch::GameOverlay => "Game overlay",
            AppSwitch::StreamOverlay => "Stream overlay",
            AppSwitch::Relay => "Relay sharing",
            _ => "Plugin",
        }
    }
}

/// Why something that is on does nothing now. No detail: that is in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppSwitchPhase {
    /// For the game, Live telemetry, or somebody else.
    Waiting,
    NotConnected,
    Failed,
}

/// One switch as the app reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSwitchState {
    pub id: AppSwitch,
    pub name: String,
    /// `null`: the app cannot say now.
    pub on: Option<bool>,
    /// On, and not working now; `null`: it works, or it is off.
    pub phase: Option<AppSwitchPhase>,
    /// It can be pressed now. Off is always possible for one that is on.
    pub available: bool,
    /// Why it cannot, in a few words.
    pub reason: Option<String>,
    /// Switching it on asks on the PC first.
    pub asks: bool,
}

/// `app_switches_get`: the switches this version has. One that is not in it (a build without the
/// relay or the stream overlay) is left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSwitches {
    pub switches: Vec<AppSwitchState>,
}

/// `app_switch_set`. The id is text here, so that an unknown one is refused in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSwitchSetRequest {
    pub id: String,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppSwitchOutcome {
    Done,
    /// Nothing changed: the main window asks.
    Asked,
}

/// The answer to `app_switch_set`: what happened, and every switch as the app reports it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSwitchSetResult {
    pub outcome: AppSwitchOutcome,
    pub switches: Vec<AppSwitchState>,
}

/// [`APP_SWITCH_ASK_EVENT`]'s payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSwitchAsk {
    pub id: AppSwitch,
    /// What the player asked for.
    pub on: bool,
}

fn state(id: AppSwitch, on: Option<bool>, off_reason: Option<&str>) -> AppSwitchState {
    // What is on can always be switched off; a reason only keeps one from being switched on.
    let reason = match on {
        Some(true) => None,
        Some(false) => off_reason,
        None => Some(off_reason.unwrap_or("Not known now")),
    };
    AppSwitchState {
        id,
        name: id.name().to_owned(),
        on,
        phase: None,
        available: reason.is_none(),
        reason: reason.map(str::to_owned),
        asks: false,
    }
}

impl AppSwitchState {
    fn phase(mut self, phase: Option<AppSwitchPhase>) -> Self {
        self.phase = phase.filter(|_| self.on == Some(true));
        self
    }
}

fn telemetry(b: &dyn Backend) -> AppSwitchState {
    let id = AppSwitch::Telemetry;
    let Ok(st) = b.telemetry_status() else {
        return state(id, None, None);
    };
    let reason = if !st.settings.enabled {
        Some("Turn on Live telemetry in the app first")
    } else if st.replay.is_some() {
        Some("A recording is playing")
    } else if b.telemetry_background_pick(&st).is_none() {
        Some("Choose a game channel in the app first")
    } else {
        None
    };
    state(id, Some(st.streaming.is_some()), reason)
}

fn alert_sounds(b: &dyn Backend) -> AppSwitchState {
    let on = b
        .telemetry_alerts()
        .ok()
        .map(|a| a.settings.notifications == Notifications::InAppSound && !a.settings.sounds.muted);
    state(AppSwitch::AlertSounds, on, None)
}

fn game_overlay(b: &dyn Backend) -> AppSwitchState {
    let id = AppSwitch::GameOverlay;
    let Ok(st) = b.game_overlay_status() else {
        return state(id, None, None);
    };
    let reason = st
        .prefs
        .design
        .is_none()
        .then_some("Choose an overlay in the app first");
    let phase = match (st.state, st.reason) {
        (GameOverlayState::Off | GameOverlayState::Waiting, Some(why)) => Some(match why {
            NotShown::LibraryMissing
            | NotShown::LibraryTooOld
            | NotShown::DesktopCannot
            | NotShown::PageFailed
            | NotShown::Error
            | NotShown::Stopped => AppSwitchPhase::Failed,
            NotShown::Off
            | NotShown::TelemetryOff
            | NotShown::NoDesign
            | NotShown::GameNotRunning
            | NotShown::Hidden
            | NotShown::GameNotInFront
            | NotShown::Opening
            | NotShown::NothingToShow => AppSwitchPhase::Waiting,
        }),
        _ => None,
    };
    state(id, Some(st.prefs.enabled), reason).phase(phase)
}

fn stream_overlay(b: &dyn Backend) -> Option<AppSwitchState> {
    let id = AppSwitch::StreamOverlay;
    if !b.overlay_host().available() {
        return None;
    }
    Some(match b.overlay_status() {
        Ok(st) => {
            let phase = match st.state {
                OverlayState::Listening if st.no_channel => Some(AppSwitchPhase::Waiting),
                OverlayState::Listening => None,
                OverlayState::Off | OverlayState::WaitingForTelemetry => {
                    Some(AppSwitchPhase::Waiting)
                }
                OverlayState::PortInUse | OverlayState::Failed => Some(AppSwitchPhase::Failed),
            };
            state(id, Some(st.enabled), None).phase(phase)
        }
        Err(_) => state(id, None, None),
    })
}

/// Why sharing cannot be started while the relay's plugin is not at work. `p`: its row.
fn relay_plugin_off(p: Option<&PluginInfo>) -> &'static str {
    match p {
        Some(p) if p.package.as_ref().is_some_and(|k| k.installed.is_none()) => {
            "Install its plugin in the app first"
        }
        // On, and held, blocked, failed or not started yet.
        Some(p) if p.enabled => "Its plugin cannot run now",
        _ => "Turn on its plugin in the app first",
    }
}

fn relay<'a>(
    b: &dyn Backend,
    plugins: impl FnOnce() -> Option<&'a [PluginInfo]>,
) -> Option<AppSwitchState> {
    let Ok(st) = b.relay_status() else {
        return Some(state(AppSwitch::Relay, None, None));
    };
    if !st.available {
        return None;
    }
    let reason = (!st.plugin).then(|| {
        let row = plugins().and_then(|l| l.iter().find(|p| p.id == ids::RELAY_ID));
        relay_plugin_off(row)
    });
    let phase = match st.publisher {
        RelayPublisher::Connected { .. } if st.blocked_by.is_empty() => None,
        RelayPublisher::Connected { .. } | RelayPublisher::Off | RelayPublisher::Waiting => {
            Some(AppSwitchPhase::Waiting)
        }
        RelayPublisher::Connecting | RelayPublisher::Unreachable { .. } => {
            Some(AppSwitchPhase::NotConnected)
        }
        RelayPublisher::NeedsSignIn | RelayPublisher::Replaced | RelayPublisher::Refused { .. } => {
            Some(AppSwitchPhase::Failed)
        }
    };
    Some(
        state(
            AppSwitch::Relay,
            Some(st.plugin && st.settings.enabled),
            reason,
        )
        .phase(phase),
    )
}

/// The party this app gives the plugin: a row with another one is not it. Dumper's Repo is run by
/// its own community.
fn party(id: AppSwitch) -> PluginParty {
    match id {
        AppSwitch::PluginDumpers => PluginParty::Third,
        _ => PluginParty::First,
    }
}

/// A plugin that is part of the app, by its fixed id; not in this build: left out.
fn plugin(id: AppSwitch, list: Option<&[PluginInfo]>) -> Option<AppSwitchState> {
    let want = id.plugin()?;
    let Some(list) = list else {
        return Some(state(id, None, None));
    };
    let p = list
        .iter()
        .find(|p| p.id == want && p.party == party(id) && p.package.is_none())?;
    let reason = matches!(p.state, PluginStateInfo::Unavailable { .. })
        .then_some("Not available on this PC");
    let phase = match p.state {
        PluginStateInfo::Running => None,
        PluginStateInfo::Off | PluginStateInfo::Waiting { .. } => Some(AppSwitchPhase::Waiting),
        PluginStateInfo::Failed { .. } | PluginStateInfo::Unavailable { .. } => {
            Some(AppSwitchPhase::Failed)
        }
    };
    let mut s = state(id, Some(p.enabled), reason).phase(phase);
    s.name = p.name.clone();
    Some(s)
}

/// The plugins' rows; `None`: they cannot be read now.
fn rows(b: &dyn Backend) -> Option<Vec<PluginInfo>> {
    let l = b.plugins_list().ok().filter(|l| l.error.is_none())?;
    Some(l.plugins)
}

/// Whether the plugin ran since the app started: the player had it on, set up.
fn ran(b: &dyn Backend, id: AppSwitch) -> bool {
    id.plugin().is_some_and(|p| {
        b.plugins_audit().is_ok_and(|a| {
            a.entries
                .iter()
                .any(|e| e.plugin == p && e.kind == "started")
        })
    })
}

/// Reads the part behind `id` only; `plugins` gives the rows when a plugin is behind it.
fn read_one<'a>(
    b: &dyn Backend,
    id: AppSwitch,
    plugins: impl FnOnce() -> Option<&'a [PluginInfo]>,
) -> Option<AppSwitchState> {
    let mut s = match id {
        AppSwitch::Telemetry => telemetry(b),
        AppSwitch::AlertSounds => alert_sounds(b),
        AppSwitch::GameOverlay => game_overlay(b),
        AppSwitch::StreamOverlay => stream_overlay(b)?,
        AppSwitch::Relay => relay(b, plugins)?,
        AppSwitch::PluginBridge
        | AppSwitch::PluginJoysticks
        | AppSwitch::PluginNav
        | AppSwitch::PluginTrades
        | AppSwitch::PluginSettingsBackup
        | AppSwitch::PluginDumpers => plugin(id, plugins())?,
    };
    s.asks = asks(b, id);
    Some(s)
}

/// Switching `id` on asks in the main window.
fn asks(b: &dyn Backend, id: AppSwitch) -> bool {
    match id.turning_on() {
        TurningOn::AtOnce => false,
        TurningOn::IfItRan => !ran(b, id),
        TurningOn::Asks => true,
    }
}

/// Every switch of this build, as the parts behind them report it.
pub fn read(b: &dyn Backend) -> Vec<AppSwitchState> {
    let plugins = rows(b);
    AppSwitch::ALL
        .into_iter()
        .filter_map(|id| read_one(b, id, || plugins.as_deref()))
        .collect()
}

fn invalid(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, msg)
}

/// The part behind the switch refused. Its own words may hold an address, so they stay here.
fn refused(name: &str) -> AppError {
    AppError::new(
        ErrorCode::Internal,
        format!("{name} did not change. Look at it in the app on the PC."),
    )
}

/// Switches `id` for the window `label`. Asks for what cannot be done from here and changes
/// nothing then. A switch that already is as asked stays as it is.
pub fn set(
    b: &dyn Backend,
    holds: &ScreenHolds,
    label: &str,
    sink: Sink,
    id: AppSwitch,
    on: bool,
) -> CmdResult<AppSwitchOutcome> {
    // Stopping to share waits for nothing: no other part, and not the relay's own status.
    if id == AppSwitch::Relay && !on && b.relay_host().available() {
        return b
            .relay_stop_sharing()
            .map(|()| AppSwitchOutcome::Done)
            .map_err(|_| refused(id.name()));
    }
    let by_plugin = id.plugin().is_some() || id == AppSwitch::Relay;
    let plugins = by_plugin.then(|| rows(b)).flatten();
    let now = read_one(b, id, || plugins.as_deref())
        .ok_or_else(|| invalid("This version of the app does not have that switch."))?;
    if now.on == Some(on) {
        return Ok(AppSwitchOutcome::Done);
    }
    if let Some(why) = now.reason {
        return Err(invalid(format!("{}: {why}.", now.name)));
    }
    if on && now.asks {
        return Ok(AppSwitchOutcome::Asked);
    }
    let failed = |_| refused(&now.name);
    match id {
        AppSwitch::Telemetry if on => {
            let st = b.telemetry_status().map_err(failed)?;
            let ch = b
                .telemetry_background_pick(&st)
                .ok_or_else(|| refused(&now.name))?;
            super::telemetry::start_for(b, holds, label, ch, sink).map_err(failed)?;
        }
        AppSwitch::Telemetry => {
            b.telemetry_stop().map_err(failed)?;
        }
        AppSwitch::AlertSounds => {
            // On: heard again as it was, every alert or the critical ones.
            let critical = b
                .telemetry_alerts()
                .map_err(failed)?
                .settings
                .sounds
                .critical_only;
            b.telemetry_alerts_mute(TelemetryAlertsMute {
                muted: !on,
                critical_only: on.then_some(critical),
            })
            .map_err(failed)?;
        }
        AppSwitch::GameOverlay => {
            let patch = Map::from_iter([("enabled".to_owned(), json!(on))]);
            b.game_overlay_set(patch).map_err(failed)?;
        }
        AppSwitch::StreamOverlay => {
            let port = b.overlay_prefs().port;
            b.overlay_configure(super::overlay::OverlayConfigureRequest { enabled: on, port })
                .map_err(failed)?;
        }
        // Stopped above; starting only asks.
        AppSwitch::Relay => return Err(refused(&now.name)),
        AppSwitch::PluginBridge
        | AppSwitch::PluginJoysticks
        | AppSwitch::PluginNav
        | AppSwitch::PluginTrades
        | AppSwitch::PluginSettingsBackup
        | AppSwitch::PluginDumpers => {
            let r = b
                .plugin_set_enabled(PluginSetRequest {
                    id: id.plugin().unwrap_or_default().to_owned(),
                    enabled: on,
                    // Off is at once, also for one that others use: they wait.
                    confirm: !on,
                })
                .map_err(failed)?;
            return match r.outcome {
                PluginSetOutcome::Done => Ok(AppSwitchOutcome::Done),
                PluginSetOutcome::NeedsConfirm | PluginSetOutcome::NeedsSetup => {
                    Ok(AppSwitchOutcome::Asked)
                }
                PluginSetOutcome::Refused => Err(refused(&now.name)),
            };
        }
    }
    Ok(AppSwitchOutcome::Done)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn app_switches_get(state: tauri::State<'_, BackendState>) -> CmdResult<AppSwitches> {
    run(&state, |b| Ok(AppSwitches { switches: read(b) })).await
}

/// One press on an `app_switch` element. Refused on a display that shows an assistant's draft
/// (`draft_blocks` in display-commands.json).
#[tauri::command(rename_all = "snake_case")]
pub async fn app_switch_set<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    holds: tauri::State<'_, ScreenHolds>,
    req: AppSwitchSetRequest,
) -> CmdResult<AppSwitchSetResult> {
    let id =
        AppSwitch::parse(&req.id).ok_or_else(|| invalid("That is not a switch of the app."))?;
    let holds = holds.inner().clone();
    let label = window.label().to_owned();
    let to = app.clone();
    let r = run(&state, move |b| {
        let sink: Sink = std::sync::Arc::new(move |ev: TelemetryEvent| {
            let _ = to.emit(TELEMETRY_EVENT, ev);
        });
        let outcome = set(b, &holds, &label, sink, id, req.on)?;
        Ok(AppSwitchSetResult {
            outcome,
            switches: read(b),
        })
    })
    .await?;
    match r.outcome {
        AppSwitchOutcome::Asked => {
            crate::tray::show_main(&app);
            let to = tauri::EventTarget::webview_window(crate::display::MAIN_LABEL);
            let _ = app.emit_to(to, APP_SWITCH_ASK_EVENT, AppSwitchAsk { id, on: req.on });
        }
        AppSwitchOutcome::Done => {
            if id == AppSwitch::AlertSounds {
                let from = FROM.to_owned();
                let _ = app.emit(TELEMETRY_ALERTS_EVENT, TelemetryStatusEvent { from });
            }
            // After every one: each window with switches on it reads them again.
            let from = id.plugin().map_or(FROM, |_| PLUGINS_EVENT);
            super::telemetry::status_changed(&app, from);
        }
    }
    Ok(r)
}

/// Command names, in handler order (`APP_SWITCH_COMMANDS` in `appSwitches.ts` matches).
pub const APP_SWITCH_COMMAND_NAMES: &[&str] = &["app_switches_get", "app_switch_set"];

#[cfg(test)]
#[path = "tests_app_switches.rs"]
pub(super) mod tests;
