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
//! window's own choice, and there is no sound.

use super::fit::{Canvas, Layout, layout};
use super::plan::{Inputs, NotShown, plan, retry, settle, wants_stream};
use super::{Area, Place, Route, Support};
use crate::contract::cockpit::CockpitDoc;
use crate::contract::game_overlay::{
    GameOverlayState as State, GameOverlayStatus, invalid, patched,
};
use crate::contract::types::{AppError, CmdResult, ErrorCode};
use crate::designer::overlay_design::{self, Follow, Serving, is_live, serve, view_values};
use crate::designer::panel_overlay::{PanelPrivacy, sample_values};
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
    /// The process id of the program in front.
    fn front(&mut self) -> Option<u32>;
    /// Build the window at `place`, hidden, as number `n`.
    fn open(&mut self, place: &Place, n: u64) -> Result<(), String>;
    fn place(&mut self, place: &Place) -> Result<(), String>;
    fn show(&mut self) -> Result<(), String>;
    fn hide(&mut self) -> Result<(), String>;
    fn close(&mut self);
    /// One message to the window's page.
    fn send(&mut self, kind: &str, data: Json);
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
    fn values(&self) -> BTreeMap<String, Json>;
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
        let spawned = std::thread::Builder::new()
            .name("starorg-game-overlay".into())
            .spawn(move || {
                let _end = end;
                let base = Instant::now();
                let now = move || base.elapsed().as_millis() as i64;
                Engine::new(desk(back), source, wants).run_guarded(&rx, now);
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
        let (tx, rx) = channel();
        self.tell(Msg::Ask(ask, Some(tx)));
        Some(rx.recv().unwrap_or_else(|_| Err(gone())))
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

struct Engine<D, S> {
    desk: D,
    src: S,
    wants: Arc<AtomicBool>,
    prefs: GameOverlayPrefs,
    support: Option<Support>,
    screens: Vec<Screen>,
    telemetry: bool,
    game: Vec<u32>,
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
        }
    }

    /// [`Self::run`]; a fault in it never leaves the window over the game, where nothing could take
    /// it away any more.
    fn run_guarded(mut self, rx: &Receiver<Msg>, now: impl Fn() -> i64) {
        if catch_unwind(AssertUnwindSafe(|| self.run(rx, now))).is_ok() {
            return;
        }
        // Not `close`: the fault may have come between the window and the note of it.
        let _ = catch_unwind(AssertUnwindSafe(|| self.desk.close()));
        let _ = catch_unwind(AssertUnwindSafe(|| {
            self.stream(false);
            self.src.activity(
                "Game overlay: stopped by a fault in it. Restart the app to use it again",
                true,
            );
        }));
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
    }

    // ---- What was asked ----------------------------------------------------------------------

    fn answer(&mut self, ask: Ask, now: i64) -> CmdResult<()> {
        match ask {
            Ask::Status => {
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
            Ask::Preview => {
                self.read_doc(now, 0);
                if self.serving.is_none() {
                    return Err(invalid("Choose an overlay first."));
                }
                self.error = None;
                self.slow_at = now;
                self.preview = Some(Preview {
                    since: now,
                    card: false,
                });
            }
            Ask::Switch(s) => self.switch(s),
            Ask::Retry => self.forgive(),
            Ask::Rule(install) => return self.rule(install),
        }
        Ok(())
    }

    fn set(&mut self, patch: &Map<String, Json>, now: i64) -> CmdResult<()> {
        let next = patched(&self.prefs, patch)?;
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
        if self.preview.is_some() && s != Switch::Show {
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
        if let Some(w) = &mut self.win {
            w.ready = true;
            w.page = None;
        }
    }

    fn page_ended(&mut self, now: i64) {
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
        self.error = None;
        self.support = None;
        if let Some(w) = &mut self.win {
            w.at = None;
        }
    }

    /// The window cannot be opened: closed until something changes.
    fn fail(&mut self, why: String) {
        self.close();
        self.src
            .activity(&format!("Game overlay: no window: {why}"), true);
        self.error = Some(why);
    }

    // ---- One round ---------------------------------------------------------------------------

    fn on(&self) -> bool {
        self.prefs.enabled || self.preview.is_some()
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
        let watch = self.prefs.front_only && self.desk.can_front() && !self.game.is_empty();
        let behind = watch
            && self.preview.is_none()
            && !self.desk.front().is_some_and(|p| self.game.contains(&p));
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
        self.project();
        if self.serving.is_none() && self.prefs.design.is_some() {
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

    /// The chosen design as this window's page gets it.
    fn project(&mut self) {
        let read = |id: &String| {
            let doc = self.doc.as_ref()?;
            let mut d = overlay_design::read(id, doc.overlay_designs.get(id)?)?;
            d.privacy = PanelPrivacy {
                crime_stat: self.prefs.crime_stat,
                teammates: true,
            };
            d.sound = false;
            Some(Arc::new(serve(d, &doc.panels, &doc.looks)))
        };
        self.serving = self.prefs.design.as_ref().and_then(read);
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
        let all: Vec<[f64; 4]> = s
            .design
            .pages
            .iter()
            .flat_map(|p| s.placed(&p.id))
            .map(|(_, at)| at)
            .collect();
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
        let Some(l) = self.lay_out(&page) else {
            return self.fail("No monitor was found.".into());
        };
        self.count += 1;
        match self.desk.open(&l.place, self.count) {
            Ok(()) => {
                self.win = Some(Win {
                    n: self.count,
                    opened: now,
                    ready: false,
                    visible: false,
                    hide_at: None,
                    at: Some(l.place),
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
                (
                    sample_values(t, crate::overlay::now_ms()),
                    "sample",
                    card.into_iter().collect(),
                )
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
            if self.desk.place(&l.place).is_err() {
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
        let showing = v.parts.len() > usize::from(alerts) || (alerts && now < w.card_until);
        if showing {
            w.hide_at = None;
            if now - w.last_beat >= BEAT_MS {
                w.last_beat = now;
                self.desk.send("beat", json!({}));
            }
            if !std::mem::replace(&mut w.visible, true)
                && let Err(e) = self.desk.show()
            {
                self.fail(e);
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
            prefs: self.prefs.clone(),
        };
        if self.last.as_ref() != Some(&st) {
            self.desk.status(&st);
            self.last = Some(st);
        }
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
