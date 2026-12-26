//! The game overlay in contract form (docs/plans/specs/game-overlay.md): one of the player's
//! overlay designs over the running game. Types, the [`GameOverlayBackend`] half of the backend
//! and the commands; [`crate::game_overlay::Host`] owns the window and `config.toml`
//! `[game_overlay]`. Mirrored in `app/src/lib/contract/gameOverlay.ts`.
//!
//! Off by default. Its transport is Tauri's own (no port, no server), and its window may call
//! [`game_overlay_ready`] and `relay_team` only (`game-overlay-commands.json`).

use super::types::*;
use super::{BackendState, run};
use crate::game_overlay::plan::{self, NotShown};
use crate::game_overlay::{Ask, Host, Route, Support, Switch};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use starorg_core::config::GameOverlayPrefs;

/// Event name of [`GameOverlayStatus`], to every window on each change. Holds no value from the
/// game.
pub const GAME_OVERLAY_EVENT: &str = "game-overlay-status";

/// Event name of a message to the overlay's own window: `{ kind, data }`.
pub const GAME_OVERLAY_PAGE_EVENT: &str = "game-overlay-page";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameOverlayState {
    Off,
    /// On, and nothing shows: [`GameOverlayStatus::reason`] says why.
    Waiting,
    Shown,
    /// Shown with made-up values, without the game.
    Preview,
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
            prefs,
        }
    }
}

/// `game_overlay_hide`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayHideRequest {
    pub hidden: bool,
}

/// `game_overlay_rule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOverlayRuleRequest {
    pub install: bool,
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

/// Command names, in handler order (the TS side's `GAME_OVERLAY_COMMANDS` matches).
pub const GAME_OVERLAY_COMMAND_NAMES: &[&str] = &[
    "game_overlay_status",
    "game_overlay_set",
    "game_overlay_preview",
    "game_overlay_hide",
    "game_overlay_retry",
    "game_overlay_rule",
    "game_overlay_ready",
];
