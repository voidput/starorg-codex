//! An assistant's draft on one of the player's displays before it is saved
//! (docs/plans/specs/mcp-cockpit-designs.md, "Show on a display").
//!
//! It lives here, in the app's memory, and nowhere else: no setting, no display's stored cockpit
//! and no layouts file is touched, so a stop, a crash or a new start of the app leaves the display
//! with what it showed. Only the main window starts it ([`crate::contract::design_draft_live`]); no
//! tool, paired device, overlay or plugin has a way here, and a slot names nothing but a display.
//!
//! While a display shows a draft, [`crate::display::guard`] refuses the commands by which a cockpit
//! acts ([`DraftDisplay::blocks`]), whatever its page does. After the stop they stay refused until
//! that display has asked and been told that it shows nothing, or is gone.

use crate::contract::BackendState;
use crate::display::{self, Slot};
use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{Emitter, Manager};

/// Event for the main window and the display: a draft came on, went off, or has a new round.
pub const DRAFT_DISPLAY_EVENT: &str = "design-draft-display";

/// The event's payload. A display that is not `slot` leaves it alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DraftDisplayEvent {
    pub slot: Slot,
    pub showing: bool,
}

/// The draft that is on a display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub slot: Slot,
    /// The draft's id.
    pub id: String,
    /// With live values instead of samples.
    pub live: bool,
    /// The display was closed before, so it closes again at the stop.
    pub opened: bool,
    /// The round the windows were last told of.
    pub round: u32,
}

#[derive(Default)]
struct State {
    shown: Option<Shown>,
    /// Stopped, and the display has not heard of it yet.
    ending: Vec<Slot>,
}

/// One for the app: a draft is on one display at a time.
#[derive(Default)]
pub struct DraftDisplay(Mutex<State>);

impl DraftDisplay {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn shown(&self) -> Option<Shown> {
        self.state().shown.clone()
    }

    /// Whether the window `label` is a display that shows a draft, or did until it hears of the
    /// stop: its cockpit's commands are refused.
    pub fn blocks(&self, label: &str) -> bool {
        let Some(slot) = display::slot_of(label) else {
            return false;
        };
        let s = self.state();
        s.shown.as_ref().is_some_and(|x| x.slot == slot) || s.ending.contains(&slot)
    }

    /// What the display `slot` is told when it asks; told "nothing", it may act again.
    pub fn asked(&self, slot: Slot) -> Option<Shown> {
        let mut s = self.state();
        if let Some(x) = s.shown.clone().filter(|x| x.slot == slot) {
            return Some(x);
        }
        s.ending.retain(|e| *e != slot);
        None
    }
}

fn of<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::State<'_, DraftDisplay> {
    app.state::<DraftDisplay>()
}

fn tell<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot, showing: bool) {
    let e = DraftDisplayEvent { slot, showing };
    let _ = app.emit_to(display::MAIN_LABEL, DRAFT_DISPLAY_EVENT, e);
    let _ = app.emit_to(slot.label(), DRAFT_DISPLAY_EVENT, e);
}

/// Puts a draft on the display `slot`, and takes it (or another) off the one it was on. The caller
/// opens the window when `opened` says that it was closed.
pub fn show<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
    id: String,
    live: bool,
    round: u32,
) -> Shown {
    let open = app.get_webview_window(slot.label()).is_some();
    let (now, before) = {
        let state = of(app);
        let mut s = state.state();
        let before = s.shown.take();
        let same = before.as_ref().filter(|b| b.slot == slot);
        let now = Shown {
            slot,
            id,
            live,
            opened: same.map_or(!open, |b| b.opened),
            round,
        };
        s.shown = Some(now.clone());
        s.ending.retain(|e| *e != slot);
        let before = before.filter(|b| b.slot != slot);
        if let Some(b) = &before {
            s.ending.push(b.slot);
        }
        (now, before)
    };
    if let Some(b) = before {
        taken_off(app, &b, false);
    }
    tell(app, slot, true);
    now
}

/// After `b` went into `ending`: its display hears of it, or closes when it was opened for the
/// draft.
fn taken_off<R: tauri::Runtime>(app: &tauri::AppHandle<R>, b: &Shown, keep_open: bool) {
    if app.get_webview_window(b.slot.label()).is_none() {
        of(app).state().ending.retain(|e| *e != b.slot);
    } else if b.opened && !keep_open {
        display::close(app, b.slot);
    }
    tell(app, b.slot, false);
}

/// Takes the draft off its display. `only`: when it is on that one. `keep_open`: the display stays
/// open even when it was opened for the draft (something else goes on it now). `false`: none was on.
pub fn stop<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    only: Option<Slot>,
    keep_open: bool,
) -> bool {
    let before = {
        let state = of(app);
        let mut s = state.state();
        if only.is_some_and(|o| s.shown.as_ref().is_some_and(|x| x.slot != o)) {
            return false;
        }
        let Some(b) = s.shown.take() else {
            return false;
        };
        s.ending.push(b.slot);
        b
    };
    taken_off(app, &before, keep_open);
    true
}

/// The display `slot` is gone for good (not reopening): its draft with it.
pub fn display_closed<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot) {
    let Some(state) = app.try_state::<DraftDisplay>() else {
        return;
    };
    let was_on = {
        let mut s = state.state();
        s.ending.retain(|e| *e != slot);
        s.shown.take_if(|x| x.slot == slot).is_some()
    };
    if was_on {
        tell(app, slot, false);
    }
}

/// The drafts changed, or their switch did: a new round is told, and a draft that is saved,
/// discarded, too old or not allowed any more comes off. One that cannot be read just now stays:
/// the display keeps its last good round.
pub fn follow<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(x) = of(app).shown() else {
        return;
    };
    let folder = app.state::<BackendState>().0.design_drafts_folder();
    let now = match folder.as_ref().map(|f| f.read(&x.id)) {
        None | Some(Ok(None)) => {
            stop(app, Some(x.slot), false);
            return;
        }
        Some(Err(_)) => return,
        Some(Ok(Some(d))) => d.round,
    };
    let new = {
        let state = of(app);
        let mut s = state.state();
        s.shown
            .as_mut()
            .filter(|s| s.id == x.id && s.slot == x.slot && s.round != now)
            .map(|s| s.round = now)
            .is_some()
    };
    if new {
        tell(app, x.slot, true);
    }
}
