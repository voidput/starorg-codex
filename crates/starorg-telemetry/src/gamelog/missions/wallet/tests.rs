//! Wallet changes and payouts (sc-telemetry `tests/test_missions.py`, the payout and wallet
//! cases of step M7). Synthetic lines and amounts only: fake mission ids, fake handles.

use super::super::{MissionsState, SharedMissions, key_of};
use super::*;
use crate::gamelog::GameLog;

const M1: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const M2: &str = "22222222-aaaa-4bbb-8ccc-000000000002";
/// 2026-01-01T10:00:00Z, Unix ms.
const BASE: i64 = 1_767_261_600_000;
/// A synthetic balance whose digits no change, sum or time below contains.
const SECRET: i64 = 7_919_393;

fn ts(sec: i64) -> String {
    let (m, s) = (sec / 60, sec % 60);
    let (h, m) = (m / 60, m % 60);
    format!("<2026-01-01T{:02}:{m:02}:{s:02}.000Z> ", 10 + h)
}

fn at(sec: i64) -> i64 {
    BASE + sec * 1000
}

fn accept(sec: i64, mid: &str) -> Vec<String> {
    vec![
        format!(
            "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  Test Bounty: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [] [Team_X][Missions]",
            ts(sec)
        ),
        format!(
            "{}[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Test_Generator], contract [Test_Bounty_Easy_0], contractDefinitionId[x], objectiveId [y]",
            ts(sec)
        ),
    ]
}

fn shared_accept(sec: i64, mid: &str) -> Vec<String> {
    let mut v = vec![format!(
        "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Shared:  Test Bounty: \" [3] to queue. New queue size: 1, MissionId: [], ObjectiveId: [] [Team_X][Missions]",
        ts(sec)
    )];
    v.extend(accept(sec, mid));
    v
}

fn end(sec: i64, mid: &str, ct: &str) -> Vec<String> {
    vec![format!(
        "{}[Notice] <EndMission> Ending mission for player. MissionId[{mid}] Player[TestPilot_1] PlayerId[1] CompletionType[{ct}] Reason[Mission Ended] [Team_X]",
        ts(sec)
    )]
}

fn join(sec: i64) -> Vec<String> {
    vec![format!(
        "{}[Notice] <Join PU> address[192.0.2.7] port[64000] shard[pub_euw1b_1_010] locationId[-1] [Team_X]",
        ts(sec)
    )]
}

fn menu(sec: i64) -> Vec<String> {
    vec![format!(
        "{}Loading screen for Frontend_Main : SC_Frontend closed after 2.0 seconds",
        ts(sec)
    )]
}

fn log_started(sec: i64) -> Vec<String> {
    vec![format!(
        "{}Log started on Thu Jan  1 10:00:00 2026",
        ts(sec)
    )]
}

/// A Game.log reader with the missions fold as its hook, fed `lines`.
fn fold(lines: &[Vec<String>]) -> (GameLog, SharedMissions) {
    let shared = SharedMissions::default();
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(shared.clone()));
    for l in lines.concat() {
        log.fold_line(&l);
    }
    (log, shared)
}

fn more(log: &mut GameLog, lines: &[Vec<String>]) {
    for l in lines.concat() {
        log.fold_line(&l);
    }
}

#[test]
fn a_rise_after_a_completed_run_is_its_payout_once() {
    let (_log, m) = fold(&[join(0), accept(10, M1), end(70, M1, "Complete")]);
    assert_eq!(m.on_balance(1000, at(60)), None, "first sample: a baseline");
    assert_eq!(m.on_balance(26_000, at(81)), Some(25_000));
    assert_eq!(m.on_balance(27_500, at(90)), None, "each run credited once");
    let v = m.view(at(95));
    assert_eq!(v.wallet.payouts.get(&key_of(M1)), Some(&25_000));
    assert_eq!(v.wallet.mission_income, Some(25_000));
    assert_eq!(v.wallet.income, Some(26_500));
    assert_eq!(v.wallet.net, Some(26_500));
}

#[test]
fn the_jump_goes_to_the_latest_run_not_an_older_unpaid_one() {
    let (_log, m) = fold(&[
        accept(10, M1),
        end(70, M1, "Complete"),
        accept(80, M2),
        end(120, M2, "Complete"),
    ]);
    m.on_balance(1000, at(110));
    // M1 ended 55 s before: in the window too, but M2 is the latest.
    assert_eq!(m.on_balance(4000, at(125)), Some(3000));
    let v = m.view(at(126));
    assert_eq!(v.wallet.payouts.get(&key_of(M2)), Some(&3000));
    assert_eq!(v.wallet.payouts.get(&key_of(M1)), None);
    // M2 is paid: the next rise is not handed down to M1.
    assert_eq!(m.on_balance(9000, at(130)), None);
    assert_eq!(m.view(at(131)).wallet.payouts.get(&key_of(M1)), None);
}

#[test]
fn a_payout_survives_a_pause_in_samples_and_zero_is_ignored() {
    let (_log, m) = fold(&[accept(10, M1), end(400, M1, "Complete")]);
    m.on_balance(1000, at(20));
    assert_eq!(
        m.on_balance(0, at(300)),
        None,
        "an unset field, not 'lost everything'"
    );
    assert_eq!(m.on_balance(-5, at(301)), None);
    // 390 s without a sample: the next one still carries the whole change.
    assert_eq!(m.on_balance(6000, at(410)), Some(5000));
    let w = m.view(at(411)).wallet;
    assert_eq!(
        (w.income, w.spent, w.net),
        (Some(5000), Some(0), Some(5000))
    );
}

#[test]
fn no_payout_for_a_shared_failed_or_out_of_window_run() {
    let (_log, m) = fold(&[
        shared_accept(10, M1),
        end(70, M1, "Complete"),
        accept(80, M2),
        end(100, M2, "Fail"),
    ]);
    m.on_balance(1000, at(90));
    assert_eq!(
        m.on_balance(2000, at(105)),
        None,
        "shared and failed runs are never paid"
    );
    let (_log, m) = fold(&[accept(10, M1), end(70, M1, "Complete")]);
    m.on_balance(1000, at(63));
    assert_eq!(
        m.on_balance(1500, at(64)),
        None,
        "6 s before the end: outside the window"
    );
    assert_eq!(m.on_balance(2500, at(191)), None, "121 s after: outside");
    assert!(m.view(at(192)).wallet.payouts.is_empty());
}

#[test]
fn a_rise_read_before_the_end_line_is_credited_when_it_comes() {
    let (mut log, m) = fold(&[accept(10, M1)]);
    m.on_balance(1000, at(60));
    // The rise comes 1 s after the end; the end line is read half a second later.
    assert_eq!(m.on_balance(4000, at(71)), None);
    more(&mut log, &[end(70, M1, "Complete")]);
    let v = m.view(at(72));
    assert_eq!(v.wallet.payouts.get(&key_of(M1)), Some(&3000));
    assert_eq!(v.wallet.mission_income, Some(3000));
    // A rise waits only so long, and only for a run whose window holds it.
    let (mut log, m) = fold(&[accept(10, M2)]);
    m.on_balance(1000, at(20));
    m.on_balance(4000, at(30));
    m.on_balance(4000, at(31 + PENDING_MS / 1000));
    more(&mut log, &[end(29, M2, "Complete")]);
    assert!(m.view(at(100)).wallet.payouts.is_empty());
}

#[test]
fn sums_and_series_per_session_with_bursts_as_one_step() {
    let (mut log, m) = fold(&[
        log_started(0),
        join(5),
        accept(10, M1),
        end(70, M1, "Complete"),
    ]);
    m.on_balance(1000, at(60));
    m.on_balance(4000, at(72)); // payout of M1
    m.on_balance(3500, at(80));
    m.on_balance(3400, at(81)); // a burst with the spend before it
    let w = m.view(at(100)).wallet;
    assert_eq!(
        w.series,
        vec![[at(60), 0], [at(72), 3000], [at(80), 2400], [at(100), 2400]]
    );
    assert_eq!(
        (w.net, w.income, w.spent, w.partial),
        (Some(2400), Some(3000), Some(600), false)
    );
    assert_eq!(w.mission_income, Some(3000));
    // Samples stopped a while ago: the series ends at the last change.
    let w = m.view(at(81) + SAMPLE_FRESH_MS + 1).wallet;
    assert_eq!(w.series.last(), Some(&[at(80), 2400]));
    // A new server connection: sums start again, sampled from its first sample on, and the
    // last sample is still the baseline.
    more(&mut log, &[menu(90), join(100)]);
    let w = m.view(at(101)).wallet;
    assert_eq!((w.net, w.partial, w.mission_income), (None, true, None));
    assert!(w.series.is_empty());
    m.on_balance(3400, at(102));
    assert_eq!(m.view(at(103)).wallet.net, Some(0));
    m.on_balance(3900, at(110));
    let w = m.view(at(111)).wallet;
    assert_eq!((w.net, w.partial), (Some(500), false));
}

#[test]
fn sums_are_partial_when_the_first_sample_came_late() {
    let (_log, m) = fold(&[log_started(0), join(5)]);
    m.on_balance(1000, at(5) + PARTIAL_LATE_MS + 1000);
    let w = m.view(at(400)).wallet;
    assert_eq!((w.net, w.partial), (Some(0), true));
}

#[test]
fn a_clear_drops_the_payouts_of_the_runs_it_drops() {
    let (_log, m) = fold(&[accept(10, M1), end(70, M1, "Complete")]);
    m.on_balance(1000, at(60));
    m.on_balance(2000, at(75));
    assert_eq!(m.view(at(76)).wallet.payouts.len(), 1);
    m.set_cleared(at(80));
    let w = m.view(at(81)).wallet;
    assert!(w.payouts.is_empty() && w.mission_income.is_none());
    assert_eq!(w.income, Some(1000), "the session's sums are not history");
}

#[test]
fn downsample_keeps_the_ends_and_the_extremes() {
    let pts: Vec<[i64; 2]> = (0..1000).map(|i| [i, (i * 37) % 101]).collect();
    let out = downsample(&pts, SERIES_POINTS);
    assert!(out.len() <= SERIES_POINTS);
    assert_eq!((out[0], out[out.len() - 1]), (pts[0], pts[999]));
    assert_eq!(out.iter().map(|p| p[1]).max(), Some(100));
    assert_eq!(out.iter().map(|p| p[1]).min(), Some(0));
    assert!(out.windows(2).all(|w| w[0][0] < w[1][0]));
    let short = vec![[1, 2], [3, 4]];
    assert_eq!(downsample(&short, SERIES_POINTS), short);
}

#[test]
fn the_raw_series_is_capped_and_keeps_its_first_point() {
    let mut w = Wallet::default();
    w.sample(1000, 0);
    for i in 1..=(SERIES_RAW_CAP as i64 + 50) {
        w.sample(1000 + i, i * 10_000);
    }
    let v = w.view(None, None);
    assert_eq!(v.series[0], [0, 0]);
    assert!(w.series.len() <= SERIES_RAW_CAP + 1);
    assert!(v.series.len() <= SERIES_POINTS);
}

#[test]
fn balance_of_reads_the_proto_string_and_numbers() {
    let f = |v: serde_json::Value| serde_json::json!({"actor": {"state": {"uec_balance": v}}});
    assert_eq!(balance_of(&f(serde_json::json!("1500"))), Some(1500));
    assert_eq!(balance_of(&f(serde_json::json!(1500))), Some(1500));
    assert_eq!(balance_of(&f(serde_json::json!("x"))), None);
    assert_eq!(balance_of(&serde_json::json!({"actor": {}})), None);
}

#[test]
fn no_balance_in_any_serialized_view_or_debug_dump() {
    let (_log, m) = fold(&[
        log_started(0),
        join(5),
        accept(10, M1),
        end(70, M1, "Complete"),
    ]);
    m.on_balance(SECRET, at(60));
    m.on_balance(SECRET + 2500, at(75));
    m.on_balance(SECRET + 2000, at(90));
    let v = m.view(at(95));
    assert_eq!(v.wallet.payouts.get(&key_of(M1)), Some(&2500));
    let json = serde_json::to_string(&v).unwrap();
    let secret = SECRET.to_string();
    for s in [
        secret.as_str(),
        &(SECRET + 2500).to_string(),
        &(SECRET + 2000).to_string(),
    ] {
        assert!(!json.contains(s), "{s} in {json}");
    }
    assert!(!json.contains("balance"));
    let dump = format!("{:?}", m.0.lock().unwrap());
    assert!(!dump.contains(&secret), "{dump}");
    let mut st = MissionsState::default();
    st.on_balance(SECRET, at(1));
    assert!(!format!("{st:?}").contains(&secret));
    // Nothing for the run history file either: a run row has no amount.
    let runs = m.drain_finished();
    let rows = serde_json::to_string(&runs).unwrap();
    assert!(!rows.contains("2500") && !rows.contains(&secret));
}

#[test]
fn absurd_balances_saturate_instead_of_overflowing() {
    let mut w = Wallet::default();
    assert_eq!(w.sample(1, BASE), None);
    assert_eq!(w.sample(i64::MAX, BASE + 10_000), Some(i64::MAX - 1));
    assert_eq!(w.sample(1, BASE + 20_000), Some(-(i64::MAX - 1)));
    assert_eq!(w.sample(i64::MAX, BASE + 30_000), Some(i64::MAX - 1));
    let v = w.view(Some(BASE), None);
    assert_eq!(v.income, Some(i64::MAX), "saturated, not wrapped");
    assert_eq!(v.spent, Some(i64::MAX - 1));
    assert_eq!(v.net, Some(1));
}
