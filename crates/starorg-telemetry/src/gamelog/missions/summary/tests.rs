//! The session summary (package C): the new lines, the fold's counts and the timeline.
//! Synthetic lines only: fake ids (`_0000000000NN`), fake handles (`TestPilot_*`), TEST-NET
//! addresses.

use super::*;
use crate::gamelog::GameLog;
use crate::gamelog::missions::{Line, MissionPlace, SharedMissions, parse};

/// 2026-01-01T10:00:00Z, Unix ms.
const BASE: i64 = 1_767_261_600_000;
const M1: &str = "11111111-aaaa-4bbb-8ccc-000000000001";

fn ts(sec: i64) -> String {
    let (m, s) = (sec / 60, sec % 60);
    let (h, m) = (m / 60, m % 60);
    format!("<2026-01-01T{:02}:{m:02}:{s:02}.000Z> ", 10 + h)
}

fn at(sec: i64) -> i64 {
    BASE + sec * 1000
}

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

fn started(sec: i64) -> String {
    format!("{}Log started on Thu Jan  1 10:00:00 2026", ts(sec))
}

fn join(sec: i64, shard: &str) -> String {
    format!(
        "{}[Notice] <Join PU> address[192.0.2.7] port[64000] shard[{shard}] locationId[-1] [Team_X]",
        ts(sec)
    )
}

fn shard_move(sec: i64, shard: &str) -> String {
    format!(
        "{}[Notice] <Update Shard Id> New Shard Id: {shard}. Old Shard Id [Team_X]",
        ts(sec)
    )
}

fn blueprint(sec: i64, name: &str) -> String {
    format!(
        "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [3] to queue. New queue size: 1, MissionId: [], ObjectiveId: [] [Team_X][UI]",
        ts(sec)
    )
}

fn place(sec: i64, place: &str) -> String {
    format!(
        "{}[Notice] <RequestLocationInventory> Player[TestPilot_1] requested inventory for Location[{place}] [Team_X][Inventory]",
        ts(sec)
    )
}

fn seat(sec: i64, ent: &str) -> String {
    format!(
        "{}[Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1] releasing control token for '{ent}' [1] [Team_X][Vehicle]",
        ts(sec)
    )
}

fn destroyed(sec: i64, ent: &str, cls: &str, a: u32, b: u32) -> String {
    format!(
        "{}[Notice] <Vehicle Destroyed> Vehicle '{ent}' [000000000031] class '{cls}' (owner player [000000000041], driver [0]) destroyed: reason [Combat] level [{a}] -> [{b}] flags [0] killer 'TestPilot_D' [000000000042] authority [0] [Team_X][Vehicle]",
        ts(sec)
    )
}

fn corpse(sec: i64) -> String {
    format!(
        "{}[Notice] <Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]> Item 'mock_item_0_000000000051 - Class(mock_item_0)', Recorded data is: Port Name 'Body_ItemPort' [Team_X][Inventory]",
        ts(sec)
    )
}

fn spawned(sec: i64) -> String {
    format!(
        "{}[Notice] [CSessionManager::OnClientSpawned] Spawned! [Team_X]",
        ts(sec)
    )
}

fn dropped(sec: i64) -> String {
    format!(
        "{}[Notice] <Channel Disconnected> cause=30000 reason=\"Timed out\" frame=1 map=\"pu\" gamerules=\"SC_Default\" uptime_secs=600.0 [Team_X]",
        ts(sec)
    )
}

fn loading(sec: i64, map: &str, rules: &str) -> String {
    format!(
        "{}Loading screen for {map} : {rules} closed after 3.2 seconds",
        ts(sec)
    )
}

fn accept(sec: i64, title: &str) -> String {
    format!(
        "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  {title}: \" [3] to queue. New queue size: 1, MissionId: [{M1}], ObjectiveId: [] [Team_X][Missions]",
        ts(sec)
    )
}

fn end(sec: i64) -> String {
    format!(
        "{}[Notice] <EndMission> Ending mission for player. MissionId[{M1}] Player[TestPilot_1] PlayerId[1] CompletionType[Complete] Reason[Mission Ended] [Team_X]",
        ts(sec)
    )
}

fn body(line: &str) -> &str {
    crate::gamelog::split_ts(line).1
}

// ---- the lines ------------------------------------------------------------------------------

#[test]
fn a_blueprint_toast_gives_its_folded_name() {
    assert_eq!(
        parse(body(&blueprint(0, "<EM4>Mock Rifle</EM4>"))),
        Some(Line::Blueprint {
            name: "Mock Rifle".into()
        })
    );
    assert_eq!(parse(body(&blueprint(0, "  "))), None, "an empty name");
    let long = "B".repeat(80);
    let Some(Line::Blueprint { name }) = parse(body(&blueprint(0, &long))) else {
        panic!("a blueprint line");
    };
    assert_eq!(name.chars().count(), NAME_MAX);
}

/// The game writes some names with quotes inside: read whole, also with extra spaces before
/// the colon.
#[test]
fn a_blueprint_name_with_quotes_is_read_whole() {
    for (raw, want) in [
        ("Mock-K9 \"Test Camo\" Rifle", "Mock-K9 \"Test Camo\" Rifle"),
        ("Mock Rifle \"Red\"", "Mock Rifle \"Red\""),
        ("Mock Compensator1  ", "Mock Compensator1"),
        (
            "Mock: Edition \"A\" [x] Rifle",
            "Mock: Edition \"A\" [x] Rifle",
        ),
    ] {
        assert_eq!(
            parse(body(&blueprint(0, raw))),
            Some(Line::Blueprint { name: want.into() }),
            "{raw}"
        );
    }
}

/// A text patch that puts notes under an item's name breaks the toast over several log lines:
/// the first line ends at the name. The lines after it, and another toast broken the same way,
/// name nothing.
#[test]
fn a_blueprint_toast_broken_over_lines_is_read_from_its_first_line() {
    let head = format!(
        "{}[Notice] <SHUDEvent_OnNotification> Added notification ",
        ts(0)
    );
    assert_eq!(
        parse(body(&format!("{head}\"Received Blueprint: Mock Module"))),
        Some(Line::Blueprint {
            name: "Mock Module".into()
        })
    );
    for rest in [
        format!("{}<EM3>WHERE TO GET</EM3>", ts(0)),
        format!(
            "{}<EM4>Reward:</EM4> Mock Contract [BP]: \" [130] to queue. New queue size: 3, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_X][Missions][Comms]",
            ts(0)
        ),
        format!("{}   \"Received Blueprint: Mock Module", ts(0)),
        format!(
            "{}[Notice] <UpdateNotificationItem> Notification \"Received Blueprint: Mock Module",
            ts(0)
        ),
        format!("{head}\"Contract Accepted: Mock Run"),
        format!("{head}\"Received Blueprint: "),
    ] {
        assert_eq!(parse(body(&rest)), None, "{rest}");
    }
}

#[test]
fn a_location_inventory_gives_its_place_up_to_60_characters() {
    assert_eq!(
        parse(body(&place(0, "Mock_Outpost"))),
        Some(Line::Place {
            place: "Mock_Outpost".into()
        })
    );
    assert!(parse(body(&place(0, &"P".repeat(60)))).is_some());
    assert_eq!(
        parse(body(&place(0, &"P".repeat(61)))),
        None,
        "61 characters"
    );
    assert_eq!(parse(body(&place(0, ""))), None, "empty");
    assert!(!format!("{:?}", parse(body(&place(0, "Mock_Outpost")))).contains("TestPilot"));
}

#[test]
fn arena_names_lose_ea_and_split_into_words() {
    assert_eq!(pretty_ea("EA_FreeFlight").as_deref(), Some("Free Flight"));
    assert_eq!(
        pretty_ea("EA_Jericho_Station").as_deref(),
        Some("Jericho Station")
    );
    assert_eq!(pretty_ea("EA_").as_deref(), None);
    assert_eq!(
        arena_map("EA_JerichoStation_FreeFlight", Some("EA_FreeFlight")),
        "EA_JerichoStation"
    );
    assert_eq!(arena_map("EA_Broken", Some("EA_FreeFlight")), "EA_Broken");
    assert_eq!(
        arena_map("EA_FreeFlight", Some("EA_FreeFlight")),
        "EA_FreeFlight"
    );
}

// ---- the fold -------------------------------------------------------------------------------

#[test]
fn blueprints_count_once_per_name_and_time() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            blueprint(30, "Mock Blueprint A"),
            blueprint(30, "Mock Blueprint A"),
            blueprint(40, "Mock Blueprint A"),
            blueprint(50, "Mock Blueprint B"),
        ],
    );
    let s = m.view(at(60)).summary;
    assert_eq!(s.blueprints, 3);
    assert_eq!(s.blueprint_names, ["Mock Blueprint B", "Mock Blueprint A"]);
    let kinds = s
        .timeline
        .iter()
        .filter(|e| e.kind == TimelineKind::Blueprint)
        .count();
    assert_eq!(kinds, 3);
}

#[test]
fn only_your_own_ship_counts_lost_or_disabled() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            seat(10, "AEGS_Gladius_000000000001"),
            destroyed(20, "AEGS_Gladius_000000000001", "AEGS_Gladius", 0, 1),
            destroyed(30, "AEGS_Gladius_000000000001", "AEGS_Gladius", 1, 2),
            // Another player's ship.
            destroyed(
                40,
                "DRAK_Cutlass_Black_000000000077",
                "DRAK_Cutlass_Black",
                0,
                2,
            ),
        ],
    );
    let s = m.view(at(60)).summary;
    assert_eq!((s.ships_lost, s.ships_disabled), (1, 1));
    let texts: Vec<&str> = s.timeline.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        texts[..2],
        [
            "Ship destroyed: AEGS Gladius",
            "Ship disabled: AEGS Gladius"
        ]
    );
    assert!(!texts.iter().any(|t| t.contains("Cutlass")));
}

#[test]
fn a_level_back_to_0_is_not_a_lost_ship() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            seat(10, "AEGS_Gladius_000000000001"),
            // Repaired (or a level we cannot read): no type, so neither lost nor disabled.
            destroyed(20, "AEGS_Gladius_000000000001", "AEGS_Gladius", 1, 0),
        ],
    );
    let s = m.view(at(60)).summary;
    assert_eq!((s.ships_lost, s.ships_disabled), (0, 0));
}

#[test]
fn a_death_is_only_a_respawn_after_a_corpse_list() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            spawned(10),
            // A corpse list alone is not your death.
            corpse(20),
        ],
    );
    log.end_poll(at(21));
    log.end_poll(at(22));
    assert_eq!(m.view(at(30)).summary.deaths, 0);
    fold(&mut log, &[corpse(40), spawned(60), spawned(300)]);
    let s = m.view(at(310)).summary;
    assert_eq!(s.deaths, 1, "the second respawn had no corpse list");
    assert_eq!(
        s.timeline
            .iter()
            .filter(|e| e.kind == TimelineKind::Death)
            .count(),
        1
    );
}

#[test]
fn shards_places_and_the_join_entries() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            place(10, "Mock_Outpost"),
        ],
    );
    let s = m.view(at(20)).summary;
    assert_eq!(s.last_place.as_deref(), Some("Mock Outpost"));
    assert_eq!(s.timeline[0].text, "Joined EUW1B · 010");
    assert_eq!(s.timeline[0].kind, TimelineKind::Join);
    fold(&mut log, &[shard_move(30, "pub_euw1b_1_020")]);
    let s = m.view(at(40)).summary;
    assert_eq!(s.shards, 2);
    assert_eq!(s.last_place, None, "a shard move clears the place");
    assert_eq!(s.timeline[0].text, "Moved to EUW1B · 020");
    // Off a shard, a location inventory is no place.
    fold(&mut log, &[dropped(50), place(55, "Mock_Station")]);
    let v = m.view(at(60));
    assert_eq!(v.place, MissionPlace::Menu);
    assert_eq!(v.summary.last_place, None);
    assert_eq!(v.summary.disconnects, 1);
    assert_eq!(v.summary.timeline[0].kind, TimelineKind::Disconnect);
    assert!(v.summary.timeline[0].text.starts_with("Dropped: Timed out"));
}

#[test]
fn a_new_connection_starts_the_summary_over() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            blueprint(10, "Mock Blueprint A"),
            dropped(20),
            join(30, "pub_euw1b_1_030"),
        ],
    );
    let s = m.view(at(40)).summary;
    assert_eq!((s.blueprints, s.shards, s.disconnects), (0, 1, 0));
    assert_eq!(s.timeline.len(), 1);
    assert_eq!(s.play_s, Some(10.0));
}

#[test]
fn accept_and_end_entries_only_on_the_pu() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            accept(10, "Mock Job"),
            end(70),
        ],
    );
    let s = m.view(at(80)).summary;
    let texts: Vec<&str> = s.timeline.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Complete: Mock Job",
            "Accepted: Mock Job",
            "Joined EUW1B · 010"
        ]
    );
    // At the menu (no join): counted, not in the timeline.
    let (mut log, m) = reader();
    fold(&mut log, &[started(0), accept(10, "Mock Job"), end(70)]);
    let v = m.view(at(80));
    assert_eq!(v.session.counts.complete, 1);
    assert!(v.summary.timeline.is_empty());
}

#[test]
fn the_timeline_is_capped_and_newest_first() {
    let (mut log, m) = reader();
    fold(&mut log, &[started(0), join(5, "pub_euw1b_1_010")]);
    for i in 0..70 {
        fold(
            &mut log,
            &[blueprint(10 + i, &format!("Mock Blueprint {i}"))],
        );
    }
    let s = m.view(at(100)).summary;
    assert_eq!(s.timeline.len(), TIMELINE_CAP);
    assert_eq!(s.timeline[0].text, "Blueprint: Mock Blueprint 69");
    assert!(s.timeline.windows(2).all(|w| w[0].t_ms >= w[1].t_ms));
    assert!(
        !s.timeline.iter().any(|e| e.kind == TimelineKind::Join),
        "the oldest went"
    );
}

#[test]
fn wallet_changes_within_2_s_are_one_entry() {
    let mut s = Summary::default();
    s.wallet(1_000, 500, None);
    s.wallet(2_500, 250, None);
    s.wallet(3_000, -100, None);
    s.wallet(6_000, 100, None);
    s.wallet(6_500, 900, Some("Mock Job"));
    let v = s.view(None, None, 0);
    let got: Vec<(TimelineKind, &str, Option<i64>)> = v
        .timeline
        .iter()
        .map(|e| (e.kind, e.text.as_str(), e.auec))
        .collect();
    assert_eq!(
        got,
        [
            (TimelineKind::Income, "Payout: Mock Job", Some(900)),
            (TimelineKind::Income, "Income", Some(100)),
            (TimelineKind::Spend, "Spent", Some(100)),
            (TimelineKind::Income, "Income", Some(750)),
        ]
    );
}

#[test]
fn per_hour_needs_15_minutes_of_play_and_a_net() {
    let s = Summary::default();
    assert_eq!(s.view(Some(899.0), Some(10_000), 0).rate_h, None);
    assert_eq!(s.view(Some(900.0), Some(10_000), 0).rate_h, Some(40_000));
    assert_eq!(s.view(Some(3600.0), None, 0).rate_h, None);
    assert_eq!(s.view(None, Some(10_000), 0).rate_h, None);
}

#[test]
fn the_play_time_ends_at_the_last_line_once_the_game_is_closed() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(60, "pub_euw1b_1_010"),
            place(120, "Mock_Outpost"),
        ],
    );
    assert_eq!(m.view(at(600)).summary.play_s, Some(540.0));
    m.game_closed_if(true);
    assert_eq!(m.view(at(900)).summary.play_s, Some(60.0));
}

#[test]
fn the_play_time_ends_at_the_leave_while_at_the_menu() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            join(60, "pub_euw1b_1_010"),
            loading(660, "Frontend_Main", "Frontend_Main"),
        ],
    );
    assert_eq!(m.view(at(7860)).summary.play_s, Some(600.0));
    // A disconnect ends it as well.
    fold(&mut log, &[join(8000, "pub_euw1b_1_011"), dropped(8300)]);
    assert_eq!(m.view(at(9999)).summary.play_s, Some(300.0));
    // Back on the PU: to now again.
    fold(&mut log, &[join(10_000, "pub_euw1b_1_012")]);
    assert_eq!(m.view(at(10_120)).summary.play_s, Some(120.0));
}

#[test]
fn an_arena_loading_screen_names_the_mode_and_the_map() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            loading(10, "EA_MockArena_MockMode", "EA_MockMode"),
        ],
    );
    let v = m.view(at(20));
    assert_eq!(v.place, MissionPlace::Arena);
    let a = v.summary.arena.expect("an arena");
    assert_eq!(
        (a.mode.as_deref(), a.map.as_deref(), a.since_ms),
        (Some("Mock Mode"), Some("Mock Arena"), Some(at(10)))
    );
    assert_eq!(
        v.summary.timeline[0].text,
        "Arena Commander: Mock Mode · Mock Arena"
    );
    // A non-EA rules value is no arena.
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[started(0), loading(10, "Stanton", "SC_Default")],
    );
    let v = m.view(at(20));
    assert_eq!(v.place, MissionPlace::Menu);
    assert!(v.summary.arena.is_none());
}

#[test]
fn arena_deaths_and_ships_count_for_the_match() {
    let (mut log, m) = reader();
    fold(
        &mut log,
        &[
            started(0),
            loading(10, "EA_MockArena_MockMode", "EA_MockMode"),
            seat(15, "AEGS_Gladius_000000000001"),
            spawned(16),
            destroyed(20, "AEGS_Gladius_000000000001", "AEGS_Gladius", 0, 2),
            corpse(25),
            spawned(30),
        ],
    );
    let a = m.view(at(40)).summary.arena.expect("an arena");
    assert_eq!((a.deaths, a.ships_lost), (1, 1));
}

#[test]
fn the_debug_values_are_served_while_fresh_and_score_the_health() {
    use crate::gamelog::missions::health::ServerNet;
    let (mut log, m) = reader();
    fold(&mut log, &[started(0), join(5, "pub_euw1b_1_010")]);
    let net = ServerNet {
        ping_ms: Some(450.0),
        packet_loss_pct: Some(0.2),
        server_fps: Some(28.5),
    };
    m.on_net(net, at(10));
    let v = m.view(at(20));
    assert_eq!(v.net, Some(net));
    assert_eq!(v.health.score, 85);
    assert_eq!(m.health(at(20)).score, 85, "the bridge's health too");
    let v = m.view(at(10) + crate::gamelog::missions::NET_FRESH_MS + 1);
    assert_eq!(v.net, None, "stale");
    assert_eq!(v.health.score, 100);
    m.on_net(ServerNet::default(), at(50));
    assert_eq!(m.view(at(51)).net, None, "none of the three");
}

#[test]
fn the_summary_debug_prints_no_name() {
    let mut s = Summary::default();
    s.blueprint(Some(1), "Mock Blueprint A");
    s.place("Mock_Outpost");
    let d = format!("{s:?}");
    assert!(!d.contains("Mock"), "{d}");
}

#[test]
fn the_mock_lines_fill_the_summary_and_the_arena_scene() {
    use crate::gamelog::mock;
    let now = BASE + 3_600_000;
    let (mut log, m) = reader();
    for l in mock::session_lines(now, false)
        .into_iter()
        .chain(mock::mission_lines(now))
        .chain(mock::summary_lines(now))
    {
        log.fold_line(&l);
    }
    let s = m.view(now).summary;
    assert_eq!(
        (
            s.blueprints,
            s.ships_lost,
            s.ships_disabled,
            s.deaths,
            s.shards
        ),
        (2, 1, 1, 1, 1)
    );
    assert_eq!(s.blueprint_names, ["Mock Blueprint A"]);
    assert_eq!(s.last_place.as_deref(), Some("Mock Outpost"));
    for k in [
        TimelineKind::Join,
        TimelineKind::Accept,
        TimelineKind::End,
        TimelineKind::Blueprint,
        TimelineKind::Death,
        TimelineKind::Ship,
    ] {
        assert!(s.timeline.iter().any(|e| e.kind == k), "{k:?}");
    }
    // The join comes first, so "this session" covers every run and payout of the mock.
    let joined = s
        .timeline
        .iter()
        .find(|e| e.kind == TimelineKind::Join)
        .and_then(|e| e.t_ms)
        .expect("a join");
    assert!(
        s.timeline
            .iter()
            .all(|e| e.t_ms.is_some_and(|t| t >= joined)),
        "{:?}",
        s.timeline
    );
    // Paid 12 500 for four runs (synthetic balances): mission income is all of it.
    for (ago, b) in [(2010, 1_000_000), (1990, 1_012_500), (1490, 1_025_000)] {
        m.on_balance(b, now - ago * 1000);
    }
    for (ago, b) in [(1130, 1_037_500), (492, 1_050_000)] {
        m.on_balance(b, now - ago * 1000);
    }
    let w = m.view(now).wallet;
    assert_eq!((w.income, w.mission_income), (Some(50_000), Some(50_000)));
    let stint = log.view("mock", true, 0).stint.expect("on the mock shard");
    assert_eq!(
        stint.instance,
        crate::gamelog::stints::node_hash(&format!("node_id={}", mock::MOCK_NODE))
    );
    let (mut log, m) = reader();
    fold(&mut log, &mock::arena_lines(now));
    let a = m.view(now).summary.arena.expect("the arena scene");
    assert_eq!(a.mode.as_deref(), Some("Mock Mode"));
    assert_eq!(a.map.as_deref(), Some("Mock Arena"));
}

#[test]
fn a_refinery_notice_is_a_timeline_entry() {
    let (mut log, m) = reader();
    let hud = |sec: i64, text: &str| {
        format!(
            "{}[Notice] <SHUDEvent_OnNotification> Added notification \"{text}: \" [2] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_X][Comms]",
            ts(sec)
        )
    };
    fold(
        &mut log,
        &[
            started(0),
            join(5, "pub_euw1b_1_010"),
            hud(
                10,
                "A Refinery Work Order has been Completed at Mock Station Two",
            ),
            hud(
                20,
                "2 Refinery Work Orders have been Completed at Mock Station Three",
            ),
        ],
    );
    let s = m.view(at(30)).summary;
    let r: Vec<(Option<i64>, &str)> = s
        .timeline
        .iter()
        .filter(|e| e.kind == TimelineKind::Refinery)
        .map(|e| (e.t_ms, e.text.as_str()))
        .collect();
    assert_eq!(
        r,
        [
            (Some(at(20)), "2 refinery orders ready: Mock Station Three"),
            (Some(at(10)), "Refinery order ready: Mock Station Two"),
        ]
    );
    assert!(s.timeline.iter().all(|e| e.auec.is_none()));
}
