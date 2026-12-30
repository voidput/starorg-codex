//! Joystick slots in contract form (`crate::joysticks`; user guide, "Joysticks"): which stick
//! is in which slot, against the order the user saved as good, and the console lines that put
//! the binds back. Self-contained like [`super::plugins`]: types, the [`JoystickBackend`] half
//! of the backend and the commands live here. Mirrored in `app/src/lib/contract/joysticks.ts`.
//!
//! - Two commands: read, and save the order shown. No command writes to the game folder, sends
//!   a console line or presses a key.
//! - While the plugin is off both are refused, before anything is read.
//! - Stick names go to the app's own window and into the app's own saved order, nowhere else:
//!   no log line, error text, diagnostics section, bridge, LAN, relay or MCP answer has them.

use super::types::*;
use super::{BackendState, run};
use crate::joysticks::flight;
use crate::joysticks::order::{self, Block, Facts, Gap, RowState, State};
use crate::joysticks::{Stick, order::Report};
use serde::{Deserialize, Serialize};

/// `joystick_slots`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoystickSlotsRequest {
    pub channel: ChannelRef,
}

/// `joystick_slots_save`: the order in the answer that carried `stamp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoystickSaveRequest {
    pub channel: ChannelRef,
    pub stamp: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoystickStick {
    pub name: String,
    /// The product id the game shows in braces; empty when it gave none.
    pub guid: String,
}

impl From<Stick> for JoystickStick {
    fn from(s: Stick) -> Self {
        Self {
            name: s.name,
            guid: s.guid,
        }
    }
}

/// One slot (js1, js2, ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoystickSlotRow {
    pub slot: u32,
    pub now: Option<JoystickStick>,
    pub saved: Option<JoystickStick>,
    /// Where `now` was saved (`moved` only).
    pub was: Option<u32>,
    /// `null`: the controls file does not say.
    pub binds: Option<u32>,
    pub state: RowState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoystickMissing {
    pub slot: u32,
    pub stick: JoystickStick,
}

/// The answer of both commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoystickSlots {
    pub channel: ChannelRef,
    pub state: State,
    /// `not_enough_data`: what is missing.
    pub gap: Option<Gap>,
    pub game_running: bool,
    pub rows: Vec<JoystickSlotRow>,
    pub missing: Vec<JoystickMissing>,
    /// What moves the ship, as the game last saved its controls: six rows, or none when the
    /// controls file does not say.
    pub flight: Vec<flight::Row>,
    /// Console lines, in the order to type them. Only with `moved` and no `blocks`.
    pub commands: Vec<String>,
    /// `moved`: why there are no lines.
    pub blocks: Vec<Block>,
    /// Both files name the same sticks for the same slots; `null`: one of them says nothing.
    pub agree: Option<bool>,
    pub can_save: bool,
    /// Send it back with a save.
    pub stamp: String,
    /// When the good order was saved (RFC 3339).
    pub saved_at: Option<String>,
    /// The saved order is there and cannot be read.
    pub saved_unreadable: bool,
    /// The game's last start, from `Game.log`.
    pub session_at: Option<String>,
    /// When the game last wrote its controls file.
    pub controls_at: Option<String>,
}

/// The files' answer as the window gets it.
pub fn view(channel: ChannelRef, f: &Facts, saved_unreadable: bool) -> JoystickSlots {
    let time = |ms: i64| u64::try_from(ms / 1000).ok().map(rfc3339);
    let Report {
        state,
        gap,
        rows,
        missing,
        swaps,
        blocks,
        agree,
        can_save,
    } = order::report(f);
    JoystickSlots {
        channel,
        state,
        gap,
        game_running: f.running,
        rows: rows
            .into_iter()
            .map(|r| JoystickSlotRow {
                slot: r.slot,
                now: r.now.map(Into::into),
                saved: r.saved.map(Into::into),
                was: r.was,
                binds: r.binds,
                state: r.state,
            })
            .collect(),
        missing: missing
            .into_iter()
            .map(|(slot, s)| JoystickMissing {
                slot,
                stick: s.into(),
            })
            .collect(),
        flight: match &f.table {
            Some(Ok(t)) => t.flight.clone(),
            _ => Vec::new(),
        },
        commands: swaps.into_iter().map(order::command).collect(),
        blocks,
        agree,
        can_save,
        stamp: order::stamp(f),
        saved_at: f.saved.as_ref().map(|s| rfc3339(s.saved_at)),
        saved_unreadable,
        session_at: f.session.as_ref().and_then(|s| time(s.start_ms)),
        controls_at: f.table_ms.and_then(time),
    }
}

fn rfc3339(s: u64) -> String {
    starorg_core::fsutil::rfc3339(s)
}

/// What a backend read for one channel.
pub struct JoystickRead {
    pub facts: Facts,
    pub saved_unreadable: bool,
}

/// The joystick half of the backend.
pub trait JoystickBackend {
    /// `[experimental] joystick_slots`.
    fn joysticks_switch(&self) -> bool;
    fn joysticks_set_switch(&self, on: bool) -> CmdResult<()>;
    /// Reads the game's two files and the saved order. Writes nothing.
    fn joysticks_read(&self, ch: &ChannelRef) -> CmdResult<JoystickRead>;
    /// Keeps the good order in the app's own data.
    fn joysticks_write_saved(&self, ch: &ChannelRef, saved: &order::Saved) -> CmdResult<()>;

    fn joystick_slots(&self, req: JoystickSlotsRequest) -> CmdResult<JoystickSlots> {
        on(self.joysticks_switch())?;
        let r = self.joysticks_read(&req.channel)?;
        Ok(view(req.channel, &r.facts, r.saved_unreadable))
    }

    fn joystick_slots_save(&self, req: JoystickSaveRequest) -> CmdResult<JoystickSlots> {
        on(self.joysticks_switch())?;
        let mut r = self.joysticks_read(&req.channel)?;
        if order::stamp(&r.facts) != req.stamp {
            return Err(AppError::new(
                ErrorCode::Stale,
                "The order changed since this page read it. Look at it again, then save.",
            ));
        }
        let Some(saved) = order::save(&r.facts, starorg_core::fsutil::unix_now()) else {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "The game's files do not say for sure which stick is where, so nothing was saved.",
            ));
        };
        self.joysticks_write_saved(&req.channel, &saved)?;
        r.facts.saved = Some(saved);
        Ok(view(req.channel, &r.facts, false))
    }
}

fn on(switch: bool) -> CmdResult<()> {
    if switch {
        return Ok(());
    }
    Err(AppError::new(ErrorCode::Invalid, "Joystick slots is off."))
}

macro_rules! joystick_commands {
    ($( $name:ident ( $arg:ident : $ty:ty ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $arg: $ty,
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($arg)).await
            }
        )*
    };
}

joystick_commands! {
    joystick_slots(req: JoystickSlotsRequest) -> JoystickSlots;
    joystick_slots_save(req: JoystickSaveRequest) -> JoystickSlots;
}

/// Command names, in handler order (the TS side's `JOYSTICK_COMMANDS` matches).
pub const JOYSTICK_COMMAND_NAMES: &[&str] = &["joystick_slots", "joystick_slots_save"];
