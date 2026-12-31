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
    /// Navigation's "Show my position over the game".
    position: bool,
    /// The relay's team.
    team: Option<starorg_relay::team::Team>,
    link: &'static str,
    alerts: Vec<HubAlert>,
    game: Vec<u32>,
    support: Support,
    screens: Vec<Screen>,
    /// `None`: this desktop cannot tell.
    front: Option<u32>,
    open_error: Option<&'static str>,
    place_error: Option<&'static str>,
    /// This call fails: "pointer false", for one.
    broken: Option<&'static str>,
    /// The desk let go of the pointer by itself.
    let_go: bool,
    can_keys: bool,
    /// The window takes the pointer.
    takes: bool,
    to_main: Vec<GameOverlayArrangeMessage>,
    /// Reading the values ends in a panic.
    fault: bool,
    /// What was done to the window and its page, in order.
    log: Vec<String>,
    sent: Vec<(String, Json)>,
    /// The last status every window was told.
    status: Option<GameOverlayStatus>,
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
        let mut w = lock(&self.0);
        w.log.push(what.into());
        match w.broken {
            Some(b) if b == what => Err(format!("no {b} today")),
            _ => Ok(()),
        }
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
    fn game_in_front(&mut self, game: &[u32]) -> Option<bool> {
        let w = lock(&self.0);
        w.front.map(|p| game.contains(&p))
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
    fn place(&mut self, place: &Place, keys: bool) -> Result<(), String> {
        let mut w = lock(&self.0);
        assert!(!w.visible, "never moved while shown");
        if let Some(e) = w.place_error {
            return Err(e.into());
        }
        w.place = Some(*place);
        drop(w);
        self.did(if keys { "place with keys" } else { "place" })
    }
    fn commands(&mut self, open: bool) {
        let _ = self.did(&format!("commands {open}"));
    }
    fn can_keys(&mut self) -> bool {
        lock(&self.0).can_keys
    }
    fn pointer(&mut self, on: bool) -> Result<(), String> {
        self.did(&format!("pointer {on}"))?;
        lock(&self.0).takes = on;
        Ok(())
    }
    fn keys(&mut self, on: bool) -> Result<(), String> {
        self.did(&format!("keys {on}"))
    }
    fn shut_rule(&mut self) -> Result<(), String> {
        self.did("shut rule")
    }
    fn focus_back(&mut self) -> Result<(), String> {
        self.did("focus back")
    }
    fn renew(&mut self) -> bool {
        !lock(&self.0).let_go
    }
    fn to_main(&mut self, m: &GameOverlayArrangeMessage) {
        let mut w = lock(&self.0);
        let kind = match m {
            GameOverlayArrangeMessage::Save { .. } => "main save",
            GameOverlayArrangeMessage::Ended { .. } => "main ended",
        };
        w.log.push(kind.into());
        w.to_main.push(m.clone());
    }
    fn focus_main(&mut self) {
        let _ = self.did("focus main");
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
        (w.visible, w.place, w.takes) = (false, None, false);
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
    fn status(&mut self, s: &GameOverlayStatus) {
        let mut w = lock(&self.0);
        w.log.push("status".into());
        w.status = Some(s.clone());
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
    fn position(&self) -> bool {
        lock(&self.0).position
    }
    fn team(&self) -> Option<starorg_relay::team::Team> {
        lock(&self.0).team.clone()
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
        .map(|(i, k)| json!({"kind": k, "at": [i * 4, 0, 4, 6], "label": "Team"}))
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
            position: false,
            team: Some(crate::contract::mock_relay::sample_team().team),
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
            broken: None,
            let_go: false,
            can_keys: true,
            takes: false,
            to_main: Vec::new(),
            fault: false,
            log: Vec::new(),
            sent: Vec::new(),
            status: None,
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

/// The page drops its cards with `gone`: back within a card's time there is nothing left to show.
#[test]
fn a_card_does_not_outlive_a_short_hide() {
    let mut r = Rig::shown();
    r.world().values.insert("ship.g".into(), json!(-1.0));
    r.world().alerts.push(card(5));
    r.go(1_000);
    assert!(r.visible() && r.reason().is_none(), "the card shows");
    r.ask(Ask::Switch(Switch::Hide)).unwrap();
    r.go(500);
    r.ask(Ask::Switch(Switch::Show)).unwrap();
    r.go(500);
    assert_eq!(r.reason(), Some(NotShown::NothingToShow));
    assert!(!r.visible(), "no empty window");
    r.world().alerts.push(card(6));
    r.go(250);
    assert!(r.visible(), "the next card shows");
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
fn behind_another_window_it_hides_after_a_short_hold_and_comes_back_at_once() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.world().front = Some(7);
    r.go(0);
    r.e.page_ready();
    r.go(10);
    assert!(r.visible());
    // A notification or a splash that has the focus for a moment: no flicker.
    r.world().front = Some(99);
    r.go(200);
    assert!(r.visible(), "within the hold");
    r.world().front = Some(7);
    r.go(250);
    assert!(r.visible());
    // Another window that stays: gone within half a second.
    r.world().front = Some(99);
    r.go(FRONT_HOLD_MS + 250);
    assert!(!r.visible());
    assert_eq!(r.reason(), Some(NotShown::GameNotInFront));
    r.world().front = Some(7);
    r.go(250);
    assert!(r.visible(), "back with the game at the next look");
    r.world().front = Some(99);
    r.set(json!({"front_only": false})).unwrap();
    assert!(r.visible());
}

/// A desktop that never shows the game's window in front (a native Wayland game, gamescope):
/// the overlay stays, as where nothing can be told.
#[test]
fn a_game_never_seen_in_front_is_not_hidden_by_other_windows() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.world().front = Some(99);
    r.go(0);
    r.e.page_ready();
    r.go(2_000);
    assert!(r.visible());
    // Once seen, the rule holds; a new game run starts over.
    r.world().front = Some(7);
    r.go(250);
    r.world().front = Some(99);
    r.go(FRONT_HOLD_MS + 250);
    assert!(!r.visible());
    r.world().game = vec![];
    r.go(3_500);
    r.world().game = vec![8];
    r.go(3_500);
    r.e.page_ready();
    r.go(500);
    assert!(r.visible(), "not seen in front in this run yet");
}

/// Where the desktop cannot tell, the switch does nothing and the page says so.
#[test]
fn cannot_tell_keeps_it_shown_and_says_so() {
    let mut r = Rig::on();
    r.world().game = vec![7];
    r.world().front = None;
    r.go(0);
    r.e.page_ready();
    r.go(1_000);
    assert!(r.visible());
    assert!(!r.e.last.clone().unwrap().can_front);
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
    assert_eq!(
        w.log[w.log.len() - 4..],
        ["close", "commands false", "shut rule", "status"]
    );
    assert!(w.lines.last().unwrap().contains("Restart the app"));
    assert!(!wants.load(Ordering::SeqCst), "the stream is let go");
    // Every window is told: no "Showing" left for the rest of the session.
    let st = w.status.as_ref().unwrap();
    assert_ne!(st.state, State::Shown);
    assert_eq!(st.reason, Some(NotShown::Stopped));
    assert!(
        !crate::tray::overlay_item(st).enabled,
        "the tray item goes grey"
    );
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

/// Navigation's parts over the game (docs/plans/specs/nav-game-overlay.md, "Over the game"): drawn
/// on this window, never on a stream; their values come only as the app's answer holds them, which
/// it does only with "Show my position over the game" on (`AppSource::values`); a Preview makes
/// up a way only then.
#[test]
fn navigation_parts_show_over_the_game_and_the_position_only_as_the_app_gives_it() {
    let r = Rig::on();
    {
        let mut w = r.world();
        w.game = vec![7];
        let d = w.doc.as_mut().unwrap();
        let design = d.overlay_designs.get_mut("overlay-1").unwrap();
        let parts = design["pages"][0]["parts"].as_array_mut().unwrap();
        parts.push(json!({"id": "way", "x": 0.3, "y": 0.0, "w": 0.4, "h": 0.15, "panel": "builtin-nav-strip"}));
        parts.push(json!({"id": "radar", "x": 0.8, "y": 0.7, "w": 0.2, "h": 0.3, "panel": "builtin-nav-radar"}));
    }
    let mut r = r;
    r.go(0);
    r.e.page_ready();
    r.go(10);
    let hello = r.sent("hello")[0].to_string();
    assert!(
        hello.contains("\"kind\":\"nav_strip\"") && hello.contains("\"kind\":\"nav_radar\""),
        "{hello}"
    );
    let d = doc();
    let mut stream = overlay_design::read(
        "overlay-1",
        &r.world().doc.as_ref().unwrap().overlay_designs["overlay-1"],
    )
    .unwrap();
    assert!(!stream.privacy.position, "a design as read is for a stream");
    stream.privacy.teammates = false;
    let stream = serve(stream, &d.panels, &d.looks).config.to_string();
    assert!(
        !stream.contains("nav_strip") && !stream.contains("nav_radar"),
        "{stream}"
    );
    let sent_nav = |r: &Rig| {
        let w = r.world();
        w.sent.iter().any(|(_, d)| d.to_string().contains("\"nav."))
    };
    assert!(!sent_nav(&r), "hidden: the app's answer has no nav.*");
    // The answer with the switch on.
    r.world()
        .values
        .insert("nav.distance".into(), json!(12_300.0));
    r.world()
        .values
        .insert("nav.dest".into(), json!("Synthetic Outpost"));
    r.go(260);
    assert!(sent_nav(&r));
    let last = r.sent("values").last().cloned().unwrap();
    assert_eq!(last["values"]["nav.distance"], json!(12_300.0), "{last}");
    // "Show my position over the game" off while the window is open: the app's answer has no
    // nav.* again, and the page is sent the whole set without them (it replaces its values; see
    // tests/gameoverlaypage.test.ts), never a change that would leave the old position standing.
    r.world().values.insert("ship.speed".into(), json!(130.0));
    r.go(520);
    r.world().values.retain(|k, _| !k.starts_with("nav."));
    r.go(780);
    let last = r.sent("values").last().cloned().unwrap();
    let keys: Vec<&String> = last["values"].as_object().unwrap().keys().collect();
    assert!(keys.iter().all(|k| !k.starts_with("nav.")), "{last}");
    assert_eq!(
        last["values"]["ship.speed"],
        json!(130.0),
        "the whole set: {last}"
    );
    // A Preview: made up, and only with the switch.
    r.world().values.retain(|k, _| !k.starts_with("nav."));
    for (position, made_up) in [(false, false), (true, true)] {
        r.world().position = position;
        r.world().sent.clear();
        r.ask(Ask::Preview).unwrap();
        r.go(260);
        let text = format!("{:?}", r.world().sent);
        assert_eq!(text.contains("Sample Farmstead"), made_up, "{text}");
        r.ask(Ask::Switch(Switch::Toggle)).unwrap();
        r.go(260);
    }
}

/// Over the live game Navigation's parts with nothing to guide by, and an untitled team part with
/// nobody in the room, draw nothing: they do not keep the window up nor say "Showing".
#[test]
fn parts_that_draw_nothing_over_the_game_do_not_keep_it_up() {
    let mut r = Rig::on();
    {
        let mut w = r.world();
        w.game = vec![7];
        // Alone in the room.
        let t = w.team.as_mut().unwrap();
        t.members.retain(|m| m.me);
        let d = w.doc.as_mut().unwrap();
        let mates = json!({"format": "starorg-codex-panel", "version": 1, "name": "Mates",
            "size": {"default": [8, 6]}, "elements": [{"kind": "party", "at": [0, 0, 12, 12]}]});
        d.panels.insert("p-2".into(), mates);
        let design = d.overlay_designs.get_mut("overlay-1").unwrap();
        design["pages"][0]["parts"] = json!([
            {"id": "way", "x": 0.3, "y": 0.0, "w": 0.4, "h": 0.15, "panel": "builtin-nav-strip"},
            {"id": "radar", "x": 0.8, "y": 0.7, "w": 0.2, "h": 0.3, "panel": "builtin-nav-radar"},
            {"id": "mates", "x": 0.0, "y": 0.4, "w": 0.2, "h": 0.3, "panel": "p-2"},
        ]);
    }
    r.go(0);
    r.e.page_ready();
    r.go(10);
    assert!(!r.visible());
    assert_eq!(r.reason(), Some(NotShown::NothingToShow));
    // A destination: the way draws.
    r.world()
        .values
        .insert("nav.dest".into(), json!("Synthetic Outpost"));
    r.go(260);
    assert!(r.visible());
    assert_eq!(r.reason(), None);
    r.world().values.remove("nav.dest");
    r.go(1_000);
    assert!(!r.visible());
    // A fix: the radar draws.
    r.world()
        .values
        .insert("nav.quality".into(), json!({"key": "good"}));
    r.go(260);
    assert!(r.visible());
    r.world().values.remove("nav.quality");
    r.go(1_000);
    assert!(!r.visible());
    // Somebody in the room: the team part draws.
    r.world().team = Some(crate::contract::mock_relay::sample_team().team);
    r.go(260);
    assert!(r.visible());
}

/// The server the player is on is drawn over the game, as the teammates are: what the app gives
/// reaches the page while a part reads it, goes when the app has none, and a stream of the same
/// design gets nothing even from an answer that holds it.
#[test]
fn the_server_shows_over_the_game_and_on_no_stream() {
    let mut r = Rig::on();
    {
        let mut w = r.world();
        w.values
            .insert("pc.shard".into(), json!("MARK9Z \u{b7} 777"));
        w.values.insert("pc.region".into(), json!("Mock Region"));
        w.values
            .insert("pc.shard.id".into(), json!("mock_mark9z_1_777"));
        w.values.insert("pc.server.time".into(), json!(61.0));
        // What the app never gives this window: it goes no further either.
        w.values.insert("pc.place".into(), json!("CANARY"));
        w.values.insert("identity.shard".into(), json!("CANARY"));
        w.values.insert("identity.shard_id".into(), json!("CANARY"));
        w.game = vec![7];
        let p = w.doc.as_mut().unwrap().panels.get_mut("p-1").unwrap();
        p["elements"] = json!([
            {"kind": "readout", "at": [0, 0, 12, 6], "signal": "pc.shard"},
            {"kind": "readout", "at": [0, 6, 12, 6], "signal": "pc.region"},
            {"kind": "readout", "at": [0, 12, 12, 6], "signal": "pc.place"},
            {"kind": "readout", "at": [12, 0, 12, 6], "signal": "pc.shard.id"},
            {"kind": "readout", "at": [12, 6, 12, 6], "signal": "pc.server.time"},
            {"kind": "readout", "at": [0, 18, 6, 6], "signal": "identity.shard"},
            {"kind": "readout", "at": [6, 18, 6, 6], "signal": "identity.shard_id"},
        ]);
    }
    r.go(0);
    r.e.page_ready();
    r.go(1_000);
    let last = |r: &Rig| {
        let w = r.world();
        let (_, v) = w
            .sent
            .iter()
            .rfind(|(_, d)| d.get("values").is_some())
            .unwrap();
        v["values"].clone()
    };
    let v = last(&r);
    assert_eq!(v["pc.shard"], json!("MARK9Z \u{b7} 777"), "{v}");
    assert_eq!(v["pc.region"], json!("Mock Region"), "{v}");
    assert_eq!(v["pc.shard.id"], json!("mock_mark9z_1_777"), "{v}");
    assert_eq!(v["pc.server.time"], json!(61.0), "{v}");
    assert!(!format!("{:?}", r.world().sent).contains("CANARY"));
    // Left the server: the page is told that there is none.
    r.world().values.insert("pc.shard".into(), Json::Null);
    r.world().values.insert("pc.region".into(), Json::Null);
    r.go(1_300);
    let v = last(&r);
    assert_eq!(
        (&v["pc.shard"], &v["pc.region"]),
        (&Json::Null, &Json::Null)
    );

    // The same design as a stream serves it.
    let w = r.world();
    let doc = w.doc.as_ref().unwrap();
    let d = overlay_design::read("overlay-1", &doc.overlay_designs["overlay-1"]).unwrap();
    assert!(!d.privacy.server, "a design as read is for a stream");
    let s = serve(d, &doc.panels, &doc.looks);
    assert!(s.config.to_string().contains("pc.shard"), "the part stays");
    let mut all = w.values.clone();
    all.insert("pc.shard".into(), json!("CANARY"));
    let (_, v) = overlay_design::view(&s, Follow::default(), &all, true, 0);
    let sent = view_values(&s, &v, &all);
    assert!(sent.keys().all(|k| !k.starts_with("pc.")), "{sent:?}");
    assert!(!json!(sent).to_string().contains("CANARY"));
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

/// A window that asks first after the fault heard no status event.
#[test]
fn a_window_that_asks_after_a_fault_is_told_it_stopped() {
    let r = Rig::on();
    r.world().game = vec![7];
    let host = Host::default();
    let w = r.w.clone();
    let (ready, listens) = channel();
    host.start(
        move |back| {
            ready.send(back).unwrap();
            Fake(w)
        },
        Fake(r.w.clone()),
    );
    let back = listens.recv().unwrap();
    assert!(host.ask(Ask::Status).unwrap().is_ok());
    r.world().fault = true;
    back.send(Msg::Ready).unwrap();
    let done = lock(&host.0.done).take().unwrap();
    let end = done.recv_timeout(Duration::from_secs(5));
    assert_eq!(end, Err(RecvTimeoutError::Disconnected));
    for _ in 0..2 {
        let st = host.ask(Ask::Status).unwrap().unwrap();
        assert_eq!(st.reason, Some(NotShown::Stopped));
    }
    // What would have to do something still says that nothing can.
    assert!(host.ask(Ask::Preview).unwrap().is_err());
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

// ---- Arrange on screen -----------------------------------------------------------------------

fn start(slot: &str, resume: bool) -> Ask {
    Ask::Arrange(GameOverlayArrangeRequest {
        slot: slot.into(),
        kit: json!({"v": 1}),
        resume,
    })
}

impl Rig {
    fn session(&self) -> u32 {
        self.e.session
    }

    fn beat(&mut self, active: bool, draft: Option<Json>) -> CmdResult<GameOverlayStatus> {
        let session = self.session();
        self.ask(Ask::ArrangeBeat(GameOverlayArrangeBeatRequest {
            session,
            active,
            draft,
        }))
    }

    /// `secs` seconds of a page that beats and a player who does nothing.
    fn beats(&mut self, secs: u32) {
        for _ in 0..secs {
            self.go(1_000);
            if self.beat(false, None).is_err() {
                return;
            }
        }
    }

    fn save(&mut self, design: Json) -> CmdResult<GameOverlayStatus> {
        self.save_open(design, false)
    }

    /// Save, or Save and open (Build on screen's Open in editor).
    fn save_open(&mut self, design: Json, open: bool) -> CmdResult<GameOverlayStatus> {
        let session = self.session();
        self.ask(Ask::ArrangeSave(GameOverlayArrangeSaveRequest {
            session,
            design,
            copy: false,
            force: false,
            open,
        }))
    }

    fn answer(&mut self, outcome: ArrangeOutcome) -> CmdResult<GameOverlayStatus> {
        let session = self.session();
        self.ask(Ask::ArrangeSaved(GameOverlayArrangeSavedRequest {
            session,
            outcome,
        }))
    }

    fn leave(&mut self, why: ArrangeLeave) -> CmdResult<GameOverlayStatus> {
        let session = self.session();
        self.ask(Ask::ArrangeEnd(GameOverlayArrangeEndRequest {
            session,
            why,
        }))
    }

    /// Over the running game, being arranged, with one unsaved change.
    fn arranged() -> Self {
        Self::shown().begun()
    }

    fn begun(mut self) -> Self {
        self.ask(start("overlay-1", false)).unwrap();
        self.beat(true, Some(json!({"w": 2560}))).unwrap();
        assert!(self.world().takes && self.visible());
        assert_eq!(self.state(), State::Arrange);
        self.done();
        self
    }

    fn phase(&self) -> Option<ArrangePhase> {
        let st = self.e.last.as_ref().unwrap();
        st.arrange.as_ref().map(|a| a.phase)
    }

    fn draft(&self) -> Option<String> {
        self.e.last.as_ref().unwrap().arrange_draft.clone()
    }

    /// How it ended, as the main window heard it, and whether the arrangement is kept.
    fn ended(&self) -> Option<(ArrangeEnd, bool)> {
        match self.world().to_main.last()? {
            GameOverlayArrangeMessage::Ended { why, draft, .. } => Some((*why, *draft)),
            GameOverlayArrangeMessage::Save { .. } => None,
        }
    }
}

/// The order of the end: clicks, commands, keys, the window, and only then the news.
const OUT: [&str; 6] = [
    "pointer false",
    "commands false",
    "keys false",
    "hide",
    "send arrange-end",
    "main ended",
];

#[test]
fn arranging_takes_the_pointer_only_once_its_page_beats() {
    let mut r = Rig::shown();
    let st = r.ask(start("overlay-1", false)).unwrap();
    assert_eq!((st.state, st.reason), (State::Arrange, None));
    assert_eq!(
        r.done(),
        [
            "send gone",
            "hide",
            "place with keys",
            "commands true",
            "send arrange"
        ]
    );
    assert_eq!(r.phase(), Some(ArrangePhase::Starting));
    assert!(!r.world().takes && !r.visible());
    let whole = r.world().place.unwrap();
    assert_eq!(whole, Place::whole(whole.monitor));
    // Where the parts show now, on the monitor, with a part hidden by its rule and every page.
    let a = r.sent("arrange")[0].clone();
    assert_eq!(
        a["monitor"],
        json!({"name": "MOCK-WIDE", "w": 3277, "h": 1382})
    );
    assert_eq!((&a["page"], &a["keys"]), (&json!("fly"), &json!(true)));
    assert_eq!(a["kit"], json!({"v": 1}));
    assert_eq!(a["idle_s"], 120);
    let rect = |page: &str, part: &str| a["rects"][page][part].clone();
    assert!(rect("fly", "gear").is_array() && rect("calm", "cards").is_array());
    assert_eq!(rect("fly", "speed")[1], 0.0);
    assert!((rect("fly", "speed")[0].as_f64().unwrap() - 410.0).abs() < 1.0);

    r.beat(false, None).unwrap();
    assert_eq!(r.done(), ["pointer true", "keys true", "show"]);
    assert_eq!(r.phase(), Some(ArrangePhase::On));
    // Made-up values only: nothing of the game goes there, and no alert.
    r.world().values.insert("ship.speed".into(), json!(1.0));
    r.world().alerts.push(card(5));
    r.beats(5);
    assert!(r.done().is_empty(), "only beats");
    r.leave(ArrangeLeave::Cancel).unwrap();
    let mut out = OUT.map(str::to_owned).to_vec();
    out.extend(
        [
            "shut rule",
            "place",
            "send hello",
            "send place",
            "send view",
            "show",
        ]
        .map(str::to_owned),
    );
    assert_eq!(r.done(), out, "and then as before");
    assert_eq!(r.ended(), Some((ArrangeEnd::Cancel, false)));
    assert_eq!(r.state(), State::Shown);
    assert!(!r.world().takes && r.sent("alert").is_empty());
}

#[test]
fn arranging_needs_no_game_and_no_switch_and_leaves_nothing_open() {
    let mut r = Rig::new(GameOverlayPrefs::default());
    r.world().telemetry = false;
    let st = r.ask(start("overlay-1", false)).unwrap();
    assert_eq!(st.state, State::Arrange);
    assert_eq!(r.done(), ["open"]);
    // Nothing counts before the page listens and was told.
    assert!(r.beat(true, None).is_err());
    r.e.page_ready();
    r.go(10);
    r.beat(true, None).unwrap();
    assert!(r.world().takes && !r.wants());
    assert_eq!(
        r.world().prefs,
        GameOverlayPrefs::default(),
        "no setting changed"
    );
    r.ask(Ask::ArrangeStop).unwrap();
    assert_eq!(r.state(), State::Off);
    assert!(r.world().place.is_none(), "closed");
    assert_eq!(
        r.ended(),
        Some((ArrangeEnd::Stopped, false)),
        "nothing was changed"
    );
    r.ask(Ask::ArrangeStop).unwrap();
}

#[test]
fn what_cannot_be_arranged_is_refused() {
    let mut r = Rig::shown();
    let code = |r: CmdResult<GameOverlayStatus>| r.unwrap_err().code;
    assert_eq!(code(r.ask(start("overlay-2", false))), ErrorCode::NotFound);
    let huge = Ask::Arrange(GameOverlayArrangeRequest {
        slot: "overlay-1".into(),
        kit: json!("x".repeat(KIT_MAX)),
        resume: false,
    });
    assert_eq!(code(r.ask(huge)), ErrorCode::Invalid);
    let was = r.world().support;
    r.world().support = Support {
        route: None,
        reason: Some(Reason::LibraryMissing),
        needs_rule: false,
    };
    let e = r.ask(start("overlay-1", false)).unwrap_err();
    assert!(e.message.contains("gtk-layer-shell"), "{}", e.message);
    r.world().support = was;
    let screens = std::mem::take(&mut r.world().screens);
    assert_eq!(code(r.ask(start("overlay-1", false))), ErrorCode::NotFound);
    r.world().screens = screens;
    assert!(r.world().to_main.is_empty() && !r.world().takes);

    let mut r = Rig::arranged();
    for a in [start("overlay-1", false), Ask::Preview, Ask::Rule(false)] {
        assert_eq!(code(r.ask(a)), ErrorCode::Invalid);
    }
    assert_eq!(r.phase(), Some(ArrangePhase::On));
}

/// The commands of another arranging, or of none, do nothing.
#[test]
fn only_the_arranging_that_is_on_is_heard() {
    let mut r = Rig::shown();
    let refused = |r: &mut Rig| {
        assert!(r.beat(true, None).is_err());
        assert!(r.save(json!({})).is_err());
        assert!(r.answer(ArrangeOutcome::Saved("overlay-1".into())).is_err());
        assert!(r.leave(ArrangeLeave::Esc).is_err());
    };
    refused(&mut r);
    assert!(r.done().is_empty());
    let mut r = Rig::arranged();
    r.e.session += 1;
    refused(&mut r);
    r.e.session -= 1;
    assert!(r.answer(ArrangeOutcome::Saved("overlay-1".into())).is_err());
    assert_eq!(r.phase(), Some(ArrangePhase::On));
    assert!(r.world().to_main.is_empty());
}

/// Every way out lets clicks through first, and says why.
#[test]
fn every_end_lets_clicks_through_before_anything_else() {
    type Way = fn(&mut Rig);
    let ways: [(ArrangeEnd, bool, Way); 11] = [
        (ArrangeEnd::Cancel, false, |r| {
            r.leave(ArrangeLeave::Cancel).unwrap();
        }),
        (ArrangeEnd::Esc, true, |r| {
            r.leave(ArrangeLeave::Esc).unwrap();
        }),
        (ArrangeEnd::Stopped, true, |r| {
            r.ask(Ask::ArrangeStop).unwrap();
        }),
        (ArrangeEnd::Flag, true, |r| {
            r.ask(Ask::Switch(Switch::Toggle)).unwrap();
            assert_eq!(r.reason(), Some(NotShown::Hidden));
        }),
        (ArrangeEnd::SwitchOff, true, |r| {
            r.set(json!({"enabled": false})).unwrap();
            assert_eq!(r.state(), State::Off);
        }),
        (ArrangeEnd::Settings, true, |r| {
            r.set(json!({"monitor_name": "MOCK-SIDE", "monitor_x": 4096, "monitor_y": 0}))
                .unwrap();
        }),
        (ArrangeEnd::MonitorGone, true, |r| {
            r.world().screens.pop();
            r.go(3_000);
        }),
        (ArrangeEnd::DesignGone, false, |r| {
            r.world().doc.as_mut().unwrap().overlay_designs.clear();
            r.go(2_000);
        }),
        (ArrangeEnd::PageQuiet, true, |r| {
            r.go(4_250);
            assert!(r.world().place.is_none(), "closed, as a page that ended");
            assert_eq!(r.e.ends.len(), 1);
        }),
        (ArrangeEnd::PageEnded, true, |r| {
            r.e.page_ended(r.now);
        }),
        (ArrangeEnd::WindowGone, true, |r| {
            r.e.window_gone(r.now);
        }),
    ];
    for (why, kept, way) in ways {
        let mut r = Rig::arranged();
        way(&mut r);
        assert_eq!(r.ended(), Some((why, kept)), "{why:?}");
        assert!(!r.world().takes, "{why:?}");
        assert_eq!(r.done()[..6], OUT, "{why:?}");
        r.go(0);
        assert_eq!(r.draft(), kept.then(|| "overlay-1".to_owned()), "{why:?}");
        assert_eq!(r.phase(), None, "{why:?}");
        assert_eq!(r.sent("arrange-end")[0], json!({"why": why}));
        assert_eq!(r.world().to_main.len(), 1, "{why:?}: said once");
    }
}

#[test]
fn a_page_that_reloads_while_arranging_ends_it() {
    let mut r = Rig::arranged();
    r.e.page_ready();
    r.go(10);
    assert_eq!(r.ended(), Some((ArrangeEnd::PageEnded, true)));
    assert_eq!(r.state(), State::Shown, "its page listens again");
}

/// `--overlay` never starts it, in any state, and `show` does not end it.
#[test]
fn the_flag_ends_arranging_and_never_starts_it() {
    for s in [Switch::Toggle, Switch::Show, Switch::Hide] {
        let mut r = Rig::shown();
        r.ask(Ask::Switch(s)).unwrap();
        r.go(5_000);
        assert_ne!(r.state(), State::Arrange);
        assert!(!r.done().iter().any(|l| l.contains("true")));
    }
    for v in [
        json!({"enabled": true}),
        json!({"scale": 0.5}),
        json!({"opacity": 0.5}),
    ] {
        let mut r = Rig::arranged();
        r.set(v).unwrap();
        r.ask(Ask::Switch(Switch::Show)).unwrap();
        assert_eq!(r.phase(), Some(ArrangePhase::On));
    }
    let mut r = Rig::shown();
    let e = r.set(json!({"arrange": true})).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
}

#[test]
fn a_page_told_to_begin_that_never_beats_never_gets_the_pointer() {
    let mut r = Rig::shown();
    r.ask(start("overlay-1", false)).unwrap();
    r.go(29_000);
    assert_eq!(r.phase(), Some(ArrangePhase::Starting));
    r.go(1_500);
    assert_eq!(r.ended(), Some((ArrangeEnd::PageQuiet, false)));
    assert!(!r.done().contains(&"pointer true".to_owned()));
}

#[test]
fn without_input_it_counts_down_and_ends_and_input_stops_that() {
    let mut r = Rig::arranged();
    r.beats(91);
    let told = r.sent("arrange-idle");
    assert_eq!(told[0], json!({"left_s": 30}));
    let left =
        r.e.last
            .as_ref()
            .unwrap()
            .arrange
            .as_ref()
            .unwrap()
            .idle_left_s;
    assert_eq!(left, Some(29));
    r.beat(true, None).unwrap();
    assert_eq!(
        r.sent("arrange-idle").last(),
        Some(&json!({"left_s": null}))
    );
    r.beats(119);
    assert_eq!(r.phase(), Some(ArrangePhase::On));
    r.beats(2);
    assert_eq!(r.ended(), Some((ArrangeEnd::Idle, true)));
}

#[test]
fn save_goes_through_the_main_window_and_shows_what_was_placed() {
    let mut r = Rig::arranged();
    r.world().prefs.scale = 0.5;
    r.e.prefs.scale = 0.5;
    r.save(json!({"w": 7})).unwrap();
    assert_eq!(r.phase(), Some(ArrangePhase::Saving));
    assert_eq!(
        r.world().to_main[0],
        GameOverlayArrangeMessage::Save {
            session: r.session(),
            slot: "overlay-1".into(),
            design: json!({"w": 7}),
            copy: false,
            force: false,
            open: false
        }
    );
    assert!(r.save(json!({})).is_err(), "one at a time");
    // Refused: on again, told why.
    let no = ArrangeOutcome::Refused(ArrangeRefusal::Conflict, "Changed.".into());
    r.answer(no).unwrap();
    assert_eq!(r.phase(), Some(ArrangePhase::On));
    assert_eq!(
        r.sent("arrange-saved")[0],
        json!({"ok": false, "why": "conflict", "message": "Changed."})
    );
    // No answer: the same.
    r.save(json!({"w": 7})).unwrap();
    r.beats(16);
    assert_eq!(r.sent("arrange-saved")[1]["why"], "no-answer");
    assert_eq!(r.phase(), Some(ArrangePhase::On));
    // Saved as a copy: that one shows now, as large as it was placed.
    r.save(json!({"w": 7})).unwrap();
    {
        let mut w = r.world();
        let all = &mut w.doc.as_mut().unwrap().overlay_designs;
        let d = all["overlay-1"].clone();
        all.insert("overlay-3".into(), d);
    }
    r.done();
    let st = r.answer(ArrangeOutcome::Saved("overlay-3".into())).unwrap();
    assert_eq!(r.done()[..6], OUT);
    assert_eq!(r.ended(), Some((ArrangeEnd::Saved, false)));
    let p = r.world().prefs.clone();
    assert_eq!((p.design.as_deref(), p.scale), (Some("overlay-3"), 1.0));
    assert_eq!((st.state, st.arrange_draft), (State::Shown, None));

    // Without the game a Preview shows the outcome.
    let mut r = Rig::on().begun_from_nothing();
    r.save(json!({"w": 7})).unwrap();
    r.answer(ArrangeOutcome::Saved("overlay-1".into())).unwrap();
    r.go(500);
    assert_eq!(r.state(), State::Preview);
    // A place that is none changes no setting.
    let mut r = Rig::arranged();
    r.save(json!({"w": 7})).unwrap();
    assert!(r.answer(ArrangeOutcome::Saved("panel-1".into())).is_err());
    assert!(!r.world().takes);
    assert_eq!(r.world().prefs.design.as_deref(), Some("overlay-1"));
}

/// Build on screen's Open in editor: the end keeps nothing, and only once the window lets clicks
/// through and is hidden is the main window brought forward; a save asked with `open` does the same,
/// and a plain save or any other end does not.
#[test]
fn open_in_editor_brings_the_app_forward_after_the_window_let_go() {
    let mut r = Rig::arranged();
    r.leave(ArrangeLeave::Editor).unwrap();
    let log = r.done();
    assert_eq!(log[..6], OUT);
    assert_eq!(log[6], "focus main", "right after the news");
    assert_eq!(log.iter().filter(|l| *l == "focus main").count(), 1);
    assert_eq!(r.ended(), Some((ArrangeEnd::Editor, false)));
    assert_eq!(r.draft(), None, "nothing kept");

    let mut r = Rig::arranged();
    r.save_open(json!({"w": 7}), true).unwrap();
    assert!(matches!(
        r.world().to_main[0],
        GameOverlayArrangeMessage::Save { open: true, .. }
    ));
    assert!(
        !r.done().contains(&"focus main".to_owned()),
        "not before the answer"
    );
    r.answer(ArrangeOutcome::Saved("overlay-1".into())).unwrap();
    let log = r.done();
    assert_eq!(
        (&log[..6], log[6].as_str()),
        (&OUT.map(str::to_owned)[..], "focus main")
    );

    // Refused, then a plain save: no editor.
    let mut r = Rig::arranged();
    r.save_open(json!({"w": 7}), true).unwrap();
    let no = ArrangeOutcome::Refused(ArrangeRefusal::Conflict, "Changed.".into());
    r.answer(no).unwrap();
    r.save(json!({"w": 7})).unwrap();
    r.answer(ArrangeOutcome::Saved("overlay-1".into())).unwrap();
    assert!(!r.done().contains(&"focus main".to_owned()));
    for why in [ArrangeLeave::Cancel, ArrangeLeave::Esc] {
        let mut r = Rig::arranged();
        r.leave(why).unwrap();
        assert!(!r.done().contains(&"focus main".to_owned()), "{why:?}");
    }
}

impl Rig {
    /// Arranged with no game and no window before.
    fn begun_from_nothing(mut self) -> Self {
        self.ask(start("overlay-1", false)).unwrap();
        self.e.page_ready();
        self.go(10);
        self.beat(true, None).unwrap();
        self
    }
}

#[test]
fn an_arrangement_that_was_not_saved_is_offered_once_more() {
    let kept = || {
        let mut r = Rig::arranged();
        r.leave(ArrangeLeave::Esc).unwrap();
        assert_eq!(r.draft().as_deref(), Some("overlay-1"));
        r
    };
    let begun = |r: &mut Rig, resume: bool| {
        r.ask(start("overlay-1", resume)).unwrap();
        assert_eq!(r.draft(), None);
        r.sent("arrange").last().unwrap()["draft"].clone()
    };
    let mut r = kept();
    assert_eq!(begun(&mut r, true), json!({"w": 2560}));
    // Left again without a change: still kept.
    r.beat(true, None).unwrap();
    r.leave(ArrangeLeave::Esc).unwrap();
    assert_eq!(r.draft().as_deref(), Some("overlay-1"));
    assert_eq!(begun(&mut r, false), json!(null), "a fresh start drops it");
    // Another monitor's shape: the places are not for it.
    let mut r = kept();
    r.set(json!({"monitor_name": "MOCK-SIDE", "monitor_x": 4096, "monitor_y": 0}))
        .unwrap();
    assert_eq!(begun(&mut r, true), json!(null));
    let mut r = kept();
    r.world().doc.as_mut().unwrap().overlay_designs.clear();
    r.go(2_100);
    assert_eq!(r.draft(), None, "deleted with its design");
    // Another place's arranging changes neither the choice nor the page that shows after it.
    let mut r = Rig::shown();
    {
        let mut w = r.world();
        let all = &mut w.doc.as_mut().unwrap().overlay_designs;
        let d = all["overlay-1"].clone();
        all.insert("overlay-2".into(), d);
    }
    let st = r.ask(start("overlay-2", false)).unwrap();
    assert_eq!(st.arrange.unwrap().slot, "overlay-2");
    assert_eq!(st.prefs.design.as_deref(), Some("overlay-1"));
    r.beat(true, None).unwrap();
    r.leave(ArrangeLeave::Esc).unwrap();
    assert_eq!(r.sent("hello").last().unwrap()["design"]["id"], "overlay-1");
}

/// What cannot be let go of is destroyed.
#[test]
fn a_window_that_keeps_the_pointer_is_closed_at_once() {
    for (broken, before) in [("pointer false", 2), ("keys false", 4), ("hide", 4)] {
        let mut r = Rig::arranged();
        r.world().broken = Some(broken);
        r.leave(ArrangeLeave::Esc).unwrap();
        let log = r.done();
        assert_eq!(log[..2], OUT[..2], "{broken}");
        let closed = log.iter().position(|l| l == "close").unwrap();
        assert!(closed <= before, "{broken}: {log:?}");
        assert!(!r.world().takes);
        assert_eq!(r.ended(), Some((ArrangeEnd::Esc, true)));
    }
    for broken in ["pointer true", "keys true", "show"] {
        let mut r = Rig::shown();
        r.ask(start("overlay-1", false)).unwrap();
        r.done();
        r.world().broken = Some(broken);
        let _ = r.beat(true, Some(json!({})));
        assert_eq!(r.ended(), Some((ArrangeEnd::Error, true)), "{broken}");
        assert!(!r.world().takes, "{broken}");
    }
    let mut r = Rig::shown();
    r.world().place_error = Some("the monitor is not there");
    r.ask(start("overlay-1", false)).unwrap();
    assert_eq!(r.ended(), Some((ArrangeEnd::Error, false)));
    assert!(!r.done().contains(&"pointer true".to_owned()));
}

/// The guard beside the host fired: the host was the one that hung.
#[test]
fn when_the_desk_let_go_by_itself_arranging_is_over() {
    let mut r = Rig::arranged();
    r.world().let_go = true;
    r.go(250);
    assert_eq!(r.ended(), Some((ArrangeEnd::Error, true)));
    assert!(!r.world().takes);
}

#[test]
fn a_fault_while_arranging_closes_the_window_and_shuts_its_commands() {
    let r = Rig::arranged();
    let w = r.w.clone();
    let (tx, rx) = channel();
    let session = r.session();
    let mut e = r.e;
    // Out of arranging the next round reads the values, and this test's fault is there.
    lock(&w).fault = true;
    tx.send(Msg::Ask(
        Ask::ArrangeEnd(GameOverlayArrangeEndRequest {
            session,
            why: ArrangeLeave::Esc,
        }),
        None,
    ))
    .unwrap();
    e.preview = None;
    e.run_guarded(&rx, || 1_020);
    let w = lock(&w);
    assert!(!w.takes && !w.visible && w.place.is_none());
    assert_eq!(
        w.log[w.log.len() - 4..],
        ["close", "commands false", "shut rule", "status"]
    );
}

#[test]
fn a_quit_while_arranging_closes_the_window() {
    let r = Rig::arranged();
    let w = r.w.clone();
    let (tx, rx) = channel();
    tx.send(Msg::Quit).unwrap();
    r.e.run_guarded(&rx, || 1_020);
    assert!(!lock(&w).takes && lock(&w).place.is_none());
    assert_eq!(lock(&w).log.last().unwrap(), "shut rule");
}

/// The answer to Save that comes after Esc, the switch or a crash: the design is written by then.
#[test]
fn a_save_that_is_answered_after_the_end_still_counts() {
    let ending = |why: ArrangeEnd| {
        let mut r = Rig::arranged();
        r.world().prefs.scale = 0.8;
        r.e.prefs.scale = 0.8;
        let session = r.session();
        r.save(json!({"w": 7})).unwrap();
        match why {
            ArrangeEnd::Esc => drop(r.leave(ArrangeLeave::Esc).unwrap()),
            ArrangeEnd::SwitchOff => drop(r.set(json!({"enabled": false})).unwrap()),
            _ => {
                let side = json!({"monitor_name": "MOCK-SIDE", "monitor_x": 4096, "monitor_y": 0});
                drop(r.set(side).unwrap());
            }
        }
        assert_eq!(r.ended(), Some((why, true)));
        assert_eq!(r.draft().as_deref(), Some("overlay-1"));
        (r, session)
    };
    let answer = |r: &mut Rig, session, outcome| {
        r.ask(Ask::ArrangeSaved(GameOverlayArrangeSavedRequest {
            session,
            outcome,
        }))
    };
    let yes = |slot: &str| ArrangeOutcome::Saved(slot.into());
    let copied = |r: &Rig| {
        let mut w = r.world();
        let all = &mut w.doc.as_mut().unwrap().overlay_designs;
        let d = all["overlay-1"].clone();
        all.insert("overlay-3".into(), d);
    };
    for why in [ArrangeEnd::Esc, ArrangeEnd::SwitchOff, ArrangeEnd::Settings] {
        let (mut r, session) = ending(why);
        let st = answer(&mut r, session, yes("overlay-1")).unwrap();
        assert_eq!((st.arrange_draft, st.prefs.scale), (None, 1.0), "{why:?}");
        assert_eq!(st.preview_left_s, None, "{why:?}: nothing opens by itself");
        assert!(answer(&mut r, session, yes("overlay-1")).is_err(), "once");
    }
    let (mut r, session) = ending(ArrangeEnd::Esc);
    copied(&r);
    let st = answer(&mut r, session, yes("overlay-3")).unwrap();
    assert_eq!(st.prefs.design.as_deref(), Some("overlay-3"));
    // Another choice of the player stays, and only what was kept goes.
    let (mut r, session) = ending(ArrangeEnd::Settings);
    copied(&r);
    let st = answer(&mut r, session, yes("overlay-3")).unwrap();
    assert_eq!(st.prefs.design.as_deref(), Some("overlay-1"));
    assert_eq!((st.arrange_draft, st.prefs.scale), (None, 0.8));
    // Not saved: what was arranged is still offered.
    let (mut r, session) = ending(ArrangeEnd::Esc);
    let no = ArrangeOutcome::Refused(ArrangeRefusal::Conflict, "Changed.".into());
    let st = answer(&mut r, session, no).unwrap();
    assert_eq!(st.arrange_draft.as_deref(), Some("overlay-1"));
    // A new arranging hears nothing of the old one.
    let (mut r, session) = ending(ArrangeEnd::Esc);
    r.ask(start("overlay-1", true)).unwrap();
    assert!(answer(&mut r, session, yes("overlay-1")).is_err());
}

/// Our KWin rule lets keys in only while arranging, also when nothing shows after it.
#[test]
fn every_end_shuts_the_rule_at_once() {
    let mut r = Rig::arranged();
    r.set(json!({"enabled": false})).unwrap();
    let log = r.done();
    assert_eq!(log[..6], OUT);
    assert_eq!(log[6], "shut rule");
    assert!(!log.iter().any(|l| l.starts_with("place")), "{log:?}");
    // It fails: said, and nothing else changes.
    let mut r = Rig::arranged();
    r.world().broken = Some("shut rule");
    r.leave(ArrangeLeave::Esc).unwrap();
    assert_eq!(r.ended(), Some((ArrangeEnd::Esc, true)));
    assert!(r.world().lines.last().unwrap().contains("KWin rule"));
}

/// The monitor went with the focused window: the focus goes back once, before it shows again.
#[test]
fn a_lost_monitor_gives_the_focus_back_once() {
    let mut r = Rig::arranged();
    r.world().screens.retain(|s| s.primary);
    r.e.monitors_changed();
    assert_eq!(r.ended(), Some((ArrangeEnd::MonitorGone, true)));
    r.go(500);
    let log = r.done();
    let at = log.iter().position(|l| l == "focus back").unwrap();
    assert_eq!(log[at + 1], "show", "{log:?}");
    r.e.monitors_changed();
    r.go(500);
    let log = r.done();
    assert!(!log.contains(&"focus back".to_owned()), "{log:?}");
    // The desktop does it by itself at every other end.
    let mut r = Rig::arranged();
    r.leave(ArrangeLeave::Esc).unwrap();
    r.go(500);
    assert!(r.visible() && !r.done().contains(&"focus back".to_owned()));
}
