//! The one owner of the game overlay's window and settings (docs/plans/specs/game-overlay.md,
//! "Who owns what"). Every change is a message to one thread; each round it looks at what there
//! is, asks [`plan`] and makes the window match.
//!
//! [`Engine`] is that thread's work without the thread: the clock is passed in, the desktop is a
//! [`Desk`] and the app a [`Source`], so the tests run all of it without a window.
//!
//! The feed is the overlay design page's own ([`PageState`], crate::overlay::designs): the design
//! by allowlist, the page and parts that show, their values. What differs is set in
//! [`Engine::project`]: a relay's teammates' parts show (this is the player's own screen;
//! the teammates themselves never pass here, the page asks `relay_team`), CrimeStat is this
//! window's own choice, and there is no sound. Navigation's parts are drawn too; where the player
//! is reaches them only through [`Source::values`], with Navigation's "Show my position over the
//! game" on (docs/plans/specs/nav-game-overlay.md, "Over the game").
//!
//! While the player arranges it on screen ([`Engine::arrange`]) there is no feed: the page draws
//! made-up values by itself, and the window takes the pointer. [`Engine::end_arrange`] is the only
//! way out, and lets clicks through before anything else.

use super::arrange::{
    Arrange, ArrangeEnd, ArrangePhase, DESIGN_MAX, Due, IDLE_MS, KIT_MAX, Kept, bytes,
};
use super::fit::{Canvas, Layout, layout, on_monitor};
use super::plan::{Inputs, NotShown, plan, retry, settle, wants_stream};
use super::{Area, Place, Reason, Route, Support};
use crate::contract::cockpit::CockpitDoc;
use crate::contract::game_overlay::{
    ArrangeLeave, ArrangeMonitor, ArrangeOutcome, ArrangePageMessage as Tell, ArrangeRefusal,
    ArrangeStart, GameOverlayArrange, GameOverlayArrangeBeatRequest, GameOverlayArrangeEndRequest,
    GameOverlayArrangeMessage, GameOverlayArrangeRequest, GameOverlayArrangeSaveRequest,
    GameOverlayArrangeSavedRequest, GameOverlayState as State, GameOverlayStatus, invalid, patched,
};
use crate::contract::types::{AppError, CmdResult, ErrorCode};
use crate::designer::overlay_design::{self, Follow, Serving, is_live, serve, view_values};
use crate::designer::panel_overlay::{PanelPrivacy, nav_sample_values, sample_values};
use crate::overlay::designs::PageState;
use crate::telemetry_hub::HubAlert;
use serde_json::{Map, Value as Json, json};
use starorg_core::config::GameOverlayPrefs;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Between two rounds while the window is there.
const FAST_MS: i64 = 250;
/// Between two looks at the game, the monitors and Live telemetry's switch.
const SLOW_MS: i64 = 3_000;
/// Between two reads of the design.
const DOC_MS: i64 = 2_000;
const BEAT_MS: i64 = 1_000;
pub const PREVIEW_MS: i64 = 20_000;
/// Another window in front this long before the overlay goes: focus passing through a
/// notification, the Steam overlay or the game's own splash leaves it alone.
pub const FRONT_HOLD_MS: i64 = 250;
/// A part's way out ends before the window goes.
const FADE_MS: i64 = 400;
/// A page that says nothing this long counts as one that ended.
const READY_MS: i64 = 30_000;

/// Show or hide: `--overlay` and the page's button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    Toggle,
    Show,
    Hide,
}

/// What a command asks of the host.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Status,
    Set(Map<String, Json>),
    Preview,
    Switch(Switch),
    Retry,
    /// Write (or remove) our KWin rule.
    Rule(bool),
    /// From the player's own button in the main window or their global key, and from nowhere else.
    Arrange(GameOverlayArrangeRequest),
    ArrangeStop,
    ArrangeSaved(GameOverlayArrangeSavedRequest),
    /// These three from the overlay's own window, while it is arranged.
    ArrangeBeat(GameOverlayArrangeBeatRequest),
    ArrangeSave(GameOverlayArrangeSaveRequest),
    ArrangeEnd(GameOverlayArrangeEndRequest),
}

type Reply = Sender<CmdResult<GameOverlayStatus>>;

pub(super) enum Msg {
    Ask(Ask, Option<Reply>),
    /// The page listens.
    Ready,
    /// The page's process ended, in the window opened as number `.0`.
    PageGone(u64),
    /// The desktop closed the window opened as number `.0`: its monitor went away, for one.
    WindowGone(u64),
    /// A monitor came or went, also when the list looks the same afterwards.
    Monitors,
    Quit,
}

/// A monitor as the host sees it: name and origin in physical px as the player's choice keeps
/// them, and its place in logical px.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub name: Option<String>,
    pub at: (i64, i64),
    pub area: Area,
    pub primary: bool,
}

/// The desktop: the window, the monitors, the program in front.
pub trait Desk {
    fn support(&mut self) -> Result<Support, String>;
    fn screens(&mut self) -> Vec<Screen>;
    fn can_front(&self) -> bool;
    /// Whether the game (one of the processes `game`) is in front; `None`: not known now.
    fn game_in_front(&mut self, game: &[u32]) -> Option<bool>;
    /// Not asked for a while: what watches the front may let go.
    fn front_idle(&mut self) {}
    /// Build the window at `place`, hidden, as number `n`.
    fn open(&mut self, place: &Place, n: u64) -> Result<(), String>;
    /// `keys`: it is about to be arranged there, and may have the keyboard.
    fn place(&mut self, place: &Place, keys: bool) -> Result<(), String>;
    fn show(&mut self) -> Result<(), String>;
    fn hide(&mut self) -> Result<(), String>;
    fn close(&mut self);
    /// One message to the window's page.
    fn send(&mut self, kind: &str, data: Json);
    /// Open or shut the commands the window has only while it is arranged.
    fn commands(&mut self, open: bool);
    /// Whether keys can reach the window here.
    fn can_keys(&mut self) -> bool;
    /// The window takes the pointer, or lets it through again. On, [`Self::renew`] has to be called
    /// every round, or the desk lets go by itself.
    fn pointer(&mut self, on: bool) -> Result<(), String>;
    /// A click gives the window the keyboard, or nothing does.
    fn keys(&mut self, on: bool) -> Result<(), String>;
    /// Our KWin rule, if there is one, lets the window have no keys, now and not at its next place.
    fn shut_rule(&mut self) -> Result<(), String>;
    /// The window was taken away with the focus on it, and the desktop then left it on nothing:
    /// give it back to the program before. The window is in place and hidden, before and after.
    fn focus_back(&mut self) -> Result<(), String>;
    /// False: the desk let go of the pointer by itself.
    fn renew(&mut self) -> bool;
    /// One message to the main window.
    fn to_main(&mut self, m: &GameOverlayArrangeMessage);
    /// The main window to the front: the player asked for the editor (Build on screen).
    fn focus_main(&mut self);
    /// Write our KWin rule for a window at this place, or remove it.
    fn rule(&mut self, place: Option<&Place>) -> Result<(), String>;
    /// Tell every window.
    fn status(&mut self, s: &GameOverlayStatus);
}

/// The app: settings, designs, values, the game's process.
pub trait Source {
    fn prefs(&self) -> GameOverlayPrefs;
    fn save(&self, p: &GameOverlayPrefs) -> CmdResult<()>;
    fn command(&self) -> String;
    fn telemetry_on(&self) -> bool;
    /// `None`: it could not be read now, or its file is damaged or a newer version's.
    fn doc(&self) -> Option<CockpitDoc>;
    /// The bus's served values, plus `nav.*` only while Navigation shows the position here, plus the
    /// server the player is on (`super::server_values`, `pc.shard` and the rest).
    fn values(&self) -> BTreeMap<String, Json>;
    /// Navigation's "Show my position over the game" is on (with the plugin): a Preview then
    /// draws made-up `nav.*` too.
    fn position(&self) -> bool;
    /// The relay's team now, for whether the team parts draw; `None`: no relay.
    fn team(&self) -> Option<starorg_relay::team::Team>;
    fn link(&self) -> &'static str;
    fn last_alert(&self) -> u64;
    fn alerts(&self, seen: u64, last: u64) -> Vec<HubAlert>;
    /// The process ids of the running game.
    fn game(&self) -> Vec<u32>;
    /// [`Host::wants_stream`] changed.
    fn stream_changed(&self);
    fn activity(&self, line: &str, warn: bool);
}

/// The handle the backend and the commands hold. Without [`Host::start`] (contract tests) there is
/// no thread and [`Host::ask`] answers `None`.
#[derive(Clone, Default)]
pub struct Host(Arc<Shared>);

#[derive(Default)]
struct Shared {
    tx: Mutex<Option<Sender<Msg>>>,
    /// Dropped by the thread when it ends.
    done: Mutex<Option<Receiver<()>>>,
    wants: Arc<AtomicBool>,
    /// The last status of a thread that stopped by a fault: what [`Ask::Status`] answers from then on.
    stopped: Arc<Mutex<Option<GameOverlayStatus>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn gone() -> AppError {
    AppError::new(
        ErrorCode::Internal,
        "The game overlay stopped. Restart the app.",
    )
}

impl Host {
    /// Start the thread, once. `desk` is made on it, with the way back for the window's messages.
    pub(super) fn start<D: Desk, S: Source + Send + 'static>(
        &self,
        desk: impl FnOnce(Sender<Msg>) -> D + Send + 'static,
        source: S,
    ) {
        let mut slot = lock(&self.0.tx);
        if slot.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (end, done) = channel::<()>();
        let (back, wants) = (tx.clone(), self.0.wants.clone());
        let stopped = self.0.stopped.clone();
        let spawned = std::thread::Builder::new()
            .name("starorg-game-overlay".into())
            .spawn(move || {
                let _end = end;
                let base = Instant::now();
                let now = move || base.elapsed().as_millis() as i64;
                let last = Engine::new(desk(back), source, wants).run_guarded(&rx, now);
                // Before `rx` goes: whoever still waits for an answer finds it.
                *lock(&stopped) = last;
            });
        if spawned.is_ok() {
            *slot = Some(tx);
            *lock(&self.0.done) = Some(done);
        }
    }

    pub fn running(&self) -> bool {
        lock(&self.0.tx).is_some()
    }

    fn tell(&self, m: Msg) -> bool {
        lock(&self.0.tx)
            .as_ref()
            .is_some_and(|tx| tx.send(m).is_ok())
    }

    /// Ask and wait for the status after it. Blocks while a window opens: never on the event
    /// loop's thread, which the window needs.
    pub fn ask(&self, ask: Ask) -> Option<CmdResult<GameOverlayStatus>> {
        if !self.running() {
            return None;
        }
        let status = ask == Ask::Status;
        let (tx, rx) = channel();
        self.tell(Msg::Ask(ask, Some(tx)));
        Some(rx.recv().unwrap_or_else(|_| {
            // A window that opens after the fault heard no status event: it is told here.
            let last = status.then(|| lock(&self.0.stopped).clone()).flatten();
            last.ok_or_else(gone)
        }))
    }

    /// `--overlay`: nothing waits for it.
    pub fn switch(&self, s: Switch) {
        self.tell(Msg::Ask(Ask::Switch(s), None));
    }

    pub fn page_ready(&self) {
        self.tell(Msg::Ready);
    }

    /// The overlay reads Live telemetry with no other screen open.
    pub fn wants_stream(&self) -> bool {
        self.0.wants.load(Ordering::SeqCst)
    }

    /// End the thread, for good. Does not wait: the event loop's thread may call it, and the
    /// thread may be waiting for that one.
    pub fn stop(&self) {
        self.tell(Msg::Quit);
        self.0.wants.store(false, Ordering::SeqCst);
    }

    /// [`Host::stop`], and wait up to `at_most` for the thread to end.
    pub fn shutdown(&self, at_most: Duration) {
        self.stop();
        if let Some(done) = lock(&self.0.done).take() {
            let _ = done.recv_timeout(at_most);
        }
    }
}

struct Win {
    n: u64,
    opened: i64,
    ready: bool,
    visible: bool,
    /// Nothing shows since; it goes when the fade is over.
    hide_at: Option<i64>,
    /// Where the window is; `None`: it has to be put there again.
    at: Option<Place>,
    /// The layout and opacity the page was told.
    told: Option<(Layout, f64)>,
    /// `None`: the page waits for `hello`.
    page: Option<PageState>,
    card_until: i64,
    last_beat: i64,
}

struct Preview {
    since: i64,
    /// Its one made-up card was sent.
    card: bool,
}

/// Arranging ended while the main window was saving.
struct Late {
    session: u32,
    /// The player chose another overlay or monitor instead: that choice stays.
    chose: bool,
}

struct Engine<D, S> {
    desk: D,
    src: S,
    wants: Arc<AtomicBool>,
    prefs: GameOverlayPrefs,
    support: Option<Support>,
    screens: Vec<Screen>,
    telemetry: bool,
    game: Vec<u32>,
    /// The game was seen in front since it started: until then (a desktop where its window is
    /// not seen at all, a game in gamescope) another window never hides the overlay.
    game_seen_in_front: bool,
    /// Since when another window is in front.
    other_since: Option<i64>,
    hidden: bool,
    preview: Option<Preview>,
    error: Option<String>,
    /// When the page's process ended by itself.
    ends: Vec<i64>,
    /// When the desktop took the window away.
    lost: Vec<i64>,
    failed: bool,
    reopen_at: Option<i64>,
    slow_at: i64,
    doc: Option<CockpitDoc>,
    doc_at: Option<i64>,
    serving: Option<Arc<Serving>>,
    follow: Follow,
    seen_alert: u64,
    win: Option<Win>,
    count: u64,
    last: Option<GameOverlayStatus>,
    arrange: Option<Arrange>,
    /// The last arrangement that was not saved.
    kept: Option<Kept>,
    late: Option<Late>,
    /// The window went with its monitor while it was arranged ([`Desk::focus_back`]).
    refocus: bool,
    session: u32,
}

/// Why the overlay cannot be arranged on this desktop.
fn cannot(reason: Option<Reason>) -> &'static str {
    match reason {
        Some(Reason::LibraryMissing) => "This desktop needs gtk-layer-shell to show the overlay.",
        Some(Reason::LibraryTooOld) => "gtk-layer-shell is older than 0.6. Update it.",
        _ => "This desktop cannot put a window over a fullscreen game.",
    }
}

impl<D: Desk, S: Source> Engine<D, S> {
    fn new(desk: D, src: S, wants: Arc<AtomicBool>) -> Self {
        Self {
            prefs: src.prefs(),
            seen_alert: src.last_alert(),
            desk,
            src,
            wants,
            support: None,
            screens: Vec::new(),
            telemetry: false,
            game: Vec::new(),
            game_seen_in_front: false,
            other_since: None,
            hidden: false,
            preview: None,
            error: None,
            ends: Vec::new(),
            lost: Vec::new(),
            failed: false,
            reopen_at: None,
            slow_at: 0,
            doc: None,
            doc_at: None,
            serving: None,
            follow: Follow::default(),
            win: None,
            count: 0,
            last: None,
            arrange: None,
            kept: None,
            late: None,
            refocus: false,
            session: 0,
        }
    }

    /// [`Self::run`]; a fault in it never leaves the window over the game, where nothing could take
    /// it away any more. The last status after a fault, `None` after a plain end.
    fn run_guarded(
        mut self,
        rx: &Receiver<Msg>,
        now: impl Fn() -> i64,
    ) -> Option<GameOverlayStatus> {
        if catch_unwind(AssertUnwindSafe(|| self.run(rx, &now))).is_ok() {
            return None;
        }
        // Not `close`: the fault may have come between the window and the note of it.
        let _ = catch_unwind(AssertUnwindSafe(|| self.desk.close()));
        let _ = catch_unwind(AssertUnwindSafe(|| self.desk.commands(false)));
        let _ = catch_unwind(AssertUnwindSafe(|| self.desk.shut_rule()));
        let _ = catch_unwind(AssertUnwindSafe(|| {
            self.stream(false);
            self.src.activity(
                "Game overlay: stopped by a fault in it. Restart the app to use it again",
                true,
            );
        }));
        // The last status: the page, its quick settings and the tray no longer say "Showing".
        let _ = catch_unwind(AssertUnwindSafe(|| {
            (self.arrange, self.preview) = (None, None);
            self.publish(Err(NotShown::Stopped), now());
        }));
        self.last.filter(|s| s.reason == Some(NotShown::Stopped))
    }

    fn run(&mut self, rx: &Receiver<Msg>, now: impl Fn() -> i64) {
        let mut waiting: Option<(Reply, CmdResult<()>)> = None;
        loop {
            let wait = self.round(now());
            if let (Some((reply, r)), Some(st)) = (waiting.take(), &self.last) {
                let _ = reply.send(r.map(|()| st.clone()));
            }
            let msg = match wait {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(ms) => rx.recv_timeout(Duration::from_millis(ms.max(0) as u64)),
            };
            match msg {
                Ok(Msg::Ask(ask, reply)) => {
                    let r = self.answer(ask, now());
                    waiting = reply.map(|tx| (tx, r));
                }
                Ok(Msg::Ready) => self.page_ready(),
                Ok(Msg::PageGone(n)) => {
                    if self.win.as_ref().is_some_and(|w| w.n == n) {
                        self.page_ended(now());
                    }
                }
                Ok(Msg::WindowGone(n)) => {
                    if self.win.as_ref().is_some_and(|w| w.n == n) {
                        self.window_gone(now());
                    }
                }
                Ok(Msg::Monitors) => {
                    self.slow_at = now();
                    self.monitors_changed();
                }
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.close();
        if self.arrange.is_some() {
            self.shut_rule();
        }
    }

    // ---- What was asked ----------------------------------------------------------------------

    fn answer(&mut self, ask: Ask, now: i64) -> CmdResult<()> {
        match ask {
            Ask::Status => {
                if self.kept.is_some() {
                    self.read_doc(now, DOC_MS);
                }
                // The settings page is open: a library installed meanwhile counts at once.
                if !self.support.is_some_and(|s| s.ready()) {
                    self.support = None;
                    self.look_at_desktop();
                }
                if !self.on() {
                    self.screens = self.desk.screens();
                }
            }
            Ask::Set(patch) => return self.set(&patch, now),
            Ask::Preview if self.arrange.is_some() => return Err(stop_first()),
            Ask::Preview => {
                self.read_doc(now, 0);
                if self.serving.is_none() {
                    return Err(invalid("Choose an overlay first."));
                }
                self.error = None;
                self.slow_at = now;
                self.start_preview(now);
            }
            Ask::Switch(s) => self.switch(s),
            Ask::Retry => self.forgive(),
            Ask::Rule(_) if self.arrange.is_some() => return Err(stop_first()),
            Ask::Rule(install) => return self.rule(install),
            Ask::Arrange(r) => return self.arrange(r, now),
            Ask::ArrangeStop => self.end_arrange(ArrangeEnd::Stopped),
            Ask::ArrangeSaved(r) => return self.saved(r, now),
            Ask::ArrangeBeat(r) => {
                let a = self.arranged(r.session)?;
                a.beat(r.active, r.draft, now);
                if a.phase() == ArrangePhase::Starting {
                    self.take_input(now);
                }
            }
            Ask::ArrangeSave(r) => return self.hand_over(r, now),
            Ask::ArrangeEnd(r) => {
                self.arranged(r.session)?;
                self.end_arrange(match r.why {
                    ArrangeLeave::Cancel => ArrangeEnd::Cancel,
                    ArrangeLeave::Esc => ArrangeEnd::Esc,
                    ArrangeLeave::Editor => ArrangeEnd::Editor,
                });
            }
        }
        Ok(())
    }

    // ---- Arrange on screen -------------------------------------------------------------------

    fn arrange(&mut self, r: GameOverlayArrangeRequest, now: i64) -> CmdResult<()> {
        let not_found = |m: &str| AppError::new(ErrorCode::NotFound, m);
        if self.arrange.is_some() {
            return Err(stop_first());
        }
        if bytes(&r.kit) > KIT_MAX {
            return Err(invalid("This overlay is too large to arrange on screen."));
        }
        self.read_doc(now, 0);
        if self.read(&r.slot).is_none() {
            return Err(not_found("There is no overlay in that place."));
        }
        // The player asks for the window, as "Try again" does.
        self.forgive();
        self.look_at_desktop();
        match self.support {
            Some(s) if s.ready() => {}
            Some(s) => return Err(invalid(cannot(s.reason))),
            None => return Err(invalid(self.error.take().unwrap_or(cannot(None).into()))),
        }
        self.screens = self.desk.screens();
        let mut a = Arrange::new(self.session.wrapping_add(1), r.slot, r.kit, now);
        let (screen, _) = self
            .screen()
            .ok_or_else(|| not_found("No monitor was found."))?;
        (a.monitor, a.monitor_name) = (screen.area, screen.name.clone());
        let same = self.prefs.design.as_ref() == Some(&a.slot);
        a.draft = self.kept.take().and_then(|k| {
            let fits = k.slot == a.slot && k.size == (a.monitor.width, a.monitor.height);
            (r.resume && fits).then_some(k.design)
        });
        self.end_preview();
        (self.late, self.refocus) = (None, false);
        self.session = a.session;
        if !same {
            self.follow = Follow::default();
        }
        self.arrange = Some(a);
        self.project();
        let page = self.page();
        if let Some(a) = &mut self.arrange {
            a.page = page;
        }
        self.src
            .activity("Game overlay: being arranged on screen", false);
        Ok(())
    }

    /// The arranging `session` is about; any other changes nothing.
    fn arranged(&mut self, session: u32) -> CmdResult<&mut Arrange> {
        self.arrange
            .as_mut()
            // Nothing from the window counts before it was told to begin.
            .filter(|a| a.session == session && a.told())
            .ok_or_else(|| invalid("The overlay is not being arranged."))
    }

    /// The page beats: the window takes the pointer. Set while it is hidden, so its first picture
    /// is also the first moment it takes anything, and no frame of the compositor is waited for.
    fn take_input(&mut self, now: i64) {
        if let Some(w) = &mut self.win {
            // Also when showing fails half way: the end hides it then.
            w.visible = true;
        }
        let on = self
            .desk
            .pointer(true)
            .and_then(|()| self.desk.keys(true))
            .and_then(|()| self.desk.show());
        if let Err(e) = on {
            self.src
                .activity(&format!("Game overlay: cannot be arranged: {e}"), true);
            return self.end_arrange(ArrangeEnd::Error);
        }
        if let Some(a) = &mut self.arrange {
            a.turn_on(now);
        }
    }

    /// Save on the bar: the main window does it.
    fn hand_over(&mut self, r: GameOverlayArrangeSaveRequest, now: i64) -> CmdResult<()> {
        let a = self.arranged(r.session)?;
        if a.phase() != ArrangePhase::On {
            return Err(invalid("It is being saved already."));
        }
        if bytes(&r.design) > DESIGN_MAX {
            return Err(invalid("This overlay is too large to save."));
        }
        a.ask_to_save(&r.design, r.open, now);
        let save = GameOverlayArrangeMessage::Save {
            session: r.session,
            slot: a.slot.clone(),
            design: r.design,
            copy: r.copy,
            force: r.force,
            open: r.open,
        };
        self.desk.to_main(&save);
        Ok(())
    }

    /// The main window's answer.
    fn saved(&mut self, r: GameOverlayArrangeSavedRequest, now: i64) -> CmdResult<()> {
        if let Some(l) = self.late.take_if(|l| l.session == r.session) {
            return match r.outcome {
                ArrangeOutcome::Saved(slot) => self.saved_late(&l, &slot, now),
                // What was arranged is kept.
                ArrangeOutcome::Refused(..) => Ok(()),
            };
        }
        let a = self.arranged(r.session)?;
        if a.phase() != ArrangePhase::Saving {
            return Err(invalid("Nothing is being saved."));
        }
        let slot = match r.outcome {
            ArrangeOutcome::Refused(why, message) => {
                self.not_saved(why, message, now);
                return Ok(());
            }
            ArrangeOutcome::Saved(slot) => slot,
        };
        self.end_arrange(ArrangeEnd::Saved);
        self.take_saved(&slot, now)?;
        if self.serving.is_some() && !(self.prefs.enabled && !self.game.is_empty()) {
            self.start_preview(now);
        }
        Ok(())
    }

    /// It ended before the answer, but the design is written: nothing is left to offer again, and
    /// it shows as large as it was placed.
    fn saved_late(&mut self, l: &Late, slot: &str, now: i64) -> CmdResult<()> {
        self.kept = None;
        if l.chose && self.prefs.design.as_deref() != Some(slot) {
            return Ok(());
        }
        self.take_saved(slot, now)
    }

    /// The saved design is the one shown in game.
    fn take_saved(&mut self, slot: &str, now: i64) -> CmdResult<()> {
        // The saved canvas is the monitor's shape: at its own size it is what the player saw.
        let mut patch = Map::new();
        patch.insert("design".into(), json!(slot));
        patch.insert("scale".into(), json!(1.0));
        let next = patched(&self.prefs, &patch)?;
        self.src.save(&next)?;
        self.prefs = next;
        self.follow = Follow::default();
        self.read_doc(now, 0);
        self.project();
        Ok(())
    }

    fn not_saved(&mut self, why: ArrangeRefusal, message: String, now: i64) {
        if let Some(a) = &mut self.arrange {
            a.back_on(now);
        }
        self.tell(Tell::ArrangeSaved(ArrangeOutcome::Refused(why, message)));
    }

    /// One of the messages arranging adds, to the page.
    fn tell(&mut self, m: Tell) {
        if let Ok(Json::Object(mut o)) = serde_json::to_value(m)
            && let Some(Json::String(kind)) = o.remove("kind")
        {
            self.desk
                .send(&kind, o.remove("data").unwrap_or_else(|| json!({})));
        }
    }

    /// The only way out of arranging, in this order: clicks go through again, the window's extra
    /// commands are shut, its keys are off, it is hidden (the desktop gives the focus back), and
    /// only then is anybody told. The rounds after it bring the overlay back as it was.
    fn end_arrange(&mut self, why: ArrangeEnd) {
        let Some(a) = self.arrange.take() else { return };
        let mut held = self.win.is_some() && self.desk.pointer(false).is_err();
        self.desk.commands(false);
        if held {
            // It may still take clicks: gone is gone.
            self.close();
        }
        if self.win.is_some() {
            held = self.desk.keys(false).is_err();
            self.conceal();
        }
        if held {
            self.close();
        }
        if let Some(w) = &mut self.win {
            // Placed and told anew before it shows, and with a KWin rule without keys.
            (w.at, w.told, w.page) = (None, None, None);
            self.tell(Tell::ArrangeEnd { why });
        }
        if self.prefs.design.as_ref() != Some(&a.slot) {
            self.follow = Follow::default();
        }
        self.late = (a.phase() == ArrangePhase::Saving && why != ArrangeEnd::Saved).then(|| Late {
            session: a.session,
            chose: why == ArrangeEnd::Settings,
        });
        self.refocus = a.phase() != ArrangePhase::Starting
            && matches!(why, ArrangeEnd::MonitorGone | ArrangeEnd::WindowGone);
        let slot = a.slot.clone();
        let editor = a.to_editor(why);
        self.kept = a.keep(why);
        let draft = self.kept.is_some();
        self.desk
            .to_main(&GameOverlayArrangeMessage::Ended { slot, why, draft });
        if editor {
            // Click-through and hidden by now: the editor opens in the main window.
            self.desk.focus_main();
        }
        self.src
            .activity("Game overlay: no longer being arranged", false);
        self.project();
        self.shut_rule();
    }

    /// The player's desktop never holds a rule that lets the window have keys for longer than
    /// arranging lasts. Only logged: the window is click-through and hidden by now.
    fn shut_rule(&mut self) {
        if let Err(e) = self.desk.shut_rule() {
            let line = format!("Game overlay: the KWin rule still lets keys in: {e}");
            self.src.activity(&line, true);
        }
    }

    /// One round of arranging.
    fn arranging(&mut self, now: i64) {
        // Alerts from now do not wait for its end.
        self.seen_alert = self.src.last_alert();
        self.open(now);
        let Some(a) = &mut self.arrange else { return };
        let Some(w) = self.win.as_mut().filter(|w| w.ready) else {
            return;
        };
        if !a.told() {
            return self.begin(now);
        }
        if a.phase() == ArrangePhase::Starting {
            return;
        }
        if !self.desk.renew() {
            // This thread stood still for too long, and the desk let go.
            return self.end_arrange(ArrangeEnd::Error);
        }
        if now - w.last_beat >= BEAT_MS {
            w.last_beat = now;
            self.desk.send("beat", json!({}));
        }
        if let Some(left_s) = a.idle_news(now) {
            self.tell(Tell::ArrangeIdle { left_s });
        }
    }

    /// The window goes to the whole monitor, hidden, and its page is told to begin.
    fn begin(&mut self, now: i64) {
        self.rest();
        let keys = self.desk.can_keys();
        let Some(place) = self.arrange.as_ref().map(|a| Place::whole(a.monitor)) else {
            return;
        };
        if self.win.is_none() || self.desk.place(&place, true).is_err() {
            self.end_arrange(ArrangeEnd::Error);
            if self.win.is_some() {
                self.window_gone(now);
            }
            return;
        }
        let Some(s) = self.serving.clone() else {
            return;
        };
        let all = every_place(&s);
        let d = &s.design;
        // Every part, also one whose panel is gone: none may lose its place.
        let pages = d.pages.iter().map(|p| {
            let parts = p.parts.iter().map(|x| (x.id.clone(), x.at)).collect();
            (p.id.as_str(), parts)
        });
        let (k, rects) = on_monitor(place.monitor, (d.w, d.h), &all, pages, &self.prefs);
        let Some(a) = &mut self.arrange else { return };
        a.tell(now);
        let start = ArrangeStart {
            session: a.session,
            slot: a.slot.clone(),
            monitor: ArrangeMonitor {
                name: a.monitor_name.clone(),
                w: a.monitor.width,
                h: a.monitor.height,
            },
            k,
            page: a.page.clone(),
            rects,
            keys,
            idle_s: (IDLE_MS / 1000) as u32,
            kit: std::mem::take(&mut a.kit),
            draft: a.draft.clone(),
        };
        self.desk.commands(true);
        self.tell(Tell::Arrange(Box::new(start)));
    }

    /// What came due since the last round.
    fn arrange_due(&mut self, now: i64) {
        match self.arrange.as_mut().and_then(|a| a.due(now)) {
            Some(Due::End(why)) => {
                self.end_arrange(why);
                if why == ArrangeEnd::PageQuiet {
                    self.page_ended(now);
                }
            }
            Some(Due::NoAnswer) => {
                let m = "The app did not answer. Try again.".to_owned();
                self.not_saved(ArrangeRefusal::NoAnswer, m, now);
            }
            None => {}
        }
    }

    // ---- What was asked, further -------------------------------------------------------------

    fn start_preview(&mut self, now: i64) {
        self.preview = Some(Preview {
            since: now,
            card: false,
        });
    }

    fn set(&mut self, patch: &Map<String, Json>, now: i64) -> CmdResult<()> {
        let next = patched(&self.prefs, patch)?;
        if self.prefs.enabled && !next.enabled {
            // Before anything that can fail.
            self.end_arrange(ArrangeEnd::SwitchOff);
        }
        let other = next.design != self.prefs.design;
        if other {
            self.read_doc(now, 0);
            if let (Some(d), Some(doc)) = (&next.design, &self.doc)
                && doc
                    .overlay_designs
                    .get(d)
                    .and_then(|v| overlay_design::read(d, v))
                    .is_none()
            {
                return Err(AppError::new(
                    ErrorCode::NotFound,
                    "There is no overlay in that place.",
                ));
            }
        }
        let monitor = |p: &GameOverlayPrefs| (p.monitor_name.clone(), p.monitor_x, p.monitor_y);
        if other || monitor(&next) != monitor(&self.prefs) {
            self.end_arrange(ArrangeEnd::Settings);
        }
        self.src.save(&next)?;
        let was = std::mem::replace(&mut self.prefs, next);
        self.error = None;
        if self.prefs.enabled != was.enabled {
            self.slow_at = now;
            self.hidden = false;
            self.forgive();
            let to = if self.prefs.enabled { "on" } else { "off" };
            self.src
                .activity(&format!("Game overlay: turned {to}"), false);
        }
        if other {
            self.follow = Follow::default();
        }
        self.project();
        Ok(())
    }

    /// Only while something shows or could: with the game not running there is nothing to hide, and
    /// a switch the player cannot see must not wait for the next game. Never turns the overlay on.
    fn switch(&mut self, s: Switch) {
        if (self.preview.is_some() || self.arrange.is_some()) && s != Switch::Show {
            self.end_arrange(ArrangeEnd::Flag);
            self.end_preview();
            self.hidden = !self.game.is_empty();
        } else if self.prefs.enabled && !self.game.is_empty() {
            self.hidden = match s {
                Switch::Toggle => !self.hidden,
                Switch::Show => false,
                Switch::Hide => true,
            };
        }
    }

    /// "Try again", and the switch turned on.
    fn forgive(&mut self) {
        self.error = None;
        self.failed = false;
        self.ends.clear();
        self.reopen_at = None;
        self.support = None;
    }

    fn rule(&mut self, install: bool) -> CmdResult<()> {
        self.look_at_desktop();
        if self
            .support
            .is_none_or(|s| s.route != Some(Route::KwinRule))
        {
            return Err(invalid("This desktop does not use the KWin rule."));
        }
        let place = if install {
            self.screens = self.desk.screens();
            let page = self.page();
            let at = self
                .lay_out(&page)
                .map(|l| l.place)
                .or_else(|| Some(Place::whole(self.screen()?.0.area)));
            Some(at.ok_or_else(|| invalid("No monitor was found."))?)
        } else {
            None
        };
        let done = self.desk.rule(place.as_ref());
        self.support = None;
        self.error = None;
        self.look_at_desktop();
        done.map_err(|e| AppError::new(ErrorCode::Internal, e))?;
        let what = if install { "added" } else { "removed" };
        self.src
            .activity(&format!("Game overlay: KWin rule {what}"), false);
        Ok(())
    }

    fn page_ready(&mut self) {
        if self.arrange.as_ref().is_some_and(Arrange::told) {
            // It loaded anew and knows nothing of it.
            self.end_arrange(ArrangeEnd::PageEnded);
        }
        if let Some(w) = &mut self.win {
            w.ready = true;
            w.page = None;
        }
    }

    fn page_ended(&mut self, now: i64) {
        self.end_arrange(ArrangeEnd::PageEnded);
        self.close();
        self.ends.push(now);
        match retry(&mut self.ends, now) {
            Some(wait) => {
                self.reopen_at = Some(now + wait);
                self.src
                    .activity("Game overlay: its page stopped and opens again", true);
            }
            None => {
                self.failed = true;
                self.src.activity(
                    "Game overlay: its page stopped three times and stays closed",
                    true,
                );
            }
        }
    }

    /// The desktop took the window away, or it is not where it can be placed. No fault of the page:
    /// it opens again after a moment, where the monitors are by then.
    fn window_gone(&mut self, now: i64) {
        self.end_arrange(ArrangeEnd::WindowGone);
        self.close();
        self.lost.push(now);
        self.reopen_at = Some(now + settle(&mut self.lost, now));
        self.slow_at = now;
        self.support = None;
        if self.lost.len() == 1 {
            self.src.activity(
                "Game overlay: the desktop closed its window; it opens again",
                false,
            );
        }
    }

    /// Errors may be over, and a surface goes with its monitor: the window is put in place again.
    fn monitors_changed(&mut self) {
        self.end_arrange(ArrangeEnd::MonitorGone);
        self.error = None;
        self.support = None;
        if let Some(w) = &mut self.win {
            w.at = None;
        }
    }

    /// The window cannot be opened: closed until something changes.
    fn fail(&mut self, why: String) {
        self.end_arrange(ArrangeEnd::Error);
        self.close();
        self.src
            .activity(&format!("Game overlay: no window: {why}"), true);
        self.error = Some(why);
    }

    // ---- One round ---------------------------------------------------------------------------

    fn on(&self) -> bool {
        self.prefs.enabled || self.preview.is_some() || self.arrange.is_some()
    }

    /// Make the window match. The answer is how long nothing has to be looked at again; `None`:
    /// until a message comes.
    fn round(&mut self, now: i64) -> Option<i64> {
        if self
            .preview
            .as_ref()
            .is_some_and(|p| now >= p.since + PREVIEW_MS)
        {
            self.end_preview();
        }
        self.arrange_due(now);
        if !self.on() {
            self.close();
            self.game.clear();
            self.hidden = false;
            self.publish(Err(NotShown::Off), now);
            self.stream(false);
            return None;
        }
        if now >= self.slow_at {
            self.slow(now);
        }
        self.read_doc(now, DOC_MS);
        self.look_at_desktop();
        if self.arrange.is_some() {
            self.arranging(now);
        }
        if self.arrange.is_some() {
            self.publish(Ok(()), now);
            self.stream(wants_stream(&Inputs {
                design: self.prefs.design.is_some(),
                ..self.inputs(false, true)
            }));
            return Some(FAST_MS);
        }
        let watch = self.prefs.front_only && self.desk.can_front() && !self.game.is_empty();
        let behind = self.behind(watch, now);
        // Would it show with a page that listens and has something to show?
        let may = plan(&Inputs {
            ready: true,
            showing: true,
            ..self.inputs(behind, false)
        });
        let mut showing = false;
        match may {
            Ok(()) => {
                self.open(now);
                showing = self.feed(now);
            }
            Err(why) => {
                // Alerts from now do not wait for the window to come back.
                self.seen_alert = self.src.last_alert();
                if why.keeps_window() {
                    self.rest();
                } else {
                    self.close();
                }
            }
        }
        let i = self.inputs(behind, showing);
        self.publish(plan(&i), now);
        self.stream(wants_stream(&i));
        let fast = watch || (may.is_ok() && self.win.is_some());
        let next = [
            Some(self.slow_at),
            fast.then_some(now + FAST_MS),
            self.reopen_at.filter(|_| self.win.is_none()),
            self.preview.as_ref().map(|p| p.since + PREVIEW_MS),
            self.win.as_ref().and_then(|w| w.hide_at),
        ];
        Some((next.into_iter().flatten().min()? - now).max(10))
    }

    /// Whether the game is behind another window: asked only while `watch`, for longer than
    /// [`FRONT_HOLD_MS`], and only after its own window was once seen in front. Back in front
    /// shows it at once.
    fn behind(&mut self, watch: bool, now: i64) -> bool {
        if !watch || self.preview.is_some() {
            if !watch {
                self.desk.front_idle();
                self.game_seen_in_front &= !self.game.is_empty();
            }
            self.other_since = None;
            return false;
        }
        let game = self.game.clone();
        match self.desk.game_in_front(&game) {
            Some(true) => {
                self.game_seen_in_front = true;
                self.other_since = None;
                false
            }
            Some(false) if self.game_seen_in_front => {
                now - *self.other_since.get_or_insert(now) >= FRONT_HOLD_MS
            }
            _ => {
                self.other_since = None;
                false
            }
        }
    }

    fn inputs(&self, behind: bool, showing: bool) -> Inputs {
        Inputs {
            enabled: self.prefs.enabled,
            telemetry: self.telemetry,
            design: self.serving.is_some(),
            support: self.support,
            failed: self.failed,
            error: self.error.is_some(),
            preview: self.preview.is_some(),
            game: !self.game.is_empty(),
            hidden: self.hidden,
            behind,
            ready: self.win.as_ref().is_some_and(|w| w.ready),
            showing,
        }
    }

    /// The game, the monitors, Live telemetry's switch.
    fn slow(&mut self, now: i64) {
        self.slow_at = now + SLOW_MS;
        self.telemetry = self.src.telemetry_on();
        let game = if self.prefs.enabled {
            self.src.game()
        } else {
            Vec::new()
        };
        if game.is_empty() {
            self.hidden = false;
        }
        self.game = game;
        let screens = self.desk.screens();
        if screens != self.screens {
            self.screens = screens;
            self.monitors_changed();
        }
    }

    fn look_at_desktop(&mut self) {
        if self.support.is_none() {
            match self.desk.support() {
                Ok(s) => self.support = Some(s),
                Err(e) => self.error = Some(e),
            }
        }
    }

    fn end_preview(&mut self) {
        self.preview = None;
        if let Some(w) = &mut self.win {
            w.card_until = 0;
        }
    }

    // ---- The design --------------------------------------------------------------------------

    fn read_doc(&mut self, now: i64, age: i64) {
        if self.doc_at.is_some_and(|at| now - at < age) {
            return;
        }
        self.doc_at = Some(now);
        // Not readable just now: what was read stays.
        let Some(doc) = self.src.doc() else { return };
        if self.doc.as_ref() == Some(&doc) {
            return;
        }
        self.doc = Some(doc);
        let lost = |id: Option<&String>| id.is_some_and(|id| self.read(id).is_none());
        let arranged = lost(self.arrange.as_ref().map(|a| &a.slot));
        let kept = lost(self.kept.as_ref().map(|k| &k.slot));
        let chosen = lost(self.prefs.design.as_ref());
        if arranged {
            self.end_arrange(ArrangeEnd::DesignGone);
        }
        if kept {
            self.kept = None;
        }
        self.project();
        if chosen {
            // The design was deleted. Forgotten, so another one saved in its place later does not
            // show in the game unasked.
            let next = GameOverlayPrefs {
                design: None,
                ..self.prefs.clone()
            };
            if self.src.save(&next).is_ok() {
                self.prefs = next;
                self.src
                    .activity("Game overlay: its overlay was deleted", false);
            }
        }
    }

    /// The design in place `id`, when there is one that can be read.
    fn read(&self, id: &str) -> Option<overlay_design::Design> {
        overlay_design::read(id, self.doc.as_ref()?.overlay_designs.get(id)?)
    }

    /// The design as this window's page gets it: the one being arranged, else the chosen one.
    fn project(&mut self) {
        let id = match &self.arrange {
            Some(a) => Some(&a.slot),
            None => self.prefs.design.as_ref(),
        };
        let serving = id.and_then(|id| {
            let mut d = self.read(id)?;
            d.privacy = PanelPrivacy {
                crime_stat: self.prefs.crime_stat,
                teammates: true,
                // The Navigation parts are drawn; their values come only as `Source::values`
                // holds them, so they read "Position is hidden" until the player shows it here.
                position: true,
                // The server the player is on, as the teammates: this is their own screen.
                server: true,
            };
            d.sound = false;
            let doc = self.doc.as_ref()?;
            Some(Arc::new(serve(d, &doc.panels, &doc.looks)))
        });
        self.serving = serving;
    }

    /// The page that shows: the last one, else the first.
    fn page(&mut self) -> String {
        let Some(s) = &self.serving else {
            return String::new();
        };
        let v = overlay_design::view(s, self.follow.clone(), &BTreeMap::new(), false, 0);
        v.1.page
    }

    /// The monitor to use, and whether the chosen one is missing.
    fn screen(&self) -> Option<(&Screen, bool)> {
        let chosen = self.prefs.monitor_at();
        let name = self.prefs.monitor_name.as_ref();
        let found = chosen.and_then(|at| {
            let same = |s: &&Screen| s.name.as_ref() == name;
            // Two of one model differ by their place; one that moved is still the only one.
            let mut named = self.screens.iter().filter(same).filter(|_| name.is_some());
            let only = named.next().filter(|_| named.next().is_none());
            self.screens
                .iter()
                .filter(same)
                .find(|s| s.at == at)
                .or(only)
        });
        let primary = || {
            self.screens
                .iter()
                .find(|s| s.primary)
                .or(self.screens.first())
        };
        let missing = chosen.is_some() && found.is_none();
        found.or_else(primary).map(|s| (s, missing))
    }

    fn lay_out(&self, page: &str) -> Option<Layout> {
        let (s, screen) = (self.serving.as_ref()?, self.screen()?.0);
        let parts = s.placed(page);
        let all = every_place(s);
        let c = Canvas {
            w: s.design.w,
            h: s.design.h,
            page,
            parts: &parts,
            all: &all,
        };
        let fixed = self
            .support
            .is_some_and(|s| s.route == Some(Route::KwinRule));
        Some(layout(screen.area, &c, &self.prefs, fixed))
    }

    // ---- The window --------------------------------------------------------------------------

    fn open(&mut self, now: i64) {
        if let Some(w) = &self.win {
            if !w.ready && now - w.opened >= READY_MS {
                self.page_ended(now);
            }
            return;
        }
        if self.reopen_at.is_some_and(|at| now < at) {
            return;
        }
        self.reopen_at = None;
        let page = self.page();
        let place = match &self.arrange {
            Some(a) => Some(Place::whole(a.monitor)),
            None => self.lay_out(&page).map(|l| l.place),
        };
        let Some(place) = place else {
            return self.fail("No monitor was found.".into());
        };
        self.count += 1;
        match self.desk.open(&place, self.count) {
            Ok(()) => {
                self.win = Some(Win {
                    n: self.count,
                    opened: now,
                    ready: false,
                    visible: false,
                    hide_at: None,
                    at: Some(place),
                    told: None,
                    page: None,
                    card_until: 0,
                    last_beat: i64::MIN / 2,
                });
            }
            Err(e) => self.fail(e),
        }
    }

    fn close(&mut self) {
        if self.win.take().is_some() {
            self.desk.close();
            self.follow = Follow::default();
        }
    }

    /// Hidden for a while: the page lets go of everything and is told again when it comes back.
    fn rest(&mut self) {
        let Some(w) = &mut self.win else { return };
        if w.page.take().is_some() {
            self.desk.send("gone", json!({}));
        }
        w.told = None;
        w.hide_at = None;
        self.conceal();
    }

    fn conceal(&mut self) {
        let Some(w) = &mut self.win else { return };
        if std::mem::take(&mut w.visible) {
            w.last_beat = i64::MIN / 2;
            if let Err(e) = self.desk.hide() {
                self.fail(e);
            }
        }
    }

    /// Bring the page up to now, and show or hide the window. Whether anything shows.
    fn feed(&mut self, now: i64) -> bool {
        let (Some(s), true) = (
            self.serving.clone(),
            self.win.as_ref().is_some_and(|w| w.ready),
        ) else {
            return false;
        };
        let last = self.src.last_alert();
        let seen = std::mem::replace(&mut self.seen_alert, last);
        let (values, link, fresh) = match &mut self.preview {
            // The bus is not even read.
            Some(p) => {
                let card = (!std::mem::replace(&mut p.card, true)).then(|| {
                    crate::overlay::preview_card(self.count << 20 | now as u64 & 0xf_ffff)
                });
                let t = (now - p.since) as f64 / 1000.0;
                let mut v = sample_values(t, crate::overlay::now_ms());
                v.extend(crate::contract::server_values::sample());
                if self.src.position() {
                    v.extend(nav_sample_values(t));
                }
                (v, "sample", card.into_iter().collect())
            }
            None => (
                self.src.values(),
                self.src.link(),
                self.src.alerts(seen, last),
            ),
        };
        let follow = std::mem::take(&mut self.follow);
        let (follow, v) = overlay_design::view(&s, follow, &values, is_live(link), now);
        self.follow = follow;
        let read = view_values(&s, &v, &values);
        let Some(l) = self.lay_out(&v.page) else {
            self.fail("No monitor was found.".into());
            return false;
        };
        // Always hidden, placed, told and shown, in that order: no picture of the old page at the
        // new place.
        if self.win.as_ref().is_some_and(|w| w.at != Some(l.place)) {
            self.conceal();
            if self.desk.place(&l.place, false).is_err() {
                // The window or its monitor went a moment ago. What stays wrong fails as it opens.
                self.window_gone(now);
                return false;
            }
        }
        let Some(w) = &mut self.win else { return false };
        w.at = Some(l.place);
        let page = w.page.get_or_insert_with(|| {
            let hello = json!({ "v": 1, "design": s.config });
            self.desk.send("hello", hello);
            w.told = None;
            // It starts with no card: the one it showed before went with `gone`, or with the page.
            w.card_until = 0;
            PageState::new(s.config.clone(), last)
        });
        let mut out = page.step(&s, link, &v, &read, &fresh);
        let told = Some((l, self.prefs.opacity));
        if w.told != told {
            // After the design it is for, before the view that needs it.
            let at = usize::from(out.first().is_some_and(|(n, _)| *n == "config"));
            let j = told
                .as_ref()
                .map(|(l, o)| l.to_json(*o))
                .unwrap_or_default();
            out.insert(at, ("place", j));
            w.told = told;
        }
        for (kind, data) in out {
            if kind == "alert" {
                let ttl = data["ttl_ms"].as_i64().unwrap_or(6_000);
                w.card_until = w.card_until.max(now + ttl + FADE_MS);
            }
            self.desk.send(kind, data);
        }
        let alerts = v.alerts(&s.design);
        // Only parts that draw: over the live game a Navigation part with nothing to guide by, or a
        // team part with no room or nobody in it, draws nothing (a Preview makes them up).
        let team = std::cell::OnceCell::new();
        let team = || team.get_or_init(|| self.src.team()).clone();
        let drawn = match self.preview {
            Some(_) => v.parts.len(),
            None => v
                .parts
                .iter()
                .filter(|x| s.draws(&v.page, x, &read, &team))
                .count(),
        };
        let showing = drawn > usize::from(alerts) || (alerts && now < w.card_until);
        if showing {
            w.hide_at = None;
            if now - w.last_beat >= BEAT_MS {
                w.last_beat = now;
                self.desk.send("beat", json!({}));
            }
            if !std::mem::replace(&mut w.visible, true) {
                let back = if std::mem::take(&mut self.refocus) {
                    self.desk.focus_back()
                } else {
                    Ok(())
                };
                if let Err(e) = back.and_then(|()| self.desk.show()) {
                    self.fail(e);
                }
            }
        } else if w.visible {
            let at = *w.hide_at.get_or_insert(now + FADE_MS);
            if now >= at {
                w.hide_at = None;
                self.conceal();
            }
        }
        showing
    }

    // ---- What the app is told ----------------------------------------------------------------

    fn stream(&self, wanted: bool) {
        if self.wants.swap(wanted, Ordering::SeqCst) != wanted {
            self.src.stream_changed();
        }
    }

    fn publish(&mut self, verdict: Result<(), NotShown>, now: i64) {
        let left = self
            .preview
            .as_ref()
            .map(|p| ((p.since + PREVIEW_MS - now).max(0) as u32).div_ceil(1000));
        let kwin = self.support.filter(|s| s.route == Some(Route::KwinRule));
        let st = GameOverlayStatus {
            state: match verdict {
                _ if self.arrange.is_some() => State::Arrange,
                Ok(()) if self.preview.is_some() => State::Preview,
                Ok(()) => State::Shown,
                Err(_) if self.on() => State::Waiting,
                Err(_) => State::Off,
            },
            reason: verdict.err(),
            route: self.support.and_then(|s| s.route),
            can_front: self.desk.can_front(),
            rule_installed: kwin.map(|s| !s.needs_rule),
            monitor_missing: self.screen().is_some_and(|(_, missing)| missing),
            preview_left_s: left,
            command: self.src.command(),
            error: self
                .error
                .clone()
                .filter(|_| verdict == Err(NotShown::Error)),
            arrange: self.arrange.as_ref().map(|a| GameOverlayArrange {
                session: a.session,
                slot: a.slot.clone(),
                phase: a.phase(),
                idle_left_s: a.idle_left(now),
            }),
            arrange_draft: self.kept.as_ref().map(|k| k.slot.clone()),
            prefs: self.prefs.clone(),
        };
        if self.last.as_ref() != Some(&st) {
            self.desk.status(&st);
            self.last = Some(st);
        }
    }
}

fn stop_first() -> AppError {
    invalid("The overlay is being arranged on screen. Save or cancel that first.")
}

/// Every place a part is drawn at, of all pages.
fn every_place(s: &Serving) -> Vec<[f64; 4]> {
    let pages = s.design.pages.iter();
    pages
        .flat_map(|p| s.placed(&p.id))
        .map(|(_, at)| at)
        .collect()
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
