//! The host's rounds against a made-up desktop and app: every row of "Window life" in
//! docs/plans/specs/game-overlay.md, and what its page is told.

use super::super::{Reason, fit};
use super::*;
use crate::designer::panel_overlay::TEAM_KINDS;
use crate::overlay::test_card;
use starorg_telemetry::alerts::Severity;

/// The outside, shared by the two halves and the test.
struct World {
    prefs: GameOverlayPrefs,
    telemetry: bool,
    doc: Option<CockpitDoc>,
    values: BTreeMap<String, Json>,
    link: &'static str,
    alerts: Vec<HubAlert>,
    game: Vec<u32>,
    support: Support,
    screens: Vec<Screen>,
    /// `None`: this desktop cannot tell.
    front: Option<u32>,
    open_error: Option<&'static str>,
    place_error: Option<&'static str>,
    /// Reading the values ends in a panic.
    fault: bool,
    /// What was done to the window and its page, in order.
    log: Vec<String>,
    sent: Vec<(String, Json)>,
    place: Option<Place>,
    visible: bool,
    opened: u64,
    syncs: u32,
    lines: Vec<String>,
}

type Shared = Arc<Mutex<World>>;

struct Fake(Shared);

impl Fake {
    fn did(&self, what: &str) -> Result<(), String> {
        lock(&self.0).log.push(what.into());
        Ok(())
    }
}

impl Desk for Fake {
    fn support(&mut self) -> Result<Support, String> {
        Ok(lock(&self.0).support)
    }
    fn screens(&mut self) -> Vec<Screen> {
        lock(&self.0).screens.clone()
    }
    fn can_front(&self) -> bool {
        lock(&self.0).front.is_some()
    }
    fn front(&mut self) -> Option<u32> {
        lock(&self.0).front
    }
    fn open(&mut self, place: &Place, n: u64) -> Result<(), String> {
        let mut w = lock(&self.0);
        w.log.push("open".into());
        if let Some(e) = w.open_error {
            return Err(e.into());
        }
        (w.place, w.opened) = (Some(*place), n);
        Ok(())
    }
    fn place(&mut self, place: &Place) -> Result<(), String> {
        let mut w = lock(&self.0);
        assert!(!w.visible, "never moved while shown");
        if let Some(e) = w.place_error {
            return Err(e.into());
        }
        w.place = Some(*place);
        drop(w);
        self.did("place")
    }
    fn show(&mut self) -> Result<(), String> {
        lock(&self.0).visible = true;
        self.did("show")
    }
    fn hide(&mut self) -> Result<(), String> {
        lock(&self.0).visible = false;
        self.did("hide")
    }
    fn close(&mut self) {
        let mut w = lock(&self.0);
        (w.visible, w.place) = (false, None);
        w.log.push("close".into());
    }
    fn send(&mut self, kind: &str, data: Json) {
        let mut w = lock(&self.0);
        w.log.push(format!("send {kind}"));
        w.sent.push((kind.into(), data));
    }
    fn rule(&mut self, place: Option<&Place>) -> Result<(), String> {
        let mut w = lock(&self.0);
        w.support.needs_rule = place.is_none();
        w.log.push(format!("rule {}", place.is_some()));
        Ok(())
    }
    fn status(&mut self, _: &GameOverlayStatus) {
        lock(&self.0).log.push("status".into());
    }
}

impl Source for Fake {
    fn prefs(&self) -> GameOverlayPrefs {
        lock(&self.0).prefs.clone()
    }
    fn save(&self, p: &GameOverlayPrefs) -> CmdResult<()> {
        lock(&self.0).prefs = p.clone();
        Ok(())
    }
    fn command(&self) -> String {
        "x --overlay toggle".into()
    }
    fn telemetry_on(&self) -> bool {
        lock(&self.0).telemetry
    }
    fn doc(&self) -> Option<CockpitDoc> {
        lock(&self.0).doc.clone()
    }
    fn values(&self) -> BTreeMap<String, Json> {
        let w = lock(&self.0);
        assert!(!w.fault, "a fault in a round (this test's own)");
        w.values.clone()
    }
    fn link(&self) -> &'static str {
        lock(&self.0).link
    }
    fn last_alert(&self) -> u64 {
        lock(&self.0).alerts.last().map_or(0, |a| a.id)
    }
    fn alerts(&self, seen: u64, last: u64) -> Vec<HubAlert> {
        let w = lock(&self.0);
        let new = |a: &&HubAlert| a.id > seen && a.id <= last;
        w.alerts.iter().filter(new).cloned().collect()
    }
    fn game(&self) -> Vec<u32> {
        lock(&self.0).game.clone()
    }
    fn stream_changed(&self) {
        lock(&self.0).syncs += 1;
    }
    fn activity(&self, line: &str, _: bool) {
        lock(&self.0).lines.push(line.into());
    }
}

/// Two pages: speed always, a rule on the gear, teammates and a button; then the alerts alone.
fn doc() -> CockpitDoc {
    let mut els: Vec<Json> = TEAM_KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| json!({"kind": k, "at": [i * 6, 0, 6, 6], "label": "Team"}))
        .collect();
    els.push(
        json!({"kind": "button", "at": [0, 12, 6, 6], "action": "v_lights",
        "state": "control.lights"}),
    );
    let part = |id: &str, x: f64, y: f64, more: Json| {
        let mut p = json!({"id": id, "x": x, "y": y, "w": 0.2, "h": 0.2});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        p
    };
    let design = json!({
        "kind": "overlay", "name": "Mine", "w": 1920, "h": 1080, "sound": true,
        "crime_stat": true,
        "pages": [
            {"id": "fly", "parts": [
                part("speed", 0.0, 0.0, json!({"panel": "builtin-speed"})),
                part("team", 0.8, 0.0, json!({"panel": "p-1"})),
                part("gear", 0.4, 0.8, json!({"panel": "builtin-speed",
                    "show": {"signal": "ship.g", "above": 3}})),
            ]},
            {"id": "calm", "parts": [part("cards", 0.4, 0.0, json!({"alerts": true}))]},
        ],
        "logic": {"wait_ms": 0, "rules": [
            {"page": "calm", "when": {"signal": "ship.g", "below": 0}},
        ]},
    });
    let panel = json!({"format": "starorg-codex-panel", "version": 1, "name": "Team",
        "size": {"default": [8, 6]}, "elements": els});
    CockpitDoc {
        panels: BTreeMap::from([("p-1".to_owned(), panel)]),
        overlay_designs: BTreeMap::from([("overlay-1".to_owned(), design)]),
        ..CockpitDoc::empty()
    }
}

fn screen(name: &str, x: i64, width: i32, height: i32, primary: bool) -> Screen {
    Screen {
        name: Some(name.into()),
        at: (x, 0),
        area: Area {
            x: x as i32,
            y: 0,
            width,
            height,
        },
        primary,
    }
}

const READY: Support = Support {
    route: Some(Route::LayerShell),
    reason: None,
    needs_rule: false,
};

struct Rig {
    w: Shared,
    e: Engine<Fake, Fake>,
    now: i64,
}

impl Rig {
    fn new(prefs: GameOverlayPrefs) -> Self {
        let w = Arc::new(Mutex::new(World {
            prefs,
            telemetry: true,
            doc: Some(doc()),
            values: BTreeMap::from([
                ("game.link".to_owned(), json!("live")),
                ("ship.speed".to_owned(), json!(120.0)),
                ("ship.g".to_owned(), json!(1.0)),
                ("control.lights".to_owned(), json!(true)),
            ]),
            link: "streaming",
            alerts: Vec::new(),
            game: Vec::new(),
            support: READY,
            screens: vec![
                screen("MOCK-WIDE", 0, 3277, 1382, true),
                screen("MOCK-SIDE", 4096, 1920, 1080, false),
            ],
            front: None,
            open_error: None,
            place_error: None,
            fault: false,
            log: Vec::new(),
            sent: Vec::new(),
            place: None,
            visible: false,
            opened: 0,
            syncs: 0,
            lines: Vec::new(),
        }));
        let e = Engine::new(Fake(w.clone()), Fake(w.clone()), Arc::default());
        Self { w, e, now: 1_000 }
    }

    /// The switch on, with the design chosen.
    fn on() -> Self {
        Self::new(GameOverlayPrefs {
            enabled: true,
            design: Some("overlay-1".into()),
            ..Default::default()
        })
    }

    /// ... the game running, its page loaded and the window shown.
    fn shown() -> Self {
        let mut r = Self::on();
        r.world().game = vec![7];
        r.go(0);
        r.e.page_ready();
        r.go(10);
        assert!(r.visible(), "{:?}", r.reason());
        r.done();
        r
    }

    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        lock(&self.w)
    }

    /// Let `ms` pass as the thread does: a round whenever one is due.
    fn go(&mut self, ms: i64) {
        let end = self.now + ms;
        loop {
            match self.e.round(self.now) {
                Some(wait) if self.now + wait <= end => self.now += wait,
                _ => break,
            }
        }
        self.now = end;
        self.e.round(self.now);
    }

    fn ask(&mut self, a: Ask) -> CmdResult<GameOverlayStatus> {
        let r = self.e.answer(a, self.now);
        self.e.round(self.now);
        r.map(|()| self.e.last.clone().unwrap())
    }

    fn set(&mut self, v: Json) -> CmdResult<GameOverlayStatus> {
        self.ask(Ask::Set(v.as_object().unwrap().clone()))
    }

    fn reason(&self) -> Option<NotShown> {
        self.e.last.as_ref().and_then(|s| s.reason)
    }

    fn state(&self) -> State {
        self.e.last.as_ref().unwrap().state
    }

    fn visible(&self) -> bool {
        self.world().visible
    }

    /// What happened since the last look, without the beats and the status.
    fn done(&self) -> Vec<String> {
        let mut log = std::mem::take(&mut self.world().log);
        log.retain(|l| l != "send beat" && l != "status");
        log
    }

    fn sent(&self, kind: &str) -> Vec<Json> {
        let w = self.world();
        let of = w.sent.iter().filter(|(k, _)| k == kind);
        of.map(|(_, d)| d.clone()).collect()
    }

    fn wants(&self) -> bool {
        self.e.wants.load(Ordering::SeqCst)
    }
}

fn card(id: u64) -> HubAlert {
    HubAlert {
        id,
        ..test_card(0, "hull_critical", Severity::Critical, None)
    }
}

#[test]
fn off_there_is_no_window_no_look_at_the_game_and_nothing_to_wake_for() {
    let mut r = Rig::new(GameOverlayPrefs {
        design: Some("overlay-1".into()),
        ..Default::default()
    });
    r.world().game = vec![7];
    assert_eq!(r.e.round(0), None, "asleep until a message comes");
    assert_eq!((r.state(), r.reason()), (State::Off, Some(NotShown::Off)));
    assert!(r.done().is_empty() && !r.wants());
    assert!(r.e.game.is_empty());
}

#[test]
fn it_opens_with_the_game_and_shows_once_its_page_listens() {
    let mut r = Rig::on();
    r.go(0);
    assert_eq!(r.reason(), Some(NotShown::GameNotRunning));
    assert!(r.wants(), "the stream is asked for");
    assert_eq!(r.world().syncs, 1);
    assert!(r.done().is_empty());

    r.world().game = vec![7];
    r.go(3_000);
    assert_eq!(r.done(), ["open"]);
    assert_eq!(r.reason(), Some(NotShown::Opening));
    // Nothing is sent to a page that does not listen yet.
    r.go(2_000);
    assert!(r.done().is_empty());
    r.e.page_ready();
    r.go(10);
    assert_eq!(r.done(), ["send hello", "send place", "send view", "show"]);
    assert_eq!((r.state(), r.reason()), (State::Shown, None));

    // Values stand still: only the beat.
    r.go(5_000);
    assert!(r.done().is_empty());
    assert!(
        (4..=7).contains(&r.sent("beat").len()),
        "{}",
        r.sent("beat").len()
    );
    r.world().values.insert("ship.speed".into(), json!(130.0));
    r.go(250);
    assert_eq!(r.done(), ["send values"]);

    r.world().game.clear();
    r.go(3_000);
    assert_eq!(r.done(), ["close"], "its web process ends with the game");
    assert_eq!(r.reason(), Some(NotShown::GameNotRunning));
    assert_eq!(r.world().syncs, 1, "and the stream stays asked for");
}

#[test]
fn nothing_to_show_hides_it_after_the_fade() {
    let mut r = Rig::shown();
    // The page logic goes to the page with the alerts alone, and there is no card.
    r.world().values.insert("ship.g".into(), json!(-1.0));
    r.go(260);
    // Another page, another place: hidden, placed, told.
    assert_eq!(r.done(), ["hide", "place", "send place", "send view"]);
    assert_eq!(r.reason(), Some(NotShown::NothingToShow));
    r.world().alerts.push(card(5));
    r.go(250);
    assert_eq!(r.done(), ["send alert", "show"]);
    // The card is over (10 s), then the fade.
    r.go(9_800);
    assert!(r.visible());
    r.go(1_500);
    assert_eq!(r.done(), ["hide"]);
}

#[test]
fn a_part_that_goes_has_time_to_fade() {
    let mut r = Rig::shown();
    r.world().link = "idle";
    r.go(250);
    assert!(r.visible(), "the way out is still drawn");
    assert_eq!(r.reason(), Some(NotShown::NothingToShow));
    r.go(400);
    assert!(!r.visible());
}

#[test]
fn hidden_by_the_player_until_shown_or_the_game_stops() {
    let mut r = Rig::shown();
    r.ask(Ask::Switch(Switch::Toggle)).unwrap();
    assert_eq!(r.done(), ["send gone", "hide"]);
    assert_eq!(r.reason(), Some(NotShown::Hidden));
    assert!(r.wants());
    // Nothing is sent and no alert waits for it.
    r.world().values.insert("ship.speed".into(), json!(99.0));
    r.world().alerts.push(card(5));
    r.go(10_000);
    assert!(r.done().is_empty());
    r.ask(Ask::Switch(Switch::Toggle)).unwrap();
    assert_eq!(r.done(), ["send hello", "send place", "send view", "show"]);
    r.ask(Ask::Switch(Switch::Hide)).unwrap();
    r.world().game.clear();
    r.go(3_000);
    r.world().game = vec![8];
    r.go(3_000);
    r.e.page_ready();
    r.go(10);
    assert!(r.visible(), "the next game starts with it shown");
}

#[test]
fn the_flag_never_turns_it_on_and_waits_for_no_later_game() {
    let mut r = Rig::new(GameOverlayPrefs {
        design: Some("overlay-1".into()),
        ..Default::default()
    });
    r.world().game = vec![7];
    let st = r.ask(Ask::Switch(Switch::Show)).unwrap();
    assert_eq!(st.state, State::Off);
    let mut r = Rig::on();
    r.go(0);
    r.ask(Ask::Switch(Switch::Hide)).unwrap();
    assert!(!r.e.hidden);
}

#[test]
fn behind_another_window_it_hides_at_once() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.world().front = Some(7);
    r.go(0);
    r.e.page_ready();
    r.go(10);
    assert!(r.visible());
    r.world().front = Some(99);
    r.go(250);
    assert!(!r.visible());
    assert_eq!(r.reason(), Some(NotShown::GameNotInFront));
    r.world().front = Some(7);
    r.go(250);
    assert!(r.visible());
    r.world().front = Some(99);
    r.set(json!({"front_only": false})).unwrap();
    assert!(r.visible());
}

#[test]
fn a_preview_shows_made_up_values_without_the_game_and_the_switch() {
    let mut r = Rig::new(GameOverlayPrefs {
        design: Some("overlay-1".into()),
        ..Default::default()
    });
    r.world().telemetry = false;
    let st = r.ask(Ask::Preview).unwrap();
    assert_eq!(
        (st.state, st.reason),
        (State::Waiting, Some(NotShown::Opening))
    );
    assert_eq!(st.preview_left_s, Some(20));
    r.e.page_ready();
    r.go(500);
    assert_eq!(r.state(), State::Preview);
    assert!(r.visible() && !r.wants());
    assert_eq!(r.sent("view")[0]["link"], "sample");
    r.go(19_600);
    assert_eq!(r.state(), State::Off);
    assert!(r.world().place.is_none(), "closed");
    // The flag ends one too.
    r.ask(Ask::Preview).unwrap();
    assert_eq!(
        r.ask(Ask::Switch(Switch::Toggle)).unwrap().state,
        State::Off
    );
    r.set(json!({"design": null})).unwrap();
    assert_eq!(r.ask(Ask::Preview).unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn a_preview_over_the_game_goes_back_to_the_real_values() {
    let mut r = Rig::shown();
    r.ask(Ask::Switch(Switch::Hide)).unwrap();
    r.ask(Ask::Preview).unwrap();
    assert_eq!(r.state(), State::Preview, "hidden does not count");
    // A real alert during it is not shown later.
    r.world().alerts.push(card(5));
    r.go(20_100);
    assert_eq!(r.reason(), Some(NotShown::Hidden));
    r.world().sent.clear();
    r.ask(Ask::Switch(Switch::Show)).unwrap();
    assert_eq!(r.sent("view")[0]["link"], "streaming");
    assert!(r.sent("alert").is_empty());
}

#[test]
fn an_edited_design_reaches_the_page_and_a_deleted_one_is_forgotten() {
    let mut r = Rig::shown();
    {
        let mut w = r.world();
        let d = w.doc.as_mut().unwrap();
        d.overlay_designs.get_mut("overlay-1").unwrap()["pages"][0]["parts"][0]["x"] = json!(0.3);
    }
    r.go(2_100);
    assert_eq!(
        r.done(),
        [
            "hide",
            "place",
            "send config",
            "send place",
            "send view",
            "show"
        ]
    );
    // Not readable for a moment: nothing changes.
    let kept = r.world().doc.take();
    r.go(2_100);
    assert!(r.done().is_empty() && r.visible());
    let mut gone = kept.clone().unwrap();
    gone.overlay_designs.clear();
    r.world().doc = Some(gone);
    r.go(2_100);
    assert_eq!(r.done(), ["close"]);
    assert_eq!(r.reason(), Some(NotShown::NoDesign));
    assert_eq!(r.world().prefs.design, None);
    // A new one in the same place is not chosen by itself.
    r.world().doc = kept;
    r.go(5_000);
    assert_eq!(r.reason(), Some(NotShown::NoDesign));
    let e = r.set(json!({"design": "overlay-2"})).unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
    r.set(json!({"design": "overlay-1"})).unwrap();
    assert_eq!(r.done(), ["open"]);
}

#[test]
fn a_new_place_is_hidden_placed_told_and_shown_and_a_new_opacity_only_told() {
    let mut r = Rig::shown();
    let st = r.set(json!({"monitor_name": "MOCK-SIDE", "monitor_x": 4096, "monitor_y": 0}));
    assert!(!st.unwrap().monitor_missing);
    assert_eq!(r.done(), ["hide", "place", "send place", "show"]);
    assert_eq!(r.world().place.unwrap().monitor.width, 1920);
    r.set(json!({"opacity": 0.5})).unwrap();
    assert_eq!(r.done(), ["send place"]);
    // Unplugged: the primary one, and the page says so.
    r.world().screens.pop();
    r.go(3_000);
    assert_eq!(r.done(), ["hide", "place", "send place", "show"]);
    assert!(r.e.last.as_ref().unwrap().monitor_missing);
    assert_eq!(r.world().place.unwrap().monitor.width, 3277);
    // The same places again after a change: the surface may have gone with its monitor.
    r.world()
        .screens
        .push(screen("MOCK-THIRD", 9000, 800, 600, false));
    r.go(3_000);
    assert_eq!(r.done(), ["hide", "place", "show"]);
    r.world().screens.clear();
    r.go(3_000);
    assert_eq!(r.reason(), Some(NotShown::Error));
    assert_eq!(r.done(), ["close"]);
    r.world().screens = vec![screen("MOCK-WIDE", 0, 3277, 1382, true)];
    r.go(3_000);
    assert_eq!(r.done(), ["open"]);
}

/// The owner's desk: the first monitor of the list is a portrait one, the main one comes second.
#[test]
fn the_main_monitor_is_the_marked_one_and_not_the_first() {
    let mut r = Rig::shown();
    r.world().screens = vec![
        screen("MOCK-TALL", 5248, 1152, 2048, false),
        screen("MOCK-WIDE", 1152, 4096, 1728, true),
        screen("MOCK-TALL", 0, 1152, 2048, false),
        screen("MOCK-STRIP", 1966, 2560, 720, false),
    ];
    r.go(3_000);
    let on = r.world().place.unwrap().monitor;
    assert_eq!((on.x, on.width), (1152, 4096));
    assert!(!r.e.last.as_ref().unwrap().monitor_missing);
}

/// The desktop closes the window with its monitor (gtk-layer-shell before 0.10).
#[test]
fn a_window_the_desktop_closed_opens_again_and_is_no_page_that_stopped() {
    let mut r = Rig::shown();
    let at = json!({"monitor_name": "MOCK-SIDE", "monitor_x": 4096, "monitor_y": 0});
    r.set(at).unwrap();
    r.done();
    r.world().screens.pop();
    r.e.window_gone(r.now);
    r.go(0);
    assert_eq!(r.done(), ["close"]);
    assert_eq!(r.reason(), Some(NotShown::Opening));
    r.go(1_000);
    assert_eq!(r.done(), ["open"]);
    assert_eq!(r.world().place.unwrap().monitor.width, 3277, "the primary");
    assert!(r.e.last.as_ref().unwrap().monitor_missing);
    assert!(r.e.ends.is_empty(), "not counted as a stopped page");
    // Taken away each time: longer waits, never a loop, and one line in Activity.
    let mut opened = 0;
    for _ in 0..1_200 {
        if r.e.win.is_some() {
            r.e.window_gone(r.now);
        }
        r.go(100);
        opened += r.done().iter().filter(|l| *l == "open").count();
    }
    assert!((3..=10).contains(&opened), "{opened} in two minutes");
    let said = |r: &Rig| {
        let w = r.world();
        w.lines
            .iter()
            .filter(|l| l.contains("the desktop closed"))
            .count()
    };
    assert_eq!(said(&r), 1);
}

/// The monitor went between the look at the list and the move.
#[test]
fn a_window_that_cannot_be_placed_opens_again_where_it_can() {
    let mut r = Rig::shown();
    let at = json!({"monitor_name": "MOCK-SIDE", "monitor_x": 4096, "monitor_y": 0});
    r.set(at).unwrap();
    r.done();
    r.world().place_error = Some("the monitor is not there");
    r.world().screens.pop();
    r.go(3_000);
    assert_eq!(r.done(), ["hide", "close"]);
    assert_ne!(
        r.reason(),
        Some(NotShown::Error),
        "not for the player to solve"
    );
    r.world().place_error = None;
    r.go(1_000);
    r.e.page_ready();
    r.go(10);
    assert!(r.visible());
    assert_eq!(r.world().place.unwrap().monitor.width, 3277);
}

/// Off and on within a moment: the list is the same, the surface is gone.
#[test]
fn a_monitor_that_blinks_has_the_window_put_back() {
    let r = Rig::shown();
    let (tx, rx) = channel();
    let w = r.w.clone();
    let mut e = r.e;
    tx.send(Msg::Monitors).unwrap();
    tx.send(Msg::WindowGone(99)).unwrap();
    tx.send(Msg::Quit).unwrap();
    e.run(&rx, || 2_000);
    let log = lock(&w).log.clone();
    let log: Vec<_> = log.iter().filter(|l| !l.contains("beat")).collect();
    // The last one is the end of the thread; another window's number closed nothing.
    assert_eq!(log[..3], ["hide", "place", "show"], "{log:?}");
    assert_eq!(log.iter().filter(|l| **l == "close").count(), 1);
}

#[test]
fn a_new_monitor_ends_an_error() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.world().open_error = Some("no window today");
    r.go(0);
    assert_eq!(r.reason(), Some(NotShown::Error));
    r.world().open_error = None;
    r.e.monitors_changed();
    r.go(0);
    assert_eq!(r.reason(), Some(NotShown::Opening));
}

/// Nothing could take the window away any more.
#[test]
fn a_fault_in_the_thread_takes_the_window_with_it() {
    let r = Rig::shown();
    let wants = r.e.wants.clone();
    r.world().fault = true;
    let w = r.w.clone();
    let (_tx, rx) = channel();
    r.e.run_guarded(&rx, || 5_000);
    let w = lock(&w);
    assert!(!w.visible && w.place.is_none());
    assert_eq!(w.log.last().unwrap(), "close");
    assert!(w.lines.last().unwrap().contains("Restart the app"));
    assert!(!wants.load(Ordering::SeqCst), "the stream is let go");
}

#[test]
fn a_chosen_monitor_is_found_by_name_and_place() {
    let mut r = Rig::on();
    r.world().screens = vec![
        screen("TWIN", 0, 800, 600, true),
        screen("TWIN", 800, 900, 600, false),
        screen("OTHER", 1700, 1000, 600, false),
    ];
    r.go(0);
    let mut at = |name: &str, x: i64| {
        let v = json!({"monitor_name": name, "monitor_x": x, "monitor_y": 0});
        r.set(v).unwrap();
        let (s, missing) = r.e.screen().unwrap();
        (s.area.width, missing)
    };
    assert_eq!(at("TWIN", 800), (900, false));
    assert_eq!(at("OTHER", 5), (1000, false), "moved, and the only one");
    assert_eq!(at("TWIN", 5), (800, true), "which of the two is not known");
}

/// The graphics driver may end the page's process again and again.
#[test]
fn a_page_that_ends_three_times_stays_closed_until_asked() {
    let mut r = Rig::shown();
    let mut opened = Vec::new();
    for _ in 0..3 {
        r.e.page_ended(r.now);
        r.done();
        let from = r.now;
        for _ in 0..200 {
            r.go(100);
            if r.done().contains(&"open".to_owned()) {
                opened.push((r.now - from) / 1000);
                break;
            }
        }
    }
    assert_eq!(opened, [2, 10]);
    assert_eq!(r.reason(), Some(NotShown::PageFailed));
    assert!(!r.wants());
    r.go(3_600_000);
    assert!(r.done().is_empty(), "no loop");
    r.ask(Ask::Retry).unwrap();
    assert_eq!(r.done(), ["open"]);
    assert!(r.world().lines.iter().any(|l| l.contains("three times")));
}

#[test]
fn a_page_that_never_listens_counts_as_ended() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.go(29_000);
    assert_eq!(r.done(), ["open"]);
    r.go(2_000);
    assert_eq!(r.done(), ["close"]);
    r.go(200_000);
    assert_eq!(r.done(), ["open", "close", "open", "close"]);
    assert_eq!(r.reason(), Some(NotShown::PageFailed));
}

#[test]
fn a_window_that_cannot_open_is_tried_once() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.world().open_error = Some("no window today");
    r.go(60_000);
    assert_eq!(r.done(), ["open"]);
    let st = r.e.last.clone().unwrap();
    assert_eq!(st.reason, Some(NotShown::Error));
    assert_eq!(st.error.as_deref(), Some("no window today"));
    r.world().open_error = None;
    r.ask(Ask::Retry).unwrap();
    assert_eq!(r.reason(), Some(NotShown::Opening));
}

#[test]
fn the_kwin_rule_is_only_ever_the_players() {
    let mut r = Rig::on();
    let e = r.ask(Ask::Rule(true)).unwrap_err();
    assert_eq!(
        e.code,
        ErrorCode::Invalid,
        "not where the layer shell works"
    );
    r.world().game = vec![7];
    r.world().support = Support {
        route: Some(Route::KwinRule),
        reason: Some(Reason::LibraryMissing),
        needs_rule: true,
    };
    r.e.support = None;
    r.go(10_000);
    assert_eq!(r.reason(), Some(NotShown::LibraryMissing));
    assert!(r.done().is_empty(), "no window and no rule by itself");
    let st = r.ask(Ask::Rule(true)).unwrap();
    assert_eq!(st.rule_installed, Some(true));
    assert_eq!(r.done(), ["rule true", "open"]);
    r.e.page_ready();
    r.go(10);
    // One fixed size: another page moves nothing, as each move writes the rule.
    r.done();
    r.world().values.insert("ship.g".into(), json!(-1.0));
    r.go(260);
    assert!(!r.done().contains(&"place".to_owned()));
    let st = r.ask(Ask::Rule(false)).unwrap();
    assert_eq!(
        (st.rule_installed, st.reason),
        (Some(false), Some(NotShown::LibraryMissing))
    );
    assert_eq!(r.done(), ["rule false", "close"]);
}

/// What a page of the window gets that no stream does, and the other way round.
#[test]
fn the_page_gets_team_parts_and_no_sound_and_crime_stat_by_this_windows_switch() {
    let mut r = Rig::shown();
    let hello = r.sent("hello")[0].to_string();
    for k in TEAM_KINDS {
        assert!(hello.contains(&format!("\"kind\":\"{k}\"")), "{k}: {hello}");
    }
    // A button is a lamp: no action.
    assert!(hello.contains("control.lights"));
    assert!(!hello.contains("v_lights") && !hello.contains("action"));
    assert!(hello.contains("\"sound\":false"), "the design asks for it");
    // The same design for a stream: no team part.
    let d = doc();
    let stream = overlay_design::read("overlay-1", &d.overlay_designs["overlay-1"]).unwrap();
    let stream = serve(stream, &d.panels, &d.looks).config.to_string();
    for k in TEAM_KINDS {
        assert!(!stream.contains(&format!("\"kind\":\"{k}\"")), "{k}");
    }

    // The alerts page, with a CrimeStat alert: the design has the switch on, this window not.
    r.world().values.insert("ship.g".into(), json!(-1.0));
    r.go(260);
    let crime = |id| HubAlert {
        id,
        ..test_card(0, "crimestat_raised", Severity::Warn, None)
    };
    assert!(crate::overlay::alert_text::entry("crimestat_raised").is_some_and(|e| e.crime));
    r.world().alerts.push(crime(5));
    r.go(260);
    assert!(r.sent("alert").is_empty());
    r.set(json!({"crime_stat": true})).unwrap();
    r.world().alerts.push(crime(6));
    let sounding = HubAlert {
        id: 7,
        plan: Some(starorg_telemetry::alerts::SoundPlan {
            tone: Some("critical".into()),
            speech: None,
            file: None,
            fallback_tone: "critical".into(),
            voice: None,
        }),
        ..card(7)
    };
    r.world().alerts.push(sounding);
    r.go(260);
    let cards = r.sent("alert");
    assert_eq!(cards.len(), 2, "{cards:?}");
    assert!(cards.iter().all(|c| c.get("sound").is_none()));
}

/// Identity signals never reach the page, whatever the bus says.
#[test]
fn no_identity_value_reaches_the_page() {
    let r = Rig::on();
    {
        let mut w = r.world();
        w.values.insert("identity.balance".into(), json!(1));
        w.values.insert("identity.handle".into(), json!("CANARY"));
        w.game = vec![7];
        let p = w.doc.as_mut().unwrap().panels.get_mut("p-1").unwrap();
        let els = p["elements"].as_array_mut().unwrap();
        els.push(json!({"kind": "readout", "at": [12, 12, 6, 6], "signal": "identity.handle"}));
    }
    let mut r = r;
    r.go(0);
    r.e.page_ready();
    r.go(1_000);
    let w = r.world();
    assert!(!w.sent.is_empty());
    for (_, d) in &w.sent {
        let t = d.to_string();
        assert!(
            !t.contains("CANARY") && !t.contains("identity.balance"),
            "{t}"
        );
        assert!(d["values"].get("identity.handle").is_none(), "{t}");
    }
}

#[test]
fn the_thread_answers_ends_and_answers_no_more() {
    let r = Rig::new(GameOverlayPrefs::default());
    let host = Host::default();
    assert!(host.ask(Ask::Status).is_none(), "not running");
    let w = r.w.clone();
    host.start(move |_| Fake(w), Fake(r.w.clone()));
    let st = host.ask(Ask::Status).unwrap().unwrap();
    assert_eq!(st.state, State::Off);
    let v = json!({"enabled": true, "design": "overlay-1"});
    let st = host.ask(Ask::Set(v.as_object().unwrap().clone())).unwrap();
    assert_eq!(st.unwrap().reason, Some(NotShown::GameNotRunning));
    assert!(host.wants_stream());
    host.shutdown(Duration::from_secs(5));
    assert!(!host.wants_stream());
    assert!(host.ask(Ask::Status).unwrap().is_err());
}

/// One message of each kind, read by `app/tests/gameoverlaypage.test.ts` through the page's own
/// code. `UPDATE_CONTRACT_SAMPLES=1` writes it.
#[test]
fn the_page_fixture_is_what_the_host_sends() {
    let mut r = Rig::shown();
    r.world().values.insert("ship.speed".into(), json!(130.0));
    r.go(300);
    {
        let mut w = r.world();
        let d = w.doc.as_mut().unwrap();
        d.overlay_designs.get_mut("overlay-1").unwrap()["name"] = json!("Mine too");
        w.values.insert("ship.g".into(), json!(-1.0));
    }
    r.go(2_100);
    r.world().alerts.push(card(5));
    r.go(300);
    r.ask(Ask::Switch(Switch::Hide)).unwrap();
    let mut out: Vec<Json> = Vec::new();
    for kind in [
        "hello", "config", "place", "view", "values", "alert", "beat", "gone",
    ] {
        let data = r.sent(kind);
        assert!(!data.is_empty(), "{kind}");
        out.push(json!({"kind": kind, "data": data[0]}));
    }
    let text = serde_json::to_string_pretty(&out).unwrap() + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/game-overlay-page.json");
    if std::env::var_os("UPDATE_CONTRACT_SAMPLES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(committed.replace("\r\n", "\n"), text);
}

#[test]
fn the_window_is_never_larger_than_its_monitor() {
    let mut r = Rig::on();
    r.go(0);
    for scale in [0.25, 1.0, 2.0] {
        r.set(json!({"scale": scale, "fit": "spread"})).unwrap();
        let l: fit::Layout = r.e.lay_out("fly").unwrap();
        assert_eq!(l.place.area(), l.place.on);
    }
}
