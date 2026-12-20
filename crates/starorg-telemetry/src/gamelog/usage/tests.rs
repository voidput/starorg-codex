//! Long-term totals: synthetic lines only (TEST-NET addresses, fake shard ids and classes).

use super::*;
use crate::gamelog::GameLog;
use crate::gamelog::mock::iso;

const T0: i64 = 1_795_000_000_000;
const MIN: i64 = 60_000;
const LOG: &str = "Mon Nov 23 10:00:00 2026";

fn at(ms: i64, body: &str) -> String {
    format!("<{}> {body}", iso(ms))
}

/// The real log's first line has no time stamp; the next lines do.
fn start(ms: i64, when: &str) -> Vec<String> {
    vec![
        format!("Log started on {when}"),
        at(ms, "FileVersion: 9.9.0.1"),
    ]
}

fn join(ms: i64, shard: &str) -> String {
    at(
        ms,
        &format!(
            "[Notice] <Join PU> address[203.0.113.7] port[64090] shard[{shard}] locationId[-3] [Team_GameServices][Login]"
        ),
    )
}

fn menu(ms: i64) -> String {
    at(
        ms,
        "Loading screen for Frontend_Main : SC_Frontend closed after 4.0 seconds",
    )
}

fn system(ms: i64, sys: &str) -> String {
    at(
        ms,
        &format!("Loading screen for {sys} : SC_Default closed after 9.1 seconds"),
    )
}

/// An Arena Commander loading screen (sc-telemetry `gamelog.py` `loading`, `EA_<mode>`).
fn arena(ms: i64) -> String {
    at(
        ms,
        "Loading screen for EA_MockArena_MockMode : EA_MockMode closed after 3.2 seconds",
    )
}

/// sc-telemetry `missions.py` `match` (catalog: `<Join Match> address[..] port[..] party[..] type[..]`).
fn join_match(ms: i64) -> String {
    at(
        ms,
        "[Notice] <Join Match> address[192.0.2.9] port[64092] party[00000000-0000-0000-0000-00000000abcd] type[1] [Team_X]",
    )
}

fn dropped(ms: i64) -> String {
    at(
        ms,
        "[Notice] <Channel Disconnected> cause=30014 reason=\"Mock timeout\" frame=1 map=\"x\" gamerules=\"SC_Default\" remoteAddr=203.0.113.7:64090 localAddr=192.0.2.5:5000 connection={1,2} session=00000000-0000-0000-0000-00000000aaaa node_id=n nickname=\"TestPilot_Self\" playerGEID=1 uptime_secs=60.0",
    )
}

/// sc-telemetry `missions.py` `pilot_end` (`ClearDriver ... releasing control token for '<ent>'`).
fn release(ms: i64, ent: &str) -> String {
    at(
        ms,
        &format!(
            "[Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1] releasing control token for '{ent}' [1] [Team_CoreGameplayFeatures][Vehicle]"
        ),
    )
}

fn pieces(lines: &[String]) -> Vec<Piece> {
    let mut g = GameLog::new(false);
    for l in lines {
        g.fold_line(l);
    }
    g.drain_usage()
}

/// (menu seconds, arena seconds, matches, launches) of `p` counted from nothing.
fn totals(p: Vec<Piece>) -> Usage {
    let mut s = Store::new(None);
    s.apply(p, 0);
    s.usage()
}

#[test]
fn menu_runs_from_the_start_to_the_join_and_from_a_leave_to_the_next_join() {
    let mut l = start(T0, LOG);
    l.push(join(T0 + 2 * MIN, "pub_euw1b_0_001"));
    l.push(system(T0 + 3 * MIN, "Stanton"));
    l.push(menu(T0 + 30 * MIN));
    l.push(join(T0 + 35 * MIN, "pub_euw1b_0_002"));
    l.push(system(T0 + 50 * MIN, "Pyro"));
    let u = totals(pieces(&l));
    assert_eq!(u.launches, 1);
    assert_eq!(u.menu_s, (7 * 60) as f64);
    assert_eq!(u.arena_s, 0.0);
}

#[test]
fn arena_runs_from_its_loading_screen_to_the_next_leave_and_each_join_match_is_a_match() {
    let mut l = start(T0, LOG);
    l.push(join_match(T0 + MIN));
    l.push(arena(T0 + 2 * MIN));
    l.push(menu(T0 + 12 * MIN));
    l.push(arena(T0 + 13 * MIN));
    l.push(join_match(T0 + 20 * MIN));
    l.push(menu(T0 + 25 * MIN));
    let u = totals(pieces(&l));
    // Menu 0-1, 12-13; arena 1-12, 13-25.
    assert_eq!(u.menu_s, (2 * 60) as f64);
    assert_eq!(u.arena_s, (23 * 60) as f64);
    // The first Join Match, the loading screen from the menu, the second Join Match.
    assert_eq!(u.arena_matches, 3);
}

#[test]
fn a_drop_goes_back_to_the_menu_and_an_open_interval_ends_at_the_last_line() {
    let mut l = start(T0, LOG);
    l.push(join(T0 + MIN, "pub_euw1b_0_001"));
    l.push(dropped(T0 + 10 * MIN));
    l.push(at(T0 + 14 * MIN, "[Notice] something else"));
    let p = pieces(&l);
    let u = totals(p);
    assert_eq!(u.menu_s, (MIN / 1000 + 4 * 60) as f64);
}

#[test]
fn an_interval_over_a_day_is_dropped() {
    let mut l = start(T0, LOG);
    l.push(join(T0 + MIN, "pub_euw1b_0_001"));
    l.push(menu(T0 + 2 * MIN));
    l.push(join(T0 + 2 * MIN + 25 * 3600 * 1000, "pub_euw1b_0_001"));
    let u = totals(pieces(&l));
    assert_eq!(u.menu_s, 60.0);
}

#[test]
fn a_seat_release_is_a_flight_of_its_class_on_the_pilot_row() {
    let mut l = start(T0, LOG);
    l.push(release(T0 + MIN, "MOCK_Fighter_000000000001"));
    l.push(release(T0 + 2 * MIN, "MOCK_Fighter_000000000001"));
    let mut s = Store::new(None);
    s.frame(T0, seat_key(Some("MOCK_Fighter"), "pilot", Some("Pilot")));
    s.frame(
        T0 + 1000,
        seat_key(Some("MOCK_Fighter"), "pilot", Some("Pilot")),
    );
    s.apply(pieces(&l), 0);
    let u = s.usage();
    assert_eq!(u.ships.len(), 1);
    assert_eq!(u.ships[0].flights, 2);
    assert_eq!(u.ships[0].seat.as_deref(), Some("Pilot"));
    // A class never seated gets a pilot row of its own.
    let mut s = Store::new(None);
    s.apply(pieces(&l[..3]), 0);
    let u = s.usage();
    assert_eq!(
        (
            u.ships[0].class.as_str(),
            u.ships[0].role.as_str(),
            u.ships[0].flights
        ),
        ("MOCK_Fighter", "pilot", 1)
    );
}

#[test]
fn the_same_log_read_again_adds_nothing_and_an_open_interval_adds_only_what_is_new() {
    let mut l = start(T0, LOG);
    l.push(join_match(T0 + MIN));
    l.push(release(T0 + 2 * MIN, "MOCK_Fighter_000000000001"));
    l.push(at(T0 + 5 * MIN, "[Notice] still here"));
    let mut s = Store::new(None);
    s.apply(pieces(&l), 0);
    let a = s.usage();
    assert_eq!(
        (a.launches, a.arena_matches, a.menu_s, a.arena_s),
        (1, 1, 60.0, 240.0)
    );
    s.apply(pieces(&l), 0);
    assert_eq!(s.usage(), a);
    // The same reader polled again: the open arena interval grows by the new part only.
    let mut g = GameLog::new(false);
    let mut s = Store::new(None);
    for x in &l {
        g.fold_line(x);
    }
    s.apply(g.drain_usage(), 0);
    g.fold_line(&at(T0 + 7 * MIN, "[Notice] later"));
    s.apply(g.drain_usage(), 0);
    assert_eq!(s.usage().arena_s, 360.0);
}

#[test]
fn nothing_before_since_counts() {
    let mut l = start(T0, LOG);
    l.push(join(T0 + 10 * MIN, "pub_euw1b_0_001"));
    let mut s = Store::new(None);
    // The file starts five minutes into the menu time: only the rest counts, not the launch.
    s.apply(pieces(&l), T0 + 5 * MIN);
    let u = s.usage();
    assert_eq!((u.launches, u.menu_s), (0, 300.0));
    assert_eq!(u.since_ms, Some(T0 + 5 * MIN));
}

#[test]
fn seat_time_adds_only_gaps_over_zero_and_up_to_five_seconds() {
    let pilot = || seat_key(Some("MOCK_Fighter"), "pilot", Some("Pilot"));
    let mut s = Store::new(None);
    assert!(
        !s.frame(T0, pilot()),
        "the first frame only starts the clock"
    );
    assert!(s.frame(T0 + 500, pilot()));
    assert!(!s.frame(T0 + 500, pilot()), "no time passed");
    assert!(!s.frame(T0 + 6_000, pilot()), "a 5.5 s gap is a pause");
    assert!(s.frame(T0 + 11_000, pilot()), "exactly 5 s counts");
    // Off the seat breaks the chain.
    assert!(!s.frame(T0 + 12_000, None));
    assert!(!s.frame(T0 + 13_000, pilot()));
    // On foot, in the menu or without a class: no row.
    assert_eq!(seat_key(Some("MOCK_Fighter"), "onfoot", None), None);
    assert_eq!(seat_key(None, "pilot", None), None);
    let u = s.usage();
    assert_eq!(u.ships.len(), 1);
    assert_eq!(u.ships[0].seconds, 5.5);
    // Another seat of the same ship is a row of its own.
    let gun = || seat_key(Some("MOCK_Gunship"), "gunner", Some("Turret Top"));
    s.frame(T0 + 20_000, gun());
    s.frame(T0 + 21_000, gun());
    assert_eq!(s.usage().ships.len(), 2);
}

#[test]
fn the_row_cap_drops_the_least_used() {
    let mut s = Store::new(None);
    for i in 0..(MAX_SHIPS + 5) {
        let k = seat_key(Some(&format!("MOCK_Ship{i:03}")), "pilot", None);
        let t = T0 + (i as i64) * 100_000;
        s.frame(t, k.clone());
        // Later ships fly longer.
        s.frame(t + 1000 + i as i64, k);
    }
    let u = s.usage();
    assert_eq!(u.ships.len(), MAX_SHIPS);
    assert!(!u.ships.iter().any(|r| r.class == "MOCK_Ship000"));
    assert!(u.ships.iter().any(|r| r.class == "MOCK_Ship304"));
}

#[test]
fn the_file_round_trips_is_written_at_most_once_a_minute_and_a_clear_resets_since() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_path_buf();
    let mut s = Store::new(Some(d.clone()));
    let k = || seat_key(Some("MOCK_Hauler"), "crew", Some("Copilot"));
    s.frame(T0, k());
    s.frame(T0 + 2_000, k());
    s.tick(T0 + 2_000);
    assert!(d.join(FILE_NAME).exists());
    assert_eq!(s.revision, 1);
    s.frame(T0 + 4_000, k());
    s.tick(T0 + 4_000);
    assert_eq!(s.revision, 1, "within a minute of the last write");
    s.end_stream();
    assert_eq!(s.revision, 2, "the stream's end writes");
    let mut again = Store::new(Some(d.clone()));
    let u = again.usage();
    assert_eq!(u.ships[0].seconds, 4.0);
    assert_eq!(u.since_ms, Some(T0 + 2_000));
    let text = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(text.contains("\"format\":1"), "{text}");
    again.clear(T0 + 10 * MIN);
    let u = again.usage();
    assert!(u.ships.is_empty());
    assert_eq!(u.since_ms, Some(T0 + 10 * MIN));
    assert_eq!(
        Store::new(Some(d)).usage().since_ms,
        Some(T0 + 10 * MIN),
        "the Clear is written"
    );
}

#[test]
fn a_bad_file_is_set_aside_and_a_newer_one_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_path_buf();
    std::fs::write(d.join(FILE_NAME), b"not json").unwrap();
    let mut s = Store::new(Some(d.clone()));
    assert_eq!(s.usage(), Usage::default());
    assert!(s.error.as_deref().unwrap().contains(BAD_NAME));
    s.clear(T0);
    assert_eq!(std::fs::read(d.join(BAD_NAME)).unwrap(), b"not json");
    assert!(Store::new(Some(d.clone())).usage().since_ms.is_some());

    std::fs::write(d.join(FILE_NAME), br#"{"format":9,"launches":3}"#).unwrap();
    let mut s = Store::new(Some(d.clone()));
    assert_eq!(s.usage().launches, 3);
    s.clear(T0);
    assert_eq!(
        std::fs::read(d.join(FILE_NAME)).unwrap(),
        br#"{"format":9,"launches":3}"#
    );
}

#[test]
fn the_file_keeps_no_log_text_beyond_the_launch_mark_and_no_amount() {
    let mut l = start(T0, LOG);
    l.push(join(T0 + MIN, "pub_euw1b_0_001"));
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::new(Some(dir.path().to_path_buf()));
    s.apply(pieces(&l), 0);
    s.flush();
    let text = std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
    assert!(!text.contains("pub_euw1b"), "no shard id: {text}");
    assert!(
        !text.contains("auec") && !text.contains("balance"),
        "{text}"
    );
}

#[test]
fn a_shard_id_line_inside_a_match_keeps_the_arena_interval() {
    let mut l = start(T0, LOG);
    l.push(join(T0, "pub_euw1b_0_001"));
    l.push(arena(T0 + MIN));
    // A match server logs a shard id of its own (a change, as a shard was known): not a join
    // of the PU.
    l.push(at(
        T0 + 5 * MIN,
        "[Notice] <Update Shard Id> New Shard Id: ea_mock_0_001. Old Shard Id [Team_X]",
    ));
    l.push(menu(T0 + 11 * MIN));
    let u = totals(pieces(&l));
    assert_eq!(u.arena_s, (10 * 60) as f64);
}

#[test]
fn a_match_before_since_does_not_count() {
    let mut l = start(T0, LOG);
    l.push(join_match(T0 + MIN));
    l.push(join_match(T0 + 8 * MIN));
    let mut s = Store::new(None);
    s.apply(pieces(&l), T0 + 5 * MIN);
    assert_eq!(s.usage().arena_matches, 1);
}
