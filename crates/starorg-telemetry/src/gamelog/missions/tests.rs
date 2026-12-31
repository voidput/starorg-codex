//! Mission lines and the missions fold (sc-telemetry `tests/test_missions.py`, the cases of
//! steps M2 and M3). Synthetic lines only: fake mission ids, fake handles (`TestPilot_*`),
//! TEST-NET addresses.

use super::*;
use crate::gamelog::GameLog;

const M1: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const M2: &str = "22222222-aaaa-4bbb-8ccc-000000000002";
/// 2026-01-01T10:00:00Z, Unix ms.
const BASE: i64 = 1_767_261_600_000;

fn ts(sec: i64) -> String {
    let (m, s) = (sec / 60, sec % 60);
    let (h, m) = (m / 60, m % 60);
    format!("<2026-01-01T{:02}:{m:02}:{s:02}.000Z> ", 10 + h)
}

fn at(sec: i64) -> i64 {
    BASE + sec * 1000
}

fn accept_as(sec: i64, mid: &str, title: &str, contract: &str, pre: &str) -> Vec<String> {
    vec![
        format!(
            "{}[Notice] <SHUDEvent_OnNotification> Added notification \"{pre}{title}: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [] [Team_X][Missions]",
            ts(sec)
        ),
        format!(
            "{}[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Test_Generator], contract [{contract}], contractDefinitionId[x], objectiveId [y]",
            ts(sec)
        ),
        format!(
            "{}[Notice] <CommsNotifications> SendCommsNotification +Missions.Organization.Navy.Tester,Missions.MissionType.Bounty,Missions.CommsNotifications.MissionAccept - [x] - Mission: [{mid}], Player: TestPilot_1[1] [Team_X]",
            ts(sec)
        ),
    ]
}

fn accept(sec: i64, mid: &str) -> Vec<String> {
    accept_as(
        sec,
        mid,
        "Test Bounty",
        "Test_Bounty_Easy_0",
        "Contract Accepted:  ",
    )
}

fn end(sec: i64, mid: &str, ct: &str) -> Vec<String> {
    vec![format!(
        "{}[Notice] <EndMission> Ending mission for player. MissionId[{mid}] Player[TestPilot_1] PlayerId[1] CompletionType[{ct}] Reason[Mission Ended] [Team_X]",
        ts(sec)
    )]
}

fn ended(sec: i64, mid: &str, state: &str) -> Vec<String> {
    vec![format!(
        "{}[Notice] <MissionEnded> Received MissionEnded push message for: mission_id {mid} - mission_state MISSION_STATE_{state} [Team_X]",
        ts(sec)
    )]
}

fn join(sec: i64) -> Vec<String> {
    vec![format!(
        "{}[Notice] <Join PU> address[192.0.2.7] port[64000] shard[pub_euw1b_1_010] locationId[-1] [Team_X]",
        ts(sec)
    )]
}

fn shard_move(sec: i64) -> Vec<String> {
    vec![format!(
        "{}[Notice] <Update Shard Id> New Shard Id: pub_euw1b_1_020. Old Shard Id [Team_X]",
        ts(sec)
    )]
}

fn log_started(sec: i64) -> Vec<String> {
    vec![format!(
        "{}Log started on Thu Jan  1 10:00:00 2026",
        ts(sec)
    )]
}

fn body(line: &str) -> &str {
    crate::gamelog::split_ts(line).1
}

/// A Game.log reader with the missions fold as its hook.
fn reader() -> (GameLog, SharedMissions) {
    let shared = SharedMissions::default();
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(shared.clone()));
    (log, shared)
}

fn fold(log: &mut GameLog, lines: &[String]) {
    for l in lines {
        log.fold_line(l);
    }
}

// ---- M2: the line parser --------------------------------------------------------------------

#[test]
fn parse_never_captures_the_player() {
    let lines: Vec<String> = [accept(0, M1), end(60, M1, "Complete")].concat();
    for l in &lines {
        let p = parse(body(l)).expect("a mission line");
        assert!(!format!("{p:?}").contains("TestPilot"), "{p:?}");
    }
    let inv = "<Player Inventory Request Complete> Request[1] for 'TestPilot_1' [1] Type[Store] Result[Failed] Item[0]";
    assert_eq!(parse(inv), Some(Line::Inventory { ok: false }));
    assert_eq!(parse("<Something> unrelated MissionId"), None);
    assert_eq!(parse("plain text"), None);
}

#[test]
fn title_markup_and_contract_name() {
    assert_eq!(
        clean_title(" <EM4>[BP]</EM4> Clear the Bunker <EM4>[5 Rep]</EM4>: "),
        ("Clear the Bunker [5 Rep]".into(), true)
    );
    assert_eq!(
        clean_title(" [BP Rare] Haul it: "),
        ("Haul it".into(), true)
    );
    assert_eq!(
        clean_title(" Plain <a very long markup tag>: "),
        ("Plain <a very long markup tag>".into(), false)
    );
    assert_eq!(
        contract_name("Test_Bounty_Easy_12").as_deref(),
        Some("Test_Bounty_Easy")
    );
    assert_eq!(
        contract_name("Test_Bounty_Easy").as_deref(),
        Some("Test_Bounty_Easy")
    );
    assert_eq!(contract_name(""), None);
}

#[test]
fn each_line_kind() {
    let mid = M1.to_owned();
    let a = accept(0, M1);
    assert_eq!(
        parse(body(&a[0])),
        Some(Line::Accept {
            mid: mid.clone(),
            title: "Test Bounty".into(),
            blueprint: false
        })
    );
    assert_eq!(
        parse(body(&a[1])),
        Some(Line::Marker {
            mid: mid.clone(),
            contract: Some("Test_Bounty_Easy".into())
        })
    );
    assert_eq!(
        parse(body(&a[2])),
        Some(Line::Comms {
            mid: mid.clone(),
            org: Some("Navy".into()),
            giver: Some("Tester".into()),
            kind: Some("Bounty".into())
        })
    );
    let shared = accept_as(0, M1, "Test Bounty", "X_1", "Contract Shared: ");
    assert_eq!(
        parse(body(&shared[0])),
        Some(Line::Shared {
            title: "Test Bounty".into()
        })
    );
    let obj = format!(
        "<SHUDEvent_OnNotification> Added notification \"New Objective: Go there: \" [4] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [o1]"
    );
    assert_eq!(
        parse(&obj),
        Some(Line::Objective {
            mid: mid.clone(),
            objective: "o1".into(),
            title: "Go there".into()
        })
    );
    // The step the game took back; without its id it says nothing.
    let gone = obj.replace("New Objective: Go there", "Objective Withdrawn: Go there");
    assert_eq!(
        parse(&gone),
        Some(Line::ObjectiveGone {
            mid: mid.clone(),
            objective: "o1".into()
        })
    );
    assert_eq!(parse(&gone.replace("[o1]", "[]")), None);
    // An accept without a mission id (all zeros) is not a contract row.
    let zero = obj
        .replace("New Objective: Go there", "Contract Accepted: X")
        .replace(M1, "00000000-0000-0000-0000-000000000000");
    assert_eq!(parse(&zero), None);
    // Other toasts are not mission lines.
    assert_eq!(
        parse(&obj.replace("New Objective: Go there", "Entered Monitored Space")),
        None
    );
    for (ct, r) in [
        ("Complete", MissionResult::Complete),
        ("Fail", MissionResult::Fail),
        ("Abandon", MissionResult::Abandon),
        ("Deactivate", MissionResult::Withdrawn),
        ("Something", MissionResult::Withdrawn),
    ] {
        assert_eq!(
            parse(body(&end(0, M1, ct)[0])),
            Some(Line::End {
                mid: mid.clone(),
                result: r,
                ended: false
            })
        );
    }
    for (st, r) in [
        ("COMPLETED", MissionResult::Complete),
        ("FAILED", MissionResult::Fail),
        ("WITHDRAWN", MissionResult::Withdrawn),
        ("EXPIRED", MissionResult::Expired),
    ] {
        assert_eq!(
            parse(body(&ended(0, M1, st)[0])),
            Some(Line::End {
                mid: mid.clone(),
                result: r,
                ended: true
            })
        );
    }
    let up = format!(
        "<ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {M1} - objective_id o2 - state MISSION_OBJECTIVE_STATE_INPROGRESS - created 1 - flags=ShowInLog"
    );
    assert_eq!(
        parse(&up),
        Some(Line::Upsert {
            mid: mid.clone(),
            objective: "o2".into(),
            state: "INPROGRESS".into()
        })
    );
    let ok = "<Player Inventory Request Complete> Request[1] for 'TestPilot_1' [1] Type[Store] Result[Succeed] Item[0]";
    assert_eq!(parse(ok), Some(Line::Inventory { ok: true }));
    let m = "[Notice] <Join Match> address[192.0.2.9] port[64092] party[abc] type[1] [Team_X]";
    assert_eq!(parse(m), Some(Line::JoinMatch));
    // Upper-case ids are the same mission.
    assert_eq!(key_of(M1), key_of(&M1.to_ascii_uppercase()));
    assert_eq!(key_of(M1).len(), 12);
    assert_ne!(key_of(M1), key_of(M2));
    // A broken id is no line.
    assert_eq!(parse(&up.replace(M1, "not-a-uuid")), None);
}

#[test]
fn the_telemetry_address_and_node_lines_are_not_read() {
    for l in [
        "<GRPC Server> x [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:2942 [Insecure]",
        "[Notice] <Something> node_id=33333333-aaaa-4bbb-8ccc-000000000003 [Team_X]",
    ] {
        assert_eq!(parse(l), None);
    }
}

// ---- M3: the fold ---------------------------------------------------------------------------

/// The steps of a contract in log order: a text only where a toast gave one, a kind only where the
/// id says it, no phase, and never an objective id in what is served.
#[test]
fn the_steps_of_a_contract() {
    let (mut log, m) = reader();
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    let toast = |s: i64, what: &str, oid: &str| {
        format!(
            "{}<SHUDEvent_OnNotification> Added notification \"{what}: \" [4] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [{oid}]",
            ts(s)
        )
    };
    let upsert = |s: i64, oid: &str, st: &str| {
        format!(
            "{}<ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {M1} - objective_id {oid} - state MISSION_OBJECTIVE_STATE_{st} - created 1 - flags=ShowInLog",
            ts(s)
        )
    };
    fold(
        &mut log,
        &[
            toast(11, "New Objective: Go there", "goto1"),
            toast(12, "New Objective: Deliver 0/8 SCU", "dropoff_1_0"),
            upsert(13, "pickup_1_0", "INPROGRESS"),
            upsert(14, "phase_1", "INPROGRESS"),
            upsert(15, "pickup_1_0", "COMPLETED"),
            upsert(16, "dropoff_1_0", "INPROGRESS"),
            toast(17, "New Objective: Extra", "extra1"),
            toast(18, "Objective Withdrawn: Extra", "extra1"),
            // No id: the text is the latest objective, and no step.
            toast(19, "New Objective: Last word", ""),
        ],
    );
    let v = m.view(at(20));
    let a = &v.active[0];
    let step = |text: Option<&str>, kind, state| MissionStep {
        text: text.map(str::to_owned),
        kind,
        state,
    };
    assert_eq!(
        a.steps,
        [
            step(Some("Go there"), None, StepState::Named),
            step(
                Some("Deliver 0/8 SCU"),
                Some(StepKind::Dropoff),
                StepState::Now
            ),
            step(None, Some(StepKind::Pickup), StepState::Done),
            step(Some("Extra"), None, StepState::Withdrawn),
        ]
    );
    assert_eq!(a.objective.as_deref(), Some("Last word"));
    // The counts are the objectives with a state, as before.
    assert_eq!((a.objectives_done, a.objectives_total), (Some(1), Some(2)));
    let json = serde_json::to_string(&v).unwrap();
    for id in ["goto1", "dropoff_1", "pickup_1", "extra1"] {
        assert!(!json.contains(id), "{id}");
    }
}

#[test]
fn a_contract_keeps_a_limited_number_of_steps() {
    let (mut log, m) = reader();
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    let lines: Vec<String> = (0..OBJECTIVES_CAP + 10)
        .map(|i| {
            format!(
                "{}<SHUDEvent_OnNotification> Added notification \"New Objective: Step {i}: \" [4] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [o{i}]",
                ts(11)
            )
        })
        .collect();
    fold(&mut log, &lines);
    assert_eq!(m.view(at(20)).active[0].steps.len(), OBJECTIVES_CAP);
}

#[test]
fn active_then_run_and_view_shape() {
    let (mut log, m) = reader();
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    fold(
        &mut log,
        &[format!(
            "{}<SHUDEvent_OnNotification> Added notification \"New Objective: Go there: \" [4] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [o1]",
            ts(12)
        )],
    );
    for (oid, st) in [
        ("o1", "COMPLETED"),
        ("o2", "INPROGRESS"),
        ("phase_x", "INPROGRESS"),
    ] {
        fold(
            &mut log,
            &[format!(
                "{}<ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {M1} - objective_id {oid} - state MISSION_OBJECTIVE_STATE_{st} - created 1 - flags=ShowInLog",
                ts(13)
            )],
        );
    }
    let v = m.view(at(20));
    assert_eq!(v.place, MissionPlace::Pu);
    let [a] = v.active.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(a.title, "Test Bounty");
    assert_eq!(a.contract.as_deref(), Some("Test_Bounty_Easy"));
    assert_eq!(a.mission_type.as_deref(), Some("Bounty"));
    assert_eq!(a.giver.as_deref(), Some("Tester"));
    assert_eq!(a.objective.as_deref(), Some("Go there"));
    assert_eq!((a.objectives_done, a.objectives_total), (Some(1), Some(2)));
    assert_eq!(a.accepted_ms, Some(at(10)));
    assert_eq!(
        (a.expires_ms, a.expires_basis),
        (None, MissionLimitBasis::None)
    );
    assert_eq!(a.key, key_of(M1));
    assert_eq!(v.session.counts.accepted, 1);
    let json = serde_json::to_string(&v).unwrap();
    assert!(!json.contains(M1) && !json.contains("11111111"), "{json}");
    assert!(
        !json.contains("TestPilot") && !json.contains("192.0.2.7"),
        "{json}"
    );

    fold(&mut log, &end(70, M1, "Complete"));
    let v = m.view(at(80));
    assert!(v.active.is_empty());
    let [r] = v.recent.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(r.result, MissionResult::Complete);
    assert_eq!(r.dur_s, Some(60.0));
    assert_eq!(r.key, a.key);
    assert_eq!(r.title.as_deref(), Some("Test Bounty"));
    assert_eq!(v.session.counts.complete, 1);
}

#[test]
fn a_shared_contract_is_marked_and_the_own_one_is_not() {
    let (mut log, m) = reader();
    let shared_toast = accept_as(0, M1, "Test Bounty", "x_1", "Contract Shared: ");
    fold(
        &mut log,
        &[
            join(0),
            vec![shared_toast[0].clone()],
            accept(5, M1),
            end(60, M1, "Complete"),
            accept(100, M2),
            end(160, M2, "Complete"),
        ]
        .concat(),
    );
    let v = m.view(at(170));
    let shared: Vec<bool> = v.recent.iter().map(|r| r.shared).collect();
    assert_eq!(
        shared,
        [false, true],
        "newest first: M2 is yours, M1 was shared"
    );
    // A shared toast too long before the accept is not this one.
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[join(0), vec![shared_toast[0].clone()], accept(200, M1)].concat(),
    );
    assert!(!m.view(at(210)).active[0].shared);
}

#[test]
fn withdrawn_becomes_expired_with_the_second_end_line() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            join(0),
            accept(10, M1),
            end(50, M1, "Deactivate"),
            ended(50, M1, "EXPIRED"),
        ]
        .concat(),
    );
    let v = m.view(at(60));
    assert_eq!(v.recent[0].result, MissionResult::Expired);
    assert_eq!(
        (v.session.counts.withdrawn, v.session.counts.expired),
        (0, 1)
    );
    // A completed run is never changed by a later line.
    fold(
        &mut log,
        &[
            accept(70, M2),
            end(80, M2, "Complete"),
            ended(80, M2, "EXPIRED"),
        ]
        .concat(),
    );
    assert_eq!(m.view(at(90)).recent[0].result, MissionResult::Complete);
    assert_eq!(m.view(at(90)).recent.len(), 2);
}

#[test]
fn a_log_restart_clears_open_contracts_but_not_history() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            join(0),
            accept(10, M1),
            end(70, M1, "Complete"),
            accept(80, M2),
        ]
        .concat(),
    );
    fold(&mut log, &log_started(90));
    let v = m.view(at(100));
    assert!(v.active.is_empty());
    assert_eq!(v.place, MissionPlace::Menu);
    assert_eq!(v.recent.len(), 1);
    assert_eq!(v.session.counts, MissionCounts::default());
    assert_eq!(v.session.game_start_ms, Some(at(90)));
    // A new file (rotation) too.
    fold(&mut log, &[join(100), accept(110, M2)].concat());
    assert_eq!(m.view(at(120)).active.len(), 1);
    log.reset();
    let v = m.view(at(130));
    assert!(v.active.is_empty() && v.recent.len() == 1);
}

#[test]
fn visit_touched_counts_accepts_and_ends_of_this_visit_only() {
    let (mut log, m) = reader();
    fold(&mut log, &join(0));
    assert_eq!(
        m.view(at(5)).session.visit_touched,
        0,
        "joined, nothing touched"
    );
    fold(&mut log, &accept(10, M1));
    assert_eq!(m.view(at(15)).session.visit_touched, 1, "accept");
    fold(&mut log, &end(20, M1, "Complete"));
    assert_eq!(m.view(at(25)).session.visit_touched, 2, "end");
    fold(&mut log, &shard_move(30));
    assert_eq!(
        m.view(at(35)).session.visit_touched,
        2,
        "a shard move keeps it"
    );
    fold(
        &mut log,
        &[format!(
            "{}Loading screen for Frontend_Main : SC_Frontend closed after 2.0 seconds",
            ts(40)
        )],
    );
    fold(&mut log, &join(100));
    assert_eq!(
        m.view(at(105)).session.visit_touched,
        0,
        "the menu and a rejoin start a new visit"
    );
}

#[test]
fn leaving_the_pu_drops_open_contracts_but_a_shard_move_keeps_them() {
    let (mut log, m) = reader();
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    fold(&mut log, &shard_move(20));
    assert_eq!(m.view(at(30)).active.len(), 1, "a seamless move keeps it");
    fold(
        &mut log,
        &[format!(
            "{}<Channel Disconnected> cause=30016 reason=\"Remote Disconnect - Player requested disconnect\" x gamerules=\"SC_Default\" uptime_secs=40.0",
            ts(40)
        )],
    );
    let v = m.view(at(50));
    assert!(v.active.is_empty() && v.recent.is_empty());
    assert_eq!(v.place, MissionPlace::Menu);
    assert_eq!(v.session.counts.dropped, 0, "your own quit is no drop");
    // Rejoin: the game logs the marker again and the row comes back (no accept counted).
    fold(
        &mut log,
        &[join(100), vec![accept(110, M1)[1].clone()]].concat(),
    );
    let v = m.view(at(120));
    let [a] = v.active.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(a.title, "Test_Bounty_Easy", "no toast: the contract name");
    assert_eq!(v.session.counts.accepted, 0);
    // The main menu drops it too.
    fold(
        &mut log,
        &[format!(
            "{}Loading screen for Frontend_Main : SC_Frontend closed after 2.0 seconds",
            ts(130)
        )],
    );
    assert!(m.view(at(140)).active.is_empty());
    // A dropped connection is counted (for this session) and drops it.
    fold(&mut log, &[join(200), accept(210, M2)].concat());
    fold(
        &mut log,
        &[format!(
            "{}<Channel Disconnected> cause=30000 reason=\"Remote Disconnect - timed out\" x gamerules=\"SC_Default\" uptime_secs=100.0",
            ts(220)
        )],
    );
    let v = m.view(at(230));
    assert!(v.active.is_empty());
    assert_eq!(v.session.counts.dropped, 1);
}

#[test]
fn a_new_server_connection_is_a_new_session_but_a_shard_move_is_not() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[log_started(0), join(5), accept(10, M1)].concat(),
    );
    fold(&mut log, &shard_move(40));
    let s = m.view(at(50)).session;
    assert_eq!(s.start_ms, Some(at(5)));
    assert_eq!(s.game_start_ms, Some(at(0)));
    assert_eq!(s.counts.accepted, 1);
    fold(
        &mut log,
        &[
            vec![format!(
                "{}Loading screen for Frontend_Main : SC_Frontend closed after 2.0 seconds",
                ts(60)
            )],
            join(100),
        ]
        .concat(),
    );
    let s = m.view(at(110)).session;
    assert_eq!(s.start_ms, Some(at(100)));
    assert_eq!(s.game_start_ms, Some(at(0)));
    assert_eq!(s.counts.accepted, 0);
}

#[test]
fn an_arena_match_is_not_the_pu() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[log_started(0), join(5), accept(10, M1)].concat(),
    );
    fold(
        &mut log,
        &[
            format!(
                "{}[Notice] <Join Match> address[192.0.2.9] port[64092] party[abc] type[1] [Team_X]",
                ts(60)
            ),
            format!(
                "{}[Notice] <Update Shard Id> New Shard Id: pub_euw1b_sc_alpha_1_glow_050. Old Shard Id [Team_X]",
                ts(61)
            ),
        ],
    );
    let v = m.view(at(80));
    assert_eq!(v.place, MissionPlace::Arena);
    assert!(v.active.is_empty());
    assert_eq!(v.session.start_ms, Some(at(60)), "a match is a new session");
    fold(&mut log, &join(200));
    let v = m.view(at(210));
    assert_eq!(v.place, MissionPlace::Pu);
    assert_eq!(v.session.start_ms, Some(at(200)));
}

#[test]
fn the_backstop_drops_a_contract_without_an_end_line() {
    let (mut log, m) = reader();
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    assert_eq!(m.view(at(10) + ACTIVE_MAX_MS).active.len(), 1);
    assert!(m.view(at(10) + ACTIVE_MAX_MS + 1).active.is_empty());
    // With a time limit from game data (none exists yet): the accept + limit + 5 minutes.
    let (mut log, m) = reader();
    m.0.lock()
        .unwrap()
        .set_time_limits(HashMap::from([("Test_Bounty_Easy".to_owned(), 10.0)]));
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    let a = &m.view(at(20)).active[0];
    assert_eq!(
        (a.expires_ms, a.expires_basis),
        (Some(at(10) + 600_000), MissionLimitBasis::Gamedata)
    );
    assert_eq!(m.view(at(10) + 600_000 + EXPIRED_GRACE_MS).active.len(), 1);
    assert!(
        m.view(at(10) + 600_000 + EXPIRED_GRACE_MS + 1)
            .active
            .is_empty()
    );
}

#[test]
fn inventory_results_are_counted_per_session() {
    let (mut log, m) = reader();
    fold(&mut log, &join(0));
    for n in 0..5 {
        let r = if n < 2 { "Failed" } else { "Succeed" };
        fold(
            &mut log,
            &[format!(
                "{}<Player Inventory Request Complete> Request[1] for 'TestPilot_1' [1] Type[Store] Result[{r}] Item[0]",
                ts(10 + n)
            )],
        );
    }
    let c = m.view(at(20)).session.counts;
    assert_eq!((c.inventory_ok, c.inventory_failed), (3, 2));
}

#[test]
fn server_health_follows_inventory_drops_and_the_hub_link() {
    let (mut log, m) = reader();
    // Before any server: nothing to judge.
    assert_eq!(m.view(at(0)).health.level, health::HealthLevel::Unknown);
    fold(&mut log, &join(0));
    let inv = |sec: i64, r: &str| {
        format!(
            "{}<Player Inventory Request Complete> Request[1] for 'TestPilot_1' [1] Type[Store] Result[{r}] Item[0]",
            ts(sec)
        )
    };
    let lines: Vec<String> = (0..10)
        .map(|n| inv(10 + n, if n < 5 { "Failed" } else { "Succeed" }))
        .collect();
    fold(&mut log, &lines);
    let h = m.view(at(20)).health;
    assert_eq!((h.inventory_requests, h.inventory_fail_pct), (10, 50.0));
    assert_eq!((h.level, h.score), (health::HealthLevel::Bad, 40));
    // The hub link goes down (after it was up), then comes back.
    fold(
        &mut log,
        &[
            format!("{}<CHubClient> connected - status[0]", ts(30)),
            format!("{}<CHubClient> disconnected - status[3]", ts(31)),
        ],
    );
    assert!(m.view(at(32)).health.hub_down);
    fold(
        &mut log,
        &[format!("{}<CHubClient> connected - status[0]", ts(33))],
    );
    assert!(!m.view(at(34)).health.hub_down);
    // An unexpected disconnect counts for an hour, off the server too.
    fold(
        &mut log,
        &[format!(
            "{}<Channel Disconnected> cause=30000 reason=\"Connection timed out\" frame=1 uptime_secs=40.0 gamerules=\"SC_Default\" [Team_X]",
            ts(40)
        )],
    );
    let h = m.view(at(400)).health;
    assert_eq!(h.disconnects_1h, 1);
    assert_eq!(h.level, health::HealthLevel::Degraded);
    let json = serde_json::to_string(&h).unwrap();
    assert!(!json.contains("timed out") && !json.contains("30000"));
    assert_eq!(m.view(at(3800)).health.level, health::HealthLevel::Unknown);
}

#[test]
fn the_same_mission_ended_again_keeps_one_row_and_runs_are_capped() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            join(0),
            accept(10, M1),
            end(20, M1, "Fail"),
            vec![accept(30, M1)[1].clone()],
            end(40, M1, "Complete"),
        ]
        .concat(),
    );
    let v = m.view(at(50));
    assert_eq!(v.recent.len(), 1);
    assert_eq!(v.recent[0].result, MissionResult::Complete);
    let mut st = MissionsState::default();
    for n in 0..(RUNS_CAP + 3) {
        let mid = format!("{n:08x}-aaaa-4bbb-8ccc-000000000000");
        st.line(body(&accept(0, &mid)[0]), Some(at(0)));
        st.line(body(&end(1, &mid, "Complete")[0]), Some(at(1)));
    }
    let v = st.view();
    assert_eq!(v.runs_held as usize, RUNS_CAP);
    assert_eq!(v.recent.len(), RECENT_CAP);
}

#[test]
fn the_mock_lines_fill_every_part_of_the_view() {
    let (mut log, m) = reader();
    let now = BASE + 3_600_000;
    for l in crate::gamelog::mock::session_lines(now, false) {
        log.fold_line(&l);
    }
    for l in crate::gamelog::mock::mission_lines(now) {
        log.fold_line(&l);
    }
    let v = m.view(now);
    assert_eq!(v.place, MissionPlace::Pu);
    assert!(!v.active.is_empty() && v.recent.len() >= 2, "{v:?}");
    assert!(v.active.iter().any(|a| a.shared) || v.recent.iter().any(|r| r.shared));
    let json = serde_json::to_string(&v).unwrap();
    assert!(!json.contains("-4000-8000-"), "no mission id: {json}");
}

#[test]
fn the_mock_lines_farm_the_courier_run_and_the_delivery_run() {
    use super::cooldowns::{CooldownTable, Overrides, Timer, view};
    let (mut log, m) = reader();
    let now = BASE + 3_600_000;
    fold(&mut log, &crate::gamelog::mock::session_lines(now, false));
    fold(&mut log, &crate::gamelog::mock::mission_lines(now));
    let v = m.view(now);
    let timer = Timer {
        basis: super::cooldowns::CooldownBasis::Gamedata,
        earliest_min: 12.0,
        latest_min: Some(18.0),
        abandon_min: None,
        abandon_latest_min: None,
        once_only: false,
    };
    let t = CooldownTable::build(
        &Overrides::new(),
        &[("Mock_Delivery_Easy".to_owned(), timer)]
            .into_iter()
            .collect(),
        &Overrides::new(),
    );
    let runs: Vec<MissionRun> = v.recent.clone();
    let c = view(&runs, &v.active, &t, now);
    let f = farm::farm(
        &runs,
        &v.active,
        &c.items,
        &m.payouts(),
        v.place,
        v.session.visit_touched,
        now,
    );
    assert!(!f.quiet);
    let names: Vec<(&str, u32)> = f
        .rows
        .iter()
        .map(|r| (r.contract.as_str(), r.runs))
        .collect();
    // Three own courier runs (the shared one does not count), running again; the delivery
    // run twice, cooling.
    assert_eq!(names, [("Mock_Courier_Run", 3), ("Mock_Delivery_Easy", 2)]);
    assert!(f.rows[0].running_since_ms.is_some());
    assert!(f.rows[1].running_since_ms.is_none() && f.rows[1].latest_ms.is_some());
    let s = f.session.unwrap();
    assert_eq!(
        s.start_ms,
        now - 2_300_000,
        "from the first delivery accept"
    );
}

// ---- review fixes ---------------------------------------------------------------------------

/// Contract titles and objectives can hold quotes: read up to the quote before the toast id.
#[test]
fn titles_with_quotes_are_read_whole() {
    let line = |prefix: &str, title: &str| {
        format!(
            "{}[Notice] <SHUDEvent_OnNotification> Added notification \"{prefix} {title}: \" [3] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [] [Team_X][Missions]",
            ts(0)
        )
    };
    assert_eq!(
        parse(body(&line(
            "Contract Accepted:",
            "Escort \"Mock Star\" Convoy"
        ))),
        Some(Line::Accept {
            mid: M1.to_owned(),
            title: "Escort \"Mock Star\" Convoy".into(),
            blueprint: false
        })
    );
    assert_eq!(
        parse(body(&line("New Objective:", "Reach \"Mock Point\""))),
        Some(Line::Objective {
            mid: M1.to_owned(),
            objective: String::new(),
            title: "Reach \"Mock Point\"".into(),
        })
    );
}

#[test]
fn a_huge_markup_title_is_read_in_linear_time_and_tags_still_go() {
    // 1 MiB of `<` (the reader's longest line): no `>` within 13 characters of any of them, so
    // each costs a bounded look. A quadratic scan would take tens of seconds here.
    let title = "<".repeat(1 << 20);
    let (t, bp) = clean_title(&title);
    assert_eq!(t.len(), 1 << 20, "no `<` dropped");
    assert!(!bp);
    let line = format!(
        "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted: {title}: \" [3] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [] [Team_X][Missions]",
        ts(0)
    );
    match parse(body(&line)) {
        Some(Line::Accept { title, .. }) => assert_eq!(title.chars().count(), TEXT_MAX),
        other => panic!("{:?}", other.map(|_| "another line")),
    }
    // Twelve characters inside is a tag, thirteen is not.
    assert_eq!(clean_title("a<123456789012>b").0, "ab");
    assert_eq!(clean_title("a<1234567890123>b").0, "a<1234567890123>b");
    assert_eq!(clean_title("<EM4>x</EM4><>").0, "x<>");
}

#[test]
fn open_contracts_and_objectives_are_capped() {
    let mut st = MissionsState::default();
    for n in 0..(ACTIVE_CAP + 5) {
        let mid = format!("{n:08x}-aaaa-4bbb-8ccc-000000000000");
        st.line(body(&accept(0, &mid)[1]), Some(at(n as i64)));
    }
    assert_eq!(st.active_len(), ACTIVE_CAP);
    let keys: Vec<String> = st.view().active.iter().map(|a| a.key.clone()).collect();
    assert!(
        !keys.contains(&key_of("00000000-aaaa-4bbb-8ccc-000000000000")),
        "the oldest accept went"
    );
    assert!(keys.contains(&key_of(&format!(
        "{:08x}-aaaa-4bbb-8ccc-000000000000",
        ACTIVE_CAP + 4
    ))));
    // Objectives: new ids past the cap are not counted; a known one still updates.
    let mut st = MissionsState::default();
    st.line(body(&accept(0, M1)[0]), Some(at(0)));
    let upsert = |o: usize, state: &str| {
        format!(
            "<ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {M1} - objective_id obj_{o} - state MISSION_OBJECTIVE_STATE_{state} [Team_X]"
        )
    };
    for o in 0..(OBJECTIVES_CAP + 10) {
        st.line(&upsert(o, "INPROGRESS"), Some(at(1)));
    }
    let a = &st.view().active[0];
    assert_eq!(a.objectives_total, Some(OBJECTIVES_CAP as u32));
    assert!(st.line(&upsert(0, "COMPLETED"), Some(at(2))));
    assert_eq!(st.view().active[0].objectives_done, Some(1));
    assert!(!st.line(&upsert(OBJECTIVES_CAP + 20, "COMPLETED"), Some(at(2))));
}

#[test]
fn the_fold_debug_prints_no_uuid_or_title() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            join(0),
            accept_as(
                10,
                M1,
                "Kill TestPilot_9",
                "Test_Bounty_Easy_0",
                "Contract Accepted:  ",
            ),
            accept(20, M2),
            end(30, M2, "Complete"),
        ]
        .concat(),
    );
    let st = m.0.lock().unwrap();
    let dbg = format!("{st:?}");
    assert!(!dbg.contains(M1) && !dbg.contains(M2), "{dbg}");
    assert!(
        !dbg.contains("TestPilot") && !dbg.contains("Test Bounty"),
        "{dbg}"
    );
    assert!(dbg.contains("active: 1"), "{dbg}");
    let bf = format!("{:?}", backfill::BackupFold::new(None));
    assert!(bf.contains("MissionsState"), "{bf}");
}

#[test]
fn a_game_closed_without_a_leave_line_leaves_the_pu() {
    // Pure rule: the log quiet past the limit and no live frame.
    let now = at(10_000);
    assert!(game_closed(Some(now - CLOSED_LOG_AGE_MS - 1), false, now));
    assert!(!game_closed(Some(now - CLOSED_LOG_AGE_MS), false, now));
    assert!(
        !game_closed(Some(now - 10 * CLOSED_LOG_AGE_MS), true, now),
        "a live frame"
    );
    assert!(!game_closed(None, false, now), "no file time (the mock)");
    // The fold: on the PU with an open contract and a healthy server, then the game crashes.
    let (mut log, m) = reader();
    let inv = |sec: i64| {
        format!(
            "{}<Player Inventory Request Complete> Request[1] for 'TestPilot_1' [1] Type[Store] Result[Succeed] Item[0]",
            ts(sec)
        )
    };
    fold(&mut log, &[join(0), accept(10, M1), vec![inv(11)]].concat());
    let v = m.view(at(12));
    assert_eq!((v.place, v.active.len()), (MissionPlace::Pu, 1));
    assert_eq!(v.health.level, health::HealthLevel::Ok);
    assert!(!m.game_closed_if(false), "not closed: nothing changes");
    assert!(m.game_closed_if(true));
    let v = m.view(at(400));
    assert_eq!((v.place, v.active.len()), (MissionPlace::Menu, 0));
    assert_eq!(v.health.level, health::HealthLevel::Unknown);
    assert!(v.recent.is_empty(), "no run, no cooldown from a crash");
    assert!(!m.game_closed_if(true), "once");
    assert_eq!(m.health(at(400)).level, health::HealthLevel::Unknown);
}

#[test]
fn the_reader_prune_drops_stale_rows_without_a_view() {
    let (mut log, m) = reader();
    fold(&mut log, &[join(0), accept(10, M1)].concat());
    assert!(!m.prune(at(20)));
    assert!(m.prune(at(10) + ACTIVE_MAX_MS + 1));
    assert!(m.0.lock().unwrap().active_len() == 0);
}

#[test]
fn a_title_naming_a_player_stays_in_memory_only() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            join(0),
            accept_as(
                10,
                M1,
                "Bounty on TestPilot_9",
                "Test_Bounty_Easy_0",
                "Contract Accepted:  ",
            ),
            end(30, M1, "Complete"),
        ]
        .concat(),
    );
    let v = m.view(at(40));
    assert_eq!(v.recent[0].title.as_deref(), Some("Bounty on TestPilot_9"));
    let mut s = store::RunStore::new(None);
    s.add(m.drain_finished());
    let rows = s.rows();
    assert_eq!(
        rows[0].title, None,
        "the history never keeps the toast's title"
    );
    assert_eq!(rows[0].contract.as_deref(), Some("Test_Bounty_Easy"));
}

#[test]
fn hidden_characters_of_a_title_or_an_objective_are_dropped() {
    assert_eq!(
        clean_title("Haul\u{202e} <EM4>[BP]</EM4> to\u{200b} A\u{1}: "),
        ("Haul to A".to_owned(), true)
    );
    assert_eq!(cap("Go\u{2066} now\n"), "Go now ");
    assert_eq!(
        cap(&"\u{200b}é".repeat(TEXT_MAX + 5)).chars().count(),
        TEXT_MAX
    );
}
