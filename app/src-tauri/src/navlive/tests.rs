//! The plugin's threads over a real plugin host with a pretend clipboard and game, and what of the
//! position leaves this module. No test reads the real clipboard. Made-up positions.

use super::*;
use crate::contract::mock::MockBackend;
use crate::contract::nav::{NavBackend, NavDest, NavGoRequest};
use crate::contract::plugins::PluginBackend;
use crate::contract::telemetry::TelemetryBackend;
use crate::plugins::options::MemOptions;
use crate::plugins::{NAV_ID, NAV_MANIFEST, TELEMETRY_MANIFEST};
use starorg_plugin_api::{Plugin, PluginError, Readiness, StopReason, SwitchOutcome};
use starorg_plugin_host::{Host, HostOptions, OptionStore, Registry};
use starorg_signals::{Bus, Class, Epoch, Family, Sources};
use std::sync::atomic::AtomicUsize;

/// Digits no other value of a test has: the spot is the player's position when they show up.
const LOC: [f64; 3] = [-692_618.25, -717_855.5, -109_361.75];
const DEST: &str = "Canary Claim";

fn dest() -> Destination {
    Destination {
        body: "Nyx1".into(),
        name: DEST.into(),
        loc: Vec3::new(LOC[0], LOC[1], LOC[2]),
    }
}

/// `/showlocation` 1 km over the destination, now.
fn here() -> Vec3 {
    let b = atlas().body("Nyx1").unwrap();
    let d = dest().loc;
    let up = d.unit().unwrap() * (d.len() + 1_000.0);
    Clock::default().to_system(b, up, now_ms()).unwrap()
}

fn until(what: &str, ok: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Stub(&'static str);

impl Plugin for Stub {
    fn manifest(&self) -> &'static str {
        self.0
    }
    fn enabled(&self) -> bool {
        false
    }
    fn set_enabled(&self, _: bool) -> Result<SwitchOutcome, PluginError> {
        Ok(SwitchOutcome::Done)
    }
    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }
    fn start(&self, _: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }
    fn stop(&self, _: StopReason) {}
}

/// The Navigation plugin over a pretend PC.
struct Nav {
    on: Arc<AtomicBool>,
    host: Arc<NavHost>,
    pc: fn() -> Pc,
    running: Mutex<Option<Running>>,
}

impl Plugin for Nav {
    fn manifest(&self) -> &'static str {
        NAV_MANIFEST
    }
    fn enabled(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.on.store(on, Ordering::SeqCst);
        Ok(SwitchOutcome::Done)
    }
    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }
    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        let r = start(self.host.clone(), ctx, (self.pc)()).map_err(PluginError::new)?;
        *self.running.lock().unwrap() = Some(r);
        Ok(())
    }
    fn stop(&self, _: StopReason) {
        self.running.lock().unwrap().take();
    }
}

struct Rig {
    bus: Bus,
    telemetry: Publisher,
    epoch: Epoch,
    options: Arc<MemOptions>,
    nav: Arc<NavHost>,
    host: Host,
    dir: tempfile::TempDir,
}

fn rig(pc: fn() -> Pc) -> Rig {
    rig_in(pc, tempfile::tempdir().unwrap())
}

fn rig_in(pc: fn() -> Pc, dir: tempfile::TempDir) -> Rig {
    let bus = Bus::new();
    let telemetry = bus
        .publisher("telemetry", &[Family::Ship, Family::Game])
        .unwrap();
    let epoch = telemetry.begin(Source::Game, 1);
    let nav: Arc<NavHost> = Arc::default();
    let options: Arc<MemOptions> = Arc::default();
    let mut r = Registry::new();
    r.register_builtin(Arc::new(Stub(TELEMETRY_MANIFEST)));
    r.register_builtin(Arc::new(Nav {
        on: Arc::new(AtomicBool::new(true)),
        host: nav.clone(),
        pc,
        running: Mutex::default(),
    }));
    let host = Host::with_options(
        r.seal().unwrap(),
        bus.clone(),
        HostOptions {
            storage_dir: Some(dir.path().join("plugins")),
            options: Some(options.clone()),
            ..HostOptions::default()
        },
    );
    host.refresh();
    let rig = Rig {
        bus,
        telemetry,
        epoch,
        options,
        nav,
        host,
        dir,
    };
    until("the plugin runs", || rig.text("nav.quality") == "none");
    rig
}

impl Rig {
    fn get(&self, id: &str) -> Value {
        self.bus
            .latest(SignalId::of(id).unwrap(), Sources::GAME)
            .value
    }

    fn text(&self, id: &str) -> String {
        match self.get(id) {
            Value::State(s) => s.key.into(),
            Value::Text(t) => t.to_string(),
            other => format!("{other:?}"),
        }
    }

    fn put(&self, source: Source, values: &[(&str, Value)]) {
        let mut b = Batch::new();
        for (id, v) in values {
            b.set(SignalId::of(id).unwrap(), v.clone());
        }
        self.telemetry.publish(self.epoch, source, 2, b);
    }

    fn fly(&self, heading: f64, speed: f64) {
        self.put(
            Source::Game,
            &[
                ("ship.heading", Value::Number(heading)),
                ("ship.speed", Value::Number(speed)),
                ("ship.vertical_speed", Value::Number(0.0)),
            ],
        );
    }
}

fn no_pc() -> Pc {
    Pc {
        game_runs: || panic!("nobody may look for a game while the option is off"),
        clipboard: || panic!("nobody may open the clipboard while the option is off"),
    }
}

#[test]
fn a_fix_and_telemetry_fill_the_signals_and_a_jump_empties_them() {
    let r = rig(no_pc);
    assert_eq!(r.text("nav.step"), "pick");
    assert!(r.nav.set_dest(Some(dest())));
    until("the destination", || r.text("nav.step") == "locate");
    assert_eq!(r.text("nav.dest"), DEST);
    assert_eq!(r.text("nav.dest.body"), "Nyx I");
    assert_eq!(r.get("nav.distance"), Value::NotAvailable);
    // 200 km north of the destination.
    let b = atlas().body("Nyx1").unwrap();
    let north = starorg_nav::guide::step(dest().loc, b.radius, 0.0, 200_000.0, 500.0);
    let at = now_ms();
    let pos = Clock::default().to_system(b, north, at).unwrap();
    r.nav.fix(pos, at, None).unwrap();
    until("the fix", || r.text("nav.quality") == "fix");
    assert_eq!(r.get("nav.turn"), Value::NotAvailable, "no telemetry yet");
    assert_eq!(r.get("nav.altitude_diff"), Value::Number(-500.0));
    assert!(matches!(r.get("nav.near1.name"), Value::Text(_)));
    r.fly(90.0, 1_000.0);
    until(
        "the turn",
        || matches!(r.get("nav.turn"), Value::Number(t) if (t - 90.0).abs() < 3.0),
    );
    until("an estimate", || r.text("nav.quality") == "estimate");
    assert_eq!(r.get("nav.speed"), Value::Number(1_000.0));
    std::thread::sleep(Duration::from_millis(3_100));
    r.put(
        Source::Game,
        &[("ship.quantum.state", Value::State(State::key("traveling")))],
    );
    until("the jump", || r.text("nav.quality") == "none");
    assert_eq!(r.text("nav.step"), "locate");
    // The destination stays for the next /showlocation: nothing to pick again in the app.
    assert_eq!(r.text("nav.dest"), DEST);
    assert_eq!(r.get("nav.near1.name"), Value::NotAvailable);
    assert_eq!(r.bus.rejected(), 0);
}

#[test]
fn a_replay_moves_nobody_and_the_switch_forgets_the_position() {
    let r = rig(no_pc);
    r.nav.set_dest(Some(dest()));
    r.nav.fix(here(), now_ms(), None).unwrap();
    r.put(
        Source::Replay,
        &[
            ("ship.heading", Value::Number(90.0)),
            ("ship.speed", Value::Number(900.0)),
        ],
    );
    until("the fix", || r.text("nav.quality") == "fix");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(r.get("nav.heading"), Value::NotAvailable);
    assert_eq!(r.text("nav.quality"), "fix");
    r.host.set_enabled(NAV_ID, false, true);
    until("nothing is published", || {
        r.get("nav.quality") == Value::NoData
    });
    let now = r.nav.now(now_ms());
    assert_eq!((now.view.you, now.view.dest), (None, None));
}

static OPENED: AtomicUsize = AtomicUsize::new(0);

/// Copies the position line twenty times a second.
struct Copies;

impl Reader for Copies {
    fn next(&mut self, _: Duration) -> Result<Option<Vec3>, clipboard::Gone> {
        std::thread::sleep(Duration::from_millis(50));
        Ok(Some(here()))
    }
}

#[test]
fn the_clipboard_is_read_only_with_the_option_on_and_a_game_running() {
    let r = rig(|| Pc {
        game_runs: || true,
        clipboard: || {
            OPENED.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(Copies))
        },
    });
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(OPENED.load(Ordering::SeqCst), 0);
    assert_eq!(r.nav.clipboard(), Clipboard::Off);
    r.options.set(NAV_ID, OPT_CLIPBOARD, true).unwrap();
    until("a fix from the clipboard", || {
        r.text("nav.quality") == "fix"
    });
    assert_eq!(r.nav.clipboard(), Clipboard::Reading);
    r.options.set(NAV_ID, OPT_CLIPBOARD, false).unwrap();
    until("the reader is gone", || r.nav.clipboard() == Clipboard::Off);
    r.nav.forget_fix();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(r.nav.now(now_ms()).view.you, None);
    assert_eq!(OPENED.load(Ordering::SeqCst), 1);
}

#[test]
fn without_a_game_the_clipboard_is_not_opened_and_a_missing_reader_is_said() {
    let r = rig(|| Pc {
        game_runs: || false,
        clipboard: || panic!("no game runs"),
    });
    r.options.set(NAV_ID, OPT_CLIPBOARD, true).unwrap();
    until("waiting", || r.nav.clipboard() == Clipboard::Waiting);
    let r = rig(|| Pc {
        game_runs: || true,
        clipboard: || None,
    });
    r.options.set(NAV_ID, OPT_CLIPBOARD, true).unwrap();
    until("missing", || r.nav.clipboard() == Clipboard::Missing);
}

/// The game's `/showlocation` line, as on the clipboard, read with the app's own parser.
struct Lines;

impl Reader for Lines {
    fn next(&mut self, _: Duration) -> Result<Option<Vec3>, clipboard::Gone> {
        std::thread::sleep(Duration::from_millis(50));
        let p = here();
        let line = format!("Coordinates: x:{} y:{} z:{}", p.x(), p.y(), p.z());
        Ok(starorg_nav::parse::showlocation(&line))
    }
}

/// The 2.1 test-build report "Position is hidden" over the game with Navigation fully on: the app side, from
/// the clipboard to the values the game overlay's window is given, holds a fix. The plugin starts
/// first, then a game session (a new telemetry stream and Game.log's "joined"); then the overlay's
/// values as `game_overlay::desk::AppSource::values` builds them, through the design as
/// `game_overlay::host` serves it, with the three ready-made Navigation parts.
#[test]
fn over_the_game_the_parts_get_a_fix_from_the_clipboard_after_a_session_starts() {
    use crate::contract::signals::{OwnScreens, view};
    use crate::designer::overlay_design::{self, Follow, serve, view_values};
    use crate::designer::panel_overlay::PanelPrivacy;
    use std::collections::BTreeMap;

    let r = rig(|| Pc {
        game_runs: || true,
        clipboard: || Some(Box::new(Lines)),
    });
    for key in [OPT_CLIPBOARD, OPT_OVERLAY] {
        r.options.set(NAV_ID, key, true).unwrap();
    }
    r.nav.set_dest(Some(dest()));
    let epoch = r.telemetry.begin(Source::Game, 3);
    let mut b = Batch::new();
    b.pulse(SignalId::of("game.log.session_joined").unwrap());
    r.telemetry.publish(epoch, Source::Game, 4, b);
    until("a fix from the clipboard", || {
        r.text("nav.quality") == "fix"
    });

    let values = || {
        let now = crate::telemetry::now_ms();
        let mut v = view(&r.bus, None, now).values;
        let position = r.host.option(NAV_ID, OPT_OVERLAY) == Some(true);
        if position {
            let own = OwnScreens {
                alerts: &r.bus,
                replay: false,
                position,
            };
            v.extend(
                view(&r.bus, Some(own), now)
                    .values
                    .into_iter()
                    .filter(|(k, _)| k.starts_with("nav.")),
            );
        }
        v
    };
    let parts = ["builtin-nav-strip", "builtin-nav-way", "builtin-nav-radar"]
        .iter()
        .enumerate()
        .map(|(i, p)| serde_json::json!({"id": format!("p{i}"), "panel": p, "x": 0, "y": 0, "w": 0.3, "h": 0.3}))
        .collect::<Vec<_>>();
    let mut d = overlay_design::read(
        "overlay-1",
        &serde_json::json!({"kind": "overlay", "name": "Way", "pages": [{"id": "a", "parts": parts}]}),
    )
    .unwrap();
    d.privacy = PanelPrivacy {
        crime_stat: false,
        teammates: true,
        position: true,
        server: false,
    };
    let s = serve(d, &BTreeMap::new(), &BTreeMap::new());
    let page = |v: &BTreeMap<String, serde_json::Value>| {
        let (_, now) = overlay_design::view(&s, Follow::default(), v, true, 0);
        assert_eq!(
            now.parts,
            ["p0", "p1", "p2"],
            "every ready-made part is drawn"
        );
        view_values(&s, &now, v)
    };
    let got = page(&values());
    assert_eq!(got["nav.quality"]["key"], "fix", "{got:?}");
    assert_eq!(got["nav.dest"], DEST);
    assert!(got["nav.distance"].is_number(), "{got:?}");
    assert!(got.contains_key("nav.near1.name"), "the radar's places");

    r.options.set(NAV_ID, OPT_OVERLAY, false).unwrap();
    let got = page(&values());
    assert!(!got.keys().any(|k| k.starts_with("nav.")), "{got:?}");
}

/// `/showlocation` `metres` north of the destination at its height, now.
fn north(metres: f64) -> Vec3 {
    let b = atlas().body("Nyx1").unwrap();
    let at = now_ms();
    let p = starorg_nav::guide::step(dest().loc, b.radius, 0.0, metres, 0.0);
    Clock::default().to_system(b, p, at).unwrap()
}

/// "Stop guiding when this close": 2 km by default, another value and Off reach the engine at once,
/// and an arrival ends guidance on the bus as "End guidance" does. Off guides all the way in.
#[test]
fn the_stop_distance_is_the_players_choice_and_read_live() {
    assert_eq!(arrive_m(None), Some(2_000.0), "a config without it");
    assert_eq!(arrive_m(Some("2 km")), Some(2_000.0));
    assert_eq!(arrive_m(Some("Off")), None);
    assert_eq!(arrive_m(Some("nonsense")), Some(2_000.0));
    let r = rig(no_pc);
    let trip = |far: f64, near: f64| {
        r.nav.set_dest(Some(dest()));
        r.nav.fix(north(far), now_ms(), None).unwrap();
        until("on the way", || r.text("nav.step") == "fly");
        r.nav.fix(north(near), now_ms(), None).unwrap();
    };
    // The default: within 2 km guidance ends.
    trip(50_000.0, 1_500.0);
    until("arrived", || r.text("nav.step") == "pick");
    assert_eq!(r.get("nav.dest"), Value::NotAvailable);
    assert_eq!(r.nav.now(now_ms()).view.arrived.as_deref(), Some(DEST));
    // 5 km, live.
    r.options.set_choice(NAV_ID, OPT_ARRIVE, "5 km").unwrap();
    trip(50_000.0, 4_000.0);
    until("arrived at 5 km", || r.text("nav.step") == "pick");
    // Off: guided all the way in (1 km out is still on the way), "You are there" within 500 m,
    // and it goes on.
    r.options.set_choice(NAV_ID, OPT_ARRIVE, "Off").unwrap();
    trip(50_000.0, 1_000.0);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(r.text("nav.step"), "fly", "1 km out with Off");
    r.nav.fix(north(300.0), now_ms(), None).unwrap();
    until("there", || r.text("nav.step") == "arrived");
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(r.text("nav.dest"), DEST, "still guided");
}

/// Every file under a folder, as text.
fn files(dir: &std::path::Path) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out += &files(&p);
        } else {
            out += &String::from_utf8_lossy(&std::fs::read(&p).unwrap());
        }
    }
    out
}

#[test]
fn only_the_correction_is_saved_and_it_comes_back() {
    let r = rig(no_pc);
    r.nav.set_dest(Some(dest()));
    let b = atlas().body("Nyx1").unwrap();
    let at = now_ms();
    let pos = Clock::default()
        .to_system(b, dest().loc.rotate_z(0.125), at)
        .unwrap();
    r.nav.fix(pos, at, None).unwrap();
    r.nav.here(&dest(), now_ms()).unwrap();
    let saved = files(r.dir.path());
    assert!(saved.contains("Nyx1") && saved.contains("0.12"), "{saved}");
    for canary in private(&pos) {
        assert!(!saved.contains(&canary), "{canary} in {saved}");
    }
    r.host.set_enabled(NAV_ID, false, true);
    until("stopped", || r.nav.now(now_ms()).corrections.is_empty());
    r.host.set_enabled(NAV_ID, true, true);
    until("the correction is back", || {
        r.nav
            .now(now_ms())
            .corrections
            .first()
            .is_some_and(|(id, d)| id == "Nyx1" && (d - 0.125).abs() < 1e-6)
    });
    assert_eq!(r.nav.now(now_ms()).view.you, None, "the position is not");
}

/// What would give the player away: the read position, their spot, the destination.
fn private(pos: &Vec3) -> Vec<String> {
    let mut out = vec![DEST.to_string()];
    for n in [pos.x(), pos.y(), pos.z()].into_iter().chain(LOC) {
        out.push(format!("{}", n.trunc().abs()));
    }
    out
}

/// The app with the plugin on, a destination and a position. The clipboard option stays off, so
/// the real one is never read.
fn app() -> (Arc<MockBackend>, Vec3) {
    let b = Arc::new(MockBackend::default().with_builtin_plugins());
    let shared: Arc<dyn crate::contract::Backend> = b.clone();
    b.plugins_attach(Arc::downgrade(&shared));
    b.plugins_host().set_enabled(NAV_ID, true, true);
    let pos = here();
    until("the plugin runs", || {
        latest(&b, "nav.quality") != Value::NoData
    });
    b.nav_go(NavGoRequest {
        dest: Some(NavDest {
            body: "Nyx1".into(),
            name: DEST.into(),
            loc: LOC,
        }),
    })
    .unwrap();
    b.nav_host().fix(pos, now_ms(), None).unwrap();
    until("the signals", || {
        matches!(latest(&b, "nav.dest"), Value::Text(t) if &*t == DEST)
            && matches!(latest(&b, "nav.distance"), Value::Number(_))
    });
    (b, pos)
}

fn latest(b: &MockBackend, id: &str) -> Value {
    b.telemetry_host()
        .signal_bus()
        .latest(SignalId::of(id).unwrap(), Sources::ALL)
        .value
}

#[test]
fn the_position_is_hidden_until_it_is_switched_on_for_each_place() {
    let (b, _) = app();
    let nav = |v: crate::contract::signals::TelemetrySignals| {
        v.values.keys().filter(|k| k.starts_with("nav.")).count()
    };
    let counts = || {
        [
            nav(b.telemetry_signals().unwrap()),
            nav(b.telemetry_signals_device().unwrap()),
            b.telemetry_position_values(Show::Overlay).len(),
            nav(b.telemetry_signals_served().unwrap()),
        ]
    };
    assert_eq!(counts(), [0, 0, 0, 0], "hidden by default");
    let set = |key: &str, on: bool| {
        b.plugins_host().set_option(NAV_ID, key, on).unwrap();
    };
    set(OPT_SCREENS, true);
    assert_eq!(counts(), [34, 0, 0, 0]);
    set(OPT_SCREENS, false);
    set(OPT_DEVICES, true);
    assert_eq!(counts(), [0, 34, 0, 0]);
    set(OPT_DEVICES, false);
    set(OPT_OVERLAY, true);
    assert_eq!(counts(), [0, 0, 34, 0], "over the game: its own switch");
    assert!(
        b.telemetry_position_values(Show::Overlay)
            .keys()
            .all(|k| k.starts_with("nav.")),
        "nothing else of the own screens' answer"
    );
    b.plugins_host().set_enabled(NAV_ID, false, true);
    assert_eq!(counts(), [0, 0, 0, 0], "off with the plugin");
}

/// The light at the destination needs no fix: a picked place is enough.
#[test]
fn the_light_at_the_destination_is_published_with_or_without_a_fix() {
    let (b, _) = app();
    until(
        "the light",
        || matches!(latest(&b, "nav.sun"), Value::State(s) if s.key == "light" || s.key == "dark"),
    );
    let (rise, set) = (latest(&b, "nav.sun.rise"), latest(&b, "nav.sun.set"));
    let now = now_ms();
    for v in [&rise, &set] {
        assert!(
            matches!(v, Value::TimeMs(t) if *t > now - 2_000 && *t % 1000 == 0),
            "{v:?}"
        );
    }
    // Nyx I turns once in 2.48 hours.
    assert_eq!(
        latest(&b, "nav.sun.day"),
        Value::Number((2.48f64 * 3600.0).round())
    );
    b.nav_host().forget_fix();
    std::thread::sleep(TICK * 3);
    assert!(
        matches!(latest(&b, "nav.sun"), Value::State(_)),
        "no fix, the same light"
    );
    b.nav_go(NavGoRequest { dest: None }).unwrap();
    until("no destination, no light", || {
        latest(&b, "nav.sun") == Value::NotAvailable
            && latest(&b, "nav.sun.rise") == Value::NotAvailable
    });
}

#[test]
fn a_body_nobody_knows_has_no_light() {
    let d = Destination {
        body: "NotABody".into(),
        name: "x".into(),
        loc: Vec3::new(LOC[0], LOC[1], LOC[2]),
    };
    assert_eq!(sun_at(&d, &Clock::default(), now_ms()), None);
}

#[test]
fn streams_reports_and_logs_never_have_the_position() {
    let (b, pos) = app();
    for key in [OPT_SCREENS, OPT_DEVICES, OPT_OVERLAY] {
        b.plugins_host().set_option(NAV_ID, key, true).unwrap();
    }
    // The stream overlay reads this one, whatever the switches say.
    let served = serde_json::to_string(&b.telemetry_signals_served().unwrap()).unwrap();
    // What a bug report holds, and what the app logs.
    use crate::contract::Backend;
    let report = b.export_diagnostics().unwrap().text;
    let host = b.plugins_host();
    let plugins = format!("{:?}{:?}{:?}", host.list(), host.audit(), host.log_lines());
    for (what, text) in [
        ("the served signals", &served),
        ("the diagnostics", &report),
        ("the plugin list, its audit and log", &plugins),
    ] {
        for canary in private(&pos) {
            assert!(!text.contains(&canary), "{canary} in {what}");
        }
    }
    assert!(!served.contains("nav."), "{served}");
}

/// The relay, the lights, the other plugins and the wildcards of any of them go by class.
#[test]
fn no_navigation_signal_is_plain_and_no_other_plugin_asks_for_one() {
    let all = SignalId::all().map(SignalId::def);
    for d in all.filter(|d| d.family == Family::Nav) {
        assert_eq!(d.class, Class::Identity, "{}", d.id);
    }
    for m in [
        TELEMETRY_MANIFEST,
        crate::plugins::BRIDGE_MANIFEST,
        crate::plugins::MCP_MANIFEST,
        crate::plugins::RELAY_MANIFEST,
        crate::plugins::JOYSTICKS_MANIFEST,
        crate::plugins::DEVTOOLS_MANIFEST,
        include_str!("../../../../crates/starorg-plugin-virpil/plugin.toml"),
    ] {
        assert!(!m.contains("nav."), "{m}");
    }
}

/// What leaves the PC or is written down is built from frames, never from the position: none of these
/// parts can even name it. The stream overlay's own drop is tested in `designer::panel_overlay`, the
/// paired devices' switch in `lan::tests`.
#[test]
fn what_is_sent_or_recorded_never_reads_the_position() {
    fn sources(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if p.is_dir() {
            for e in std::fs::read_dir(p).unwrap() {
                sources(&e.unwrap().path(), out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p.to_path_buf());
        }
    }
    let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for part in [
        "src/bridge",
        "src/bridge.rs",
        "src/relay",
        "src/relay.rs",
        "src/overlay",
        "src/overlay.rs",
        "src/telemetry",
        "src/telemetry.rs",
        "src/telemetry_hub.rs",
        "src/devices",
        "src/mcp.rs",
        "../../crates/starorg-telemetry/src",
        "../../crates/starorg-mcp/src",
    ] {
        let at = app.join(part);
        assert!(at.exists(), "{part} moved: put its new place here");
        sources(&at, &mut files);
    }
    assert!(files.len() > 30);
    // Test-only files (declared under `#[cfg(test)]`, and what lies under them): a test may read the
    // user's own screens' answer to compare with what is sent; what is built never may.
    let tests = test_files(&files);
    assert!(
        tests.iter().any(|t| t.ends_with("overlay/panels_tests.rs")),
        "the test files are no longer found: {tests:?}"
    );
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        for word in [
            "navlive",
            "nav_host",
            "nav_live",
            "\"nav.",
            "telemetry_signals_own",
            "telemetry_signals_device",
        ] {
            assert!(!text.contains(word), "{} names {word}", f.display());
        }
        if tests.iter().any(|t| f.starts_with(t)) {
            continue;
        }
        // The user's own screens' answer holds `nav.*` while the cockpit shows the position.
        for word in ["telemetry_signals()", "telemetry_position"] {
            assert!(!text.contains(word), "{} names {word}", f.display());
        }
    }
}

/// The files of `files` that are test modules: `mod x;` right under `#[cfg(test)]` (a `#[path]`
/// between them honoured), with the folder of each such module's own children.
fn test_files(files: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap();
        let dir = f.parent().unwrap();
        let stem = f.file_stem().unwrap().to_str().unwrap();
        // Where a child `mod x;` of this file lives.
        let base = if matches!(stem, "mod" | "lib" | "main") {
            dir.to_path_buf()
        } else {
            dir.join(stem)
        };
        let mut lines = text.lines().map(str::trim);
        while let Some(l) = lines.next() {
            if l != "#[cfg(test)]" {
                continue;
            }
            let mut path = None;
            for l in lines.by_ref() {
                if let Some(p) = l.strip_prefix("#[path = \"") {
                    path = p.strip_suffix("\"]").map(str::to_owned);
                    continue;
                }
                if l.starts_with("#[") {
                    continue;
                }
                if let Some(name) = l.strip_prefix("mod ").and_then(|m| m.strip_suffix(';')) {
                    let file = match &path {
                        Some(p) => dir.join(p),
                        None => base.join(format!("{name}.rs")),
                    };
                    out.push(file.with_extension(""));
                    out.push(file);
                }
                break;
            }
        }
    }
    out
}

/// The catalogue says 0 to 359: an angle that rounds to 360 is published as 0.
#[test]
fn an_angle_just_under_360_is_published_as_0() {
    let v = View {
        dest: None,
        arrived: None,
        you: None,
        lost: None,
        way: Some(starorg_nav::live::Way {
            distance: 1_000.0,
            bearing: Some(359.7),
            turn: None,
            eta: None,
            climb: 0.0,
        }),
        heading: Some(359.5),
        speed: None,
        step: starorg_nav::live::Step::Fly,
        near: vec![starorg_nav::live::Near {
            name: "Somewhere",
            kind: "outpost",
            distance: 10.0,
            bearing: 359.99,
        }],
    };
    let out = signals(&v, 0);
    let get = |id: &str| {
        out.iter()
            .find(|(s, _)| *s == SignalId::of(id).unwrap())
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    for id in ["nav.bearing", "nav.heading", "nav.near1.bearing"] {
        assert_eq!(get(id), Value::Number(0.0), "{id}");
    }
    let v = View {
        heading: Some(359.4),
        ..v
    };
    assert_eq!(
        signals(&v, 0)
            .into_iter()
            .find(|(s, _)| *s == SignalId::of("nav.heading").unwrap())
            .unwrap()
            .1,
        Value::Number(359.0)
    );
}
