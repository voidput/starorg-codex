//! Cooldown timers on synthetic runs and contracts (fake names and keys only). Ported from
//! sc-telemetry's tests/test_missions.py (9d74f91): shared has no cooldown, observed needs
//! samples, game data cooldowns, layer merge.

use super::*;
use starorg_core::model::Wait;

const BASE: i64 = 1_767_261_600_000; // 2026-01-01T10:00:00Z
const MIN: i64 = 60_000;

fn run(key: &str, contract: &str, acc_s: i64, end_s: i64, result: MissionResult) -> MissionRun {
    MissionRun {
        key: key.into(),
        contract: Some(contract.into()),
        title: Some(format!("{contract} title")),
        mission_type: None,
        accepted_ms: Some(BASE + acc_s * 1000),
        ended_ms: Some(BASE + end_s * 1000),
        dur_s: Some((end_s - acc_s) as f64),
        result,
        shared: false,
    }
}

fn active(contract: &str) -> ActiveMission {
    ActiveMission {
        key: "aaaaaaaaaaaa".into(),
        title: "Open".into(),
        contract: Some(contract.into()),
        mission_type: None,
        giver: None,
        accepted_ms: Some(BASE),
        shared: false,
        blueprint: false,
        objective: None,
        objectives_done: None,
        objectives_total: None,
        steps: Vec::new(),
        expires_ms: None,
        expires_basis: super::super::MissionLimitBasis::None,
        tracked: Some(false),
        details: None,
        rewards: None,
        map: None,
    }
}

fn ov(e: f64, l: Option<f64>) -> Override {
    Override {
        earliest_min: e,
        latest_min: l,
    }
}

fn table_of(user: &[(&str, Override)]) -> CooldownTable {
    let u: Overrides = user.iter().map(|(k, o)| ((*k).to_owned(), *o)).collect();
    CooldownTable::build(&Overrides::new(), &BTreeMap::new(), &u)
}

fn contract(name: &str, cd: Option<(f64, f64)>, rs: Option<(f64, f64)>, once: bool) -> Contract {
    let w = |(minutes, variation)| Wait { minutes, variation };
    Contract {
        debug_name: name.into(),
        cooldown: cd.map(w),
        respawn: rs.map(w),
        once_only: once,
        ..Contract::default()
    }
}

#[test]
fn shared_contract_has_no_cooldown() {
    let t = table_of(&[("Test_Bounty_Easy", ov(10.0, Some(15.0)))]);
    let mut shared = run("k1", "Test_Bounty_Easy", 5, 60, MissionResult::Complete);
    shared.shared = true;
    let own = run("k2", "Test_Bounty_Easy", 100, 160, MissionResult::Complete);
    let v = view(&[own, shared.clone()], &[], &t, BASE + 170_000);
    let [c] = v.items.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(c.last_end_ms, BASE + 160_000);
    assert_eq!(c.earliest_ms, Some(BASE + 160_000 + 10 * MIN));
    assert_eq!(c.latest_ms, Some(BASE + 160_000 + 15 * MIN));
    assert_eq!((c.basis, c.key.as_str()), (CooldownBasis::Config, "k2"));
    // Only the shared run: no row at all.
    assert!(view(&[shared], &[], &t, BASE + 70_000).items.is_empty());
}

#[test]
fn observed_cooldown_needs_samples() {
    // Ends at +60 s, accepted again 300 s later, four times: three gaps.
    let runs: Vec<MissionRun> = (0..4)
        .map(|n| {
            let k = format!("k{n}");
            run(
                &k,
                "Test_Bounty_Easy",
                n * 360,
                n * 360 + 60,
                MissionResult::Complete,
            )
        })
        .collect();
    let none = CooldownTable::default();
    let v = view(&runs, &[], &none, BASE + (3 * 360 + 70) * 1000);
    let [c] = v.items.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(c.basis, CooldownBasis::Observed);
    assert_eq!(c.earliest_ms, Some(c.last_end_ms + 300_000));
    assert_eq!(c.latest_ms, None);
    assert_eq!(v.observed_min_samples, 3);
    // Two gaps are not enough: no time is shown.
    let v = view(&runs[..3], &[], &none, BASE + (2 * 360 + 70) * 1000);
    let [c] = v.items.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(
        (c.basis, c.earliest_ms, c.latest_ms),
        (CooldownBasis::None, None, None)
    );
    // A shared run in between neither counts nor breaks the gaps.
    let mut with_shared = runs.clone();
    let mut s = run(
        "ks",
        "Test_Bounty_Easy",
        1000,
        1010,
        MissionResult::Complete,
    );
    s.shared = true;
    with_shared.insert(2, s);
    let v = view(&with_shared, &[], &none, BASE + (3 * 360 + 70) * 1000);
    assert_eq!(v.items[0].basis, CooldownBasis::Observed);
    assert_eq!(v.items[0].key, "k3");
}

#[test]
fn gamedata_cooldowns() {
    let cs = [
        contract(
            "Test_Bounty_Easy",
            Some((60.0, 5.0)),
            Some((5.0, 2.0)),
            false,
        ),
        contract("No_Timer", None, None, false),
        contract("Once_Test", None, None, true),
        contract("Respawn_Only", None, Some((5.0, 5.0)), false),
        // The same name again (other case): the first one wins.
        contract("test_bounty_easy", Some((1.0, 0.0)), None, false),
    ];
    let gd = gamedata_timers(&cs);
    assert_eq!(
        gd.keys().map(String::as_str).collect::<Vec<_>>(),
        ["Once_Test", "Respawn_Only", "Test_Bounty_Easy"]
    );
    let e = gd["Test_Bounty_Easy"];
    assert_eq!(
        (e.basis, e.earliest_min, e.latest_min, e.once_only),
        (CooldownBasis::Gamedata, 58.0, Some(72.0), false)
    );
    assert_eq!(
        (e.abandon_min, e.abandon_latest_min),
        (None, None),
        "step M1"
    );
    assert_eq!(gd["Respawn_Only"].earliest_min, 0.0);
    assert_eq!(gd["Respawn_Only"].latest_min, Some(10.0));
    assert!(gd["Once_Test"].once_only);

    let t = CooldownTable::build(&Overrides::new(), &gd, &Overrides::new());
    assert_eq!((t.gamedata, t.config, t.len()), (3, 0, 3));
    let first = run("k1", "Test_Bounty_Easy", 0, 60, MissionResult::Complete);
    // Running again: hidden.
    let v = view(
        std::slice::from_ref(&first),
        &[active("Test_Bounty_Easy")],
        &t,
        BASE + 110_000,
    );
    assert!(v.items.is_empty());
    let v = view(std::slice::from_ref(&first), &[], &t, BASE + 70_000);
    let c = &v.items[0];
    assert_eq!(c.basis, CooldownBasis::Gamedata);
    assert_eq!(c.earliest_ms, Some(BASE + 60_000 + 58 * MIN));
    assert_eq!(c.latest_ms, Some(BASE + 60_000 + 72 * MIN));
    assert_eq!(c.title, "Test_Bounty_Easy title");
    assert_eq!(v.gamedata_timers, 3);
    // Looked up without case (the log's name and game data's may differ in case).
    let lower = run("k9", "test_bounty_EASY", 0, 60, MissionResult::Fail);
    assert_eq!(
        view(&[lower], &[], &t, BASE + 70_000).items[0].basis,
        CooldownBasis::Gamedata
    );
    // Abandoned: game data has no abandon cooldown yet (M1), so no time.
    let ab = run("k2", "Test_Bounty_Easy", 100, 160, MissionResult::Abandon);
    let v = view(&[first.clone(), ab], &[], &t, BASE + 170_000);
    let c = &v.items[0];
    assert_eq!((c.key.as_str(), c.result), ("k2", MissionResult::Abandon));
    assert_eq!(
        (c.basis, c.earliest_ms, c.latest_ms),
        (CooldownBasis::None, None, None)
    );
}

#[test]
fn abandon_bounds_when_known() {
    // What step M1 will give: the abandon cooldown, not the completed run's.
    let mut gd = BTreeMap::new();
    gd.insert(
        "Test_Bounty_Easy".to_owned(),
        Timer {
            basis: CooldownBasis::Gamedata,
            earliest_min: 58.0,
            latest_min: Some(72.0),
            abandon_min: Some(3.0),
            abandon_latest_min: Some(9.0),
            once_only: false,
        },
    );
    let t = CooldownTable::build(&Overrides::new(), &gd, &Overrides::new());
    let ab = run("k2", "Test_Bounty_Easy", 100, 160, MissionResult::Abandon);
    let c = &view(&[ab], &[], &t, BASE + 170_000).items[0];
    assert_eq!(c.basis, CooldownBasis::Gamedata);
    assert_eq!(c.earliest_ms, Some(BASE + 160_000 + 3 * MIN));
    assert_eq!(c.latest_ms, Some(BASE + 160_000 + 9 * MIN));
}

#[test]
fn once_only_completed_is_gone_for_good() {
    let gd = gamedata_timers(&[contract("Once_Test", Some((10.0, 0.0)), None, true)]);
    let t = CooldownTable::build(&Overrides::new(), &gd, &Overrides::new());
    let done = run("k1", "Once_Test", 0, 60, MissionResult::Complete);
    assert!(view(&[done], &[], &t, BASE + 70_000).items.is_empty());
    let failed = run("k2", "Once_Test", 0, 60, MissionResult::Fail);
    let v = view(&[failed], &[], &t, BASE + 70_000);
    assert_eq!(v.items[0].latest_ms, Some(BASE + 60_000 + 10 * MIN));
}

#[test]
fn cooldown_layers_merge() {
    let pk = overrides_from_json(&serde_json::json!({"contracts": {
        "A": {"cooldown_min": 6, "latest_min": 99}, "B": {"cooldown_min": 50},
        "C": {"cooldown_min": 4}, "P": {"cooldown_min": 1}}}));
    // `[mission_cooldowns]` in config.toml: the table itself.
    let us = overrides_from_json(&serde_json::json!({
        "C": {"cooldown_min": 2}, "D": {"cooldown_min": 30}}));
    let gd: BTreeMap<String, Timer> = ["A", "B", "C", "D"]
        .iter()
        .map(|k| {
            (
                (*k).to_owned(),
                Timer {
                    basis: CooldownBasis::Gamedata,
                    earliest_min: 3.0,
                    latest_min: Some(17.0),
                    abandon_min: None,
                    abandon_latest_min: None,
                    once_only: *k == "D",
                },
            )
        })
        .collect();
    let t = CooldownTable::build(&pk, &gd, &us);
    let got = |k: &str| {
        let e = t.get(k).unwrap();
        (e.earliest_min, e.latest_min, e.basis)
    };
    // Seen in play raises the earliest; game data's latest stays.
    assert_eq!(got("A"), (6.0, Some(17.0), CooldownBasis::Gamedata));
    // Never past the latest.
    assert_eq!(got("B"), (17.0, Some(17.0), CooldownBasis::Gamedata));
    // The user's entry wins outright.
    assert_eq!(got("C"), (2.0, Some(17.0), CooldownBasis::Config));
    assert_eq!(got("D"), (30.0, Some(30.0), CooldownBasis::Config));
    assert!(t.get("d").unwrap().once_only, "game data's once-only stays");
    assert_eq!(got("P"), (1.0, None, CooldownBasis::Config));
    assert_eq!((t.gamedata, t.config), (2, 3));
}

#[test]
fn overrides_read_only_good_entries() {
    let p = packaged();
    assert_eq!(p.len(), 2);
    let m6 = p["GillysPilotSchool_Mission06"];
    assert_eq!((m6.earliest_min, m6.latest_min), (6.0, Some(17.0)));
    let o = overrides_from_json(&serde_json::json!({
        "_note": {"cooldown_min": 1},
        "": {"cooldown_min": 1},
        "Neg": {"cooldown_min": -1},
        "Text": {"cooldown_min": "5"},
        "NoEarliest": {"latest_min": 5},
        "Low": {"cooldown_min": 10, "latest_min": 4},
        "BadLatest": {"cooldown_min": 10, "latest_min": "x"},
        "X".repeat(121): {"cooldown_min": 1},
    }));
    assert_eq!(
        o.keys().map(String::as_str).collect::<Vec<_>>(),
        ["BadLatest", "Low"]
    );
    assert_eq!(o["Low"].latest_min, Some(10.0), "raised to the earliest");
    assert_eq!(o["BadLatest"].latest_min, None);
    assert!(overrides_from_json(&serde_json::json!(5)).is_empty());
}

#[test]
fn an_entry_without_a_latest_time_has_no_firm_bound() {
    // `Name = { cooldown_min = 5 }`: the source made the earliest both bounds; decision 15 says
    // the earliest is only an estimate, so no latest (firm) time is given.
    let t = table_of(&[("Only_Earliest", ov(5.0, None))]);
    let r = run("k1", "Only_Earliest", 0, 60, MissionResult::Complete);
    let v = view(std::slice::from_ref(&r), &[], &t, BASE + 70_000);
    let c = &v.items[0];
    assert_eq!(c.basis, CooldownBasis::Config);
    assert_eq!(c.earliest_ms, Some(BASE + 60_000 + 5 * MIN));
    assert_eq!(c.latest_ms, None, "never shown as back on the board");
    // Still listed past its earliest time, up to SHOW_MS after it.
    let later = view(
        std::slice::from_ref(&r),
        &[],
        &t,
        BASE + 60_000 + 5 * MIN + SHOW_MS,
    );
    assert_eq!(later.items.len(), 1);
    assert_eq!(later.items[0].latest_ms, None);
    assert!(
        view(&[r], &[], &t, BASE + 60_000 + 5 * MIN + SHOW_MS + 1)
            .items
            .is_empty()
    );
    // A user entry without a latest over a game data timer keeps game data's latest.
    let mut gd = BTreeMap::new();
    gd.insert(
        "Only_Earliest".to_owned(),
        Timer {
            basis: CooldownBasis::Gamedata,
            earliest_min: 10.0,
            latest_min: Some(20.0),
            abandon_min: None,
            abandon_latest_min: None,
            once_only: false,
        },
    );
    let u: Overrides = [("Only_Earliest".to_owned(), ov(5.0, None))]
        .into_iter()
        .collect();
    let t = CooldownTable::build(&Overrides::new(), &gd, &u);
    let r = run("k2", "Only_Earliest", 0, 60, MissionResult::Complete);
    let c = &view(&[r], &[], &t, BASE + 70_000).items[0];
    assert_eq!(c.latest_ms, Some(BASE + 60_000 + 20 * MIN));
}

#[test]
fn rows_go_after_their_latest_time_and_sort_soonest_first() {
    let t = table_of(&[
        ("Slow", ov(60.0, Some(90.0))),
        ("Fast", ov(5.0, Some(10.0))),
    ]);
    let runs = [
        run("k1", "Slow", 0, 60, MissionResult::Complete),
        run("k2", "Fast", 0, 120, MissionResult::Complete),
        run("k3", "Unknown_B", 0, 200, MissionResult::Complete),
        run("k4", "Unknown_A", 0, 100, MissionResult::Complete),
    ];
    let v = view(&runs, &[], &t, BASE + 300_000);
    let order: Vec<&str> = v.items.iter().map(|c| c.contract.as_str()).collect();
    // Timed rows by earliest time, then untimed rows, latest end first.
    assert_eq!(order, ["Fast", "Slow", "Unknown_B", "Unknown_A"]);
    // Three hours after Fast's latest time it is gone; Slow stays until its own.
    let later = BASE + 120_000 + 10 * MIN + SHOW_MS + 1;
    let v = view(&runs, &[], &t, later);
    let order: Vec<&str> = v.items.iter().map(|c| c.contract.as_str()).collect();
    assert_eq!(order, ["Slow"]);
    // The last own run of a contract decides; at most CAP rows.
    let many: Vec<MissionRun> = (0..12)
        .map(|n| {
            run(
                &format!("k{n}"),
                &format!("C{n:02}"),
                0,
                60,
                MissionResult::Complete,
            )
        })
        .collect();
    assert_eq!(view(&many, &[], &t, BASE + 70_000).items.len(), CAP);
}

#[test]
fn rows_carry_no_mission_id() {
    let t = table_of(&[("Test_Bounty_Easy", ov(10.0, Some(15.0)))]);
    let r = run(
        "0123456789ab",
        "Test_Bounty_Easy",
        0,
        60,
        MissionResult::Complete,
    );
    let v = view(&[r], &[], &t, BASE + 70_000);
    let s = serde_json::to_string(&v).unwrap();
    assert!(s.contains("\"key\":\"0123456789ab\""));
    for field in ["mission_id", "giver", "player", "auec"] {
        assert!(!s.contains(field), "{field} in {s}");
    }
}

#[test]
fn ready_stage_goes_maybe_at_the_earliest_and_up_at_the_latest() {
    // The vectors the TS twin `readyStage` (app/tests/missions.test.ts) checks too.
    let (e, l) = (BASE + 12 * MIN, BASE + 18 * MIN);
    assert_eq!(ready_stage(Some(e), Some(l), e - 1), None, "before");
    assert_eq!(
        ready_stage(Some(e), Some(l), e),
        Some(ReadyStage::Maybe),
        "at earliest"
    );
    assert_eq!(
        ready_stage(Some(e), Some(l), l - 1),
        Some(ReadyStage::Maybe)
    );
    assert_eq!(
        ready_stage(Some(e), Some(l), l),
        Some(ReadyStage::Up),
        "at latest"
    );
    assert_eq!(
        ready_stage(Some(e), None, l + 3_600_000),
        Some(ReadyStage::Maybe),
        "no latest: never up"
    );
    assert_eq!(ready_stage(None, Some(l), l), None, "no earliest: no stage");
    assert_eq!(ready_stage(None, None, l), None);
    assert_eq!(
        serde_json::to_value(ReadyStage::Maybe).unwrap(),
        serde_json::json!("maybe")
    );
}
