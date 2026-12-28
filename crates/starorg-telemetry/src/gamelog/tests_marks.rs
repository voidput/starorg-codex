//! Marks (the `game.log.*` signals) and log watches, on synthetic lines.

use super::marks::{LogPlace, Mark};
use super::missions::SharedMissions;
use super::mock::iso;
use super::*;
use crate::publish::{LogFired, LogSignals};
use starorg_core::telemetry::watches::LogWatch;
use starorg_signals::{Bus, Family, SignalId, Source, Sources, Value};

const T0: i64 = 1_800_000_000_000;

fn line(at_s: i64, body: &str) -> String {
    format!("<{}> {body}", iso(T0 + at_s * 1000))
}

fn notice(at_s: i64, text: &str) -> String {
    line(
        at_s,
        &format!("<SHUDEvent_OnNotification> Added notification \"{text}: \" [1] to queue."),
    )
}

fn log(lines: &[String]) -> GameLog {
    let mut g = GameLog::new(false);
    lines.iter().for_each(|l| g.fold_line(l));
    g
}

fn counts(g: &GameLog) -> Vec<(&'static str, u32)> {
    let n = g.log_now();
    Mark::ALL
        .into_iter()
        .map(|m| (m.key(), n.marks.get(m).count))
        .filter(|(_, c)| *c > 0)
        .collect()
}

#[test]
fn zones_are_marked_without_their_names() {
    let g = log(&[
        notice(1, "Entered Armistice Zone"),
        notice(2, "Left Armistice Zone"),
        notice(3, "Entered Monitored Space"),
        notice(4, "Entered AAA Jurisdiction"),
        notice(5, "Entered BBB Jurisdiction"),
        notice(6, "Entered BBB Jurisdiction"),
        notice(7, "Left Monitored Space"),
        notice(8, "Entered BBB Jurisdiction"),
    ]);
    assert_eq!(
        counts(&g),
        [
            ("armistice_entered", 1),
            ("armistice_left", 1),
            ("monitored_entered", 1),
            ("monitored_left", 1),
            // The first jurisdiction is where you are; the third time is the same one.
            ("jurisdiction_changed", 1),
        ]
    );
    assert_eq!(
        g.log_now().marks.get(Mark::ArmisticeLeft).last_ms,
        Some(T0 + 2000)
    );
}

#[test]
fn a_ship_is_lost_only_when_yours_and_not_only_disabled() {
    let gone = |at, id: &str, to: u32| {
        line(
            at,
            &format!(
                "<Vehicle Destroyed> Vehicle 'TEST_Ship_{id}' [{id}] class 'TEST_Ship' \
                 destroyed: reason [Combat] level [0] -> [{to}]"
            ),
        )
    };
    let g = log(&[
        line(
            1,
            "<Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client releasing \
             control token for 'TEST_Ship_000000000001' [000000000001]",
        ),
        gone(2, "000000000001", 1),
        gone(3, "000000000001", 2),
        gone(4, "000000000002", 2),
        gone(5, "000000000003", 1),
    ]);
    assert_eq!(counts(&g), [("ship_destroyed", 1), ("ship_lost", 1)]);
}

#[test]
fn an_atc_call_that_logs_twice_is_one_call() {
    let hail = |at| {
        line(
            at,
            "<Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon: x \
             communication partner AImodule_ATC_MockHavenATC01_000000000001 y",
        )
    };
    assert_eq!(
        counts(&log(&[hail(1), hail(2), hail(60)])),
        [("atc_called", 2)]
    );
}

#[test]
fn the_mock_session_and_contracts_mark() {
    let now = T0 + 7_200_000;
    let mut g = GameLog::new(false);
    let m = SharedMissions::default();
    g.set_hook(Box::new(m.clone()));
    for l in mock::session_lines(now, false)
        .into_iter()
        .chain(mock::mission_lines(now))
        .chain(mock::summary_lines(now))
    {
        g.fold_line(&l);
    }
    let v = m.view(now);
    let c = m.marks();
    assert!(c.get(Mark::ContractAccepted).count > 0);
    assert!(c.get(Mark::ContractCompleted).count >= v.session.counts.complete);
    assert!(c.get(Mark::BlueprintReceived).count > 0);
    let l = g.log_now();
    assert_eq!(l.place, Some(LogPlace::Game));
    assert_eq!(l.ships_nearby, g.view("mock", true, 0).signals.nearby_count);
    assert!(l.marks.get(Mark::SessionJoined).count > 0);
    // A new Game.log: nothing has happened yet.
    g.reset();
    assert!(counts(&g).is_empty());
    assert_eq!(m.marks().get(Mark::ContractAccepted).count, 0);
    assert_eq!(m.marks().last(), None);
}

struct Rig {
    bus: Bus,
    publisher: starorg_signals::Publisher,
    epoch: starorg_signals::Epoch,
    signals: LogSignals,
}

impl Rig {
    fn new() -> Rig {
        let bus = Bus::new();
        let publisher = bus.publisher("test", &Family::ALL).unwrap();
        let epoch = publisher.begin(Source::Game, 0);
        Rig {
            bus,
            publisher,
            epoch,
            signals: LogSignals::default(),
        }
    }

    fn step(&mut self, g: &GameLog, closed: bool, now: i64) -> (bool, Vec<LogFired>) {
        let (b, fired) = self.signals.step(&g.log_now(), None, closed, now);
        let some = b.is_some();
        if let Some(b) = b {
            self.publisher.publish(self.epoch, Source::Game, 0, b);
        }
        assert_eq!(self.bus.rejected(), 0);
        (some, fired)
    }

    fn get(&self, id: &str) -> Value {
        self.bus
            .latest(SignalId::of(id).unwrap(), Sources::ALL)
            .value
    }
}

fn watch(slot: u8, pattern: &str, active_s: u32) -> LogWatch {
    LogWatch {
        slot,
        name: "Test".into(),
        pattern: pattern.into(),
        active_s,
    }
}

#[test]
fn signals_say_when_and_how_often_and_old_lines_are_no_pulse() {
    let mut r = Rig::new();
    let mut g = log(&[notice(0, "Entered Armistice Zone")]);
    g.set_watches(&[watch(3, "Door * open", 10)]);
    // Read an hour later: it has its time, and nothing is told as news.
    let (_, fired) = r.step(&g, false, T0 + 3_600_000);
    assert_eq!(fired, []);
    assert_eq!(
        r.get("game.log.armistice_entered.since"),
        Value::Number(3600.0)
    );
    assert!(!matches!(
        r.get("game.log.armistice_entered"),
        Value::Pulse { .. }
    ));
    assert_eq!(
        r.get("game.log.last_event"),
        Value::Text("Armistice entered (1)".into())
    );
    assert_eq!(r.get("game.log.armistice_left.since"), Value::NotAvailable);
    // Missions off: its marks are not available.
    assert_eq!(
        r.get("game.log.contract_accepted.since"),
        Value::NotAvailable
    );
    // A watch that is set reads 0, one that is not reads N/A.
    assert_eq!(r.get("game.log.watch3.count"), Value::Count(0));
    assert_eq!(r.get("game.log.watch3.active"), Value::Bool(false));
    assert_eq!(r.get("game.log.watch4.count"), Value::NotAvailable);
    assert_eq!(r.get("game.log.watch4.active"), Value::NotAvailable);
    // The same moment again: no batch.
    assert!(!r.step(&g, false, T0 + 3_600_000).0);

    for s in 3600..3603 {
        g.fold_line(&line(s, "Door 7 is open"));
    }
    let (_, fired) = r.step(&g, false, T0 + 3_605_000);
    assert_eq!(fired.len(), 1, "one pulse a poll: {fired:?}");
    assert_eq!(
        (fired[0].event.as_str(), fired[0].words.as_str()),
        ("watch3", "Game log watch 3")
    );
    assert_eq!(r.get("game.log.watch3"), Value::Pulse { count: 1 });
    assert_eq!(r.get("game.log.watch3.count"), Value::Count(3));
    assert_eq!(r.get("game.log.watch3.since"), Value::Number(3.0));
    assert_eq!(r.get("game.log.watch3.active"), Value::Bool(true));
    r.step(&g, false, T0 + 3_612_000);
    assert_eq!(r.get("game.log.watch3.active"), Value::Bool(false));
    // The game is gone: counts stay, the rest is not available.
    r.step(&g, true, T0 + 3_613_000);
    assert_eq!(r.get("game.log.watch3.count"), Value::Count(3));
    assert_eq!(r.get("game.log.watch3.since"), Value::NotAvailable);
    assert_eq!(r.get("game.log.place"), Value::NotAvailable);
}

#[test]
fn a_stale_stream_leaves_the_log_signals() {
    let mut r = Rig::new();
    let g = log(&[notice(0, "Entered Armistice Zone")]);
    r.step(&g, false, T0 + 1000);
    r.publisher
        .frames_stale(r.epoch, &crate::publish::FRAME_FAMILIES, 1);
    assert_eq!(
        r.get("game.log.armistice_entered.since"),
        Value::Number(1.0)
    );
    assert_eq!(r.get("game.armistice"), Value::NoData);
    r.publisher
        .publish(r.epoch, Source::Game, 2, crate::publish::log_off_batch());
    assert_eq!(r.get("game.log.armistice_entered.since"), Value::NoData);
}

#[test]
fn a_watch_matches_plain_text_with_stars() {
    let m = |p: &str, l: &str| watch::Matcher::new(p).matches(l.as_bytes());
    assert!(m("door", "the door opens"));
    assert!(m("*door*", "the door opens"));
    assert!(m("the*opens", "the door opens"));
    assert!(!m("opens*the", "the door opens"));
    assert!(!m("Door", "the door opens"));
    // Never the same text twice, and nothing in a pattern is special but the star.
    assert!(!m("aba*aba", "xababax"));
    assert!(m("a.c[1]*(x)", "a.c[1] then (x)"));
    assert!(!m("a.cd", "abcd"));
    // Only the first part of a line is looked at.
    let far = format!("{}door", "x".repeat(watch::LINE_LOOK));
    assert!(!m("door", &far));
}

#[test]
fn watches_keep_their_count_and_a_new_pattern_starts_over() {
    let mut g = GameLog::new(false);
    g.set_watches(&[watch(1, "door", 5), watch(8, "open", 5)]);
    g.fold_line(&line(1, "door open"));
    g.set_watches(&[watch(1, "door", 60), watch(8, "shut", 5)]);
    let w = g.log_now().watches;
    assert_eq!((w[0].unwrap().hits.count, w[0].unwrap().active_s), (1, 60));
    assert_eq!(w[7].unwrap().hits.count, 0);
    // A match is no change of the view the panels, the bridge and the LAN view get.
    let v = g.version();
    g.fold_line(&line(2, "a door nobody else reads"));
    assert_eq!(g.version(), v);
    assert_eq!(g.log_now().watches[0].unwrap().hits.count, 2);
    let view = serde_json::to_string(&g.view("game_log", true, 0)).unwrap();
    assert!(!view.contains("watch") && !view.contains("nobody"));
    g.reset();
    assert_eq!(g.log_now().watches[0].unwrap().hits.count, 0);
}

/// 100,000 lines with eight watches made to be slow: many parts, long lines that nearly match.
#[test]
fn a_storm_of_lines_stays_cheap() {
    let slow = "ab*".repeat(66);
    let defs: Vec<LogWatch> = (1..=8).map(|s| watch(s, &format!("{slow}zz"), 5)).collect();
    let mut with = GameLog::new(false);
    with.set_watches(&defs);
    let mut without = GameLog::new(false);
    let text = (0..100_000)
        .map(|i| line(i / 100, &format!("<Storm> {} {i}\n", "ab ".repeat(80))))
        .collect::<String>();
    let time = |g: &mut GameLog| {
        let t = std::time::Instant::now();
        g.feed_bytes(text.as_bytes());
        t.elapsed()
    };
    let (base, all) = (time(&mut without), time(&mut with));
    assert_eq!(with.log_now().watches[0].unwrap().hits.count, 0);
    // Debug build on a busy machine: 60 µs a line for all eight at most.
    assert!(
        all.saturating_sub(base) < std::time::Duration::from_secs(6),
        "{base:?} -> {all:?}"
    );
    eprintln!("100,000 lines: {base:?} without, {all:?} with eight watches");
}

#[test]
fn a_test_run_counts_and_shows_the_newest_lines() {
    let text = (0..8)
        .map(|i| line(i, &format!("door {i} open\r\n")) + &line(i, "other\n"))
        .collect::<String>();
    let s = watch::scan_bytes(text.as_bytes(), " door * open ").unwrap();
    assert!(s.found);
    assert_eq!((s.matched, s.lines.len()), (8, watch::SCAN_LINES));
    assert_eq!((s.first_ms, s.last_ms), (Some(T0), Some(T0 + 7000)));
    assert_eq!(s.lines[0].text, "door 7 open");
    // The last line has no end yet, and is long.
    let long = format!("door {} open", "x".repeat(3000));
    let s = watch::scan_bytes(long.as_bytes(), "door * open").unwrap();
    assert_eq!(s.matched, 0, "a line still being written is not read");
    assert!(watch::scan_bytes(&b""[..], "a*b").is_err());
    let none = watch::scan(Some(std::path::Path::new("/nonexistent/Game.log")), "door").unwrap();
    assert!(!none.found);
}

#[test]
fn injury_signals_say_which_parts_worst_first_and_na_once_the_game_is_gone() {
    let mut r = Rig::new();
    let mut g = GameLog::new(false);
    // Nothing yet: no text, none counted, worst `none`.
    r.step(&g, false, T0);
    assert_eq!(r.get("game.log.injuries"), Value::NotAvailable);
    assert_eq!(r.get("game.log.injuries.count"), Value::Count(0));
    assert!(matches!(r.get("game.log.injuries.worst"), Value::State(s) if s.key == "none"));
    g.fold_line(&notice(
        1,
        "Moderate Injury Detected - Right leg - Tier 2 Treatment Required ",
    ));
    g.fold_line(&notice(
        2,
        "Severe Injury Detected - Torso - Tier 1 Treatment Required ",
    ));
    assert!(r.step(&g, false, T0 + 3000).0);
    assert_eq!(
        r.get("game.log.injuries"),
        Value::Text("TORSO T1 · R LEG T2".into())
    );
    assert_eq!(r.get("game.log.injuries.count"), Value::Count(2));
    assert!(matches!(r.get("game.log.injuries.worst"), Value::State(s) if s.key == "severe"));
    // An injury is no mark: the last event is not about it.
    assert_eq!(r.get("game.log.last_event"), Value::NotAvailable);
    // The game is gone: N/A, nothing claims what happened since.
    r.step(&g, true, T0 + 4000);
    assert_eq!(r.get("game.log.injuries"), Value::NotAvailable);
    assert_eq!(r.get("game.log.injuries.count"), Value::NotAvailable);
    assert_eq!(r.get("game.log.injuries.worst"), Value::NotAvailable);
}
