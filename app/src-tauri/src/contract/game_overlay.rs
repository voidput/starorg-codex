//! The game overlay in contract form (docs/plans/specs/game-overlay.md): one of the player's
//! overlay designs over the running game. Types, the [`GameOverlayBackend`] half of the backend
//! and the commands; [`crate::game_overlay::Host`] owns the window and `config.toml`
//! `[game_overlay]`. Mirrored in `app/src/lib/contract/gameOverlay.ts`.
//!
//! Off by default. Its transport is Tauri's own (no port, no server), and its window may call
//! [`game_overlay_ready`] and `relay_team` only (`game-overlay-commands.json`), and three more
//! while the player arranges it on screen (`game_overlay_arrange_*`), which only the main window
//! starts.

use super::types::*;
use super::{BackendState, run};
use crate::game_overlay::arrange::{ArrangeEnd, ArrangePhase};
use crate::game_overlay::plan::{self, NotShown};
use crate::game_overlay::{Ask, Host, Route, Support, Switch};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use starorg_core::config::GameOverlayPrefs;
use std::collections::BTreeMap;

/// Event name of [`GameOverlayStatus`], to every window on each change. Holds no value from the
/// game.
pub const GAME_OVERLAY_EVENT: &str = "game-overlay-status";

/// Event name of a message to the overlay's own window: `{ kind, data }`.
pub const GAME_OVERLAY_PAGE_EVENT: &str = "game-overlay-page";

/// Event name of a [`GameOverlayArrangeMessage`], to the main window.
pub const GAME_OVERLAY_ARRANGE_EVENT: &str = "game-overlay-arrange";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameOverlayState {
    Off,
    /// On, and nothing shows: [`GameOverlayStatus::reason`] says why.
    Waiting,
    Shown,
    /// Shown with made-up values, without the game.
    Preview,
    /// The player arranges it on screen: [`GameOverlayStatus::arrange`].
    Arrange,
}

/// `game_overlay_status` and every other command of the main window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameOverlayStatus {
    pub prefs: GameOverlayPrefs,
    pub state: GameOverlayState,
    /// `None` while it shows.
    pub reason: Option<NotShown>,
    /// How the window gets over the game; `None`: not asked yet, or not at all.
    pub route: Option<Route>,
    /// This system can tell whether the game is in front.
    pub can_front: bool,
    /// KDE without the library only.
    pub rule_installed: Option<bool>,
    /// The chosen monitor is not there: the primary one is used.
    pub monitor_missing: bool,
    pub preview_left_s: Option<u32>,
    /// The line to bind to a key, with this install's own path.
    pub command: String,
    /// With `reason: error`.
    pub error: Option<String>,
    pub arrange: Option<GameOverlayArrange>,
    /// The place whose arrangement was not saved and can be taken up again.
    pub arrange_draft: Option<String>,
}

impl GameOverlayStatus {
    /// The settings alone, before the host runs.
    pub fn idle(prefs: GameOverlayPrefs, telemetry: bool, command: String) -> Self {
        let verdict = plan::plan(&plan::Inputs {
            enabled: prefs.enabled,
            telemetry,
            design: prefs.design.is_some(),
            support: None::<Support>,
            failed: false,
            error: false,
            preview: false,
            game: false,
            hidden: false,
            behind: false,
            ready: false,
            showing: false,
        });
        Self {
            state: if prefs.enabled {
                GameOverlayState::Waiting
            } else {
                GameOverlayState::Off
            },
            reason: verdict.err(),
            route: None,
            can_front: crate::game_overlay::front::CAN_TELL,
            rule_installed: None,
            monitor_missing: false,
            preview_left_s: None,
            command,
            error: None,
            arrange: None,
            arrange_draft: None,
            prefs,
        }
    }
}

/// `game_overlay_hide`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayHideRequest {
    pub hidden: bool,
}

/// `game_overlay_fov`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameFovRequest {
    pub channel: ChannelRef,
}

/// The field of view the game saved, for the cockpit guides of the overlay editor. This number and
/// nothing else of the game's settings file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct GameFov {
    /// Degrees from the top of the view to its bottom, 20 to 150; `None`: the game's file says none.
    pub vertical: Option<f64>,
}

/// `game_overlay_rule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayRuleRequest {
    pub install: bool,
}

/// Arranging, as every window sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayArrange {
    pub session: u32,
    pub slot: String,
    pub phase: ArrangePhase,
    /// Counted down near the end of the time without input.
    pub idle_left_s: Option<u32>,
}

/// `game_overlay_arrange`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameOverlayArrangeRequest {
    pub slot: String,
    /// What the window draws and adds from: made and read in TypeScript, only handed on here.
    pub kit: Value,
    /// Begin with the arrangement kept of this place, if there is one.
    pub resume: bool,
}

/// `game_overlay_arrange_saved`: the main window's answer to
/// [`GameOverlayArrangeMessage::Save`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayArrangeSavedRequest {
    pub session: u32,
    pub outcome: ArrangeOutcome,
}

/// `{ ok: true, slot }` or `{ ok: false, why, message }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawOutcome", into = "RawOutcome")]
pub enum ArrangeOutcome {
    /// Saved in this place.
    Saved(String),
    Refused(ArrangeRefusal, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrangeRefusal {
    /// The design was changed in the app meanwhile.
    Conflict,
    /// No free place for a copy.
    Full,
    Error,
    /// The main window said nothing. Only the host says this one.
    NoAnswer,
}

#[derive(Serialize, Deserialize)]
struct RawOutcome {
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    why: Option<ArrangeRefusal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

impl TryFrom<RawOutcome> for ArrangeOutcome {
    type Error = &'static str;

    fn try_from(r: RawOutcome) -> Result<Self, Self::Error> {
        match (r.ok, r.slot, r.why) {
            (true, Some(slot), _) => Ok(Self::Saved(slot)),
            (false, _, Some(why)) => Ok(Self::Refused(why, r.message.unwrap_or_default())),
            _ => Err("saved needs a slot, not saved a reason"),
        }
    }
}

impl From<ArrangeOutcome> for RawOutcome {
    fn from(o: ArrangeOutcome) -> Self {
        let (slot, why, message) = match o {
            ArrangeOutcome::Saved(slot) => (Some(slot), None, None),
            ArrangeOutcome::Refused(why, message) => (None, Some(why), Some(message)),
        };
        Self {
            ok: why.is_none(),
            slot,
            why,
            message,
        }
    }
}

/// `game_overlay_arrange_beat`, every second from the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameOverlayArrangeBeatRequest {
    pub session: u32,
    /// A pointer or key event since the last one.
    pub active: bool,
    /// The arrangement, only when it changed.
    pub draft: Option<Value>,
}

/// `game_overlay_arrange_save`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameOverlayArrangeSaveRequest {
    pub session: u32,
    pub design: Value,
    pub copy: bool,
    pub force: bool,
    /// Save and open (Build on screen's Open in editor): the main window opens the overlay editor
    /// after the save, and the host brings it to the front. Absent in an older page: false.
    #[serde(default)]
    pub open: bool,
}

/// `game_overlay_arrange_end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayArrangeEndRequest {
    pub session: u32,
    pub why: ArrangeLeave,
}

/// How the player leaves on the window itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrangeLeave {
    Cancel,
    Esc,
    /// Open in editor without a save (Build on screen): not kept.
    Editor,
}

/// To the main window only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "kebab-case")]
pub enum GameOverlayArrangeMessage {
    /// Save this, and answer with `game_overlay_arrange_saved`.
    Save {
        session: u32,
        slot: String,
        design: Value,
        copy: bool,
        force: bool,
        /// Open the overlay editor on the saved place after it.
        #[serde(default)]
        open: bool,
    },
    Ended {
        slot: String,
        why: ArrangeEnd,
        /// The arrangement is kept.
        draft: bool,
    },
}

/// `arrange` to the window: logical px of the monitor, counted from its corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrangeStart {
    pub session: u32,
    pub slot: String,
    pub monitor: ArrangeMonitor,
    /// Canvas px to logical px, as the overlay shows now.
    pub k: f64,
    /// The page to begin with.
    pub page: String,
    /// x, y, width and height of every part, by page and part.
    pub rects: BTreeMap<String, BTreeMap<String, [f64; 4]>>,
    /// Keys can reach the window here.
    pub keys: bool,
    pub idle_s: u32,
    pub kit: Value,
    pub draft: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrangeMonitor {
    pub name: Option<String>,
    pub w: i32,
    pub h: i32,
}

/// What arranging adds to the messages of [`GAME_OVERLAY_PAGE_EVENT`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "kebab-case")]
pub enum ArrangePageMessage {
    /// Sent hidden; the usual messages stop until [`Self::ArrangeEnd`].
    Arrange(Box<ArrangeStart>),
    /// Each second near the end of the time without input; `None` when input came again.
    ArrangeIdle {
        left_s: Option<u32>,
    },
    /// Not saved, always `ok: false`.
    ArrangeSaved(ArrangeOutcome),
    ArrangeEnd {
        why: ArrangeEnd,
    },
}

pub(crate) fn invalid(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, msg)
}

/// `prefs` with the keys of `patch` set (`null`: the default). All or nothing.
pub fn patched(
    prefs: &GameOverlayPrefs,
    patch: &Map<String, Value>,
) -> CmdResult<GameOverlayPrefs> {
    patch.iter().try_fold(prefs.clone(), |p, (k, v)| {
        let v = match v {
            Value::Null => None,
            v => Some(
                toml::Value::try_from(v)
                    .map_err(|_| invalid(format!("{k} cannot have that value.")))?,
            ),
        };
        p.with(k, v)
            .ok_or_else(|| invalid(format!("{k} cannot have that value.")))
    })
}

/// The line that shows and hides the overlay: this program (the AppImage itself, not what it
/// unpacked) with the flag.
pub fn toggle_command() -> String {
    let exe = std::env::var_os("APPIMAGE")
        .filter(|_| cfg!(target_os = "linux"))
        .map(std::path::PathBuf::from)
        .or_else(|| tauri::utils::platform::current_exe().ok())
        .map_or_else(
            || "starorg-codex-app".to_owned(),
            |p| p.display().to_string(),
        );
    command_line(&exe, cfg!(windows))
}

/// `exe` quoted for the system's own way to start a line.
pub fn command_line(exe: &str, windows: bool) -> String {
    let exe = exe.strip_prefix(r"\\?\").unwrap_or(exe);
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+:\\".contains(c);
    let exe = if windows {
        format!("\"{exe}\"")
    } else if exe.chars().all(|c| plain(c) && c != '\\') {
        exe.to_owned()
    } else {
        format!("'{}'", exe.replace('\'', r"'\''"))
    };
    format!("{exe} --overlay toggle")
}

/// The game overlay's half of the backend: where its settings are. The commands ask the host;
/// before it runs (contract tests) they answer from the settings.
pub trait GameOverlayBackend {
    fn game_overlay_host(&self) -> &Host;
    /// `[game_overlay]` as saved.
    fn game_overlay_prefs(&self) -> GameOverlayPrefs;
    /// Save `[game_overlay]`. Only the host calls it once it runs.
    fn game_overlay_save(&self, prefs: &GameOverlayPrefs) -> CmdResult<()>;
    /// Live telemetry's switch.
    fn game_overlay_telemetry_on(&self) -> bool;
    /// One Activity line: a state or an error, never a value.
    fn game_overlay_activity(&self, _line: &str, _warn: bool) {}
    /// Read from the game's own file, which is only ever read. Unreadable counts as `None`.
    fn game_overlay_fov(&self, req: GameFovRequest) -> CmdResult<GameFov>;
    /// [`GameOverlayStatus::command`].
    fn game_overlay_command(&self) -> String {
        toggle_command()
    }

    /// The host's answer to `ask`, or the settings alone while it does not run.
    fn game_overlay_ask(&self, ask: Ask) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_host().ask(ask).unwrap_or_else(|| {
            Ok(GameOverlayStatus::idle(
                self.game_overlay_prefs(),
                self.game_overlay_telemetry_on(),
                self.game_overlay_command(),
            ))
        })
    }

    fn game_overlay_status(&self) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_ask(Ask::Status)
    }

    /// Change the given settings (`null`: back to the default); the others stay.
    fn game_overlay_set(&self, req: Map<String, Value>) -> CmdResult<GameOverlayStatus> {
        if !self.game_overlay_host().running() {
            self.game_overlay_save(&patched(&self.game_overlay_prefs(), &req)?)?;
        }
        self.game_overlay_ask(Ask::Set(req))
    }

    /// Show the overlay for 20 s with made-up values, with or without the game.
    fn game_overlay_preview(&self) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_ask(Ask::Preview)
    }

    /// "Hide now" and "Show again": what `--overlay` does.
    fn game_overlay_hide(&self, req: GameOverlayHideRequest) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_ask(Ask::Switch(if req.hidden {
            Switch::Hide
        } else {
            Switch::Show
        }))
    }

    /// "Try again" after the page stopped three times or the window could not open.
    fn game_overlay_retry(&self) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_ask(Ask::Retry)
    }

    /// KDE without the library: write or remove our own KWin rule. Only ever from the player's
    /// own button.
    fn game_overlay_rule(&self, req: GameOverlayRuleRequest) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_ask(Ask::Rule(req.install))
    }

    /// [`Self::game_overlay_ask`] for what only a running host can do.
    fn game_overlay_arranging(&self, ask: Ask) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_host()
            .ask(ask)
            .unwrap_or_else(|| Err(invalid("The game overlay does not run.")))
    }

    /// The player's own button or global key: the overlay takes the pointer and is arranged where it is seen.
    fn game_overlay_arrange(&self, req: GameOverlayArrangeRequest) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_arranging(Ask::Arrange(req))
    }

    fn game_overlay_arrange_stop(&self) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_ask(Ask::ArrangeStop)
    }

    fn game_overlay_arrange_saved(
        &self,
        req: GameOverlayArrangeSavedRequest,
    ) -> CmdResult<GameOverlayStatus> {
        self.game_overlay_arranging(Ask::ArrangeSaved(req))
    }

    fn game_overlay_arrange_beat(&self, req: GameOverlayArrangeBeatRequest) -> CmdResult<()> {
        self.game_overlay_arranging(Ask::ArrangeBeat(req)).map(drop)
    }

    fn game_overlay_arrange_save(&self, req: GameOverlayArrangeSaveRequest) -> CmdResult<()> {
        self.game_overlay_arranging(Ask::ArrangeSave(req)).map(drop)
    }

    fn game_overlay_arrange_end(&self, req: GameOverlayArrangeEndRequest) -> CmdResult<()> {
        self.game_overlay_arranging(Ask::ArrangeEnd(req)).map(drop)
    }
}

macro_rules! game_overlay_commands {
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

game_overlay_commands! {
    game_overlay_status() -> GameOverlayStatus;
    game_overlay_set(req: Map<String, Value>) -> GameOverlayStatus;
    game_overlay_preview() -> GameOverlayStatus;
    game_overlay_hide(req: GameOverlayHideRequest) -> GameOverlayStatus;
    game_overlay_retry() -> GameOverlayStatus;
    game_overlay_rule(req: GameOverlayRuleRequest) -> GameOverlayStatus;
    game_overlay_fov(req: GameFovRequest) -> GameFov;
}

/// The overlay's page listens now: the host answers with `hello` and `place`. Of no use to any
/// other window.
#[tauri::command(rename_all = "snake_case")]
pub fn game_overlay_ready<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    state: tauri::State<'_, BackendState>,
) -> CmdResult<()> {
    if window.label() != crate::game_overlay::LABEL {
        return Err(invalid("Only the game overlay's own window says this."));
    }
    state.0.game_overlay_host().page_ready();
    Ok(())
}

/// Refused unless the caller is the window `label`, whatever the guard let through.
fn only_from<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, label: &str) -> CmdResult<()> {
    if window.label() == label {
        return Ok(());
    }
    Err(invalid("This window cannot do this."))
}

macro_rules! arrange_commands {
    ($( $from:expr => $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name<R: tauri::Runtime>(
                window: tauri::WebviewWindow<R>,
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                only_from(&window, $from)?;
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

// The main window starts it, stops it and saves; the overlay's own window beats, asks to save and
// leaves, and only while it is on (`display::display_may_call`, then the host).
arrange_commands! {
    crate::display::MAIN_LABEL => game_overlay_arrange(req: GameOverlayArrangeRequest) -> GameOverlayStatus;
    crate::display::MAIN_LABEL => game_overlay_arrange_stop() -> GameOverlayStatus;
    crate::display::MAIN_LABEL => game_overlay_arrange_saved(req: GameOverlayArrangeSavedRequest) -> GameOverlayStatus;
    crate::game_overlay::LABEL => game_overlay_arrange_beat(req: GameOverlayArrangeBeatRequest) -> ();
    crate::game_overlay::LABEL => game_overlay_arrange_save(req: GameOverlayArrangeSaveRequest) -> ();
    crate::game_overlay::LABEL => game_overlay_arrange_end(req: GameOverlayArrangeEndRequest) -> ();
}

/// Command names, in handler order (the TS side's `GAME_OVERLAY_COMMANDS` matches).
pub const GAME_OVERLAY_COMMAND_NAMES: &[&str] = &[
    "game_overlay_status",
    "game_overlay_set",
    "game_overlay_preview",
    "game_overlay_hide",
    "game_overlay_retry",
    "game_overlay_rule",
    "game_overlay_ready",
    "game_overlay_arrange",
    "game_overlay_arrange_stop",
    "game_overlay_arrange_saved",
    "game_overlay_arrange_beat",
    "game_overlay_arrange_save",
    "game_overlay_arrange_end",
    "game_overlay_fov",
];
