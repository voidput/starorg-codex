//! The farm on synthetic runs (fake names and keys only): the session chain, its earnings,
//! the rows, quiet mode and the ready tracker. Vectors after OXE `sc-missions` and
//! sc-telemetry `_earnings`.

use super::super::MissionLimitBasis;
use super::super::cooldowns::CooldownBasis;
use super::*;

const BASE: i64 = 1_767_261_600_000; // 2026-01-01T10:00:00Z
const MIN: i64 = 60_000;

/// A run of `contract` accepted at `acc_m` and ended at `end_m` minutes after BASE.
fn run(key: &str, contract: &str, acc_m: i64, end_m: i64, result: MissionResult) -> MissionRun {
    MissionRun {
        key: key.into(),
        contract: Some(contract.into()),
        title: Some(format!("{contract} title")),
        mission_type: None,
        accepted_ms: Some(BASE + acc_m * MIN),
        ended_ms: Some(BASE + end_m * MIN),
        dur_s: Some(((end_m - acc_m) * 60) as f64),
        result,
        shared: false,
    }
}

fn done(key: &str, contract: &str, acc_m: i64, end_m: i64) -> MissionRun {
    run(key, contract, acc_m, end_m, MissionResult::Complete)
}

fn open(contract: &str, acc_m: i64) -> ActiveMission {
    ActiveMission {
        key: format!("open{contract}"),
        title: format!("{contract} title"),
        contract: Some(contract.into()),
        mission_type: None,
        giver: None,
        accepted_ms: Some(BASE + acc_m * MIN),
        shared: false,
        blueprint: false,
        objective: None,
        objectives_done: None,
        objectives_total: None,
        steps: Vec::new(),
        expires_ms: None,
        expires_basis: MissionLimitBasis::None,
        tracked: Some(false),
        details: None,
        rewards: None,
        map: None,
    }
}

fn cooling(contract: &str, end_m: i64, earliest_m: i64, latest_m: Option<i64>) -> MissionCooldown {
    MissionCooldown {
        key: format!("cool{contract}"),
        contract: contract.into(),
        title: format!("{contract} title"),
        last_end_ms: BASE + end_m * MIN,
        result: MissionResult::Complete,
        earliest_ms: Some(BASE + earliest_m * MIN),
        latest_ms: latest_m.map(|l| BASE + l * MIN),
        basis: CooldownBasis::Gamedata,
    }
}

fn pay(pairs: &[(&str, i64)]) -> BTreeMap<String, i64> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

fn at(m: i64) -> i64 {
    BASE + m * MIN
}

fn f(
    runs: &[MissionRun],
    active: &[ActiveMission],
    cool: &[MissionCooldown],
    p: &BTreeMap<String, i64>,
    now_m: i64,
) -> MissionFarm {
    farm(runs, active, cool, p, MissionPlace::Pu, 1, at(now_m))
}

#[test]
fn the_chain_holds_at_a_30_minute_gap_and_stops_at_31() {
    // Newest run ended at 100; the one before ended 30 min before its accept.
    let held = [done("a", "X", 0, 10), done("b", "X", 40, 100)];
    let s = f(&held, &[], &[], &pay(&[]), 100).session.unwrap();
    assert_eq!((s.runs, s.start_ms), (2, at(0)));
    let broken = [done("a", "X", 0, 9), done("b", "X", 40, 100)];
    let s = f(&broken, &[], &[], &pay(&[]), 100).session.unwrap();
    assert_eq!((s.runs, s.start_ms), (1, at(40)));
    // The newest gap is to now: 30 min holds, 31 min is no session at all.
    assert!(f(&held, &[], &[], &pay(&[]), 130).session.is_some());
    assert!(f(&held, &[], &[], &pay(&[]), 131).session.is_none());
}

#[test]
fn an_open_contract_keeps_the_newest_gap_open() {
    let runs = [done("a", "X", 0, 10)];
    assert!(f(&runs, &[], &[], &pay(&[]), 200).session.is_none());
    let s = f(&runs, &[open("Y", 190)], &[], &pay(&[]), 200)
        .session
        .unwrap();
    assert_eq!(s.runs, 1);
    // Someone else's open contract does not.
    let mut theirs = open("Y", 190);
    theirs.shared = true;
    assert!(f(&runs, &[theirs], &[], &pay(&[]), 200).session.is_none());
}

#[test]
fn a_run_with_no_accept_time_chains_from_its_end() {
    let mut b = done("b", "X", 20, 30);
    b.accepted_ms = None;
    // a ended at 10; b has no accept, so the gap is to b's end (20 min): held.
    let s = f(&[done("a", "X", 0, 10), b], &[], &[], &pay(&[]), 30)
        .session
        .unwrap();
    assert_eq!((s.runs, s.start_ms), (2, at(0)));
}

#[test]
fn the_rate_shows_from_15_minutes_of_session() {
    let p = pay(&[("a", 10_000), ("b", 10_000)]);
    // Start 0, newest end 14: no rate.
    let s = f(
        &[done("a", "X", 0, 5), done("b", "X", 6, 14)],
        &[],
        &[],
        &p,
        14,
    )
    .session
    .unwrap();
    assert_eq!((s.earned, s.rate_h), (Some(20_000), None));
    // Newest end 15: 20 000 in a quarter hour.
    let s = f(
        &[done("a", "X", 0, 5), done("b", "X", 6, 15)],
        &[],
        &[],
        &p,
        15,
    )
    .session
    .unwrap();
    assert_eq!(s.rate_h, Some(80_000));
    assert!(!s.partial && !s.estimated);
}

#[test]
fn estimated_and_partial_values() {
    // X: two measured payouts (median 11 000), the third run is unmeasured -> estimated.
    let runs = [
        done("a", "X", 0, 5),
        done("b", "X", 6, 10),
        done("c", "X", 11, 15),
        done("d", "Y", 16, 20),
    ];
    let p = pay(&[("a", 10_000), ("b", 12_000)]);
    let s = f(&runs, &[], &[], &p, 20).session.unwrap();
    // Y has no payout at all: partial; X's third is estimated at the median.
    assert_eq!(s.earned, Some(10_000 + 12_000 + 11_000));
    assert!(s.estimated && s.partial);
    // Nothing known: no earnings, no rate.
    let s = f(&runs, &[], &[], &pay(&[]), 20).session.unwrap();
    assert_eq!((s.earned, s.rate_h), (None, None));
    assert!(s.partial && !s.estimated);
}

#[test]
fn shared_and_failed_runs_do_not_count() {
    let mut shared = done("s", "X", 0, 5);
    shared.shared = true;
    let failed = run("f", "X", 6, 9, MissionResult::Fail);
    let runs = [shared, failed, done("a", "X", 10, 15)];
    let farm = f(
        &runs,
        &[],
        &[cooling("X", 15, 25, Some(30))],
        &pay(&[("s", 99_000)]),
        16,
    );
    let s = farm.session.unwrap();
    // The failed run is in the chain (value 0), the shared one is not.
    assert_eq!((s.runs, s.start_ms, s.earned), (2, at(6), None));
    // One own completed run: no farm row yet.
    assert!(farm.rows.is_empty());
}

#[test]
fn a_row_needs_two_completes_and_a_running_or_cooling_state() {
    let runs = [done("a", "X", 0, 5), done("b", "X", 6, 10)];
    let p = pay(&[("a", 10_000), ("b", 14_000)]);
    // Neither open nor on cooldown: no row.
    assert!(f(&runs, &[], &[], &p, 11).rows.is_empty());
    // Running again.
    let rows = f(&runs, &[open("X", 11)], &[], &p, 12).rows;
    let [r] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!((r.runs, r.running_since_ms), (2, Some(at(11))));
    assert_eq!((r.typical_auec, r.typical_samples), (Some(12_000), 2));
    assert_eq!((r.last_end_ms, r.earliest_ms), (None, None));
    assert_eq!(r.key, "openX");
    // Cooling.
    let rows = f(&runs, &[], &[cooling("X", 10, 22, Some(28))], &p, 12).rows;
    let [r] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(r.running_since_ms, None);
    assert_eq!(
        (r.last_end_ms, r.earliest_ms, r.latest_ms),
        (Some(at(10)), Some(at(22)), Some(at(28)))
    );
    assert_eq!(
        r.last_runs,
        vec![
            FarmRun {
                ended_ms: at(10),
                dur_s: Some(240.0),
                auec: Some(14_000)
            },
            FarmRun {
                ended_ms: at(5),
                dur_s: Some(300.0),
                auec: Some(10_000)
            },
        ]
    );
}

#[test]
fn rows_are_capped_at_four_most_runs_first_then_title_and_list_five_runs() {
    let mut runs = Vec::new();
    let mut active = Vec::new();
    // Contracts B..F with 2 runs each, A with 6: A first, then B, C, D by title.
    for (n, c) in ["F", "E", "D", "C", "B"].iter().enumerate() {
        let t = n as i64 * 10;
        runs.push(done(&format!("{c}1"), c, t, t + 2));
        runs.push(done(&format!("{c}2"), c, t + 3, t + 5));
        active.push(open(c, 60));
    }
    for i in 0..6 {
        runs.push(done(&format!("A{i}"), "A", 50 + i, 50 + i));
    }
    active.push(open("A", 60));
    let rows = f(&runs, &active, &[], &pay(&[]), 61).rows;
    let names: Vec<&str> = rows.iter().map(|r| r.contract.as_str()).collect();
    assert_eq!(names, ["A", "B", "C", "D"]);
    assert_eq!(rows[0].runs, 6);
    assert_eq!(rows[0].last_runs.len(), LAST_RUNS);
    assert_eq!(rows[0].last_runs[0].ended_ms, at(55), "newest first");
}

#[test]
fn without_a_session_the_last_three_hours_count() {
    // Two runs 2 h ago, idle since: no session, but they are within the 3 h window.
    let runs = [done("a", "X", 0, 5), done("b", "X", 6, 10)];
    let cool = [cooling("X", 10, 130, None)];
    let farm = f(&runs, &[], &cool, &pay(&[]), 130);
    assert!(farm.session.is_none());
    assert_eq!(farm.rows.len(), 1);
    // 3 h after the first: it falls out of the window.
    assert!(f(&runs, &[], &cool, &pay(&[]), 186).rows.is_empty());
}

#[test]
fn quiet_off_the_pu_or_with_nothing_touched_this_visit() {
    let runs = [done("a", "X", 0, 5)];
    let q = |place, touched, active: &[ActiveMission]| {
        farm(&runs, active, &[], &pay(&[]), place, touched, at(6)).quiet
    };
    assert!(q(MissionPlace::Menu, 3, &[]));
    assert!(q(MissionPlace::Arena, 3, &[]));
    assert!(q(MissionPlace::Pu, 0, &[]));
    assert!(!q(MissionPlace::Pu, 0, &[open("Y", 5)]));
    assert!(!q(MissionPlace::Pu, 1, &[]));
}

fn cooling_farm(earliest_m: i64, latest_m: Option<i64>, end_m: i64) -> MissionFarm {
    let runs = [
        done("a", "X", end_m - 10, end_m - 6),
        done("b", "X", end_m - 5, end_m),
    ];
    f(
        &runs,
        &[],
        &[cooling("X", end_m, earliest_m, latest_m)],
        &pay(&[]),
        end_m,
    )
}

#[test]
fn the_ready_tracker_reports_each_certain_stage_once() {
    let mut t = ReadyTracker::default();
    let farm = cooling_farm(20, Some(30), 10);
    // First check: stored only, even though it is already up at 40.
    assert!(t.check(&farm, at(40)).is_empty(), "first check silent");
    assert!(t.check(&farm, at(41)).is_empty(), "same pair");

    let mut t = ReadyTracker::default();
    assert!(t.check(&farm, at(11)).is_empty());
    // Maybe with a latest time: never reported.
    assert!(t.check(&farm, at(20)).is_empty());
    assert!(t.check(&farm, at(25)).is_empty());
    let r = t.check(&farm, at(30));
    assert_eq!(
        r,
        vec![ReadyReport {
            contract: "X".into(),
            stage: ReadyStage::Up
        }]
    );
    assert!(t.check(&farm, at(31)).is_empty(), "once");
    // A new last end (another run) reports again when it comes up.
    let later = cooling_farm(70, Some(80), 60);
    assert!(t.check(&later, at(61)).is_empty());
    assert_eq!(t.check(&later, at(80)).len(), 1);
}

#[test]
fn maybe_without_a_latest_time_is_certain_enough() {
    let mut t = ReadyTracker::default();
    let farm = cooling_farm(20, None, 10);
    assert!(t.check(&farm, at(11)).is_empty());
    let r = t.check(&farm, at(20));
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].stage, ReadyStage::Maybe);
}

#[test]
fn quiet_never_reports_and_a_reset_seeds_again() {
    let mut t = ReadyTracker::default();
    let mut farm = cooling_farm(20, Some(30), 10);
    assert!(t.check(&farm, at(11)).is_empty());
    farm.quiet = true;
    assert!(t.check(&farm, at(30)).is_empty(), "quiet");
    farm.quiet = false;
    assert_eq!(t.check(&farm, at(31)).len(), 1, "after quiet ends");
    t.reset();
    let later = cooling_farm(70, Some(80), 60);
    assert!(t.check(&later, at(90)).is_empty(), "seeds after a reset");
}

#[test]
fn a_running_row_has_no_stage_and_reports_nothing() {
    let runs = [done("a", "X", 0, 5), done("b", "X", 6, 10)];
    let farm = f(&runs, &[open("X", 11)], &[], &pay(&[]), 12);
    let mut t = ReadyTracker::default();
    assert!(t.check(&farm, at(12)).is_empty());
    assert!(t.check(&farm, at(500)).is_empty());
}

#[test]
fn rows_that_show_up_while_settling_or_with_new_timers_are_only_stored() {
    let mut t = ReadyTracker::default();
    let empty = f(&[], &[], &[], &pay(&[]), 0);
    assert!(!empty.quiet);
    assert!(t.settle(0, 0, false));
    assert!(t.check(&empty, at(1)).is_empty(), "seeded with no rows");
    // A long log (or a backup) is still read: no check, and the next one only stores.
    assert!(!t.settle(0, 0, true));
    let long_ago = cooling_farm(20, Some(30), 10);
    assert!(t.settle(0, 0, false));
    assert!(
        t.check(&long_ago, at(90)).is_empty(),
        "cooldown ended long ago"
    );
    // New timers move the row's times: stored, not reported.
    let retimed = cooling_farm(15, Some(25), 10);
    assert!(t.settle(0, 1, false));
    assert!(t.check(&retimed, at(91)).is_empty(), "new timers");
    // A new Game.log as well.
    let next = cooling_farm(70, Some(80), 60);
    assert!(t.settle(1, 1, false));
    assert!(t.check(&next, at(92)).is_empty(), "new log");
    // Settled and unchanged: a cooldown that comes up now is reported.
    let fresh = cooling_farm(100, Some(110), 95);
    assert!(t.settle(1, 1, false));
    assert!(t.check(&fresh, at(96)).is_empty());
    assert_eq!(t.check(&fresh, at(110)).len(), 1);
}

#[test]
fn a_failed_run_earns_nothing_not_the_median() {
    let runs = [
        done("a", "X", 0, 5),
        done("b", "X", 6, 10),
        run("c", "X", 11, 15, MissionResult::Fail),
    ];
    let p = pay(&[("a", 10_000), ("b", 12_000)]);
    let s = f(&runs, &[], &[], &p, 15).session.unwrap();
    assert_eq!((s.runs, s.earned), (3, Some(22_000)));
    assert!(!s.estimated && !s.partial);
}

#[test]
fn someone_elses_open_contract_is_not_your_running_row() {
    let runs = [done("a", "X", 0, 5), done("b", "X", 6, 10)];
    let mut theirs = open("X", 11);
    theirs.shared = true;
    let rows = f(
        &runs,
        &[theirs],
        &[cooling("X", 10, 22, Some(28))],
        &pay(&[]),
        12,
    )
    .rows;
    let [r] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!((r.key.as_str(), r.running_since_ms), ("coolX", None));
    assert_eq!(r.last_end_ms, Some(at(10)));
}
