//! Game.log signals and people: synthetic lines only (fake entity ids, TEST-NET addresses,
//! `TestPilot_*` handles).

use super::mock::{iso, session_lines};
use super::people::{clean_name, is_npc, toast_hits, valid_handle};
use super::signals::{ATC_HINT_MAX_MS, atc_name, classify_refinery, classify_zone};
use super::tail::Tail;
use super::*;
use std::io::Write;

const T0: i64 = 1_795_000_000_000;

fn at(ms: i64, body: &str) -> String {
    format!("<{}> {body}", iso(ms))
}

fn kinds(log: &GameLog) -> Vec<EventKind> {
    log.view("game_log", true, 0)
        .events
        .iter()
        .map(|e| e.kind)
        .collect()
}

fn nav(e: &str) -> String {
    format!(
        "[Notice] <Local Route Guard - Server Rerouted> [ItemNavigation][CL][1] | NOT AUTH | {e}[{e}]|CSCItemNavigation::PostInitialize::<lambda_1>::operator ()|FinalStop=0"
    )
}

fn hud(t: &str) -> String {
    format!(
        "[Notice] <SHUDEvent_OnNotification> Added notification \"{t}: \" [3] to queue. New queue size: 1"
    )
}

const TAIL_Q: &str =
    ": \" [1] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000]";

#[test]
fn time_stamps() {
    assert_eq!(parse_ts("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_ts("2000-03-01T00:00:00.5Z"), Some(951_868_800_500));
    assert_eq!(
        parse_ts("2026-11-21T12:34:56.789Z").map(iso),
        Some("2026-11-21T12:34:56.789Z".into())
    );
    assert_eq!(iso(T0).len(), 24);
    assert_eq!(parse_ts(&iso(T0)), Some(T0));
    for bad in [
        "",
        "2026-11-21",
        "2026-13-01T00:00:00Z",
        "2026-11-21T12:34:56",
        "2026-11-21T12:34:56.Z",
        "２０２６-11-21T12:34:56Z",
    ] {
        assert_eq!(parse_ts(bad), None, "{bad}");
    }
    assert_eq!(
        split_ts("<2026-11-21T00:00:00.000Z> body"),
        (Some("2026-11-21T00:00:00.000Z"), "body")
    );
    assert_eq!(split_ts("<Join PU> x"), (None, "<Join PU> x"));
}

#[test]
fn session_lines_build_the_session_without_addresses() {
    let mut log = GameLog::new(false);
    for l in [
        "Log started on Mon Nov 23 10:00:00 2026".to_owned(),
        "FileVersion: 5.0.202.1".into(),
        "Executable: D:\\Games\\StarCitizen\\PTU\\Bin64\\StarCitizen.exe".into(),
        at(
            T0,
            "[Trace] @session: 'aaaaaaaa-0000-0000-0000-000000000000'",
        ),
        at(
            T0,
            "[Notice] <AccountLoginQueueStatus> Queue: queue name pu - position 12 - eta (seconds) 90 [Login]",
        ),
        at(
            T0 + 1000,
            "[Notice] <AccountLoginQueueStatus> Queue: queue name pu - position 12 - eta (seconds) 80 [Login]",
        ),
        at(
            T0 + 2000,
            "[Notice] <Join PU> address[203.0.113.7] port[64090] shard[ptu_use1b_1_020] locationId[7] [Login]",
        ),
        at(
            T0 + 3000,
            "Loading screen for Stanton : abc closed after 10.0 seconds",
        ),
        at(T0 + 4000, "[Notice] <Hub> disconnected - status[3]"),
        at(T0 + 5000, "[Notice] <Hub> connected"),
        at(
            T0 + 6000,
            "[Notice] <Update Shard Id> New Shard Id: ptu_euw1a_2_007.",
        ),
        at(
            T0 + 7000,
            "[Notice] <Channel Disconnected> cause=1 reason=\"Timeout\" remoteAddr=203.0.113.7 gamerules=\"SC_Default\" uptime_secs=125.0",
        ),
        at(
            T0 + 7500,
            "[Notice] <Channel Disconnected> cause=1 reason=\"Timeout\" gamerules=\"SC_Default\"",
        ),
        at(
            T0 + 9000,
            "Loading screen for Frontend_Main : abc closed after 1.0 seconds",
        ),
    ] {
        log.fold_line(&l);
    }
    let v = log.view("game_log", true, 0);
    let s = &v.session;
    assert_eq!(s.channel.as_deref(), Some("PTU"));
    assert_eq!(s.build.as_deref(), Some("5.0.202.1"));
    assert_eq!(s.system.as_deref(), Some("Main menu"));
    assert_eq!(s.shard, None, "left the shard at the menu");
    assert_eq!(
        s.disconnects, 1,
        "the second channel's line is the same disconnect"
    );
    assert_eq!(s.last_disconnect_expected, Some(false));
    assert_eq!(s.queue_position, None, "cleared on join");
    use EventKind as K;
    assert_eq!(
        kinds(&log),
        [
            K::LogStarted,
            K::SessionQueue,
            K::SessionJoin,
            K::SessionSystem,
            K::SessionHubDown,
            K::SessionHubUp,
            K::SessionShardChange,
            K::SessionDropped,
            K::SessionLeave,
            K::SessionSystem
        ]
    );
    let e = &v.events;
    assert_eq!(e[2].detail, "ptu_use1b_1_020 (US East)");
    assert_eq!(e[6].detail, "ptu_euw1a_2_007 (EU West)");
    assert_eq!(e[7].detail, "Timeout (after 2m 05s)");
    let json = serde_json::to_string(&v).unwrap();
    for private in ["203.0.113.7", "64090", "aaaaaaaa"] {
        assert!(!json.contains(private), "{private} in {json}");
    }
}

#[test]
fn nearby_ships_burst_into_one_event_and_own_ships_are_excluded() {
    let mut log = GameLog::new(false);
    log.fold_line(&at(T0, "[Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1] releasing control token for 'RSI_Perseus_000000000001' [1]"));
    for e in [
        "DRAK_Corsair_000000000101",
        "DRAK_Corsair_000000000102",
        "ANVL_Lightning_F8C_Exec_000000000103",
        "RSI_Perseus_000000000001",
        "DRAK_Corsair_000000000101",
    ] {
        log.fold_line(&at(T0 + 1000, &nav(e)));
    }
    // A NULL ENTITY line has no class: skipped.
    log.fold_line(&at(T0 + 1000, "[Notice] <Local Route Guard - Server Rerouted> [ItemNavigation][CL][1] | NOT AUTH | NULL ENTITY|CSCItemNavigation::PostInitialize|x"));
    log.end_poll(T0);
    log.fold_line(&at(T0 + 1500, &nav("ORIG_300i_000000000104")));
    log.end_poll(T0 + 200);
    let v = log.view("game_log", true, 0);
    let ev: Vec<&LogEvent> = v
        .events
        .iter()
        .filter(|e| e.kind == EventKind::NearbyShip)
        .collect();
    assert_eq!(ev.len(), 1, "the second sighting waits for the rate limit");
    assert_eq!(
        ev[0].detail,
        "3 new ships: DRAK Corsair, ANVL Lightning F8C Exec"
    );
    log.end_poll(T0 + 1300);
    let v = log.view("game_log", true, 0);
    assert_eq!(v.events.last().unwrap().detail, "ORIG 300i");
    assert_eq!(v.signals.nearby_count, 4);
    assert_eq!(v.signals.nearby[0].class, "ORIG_300i");
    let corsair = v
        .signals
        .nearby
        .iter()
        .find(|n| n.class == "DRAK_Corsair")
        .unwrap();
    assert_eq!(corsair.count, 2);
    assert_eq!(v.signals.own_ship.as_ref().unwrap().display, "RSI Perseus");
    let json = serde_json::to_string(&v).unwrap();
    assert!(
        !json.contains("000000000101"),
        "entity ids stay inside: {json}"
    );
}

#[test]
fn quantum_route_arrival_and_location() {
    let mut log = GameLog::new(false);
    // Telemetry names the ship by class only (newer builds); the route line names its entity.
    log.set_telemetry_vehicle(Some("Mock Gladius"), Some("AEGS_Gladius"));
    let pipe = "[ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]";
    log.fold_line(&at(T0, &format!("[Notice] <Player Selected Quantum Target - Local> {pipe}|CSCItemNavigation::OnPlayerSelectedQuantumTarget|Player has selected point Mock_Dest_1 as their destination, routing locally [Team_X]")));
    log.fold_line(&at(T0, &format!("[Notice] <Player Selected Quantum Target - Local> {pipe}|CSCItemNavigation::OnPlayerSelectedQuantumTarget|Player has selected point Mock_Dest_1 as their destination, routing locally [Team_X]")));
    log.fold_line(&at(T0 + 10, &format!("[Notice] <Calculate Route> {pipe}|CSCItemNavigation::CalculateRoute|Successfully calculated route to Mock_Dest_1 fuel estimate 250.5 [Team_X]")));
    log.fold_line(&at(T0 + 10, &format!("[Notice] <Calculate Route> {pipe}|CSCItemNavigation::CalculateRoute|Projected Start Location is Mock Moon for route to destination Mock_Dest_1 [Team_X]")));
    let v = log.view("game_log", true, 0);
    assert_eq!(v.signals.qt.state, "routed");
    assert_eq!(v.signals.qt.destination.as_deref(), Some("Mock_Dest_1"));
    assert_eq!(v.signals.qt.fuel_estimate, Some(250.5));
    assert_eq!(v.signals.location.as_deref(), Some("Mock Moon"));
    assert_eq!(
        kinds(&log),
        [EventKind::QtRoute],
        "a re-plan to the same point is one route"
    );
    log.fold_line(&at(T0 + 60_000, &format!("[Notice] <Quantum Drive Arrived - Arrived at Final Destination> {pipe}|CSCItemNavigation::OnQuantumDriveArrived|arrived")));
    log.fold_line(&at(T0 + 61_000, "[Notice] <Quantum Drive Arrived - Arrived at Final Destination> [ItemNavigation][CL][1] | NOT AUTH | MISC_Freelancer_000000000014[000000000014]|CSCItemNavigation::OnQuantumDriveArrived|arrived"));
    let v = log.view("game_log", true, 0);
    assert_eq!(v.signals.qt.state, "idle");
    assert_eq!(v.signals.qt.last_arrival.as_deref(), Some("Mock_Dest_1"));
    let d: Vec<&str> = v.events.iter().map(|e| e.detail.as_str()).collect();
    assert_eq!(d[1], "You (AEGS Gladius) arrived at Mock_Dest_1");
    assert_eq!(d[2], "MISC Freelancer arrived from quantum");
    assert_eq!(
        v.signals.nearby_count, 1,
        "another ship's arrival is a sighting; yours is not"
    );
    // A route without arrival times out (no abort line).
    log.fold_line(&at(T0 + 70_000, &format!("[Notice] <Player Selected Quantum Target - Local> {pipe}|CSCItemNavigation::OnPlayerSelectedQuantumTarget|Player has selected point Mock_Dest_2 as their destination, routing locally")));
    log.fold_line(&at(
        T0 + 70_000 + 11 * 60_000,
        &hud("Hangar Request Completed"),
    ));
    assert_eq!(log.view("game_log", true, 0).signals.qt.state, "idle");
}

#[test]
fn zones() {
    assert_eq!(
        classify_zone("Entering Armistice Zone - Combat Prohibited: ")
            .unwrap()
            .0,
        "armistice"
    );
    assert_eq!(
        classify_zone("Leaving Armistice Zone - Caution Advised")
            .unwrap()
            .2,
        Some(false)
    );
    let (k, _, _, j) = classify_zone("Entered Ungoverned Jurisdiction: ").unwrap();
    assert_eq!((k, j.as_deref()), ("ungoverned", Some("Ungoverned")));
    let (k, _, _, j) = classify_zone("Entered Mock Alliance Jurisdiction").unwrap();
    assert_eq!((k, j.as_deref()), ("jurisdiction", Some("Mock Alliance")));
    assert_eq!(
        classify_zone("Entered Monitored Space").unwrap().0,
        "monitored"
    );
    assert!(classify_zone("Hangar Request Completed").is_none());
    assert!(classify_zone("Entered the hangar").is_none());
    let mut log = GameLog::new(false);
    log.fold_line(&at(T0, &hud("Entering Armistice Zone - Combat Prohibited")));
    log.fold_line(&at(
        T0 + 1,
        &hud("Entering Armistice Zone - Combat Prohibited"),
    ));
    log.fold_line(&at(T0 + 2, &hud("Entered Monitored Space")));
    let v = log.view("game_log", true, 0);
    assert!(v.signals.armistice, "only Leaving Armistice clears it");
    assert_eq!(v.signals.zone.unwrap().kind, "monitored");
    assert_eq!(kinds(&log), [EventKind::Zone, EventKind::Zone]);
}

#[test]
fn refinery_notices() {
    assert_eq!(
        classify_refinery("A Refinery Work Order has been Completed at Mock Station Two: "),
        Some((1, "Mock Station Two".into()))
    );
    // UNVERIFIED shape (a guess from the wording): read the same way.
    assert_eq!(
        classify_refinery("3 Refinery Work Orders have been Completed at Mock-L1 Station"),
        Some((3, "Mock-L1 Station".into()))
    );
    assert_eq!(
        classify_refinery("a refinery work order has been completed at mock station"),
        Some((1, "mock station".into()))
    );
    for bad in [
        "",
        "Refinery Work Order has been Completed at Mock Station",
        "A Refinery Work Order has been Completed at X",
        "A Refinery Work Order has been Started at Mock Station",
        "0 Refinery Work Orders have been Completed at Mock Station",
        "1234 Refinery Work Orders have been Completed at Mock Station",
        "Entering Armistice Zone - Combat Prohibited",
        &format!(
            "A Refinery Work Order has been Completed at {}",
            "x".repeat(81)
        ),
    ] {
        assert_eq!(classify_refinery(bad), None, "{bad}");
    }
    let mut log = GameLog::new(false);
    log.fold_line(&at(
        T0,
        &hud("A Refinery Work Order has been Completed at Mock Station Two"),
    ));
    // The game's own repeats of the same notice (not an `Added notification` line) are not read.
    log.fold_line(&at(T0 + 1, "[Notice] <UpdateNotificationItem> Notification \"A Refinery Work Order has been Completed at Mock Station Two: \" [3], Action: Next"));
    log.fold_line(&at(
        T0 + 2,
        &hud("2 Refinery Work Orders have been Completed at Mock Station Three"),
    ));
    let v = log.view("game_log", true, 0);
    assert_eq!(
        kinds(&log),
        [EventKind::RefineryDone, EventKind::RefineryDone]
    );
    assert_eq!(
        v.events[0].detail,
        "Refinery work order ready at Mock Station Two"
    );
    assert_eq!(
        v.events[0].data,
        Some(EventData::RefineryDone {
            count: 1,
            station: "Mock Station Two".into()
        })
    );
    assert_eq!(
        v.events[1].detail,
        "2 refinery work orders ready at Mock Station Three"
    );
    // Not a zone notice: the zone and armistice state are untouched.
    assert!(v.signals.zone.is_none() && !v.signals.armistice);
    let json = serde_json::to_string(&v.events[1]).unwrap();
    assert!(json.contains("\"type\":\"refinery_done\""), "{json}");
}

/// A notice text holding quotes is read up to the quote before the toast id, not the first.
#[test]
fn notice_texts_with_quotes_are_read_whole() {
    let mut log = GameLog::new(false);
    log.fold_line(&at(
        T0,
        &hud("A Refinery Work Order has been Completed at Mock \"Q\" Station"),
    ));
    log.fold_line(&at(
        T0 + 1,
        &hud("Entering Mock \"Quiet\" Armistice Zone - Combat Prohibited"),
    ));
    let v = log.view("game_log", true, 0);
    assert_eq!(
        v.events[0].data,
        Some(EventData::RefineryDone {
            count: 1,
            station: "Mock \"Q\" Station".into()
        })
    );
    let zone = v.signals.zone.unwrap();
    assert_eq!(
        zone.text,
        "Entering Mock \"Quiet\" Armistice Zone - Combat Prohibited"
    );
    assert!(v.signals.armistice);
}

fn atc(module: &str) -> String {
    format!(
        "[Notice] <Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon: Update bubble created for communication connection '000000000091' on channel '0' for TestPilot_Self [000000000092] to track their communication partner {module} [000000000093] [Team_CoreGameplayFeatures][Comms]"
    )
}

#[test]
fn atc_names_are_read_from_the_module_name() {
    assert_eq!(
        atc_name("AImodule_ATC_MockHaven_000000000001").as_deref(),
        Some("Mock Haven")
    );
    assert_eq!(
        atc_name("AImodule_ATC_MockCityATC01_000000000001").as_deref(),
        Some("Mock City")
    );
    assert_eq!(
        atc_name("AImodule_ATC_NewMockATC02_000000000001").as_deref(),
        Some("New Mock")
    );
    // Digits go only with the `ATC` suffix: a name ending in digits keeps them.
    assert_eq!(
        atc_name("AImodule_ATC_Mock18_000000000001").as_deref(),
        atc_name("AImodule_ATC_Mock18ATC01_000000000001").as_deref(),
    );
    assert!(
        atc_name("AImodule_ATC_Mock18_000000000001").is_some_and(|n| n.contains("18")),
        "{:?}",
        atc_name("AImodule_ATC_Mock18_000000000001")
    );
    assert_eq!(
        atc_name("AImodule_ATC_Mock_Port_ATC_01_000000000001").as_deref(),
        Some("Mock Port")
    );
    for none in [
        "AImodule_ATC_000000000001",
        "AImodule_ATC_SystemATC01_000000000001",
        "AImodule_ATC_",
        "AImodule_Other_MockHaven_000000000001",
        "MockHaven",
    ] {
        assert_eq!(atc_name(none), None, "{none}");
    }
}

#[test]
fn the_atc_hint_and_when_it_ends() {
    let mut log = GameLog::new(true);
    let hint = |log: &GameLog| {
        log.view("game_log", true, 0)
            .signals
            .atc
            .map(|a| (a.name, a.since_ms))
    };
    log.fold_line(&at(T0, &atc("AImodule_ATC_MockHaven_000000000001")));
    assert_eq!(hint(&log), Some(("Mock Haven".into(), Some(T0))));
    assert!(kinds(&log).is_empty(), "a hint, not an event");
    // The stop line and an ATC without a name change nothing; another named one replaces it.
    log.fold_line(&at(T0 + 1000, "[Notice] <Connection Flow> CSCCommsComponent::DoStopCommunicationCommon: Update bubble removed for communication connection '000000000091' on channel '0' for TestPilot_Self [000000000092] to track their communication partner AImodule_ATC_MockHaven_000000000001 [000000000001]"));
    log.fold_line(&at(T0 + 2000, &atc("AImodule_ATC_000000000002")));
    assert_eq!(hint(&log).unwrap().0, "Mock Haven");
    log.fold_line(&at(
        T0 + 3000,
        &atc("AImodule_ATC_MockCityATC01_000000000003"),
    ));
    assert_eq!(hint(&log), Some(("Mock City".into(), Some(T0 + 3000))));
    // The handle in the line is never kept with the hint.
    let json = serde_json::to_string(&log.view("game_log", true, 0).signals).unwrap();
    assert!(
        !json.contains("TestPilot") && !json.contains("000000000003"),
        "{json}"
    );
    // Entering an armistice zone keeps it, leaving one ends it.
    log.fold_line(&at(
        T0 + 4000,
        &hud("Entering Armistice Zone - Combat Prohibited"),
    ));
    assert!(hint(&log).is_some());
    log.fold_line(&at(
        T0 + 5000,
        &hud("Leaving Armistice Zone - Caution Advised"),
    ));
    assert_eq!(hint(&log), None);
    // A quantum route of yours ends it.
    log.fold_line(&at(T0 + 6000, &atc("AImodule_ATC_MockHaven_000000000001")));
    let pipe = "[ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]";
    log.fold_line(&at(T0 + 7000, &format!("[Notice] <Player Selected Quantum Target - Local> {pipe}|CSCItemNavigation::OnPlayerSelectedQuantumTarget|Player has selected point Mock_Dest_1 as their destination, routing locally")));
    assert_eq!(hint(&log), None);
    // Another ship's arrival keeps a new hint; your own arrival ends it.
    log.set_telemetry_vehicle(Some("Mock Gladius"), Some("AEGS_Gladius"));
    log.fold_line(&at(T0 + 7100, &atc("AImodule_ATC_MockHaven_000000000001")));
    log.fold_line(&at(T0 + 7200, "[Notice] <Quantum Drive Arrived - Arrived at Final Destination> [ItemNavigation][CL][1] | NOT AUTH | MISC_Freelancer_000000000014[000000000014]|CSCItemNavigation::OnQuantumDriveArrived|arrived"));
    assert!(hint(&log).is_some());
    log.fold_line(&at(T0 + 7300, &format!("[Notice] <Quantum Drive Arrived - Arrived at Final Destination> {pipe}|CSCItemNavigation::OnQuantumDriveArrived|arrived")));
    assert_eq!(hint(&log), None);
    // So does a new shard.
    log.fold_line(&at(T0 + 8000, &atc("AImodule_ATC_MockHaven_000000000001")));
    log.fold_line(&at(T0 + 9000, "[Notice] <Join PU> address[203.0.113.10] port[64000] shard[mock_use1b_0_002] locationId[0] [Team_GameServices][Login]"));
    assert_eq!(hint(&log), None);
    // The login spawn keeps it; a respawn (you regenerated elsewhere) ends it.
    log.fold_line(&at(T0 + 9100, &atc("AImodule_ATC_MockHaven_000000000001")));
    log.fold_line(&at(T0 + 9200, SPAWNED));
    assert!(hint(&log).is_some());
    log.fold_line(&at(T0 + 9300, SPAWNED));
    assert_eq!(hint(&log), None);
    // And time: past the limit (log time) it is no longer shown.
    log.fold_line(&at(
        T0 + 10_000,
        &atc("AImodule_ATC_MockHaven_000000000001"),
    ));
    log.fold_line(&at(
        T0 + 10_000 + ATC_HINT_MAX_MS,
        &hud("Hangar Request Completed"),
    ));
    assert!(hint(&log).is_some());
    log.fold_line(&at(
        T0 + 10_001 + ATC_HINT_MAX_MS,
        &hud("Hangar Request Completed"),
    ));
    assert_eq!(hint(&log), None);
}

fn corpse(log: &mut GameLog, ms: i64, n: u32) {
    for i in 0..n {
        log.fold_line(&at(ms + i64::from(i), &format!("[Notice] <Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]> Item 'mock_{i}_00000000009{i} - Class(mock_{i})', Recorded data is: Port Name 'Body_ItemPort'")));
    }
}

const SPAWNED: &str = "[Notice] [CSessionManager::OnClientSpawned] Spawned! [Team_GameServices]";

#[test]
fn a_corpse_followed_by_your_respawn_is_a_death() {
    let mut log = GameLog::new(false);
    log.fold_line(&at(T0, SPAWNED));
    corpse(&mut log, T0 + 10_000, 3);
    log.end_poll(T0); // touched this poll
    log.end_poll(T0); // idle poll closes the list
    // Another corpse far from any respawn of yours: not your death.
    corpse(&mut log, T0 + 100_000, 2);
    corpse(&mut log, T0 + 200_000, 4); // a new list: the previous one closes
    log.fold_line(&at(T0 + 230_000, SPAWNED));
    let v = log.view("game_log", true, 0);
    use EventKind as K;
    assert_eq!(
        kinds(&log),
        [
            K::Spawned,
            K::CorpseItems,
            K::CorpseItems,
            K::CorpseItems,
            K::Respawned
        ]
    );
    assert_eq!(v.events[1].detail, "Corpse nearby: 3 items (owner unknown)");
    assert_eq!(
        v.events[4].detail,
        "Respawned after a death (4 items left on the body)"
    );
    assert_eq!((v.signals.deaths, v.signals.respawns), (1, 1));
    // A respawn long after the last corpse: a respawn, not a counted death.
    corpse(&mut log, T0 + 300_000, 1);
    log.end_poll(T0);
    log.end_poll(T0);
    log.fold_line(&at(T0 + 500_000, SPAWNED));
    let v = log.view("game_log", true, 0);
    assert_eq!(v.events.last().unwrap().detail, "Respawned");
    assert_eq!((v.signals.deaths, v.signals.respawns), (1, 2));
    // A new shard: the next spawn is a login again; the counts stay for the file.
    log.fold_line(&at(
        T0 + 600_000,
        "[Notice] <Join PU> address[203.0.113.1] port[1] shard[pub_use1b_1_002]",
    ));
    log.fold_line(&at(T0 + 610_000, SPAWNED));
    let v = log.view("game_log", true, 0);
    assert_eq!(v.events.last().unwrap().kind, K::Spawned);
    assert_eq!(v.signals.deaths, 1);
}

#[test]
fn vehicle_destroyed_names_no_one_in_events() {
    let mut log = GameLog::new(true);
    log.fold_line(&at(T0, "[Notice] <Vehicle Destroyed> Vehicle 'ANVL_Arrow_000000000032' [000000000032] class 'ANVL_Arrow' (owner player [000000000042], driver [0]) destroyed: reason [Combat] level [0] -> [1] flags [0] killer 'TestPilot_D' [000000000043] authority [0] [Team_X][Vehicle]"));
    let v = log.view("game_log", true, 0);
    assert_eq!(
        v.events[0].detail,
        "ANVL Arrow nearby was disabled (Combat)"
    );
    assert_eq!(v.signals.vehicles_destroyed, 1);
    let ev = serde_json::to_string(&v.events).unwrap();
    assert!(!ev.contains("TestPilot"), "{ev}");
    let p = v.people.unwrap();
    assert_eq!(p.people[0].name, "TestPilot_D");
    assert_eq!(p.people[0].relation, "nearby");
}

#[test]
fn names_and_npcs() {
    for npc in [
        "",
        "none",
        "PU_Pilots-Human",
        "AI_Guard",
        "Citizen-12",
        "Pilot_123456",
    ] {
        assert!(is_npc(npc), "{npc}");
    }
    for real in ["TestPilot_A", "Test-Pilot", "AB_12345"] {
        assert!(!is_npc(real), "{real}");
    }
    assert!(clean_name("x'y").is_none());
    assert!(clean_name(&"a".repeat(65)).is_none());
    assert!(valid_handle("TestPilot_A") && !valid_handle("Test Pilot") && !valid_handle("a"));
}

#[test]
fn toast_rules() {
    let h = toast_hits("You have joined channel 'Drake Cutlass Black : TestPilot_Own'.");
    assert_eq!(
        (h[0].0, h[0].1, h[0].3),
        ("crew", "TestPilot_Own", Some("Drake Cutlass Black"))
    );
    let h = toast_hits("New Member Joined\nTestPilot_B has joined the party.");
    assert_eq!((h[0].0, h[0].1), ("party", "TestPilot_B"));
    let h = toast_hits("Member Left\nTestPilot_B has left the party.");
    assert_eq!(h[0].4, Some(true));
    assert!(
        toast_hits("You have joined\nparty").is_empty(),
        "the literal word party is no leader"
    );
    let h = toast_hits("New Party Leader\nTestPilot_L is now party leader.");
    assert!(h[0].5);
    let h = toast_hits("Quantum Travel Calibration Started By TestPilot_C");
    assert_eq!((h[0].0, h[0].1), ("party_likely", "TestPilot_C"));
    let h = toast_hits("Party\nTestPilot_E disconnected.");
    assert_eq!(h[0].1, "TestPilot_E");
    let h = toast_hits("TestPilot_F has joined the channel 'Cutlass : TestPilot_G'.");
    assert_eq!((h[0].1, h[1].1), ("TestPilot_F", "TestPilot_G"));
    let h = toast_hits("Incoming\nTestPilot_H has started to QT to your current location.");
    assert_eq!(h[0].1, "TestPilot_H");
    // Not under their titles: ignored.
    assert!(toast_hits("Something\nTestPilot_B has joined the party.").is_empty());
}

#[test]
fn a_login_line_quoted_inside_another_line_is_not_you() {
    let mut log = GameLog::new(true);
    let fake = "<AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 6666 - accountId 1 - name Evil_Pilot - state STATE_CURRENT";
    for body in [
        "[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name TestPilot_Self - state STATE_CURRENT [Login]".to_owned(),
        format!("[Notice] <Voice> Joined channel=\"{fake}\" id 5"),
        format!("TestPilot_X has joined '{fake}'."),
    ] {
        log.fold_line(&at(T0, &body));
    }
    let p = log.view("game_log", true, 0).people.unwrap();
    assert_eq!(p.self_name.as_deref(), Some("TestPilot_Self"));
    assert_eq!(log.handles(), ["TestPilot_Self"]);
}

#[test]
fn other_self_markers_quoted_inside_another_line_are_not_you() {
    let mut log = GameLog::new(true);
    for body in [
        "[Notice] <Voice> Joined channel=\"User Login Success - Handle[Evil_A]\" id 5",
        "[Notice] <Voice> channel 'Fully authenticated : handle[Evil_B]'",
        "[Notice] <Voice> channel 'destinations received for player [Evil_C]'",
        "[Notice] <Voice> channel 'ClearDriver: Local client node [6666]'",
        "TestPilot_X has joined 'User Login Success - Handle[Evil_D]'.",
    ] {
        log.fold_line(&at(T0, body));
    }
    let p = log.view("game_log", true, 0).people.unwrap();
    assert_eq!(p.self_name, None);
    assert!(log.handles().is_empty(), "{:?}", log.handles());
    // A toast start quoted inside another line starts no toast.
    log.fold_line(&at(
        T0,
        &format!("[Notice] <Voice> channel '<SHUDEvent_OnNotification> Added notification \"Quantum Travel Calibration Started By TestPilot_Q{TAIL_Q}'"),
    ));
    assert!(log.handles().is_empty(), "{:?}", log.handles());
    // 6666 did not become your id: a killer with it is someone else.
    log.fold_line(&at(T0, "[Notice] <Vehicle Destroyed> Vehicle 'ANVL_Arrow_000000000032' [000000000032] class 'ANVL_Arrow' (owner player [55], driver [0]) destroyed: reason [Combat] level [0] -> [2] flags [0] killer 'TestPilot_K' [6666] authority [0]"));
    assert_eq!(log.handles(), ["TestPilot_K"]);
    log.clear_people();
    // The real lines still count, SPAM-throttled ones too.
    log.fold_line(&at(T0, "[SPAM 3][Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1001] releasing control token for 'RSI_Perseus_000000000001' [1]"));
    log.fold_line(&at(T0, "[Notice] <Legacy login response> [CIG-net] User Login Success - Handle[TestPilot_Self] - Time[1]"));
    log.fold_line(&at(T0, "[Notice] <Vehicle Destroyed> Vehicle 'ANVL_Arrow_000000000033' [000000000033] class 'ANVL_Arrow' (owner player [56], driver [0]) destroyed: reason [Combat] level [0] -> [2] flags [0] killer 'TestPilot_Alt' [1001] authority [0]"));
    assert_eq!(log.handles(), ["TestPilot_Self"]);
}

#[test]
fn spam_throttled_login_line_is_you() {
    for spam in ["[SPAM 3]", "[SPAM 3] "] {
        let mut log = GameLog::new(true);
        log.fold_line(&at(T0, &format!("{spam}[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name TestPilot_Self - state STATE_CURRENT [Login]")));
        let p = log.view("game_log", true, 0).people.unwrap();
        assert_eq!(p.self_name.as_deref(), Some("TestPilot_Self"), "{spam}");
    }
    // A SPAM-throttled toast start still opens a toast.
    let mut log = GameLog::new(true);
    log.fold_line(&at(
        T0,
        "[SPAM 3] [Notice] <SHUDEvent_OnNotification> Added notification \"New Member Joined",
    ));
    log.fold_line(&at(
        T0,
        &format!("TestPilot_B has joined the party.{TAIL_Q}"),
    ));
    assert_eq!(log.handles(), ["TestPilot_B"]);
}

#[test]
fn people_from_multi_line_toasts_across_reads_and_self_is_never_listed() {
    let mut log = GameLog::new(true);
    let note = "[Notice] <SHUDEvent_OnNotification> Added notification \"";
    let text = [
        at(T0, "[Notice] <Legacy login response> [CIG-net] User Login Success - Handle[TestPilot_Self] - Time[1]"),
        at(T0, "[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name TestPilot_Self - state STATE_CURRENT [Login]"),
        at(T0 + 1, &format!("{note}New Member Joined")),
        at(T0 + 1, &format!("TestPilot_B has joined the party.{TAIL_Q}")),
        at(T0 + 2, &format!("{note}Quantum Travel Calibration Started By TestPilot_Self{TAIL_Q}")),
        at(T0 + 3, &format!("{note}Quantum Travel Calibration Started By PU_Pilot{TAIL_Q}")),
        // A toast interrupted by a tagged line: dropped.
        at(T0 + 4, &format!("{note}New Member Joined")),
        at(T0 + 4, "[Notice] <Other> something"),
        at(T0 + 4, &format!("TestPilot_X has joined the party.{TAIL_Q}")),
        at(T0 + 5, &format!("{note}You have joined channel 'Drake Cutlass Black : TestPilot_Lead'.{TAIL_Q}")),
    ]
    .join("\r\n")
        + "\r\n";
    // Split inside a line and between the two lines of a toast.
    let bytes = text.as_bytes();
    let cut = text.find("TestPilot_B has").unwrap() + 4;
    log.feed_bytes(&bytes[..cut]);
    log.end_poll(T0);
    log.feed_bytes(&bytes[cut..]);
    let p = log.view("game_log", true, 0).people.unwrap();
    let names: Vec<&str> = p.people.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(
        names,
        ["TestPilot_Lead", "TestPilot_B"],
        "crew first, then party"
    );
    assert_eq!(p.self_name.as_deref(), Some("TestPilot_Self"));
    assert_eq!(p.people[0].ship.as_deref(), Some("Drake Cutlass Black"));
    assert_eq!((p.counts.crew, p.counts.party, p.counts.total), (1, 1, 2));
    let mut redact = log.handles();
    redact.sort();
    assert_eq!(redact, ["TestPilot_B", "TestPilot_Lead", "TestPilot_Self"]);
    // Clear: everyone goes, you stay known (a later line naming you is still not listed).
    log.clear_people();
    log.fold_line(&at(
        T0 + 6,
        &format!("{note}Quantum Travel Calibration Started By TestPilot_Self{TAIL_Q}"),
    ));
    let p = log.view("game_log", true, 0).people.unwrap();
    assert!(p.people.is_empty());
    assert_eq!(p.self_name.as_deref(), Some("TestPilot_Self"));
}

#[test]
fn killers_and_victims_and_the_shard_clears_nearby_people() {
    let mut log = GameLog::new(true);
    let vd = |owner: &str, killer: &str, kid: &str| {
        format!(
            "[Notice] <Vehicle Destroyed> Vehicle 'ANVL_Arrow_000000000032' [000000000032] class 'ANVL_Arrow' (owner player [{owner}], driver [0]) destroyed: reason [Combat] level [0] -> [2] flags [0] killer '{killer}' [{kid}] authority [0]"
        )
    };
    // The victim (owner 55) is not named yet; later 55 kills someone and is named.
    log.fold_line(&at(T0, &vd("55", "TestPilot_K", "66")));
    log.fold_line(&at(T0 + 1, &vd("0", "TestPilot_V", "55")));
    log.fold_line(&at(T0 + 2, &vd("55", "PU_Criminal_000000000043", "77")));
    let p = log.view("game_log", true, 0).people.unwrap();
    let mut names: Vec<&str> = p.people.iter().map(|x| x.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["TestPilot_K", "TestPilot_V"]);
    assert_eq!(p.counts.nearby, 2);
    log.fold_line(&at(
        T0 + 3,
        "[Notice] <Join PU> address[203.0.113.1] port[1] shard[pub_use1b_1_002]",
    ));
    assert!(
        log.view("game_log", true, 0)
            .people
            .unwrap()
            .people
            .is_empty()
    );
}

#[test]
fn people_off_keeps_no_handle() {
    let mut log = GameLog::new(false);
    for l in session_lines(T0, true) {
        log.fold_line(&l);
    }
    let v = log.view("mock", false, 0);
    assert!(v.people.is_none());
    assert!(log.handles().is_empty());
    let json = serde_json::to_string(&v).unwrap();
    assert!(!json.contains("TestPilot"), "{json}");
}

#[test]
fn the_mock_session_has_every_kind_of_signal() {
    let mut log = GameLog::new(true);
    for l in session_lines(T0, true) {
        log.fold_line(&l);
    }
    log.end_poll(T0);
    let v = log.view("mock", false, 0);
    assert_eq!(v.session.channel.as_deref(), Some("PTU"));
    assert_eq!(v.session.system.as_deref(), Some("Stanton"));
    assert_eq!(v.signals.deaths, 1);
    assert_eq!(
        v.signals.qt.last_arrival.as_deref(),
        Some("Mock_Station_Alpha")
    );
    assert_eq!(v.signals.location.as_deref(), Some("Mock Planet One"));
    assert_eq!(v.signals.own_ship.as_ref().unwrap().class, "AEGS_Gladius");
    assert_eq!(v.signals.atc.as_ref().unwrap().name, "Mock Port");
    let p = v.people.unwrap();
    assert_eq!(p.counts.total, 4, "{:?}", p.people);
    assert_eq!(p.self_name.as_deref(), Some("TestPilot_Self"));
    use EventKind as K;
    for k in [
        K::LogStarted,
        K::SessionJoin,
        K::Zone,
        K::NearbyShip,
        K::QtRoute,
        K::QtArrived,
        K::VehicleDestroyed,
        K::VehicleReleased,
        K::CorpseItems,
        K::Respawned,
        K::RefineryDone,
    ] {
        assert!(v.events.iter().any(|e| e.kind == k), "{k:?}");
    }
}

#[test]
fn events_are_bounded() {
    let mut log = GameLog::new(false);
    for i in 0..(EVENTS_CAP as i64 + 50) {
        let text = if i % 2 == 0 {
            "Entered Monitored Space"
        } else {
            "Entering Armistice Zone"
        };
        log.fold_line(&at(T0 + i, &hud(text)));
    }
    let v = log.view("game_log", true, 0);
    assert_eq!(v.events.len(), EVENTS_CAP);
    assert_eq!(v.events[0].seq, 51);
    // Ships: at most ENTITY_CAP remembered.
    for i in 0..(signals::ENTITY_CAP + 10) {
        log.fold_line(&at(T0, &nav(&format!("MOCK_Ship_{:012}", 1000 + i))));
    }
    assert_eq!(
        log.view("game_log", true, 0).signals.nearby_count as usize,
        signals::ENTITY_CAP
    );
    // A huge "line" is dropped, the next one still parses.
    let mut big = vec![b'x'; LINE_MAX + 10];
    big.extend_from_slice(b"\n");
    log.feed_bytes(&big);
    log.feed_bytes(format!("{}\n", at(T0, &hud("Entered Monitored Space"))).as_bytes());
    assert_eq!(
        log.view("game_log", true, 0).events.last().unwrap().detail,
        "Entered Monitored Space"
    );
}

// ---- the tail ---------------------------------------------------------------------------

fn append(path: &std::path::Path, text: &str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

/// Replace a file (retrying while Windows still reports the old handle as busy).
fn replace(path: &std::path::Path, text: &str) {
    for i in 0..50 {
        match std::fs::write(path, text) {
            Ok(()) => return,
            Err(_) if i < 49 => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => panic!("{e}"),
        }
    }
}

#[test]
fn tail_reads_only_new_bytes_and_handles_truncation_and_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let ch = dir.path().join("PTU");
    std::fs::create_dir(&ch).unwrap();
    let mut tail = Tail::for_channel(&ch);
    let mut log = GameLog::new(false);
    // No Game.log yet.
    assert!(!tail.step(&mut log, T0));
    assert!(!tail.found);
    // Lower-case on disk: found in its own spelling.
    let path = ch.join("game.log");
    let first = format!(
        "Log started on A\n{}\n",
        at(T0, &hud("Entered Monitored Space"))
    );
    append(&path, &first);
    assert!(tail.step(&mut log, T0));
    assert!(tail.found);
    assert_eq!(log.view("game_log", true, 0).events.len(), 2);
    // A partial line waits for its newline.
    let line = at(T0 + 1, &hud("Entering Armistice Zone"));
    append(&path, &line[..20]);
    tail.step(&mut log, T0);
    assert_eq!(log.view("game_log", true, 0).events.len(), 2);
    append(&path, &format!("{}\n", &line[20..]));
    tail.step(&mut log, T0);
    assert_eq!(log.view("game_log", true, 0).events.len(), 3);
    // Nothing new: nothing read.
    assert!(!tail.step(&mut log, T0));
    // Truncated and rewritten shorter (a new launch): read again from the start.
    replace(
        &path,
        &format!(
            "Log started on B\n{}\n",
            at(T0, &hud("Entered Monitored Space"))
        ),
    );
    assert!(tail.step(&mut log, T0));
    assert_eq!(tail.rotations, 1);
    let v = log.view("game_log", true, tail.rotations);
    assert_eq!(v.events.len(), 2, "{:?}", v.events);
    assert_eq!(v.session.log_started.as_deref(), Some("B"));
    // Same size, different head (rewritten in place): also a new file.
    let same_len = std::fs::metadata(&path).unwrap().len() as usize;
    let mut other = format!(
        "Log started on C\n{}\n",
        at(T0, &hud("Entered Monitored Space"))
    );
    other.truncate(same_len);
    replace(&path, &other);
    tail.step(&mut log, T0);
    assert_eq!(tail.rotations, 2);
    // Gone (moved to logbackups/): the session ends; a new file is read from its start.
    std::fs::create_dir(ch.join("logbackups")).unwrap();
    let mut moved = false;
    for _ in 0..50 {
        if std::fs::rename(&path, ch.join("logbackups").join("old.log")).is_ok() {
            moved = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(moved, "the tail holds no handle between polls");
    assert!(tail.step(&mut log, T0));
    assert!(!tail.found);
    assert!(log.view("game_log", false, 0).events.is_empty());
    append(&ch.join("Game.log"), "Log started on D\n");
    tail.step(&mut log, T0);
    assert!(tail.found);
    assert_eq!(
        log.view("game_log", true, 0).session.log_started.as_deref(),
        Some("D")
    );
}

#[test]
fn tail_reads_a_big_log_in_bounded_steps() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Game.log");
    let line = format!("{}\n", at(T0, &nav("MOCK_Ship_000000000001")));
    let n = (tail::READ_MAX_PER_POLL as usize / line.len()) + 100;
    append(&path, &line.repeat(n));
    let mut tail = Tail::for_file(&path);
    let r = tail.read();
    assert!(r.more);
    assert_eq!(r.data.len() as u64, tail::READ_MAX_PER_POLL);
    let r = tail.read();
    assert!(!r.more);
    assert_eq!(
        r.data.len() + tail::READ_MAX_PER_POLL as usize,
        line.len() * n
    );
}

#[test]
fn a_directory_named_game_log_is_not_opened() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Game.log")).unwrap();
    let mut tail = Tail::for_channel(dir.path());
    let mut log = GameLog::new(false);
    assert!(!tail.step(&mut log, T0));
    assert!(!tail.found);
}

#[test]
fn a_held_open_log_that_grows_is_fresh_even_with_a_stale_write_time() {
    // The game holds Game.log open; on Windows its last-write time can lag behind. Growth
    // since the last poll counts as a write now.
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("Game.log");
    let mut w = std::fs::File::create(&p).unwrap();
    w.write_all(b"<t> Log started\n").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    w.set_modified(old).unwrap();
    let mut t = tail::Tail::for_channel(tmp.path());
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64
    };
    t.read();
    // First read: only the time the file reports (an hour old).
    assert!(t.log_age_s(now()).unwrap() > 3000.0);
    // The writer (still open) adds a line but the reported time stays old.
    w.write_all(b"<t> more\n").unwrap();
    w.set_modified(old).unwrap();
    let r = t.read();
    assert!(!r.data.is_empty());
    assert!(
        t.log_age_s(now()).unwrap() < 60.0,
        "growth counts as a write"
    );
    // A quiet poll keeps the write seen (never backwards for the same file).
    t.read();
    assert!(t.log_age_s(now()).unwrap() < 60.0);
    drop(w);
}

#[test]
fn catching_up_on_an_old_big_log_is_not_a_fresh_write() {
    // A log from a game that closed an hour ago, too big for one poll: the polls that only
    // read what was already there keep the file's own time.
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("Game.log");
    let line = format!("{}\n", at(T0, &nav("MOCK_Ship_000000000001")));
    let n = (tail::READ_MAX_PER_POLL as usize / line.len()) * 2 + 100;
    let mut w = std::fs::File::create(&p).unwrap();
    w.write_all(line.repeat(n).as_bytes()).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    w.set_modified(old).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let mut t = tail::Tail::for_channel(tmp.path());
    let mut polls = 0;
    loop {
        let r = t.read();
        polls += 1;
        assert!(!r.data.is_empty());
        assert!(
            t.log_age_s(now).unwrap() > 3000.0,
            "poll {polls} counted as a write"
        );
        if !r.more {
            break;
        }
    }
    assert!(polls >= 3);
    // Then the (held-open) writer adds a line with a stale time: that one is a write.
    w.write_all(b"<t> more\n").unwrap();
    w.set_modified(old).unwrap();
    t.read();
    assert!(t.log_age_s(now).unwrap() < 60.0);
}

/// The real line shape of an injury notice (4.10 and 5.0), with a fake toast id.
fn injury(t: &str) -> String {
    format!(
        "[Notice] <SHUDEvent_OnNotification> Added notification \"{t} : \" [26] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]"
    )
}

fn injuries_now(log: &GameLog) -> Vec<(String, String, Option<u8>)> {
    log.view("game_log", true, 0)
        .signals
        .injuries
        .iter()
        .map(|i| (i.part.clone(), i.severity.clone(), i.tier))
        .collect()
}

#[test]
fn injury_notices_become_events_and_one_row_per_part() {
    let mut log = GameLog::new(false);
    log.fold_line(&at(T0, SPAWNED));
    log.fold_line(&at(
        T0 + 1000,
        &injury("Minor Injury Detected - Left arm - Tier 3 Treatment Required"),
    ));
    log.fold_line(&at(
        T0 + 2000,
        &injury("Severe Injury Detected - Torso - Tier 1 Treatment Required"),
    ));
    // The same notice again: the row updates, no second event.
    log.fold_line(&at(
        T0 + 3000,
        &injury("Minor Injury Detected - Left arm - Tier 3 Treatment Required"),
    ));
    use EventKind as K;
    assert_eq!(kinds(&log), [K::Spawned, K::Injury, K::Injury]);
    let v = log.view("game_log", true, 0);
    assert_eq!(v.events[2].detail, "Severe injury: torso. Tier 1 treatment");
    assert_eq!(
        v.events[2].data,
        Some(EventData::Injury {
            severity: "severe".into(),
            part: "torso".into(),
            part_text: "torso".into(),
            tier: Some(1),
        })
    );
    assert_eq!(
        injuries_now(&log),
        [
            ("torso".into(), "severe".into(), Some(1)),
            ("left_arm".into(), "minor".into(), Some(3)),
        ]
    );
    let arm = &v.signals.injuries[1];
    assert_eq!(
        (arm.first_ms, arm.last_ms),
        (Some(T0 + 1000), Some(T0 + 3000))
    );
    let now = log.log_now();
    assert_eq!(now.injuries.text, "TORSO T1 · L ARM T3");
    assert_eq!(now.injuries.count, 2);
    // A notice that is not an injury still goes to the zone reader.
    log.fold_line(&at(
        T0 + 4000,
        &hud("Entering Armistice Zone - Combat Prohibited"),
    ));
    assert_eq!(kinds(&log).last(), Some(&K::Zone));
    // Thirty minutes after the last notice nothing is shown.
    log.fold_line(&at(
        T0 + 3000 + injuries::INJURY_MAX_MS + 1,
        &nav("ANVL_Arrow_000000000001"),
    ));
    assert!(injuries_now(&log).is_empty());
    assert_eq!(log.log_now().injuries, injuries::Summary::default());
}

#[test]
fn injuries_clear_on_death_respawn_med_bed_menu_and_a_new_launch() {
    let hit = |log: &mut GameLog, t: i64| {
        log.fold_line(&at(
            t,
            &injury("Severe Injury Detected - Head - Tier 1 Treatment Required"),
        ));
        log.fold_line(&at(
            t,
            &injury("Moderate Injury Detected - Left leg - Tier 2 Treatment Required"),
        ));
        assert_eq!(injuries_now(log).len(), 2);
    };
    let mut log = GameLog::new(false);
    log.fold_line(&at(T0, SPAWNED));
    // A med bed (4.10.197 and before) treats the parts it marks true; never the actor.
    hit(&mut log, T0 + 1000);
    log.fold_line(&at(T0 + 2000, "[Notice] <MED BED HEAL> Actor: TestPilot_Self (Non-Authoritative CLIENT: TestPilot_Self) | [CEntityComponentMedBed::HandleComponentEvent:1101] | -> Perform surgery event Success, med bed name: Bed_Mock_01, vehicle name: none, head: true torso: false leftArm: false rightArm: false leftLeg: false rightLeg: false [Team_ActorFeatures][Actor]"));
    assert_eq!(
        injuries_now(&log),
        [("left_leg".into(), "moderate".into(), Some(2))]
    );
    // Your own death notice.
    hit(&mut log, T0 + 3000);
    log.fold_line(&at(
        T0 + 4000,
        &hud("Standby, Local Emergency Services Are En Route"),
    ));
    assert!(injuries_now(&log).is_empty());
    // A respawn.
    hit(&mut log, T0 + 5000);
    log.fold_line(&at(T0 + 6000, SPAWNED));
    assert!(injuries_now(&log).is_empty());
    // A shard change keeps them: the body goes with you.
    hit(&mut log, T0 + 7000);
    log.fold_line(&at(
        T0 + 8000,
        "[Notice] <Join PU> address[203.0.113.7] port[64090] shard[ptu_use1b_1_020] locationId[7] [Login]",
    ));
    assert_eq!(injuries_now(&log).len(), 2);
    // Back at the menu: gone.
    log.fold_line(&at(
        T0 + 9000,
        "Loading screen for Frontend_Main : abc closed after 1.0 seconds",
    ));
    assert!(
        log.view("game_log", true, 0)
            .events
            .iter()
            .any(|e| e.kind == EventKind::SessionLeave)
    );
    assert!(injuries_now(&log).is_empty());
    // A new launch and a new Game.log.
    hit(&mut log, T0 + 10_000);
    log.fold_line("Log started on Mon Nov 23 10:00:00 2026");
    assert!(injuries_now(&log).is_empty());
    hit(&mut log, T0 + 11_000);
    log.reset();
    assert!(injuries_now(&log).is_empty());
}

#[test]
fn the_mock_session_has_its_injuries() {
    let mut log = GameLog::new(false);
    for l in session_lines(T0, false) {
        log.fold_line(&l);
    }
    assert_eq!(
        injuries_now(&log),
        [
            ("torso".into(), "severe".into(), Some(1)),
            ("left_arm".into(), "minor".into(), Some(3)),
        ]
    );
}

#[test]
fn the_where_line_is_the_views_place() {
    let mut log = GameLog::new(false);
    assert_eq!(log.where_line(), None, "nothing read yet");
    let pipe = "[ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]";
    log.fold_line(&at(T0, &format!("[Notice] <Calculate Route> {pipe}|CSCItemNavigation::CalculateRoute|Projected Start Location is Mock Moon for route to destination Mock_Dest_1 [Team_X]")));
    assert_eq!(log.where_line().as_deref(), Some("Mock Moon"));
    log.fold_line(&at(T0 + 10, &atc("AImodule_ATC_MockHaven_000000000001")));
    let v = log.view("game_log", true, 0);
    assert!(v.signals.atc.is_some());
    assert_eq!(
        log.where_line().as_deref(),
        Some("Mock Moon \u{b7} near Mock Haven (ATC, from Game.log)")
    );
}

/// What a panel may show of the shard: never an id whole, and only while the player is on a server.
#[test]
fn the_server_now_is_short_and_goes_with_the_leave() {
    use super::session::{shown_id, shown_shard};
    let shown = |id: &str| shown_shard(id).map(|s| (s.short, s.region, s.code, s.number));
    let all = |short: &str, region: &str, code: &str, number: Option<&str>| {
        let s = str::to_owned;
        Some((s(short), s(region), s(code), number.map(s)))
    };
    assert_eq!(
        shown("ptu_use1b_1_020"),
        all("USE1B \u{b7} 020", "US East", "USE1B", Some("020"))
    );
    assert_eq!(
        shown("mock_zz9a_1_007"),
        all("ZZ9A \u{b7} 007", "ZZ9A", "ZZ9A", Some("007"))
    );
    assert_eq!(shown("mock_euw1a"), all("EUW1A", "EU West", "EUW1A", None));
    // A last part that is no instance number is left out.
    assert_eq!(
        shown("mock_use1b_0123456789abcdef"),
        all("USE1B", "US East", "USE1B", None)
    );
    for odd in [
        "",
        "madeupidwithoutparts",
        "mock_",
        "mock_averylongmadeupcode_1_1",
        "mock_a b_1_1",
    ] {
        assert_eq!(shown_shard(odd), None, "{odd}");
    }

    // The id itself, as written; never a text that is none.
    assert_eq!(shown_id("ptu_use1b_1_020"), Some("ptu_use1b_1_020"));
    for odd in ["", "a b", "203.0.113.7:64090", "<x>", &"a".repeat(65)] {
        assert_eq!(shown_id(odd), None, "{odd}");
    }

    let mut log = GameLog::new(false);
    let mut t = T0;
    let mut say = |log: &mut GameLog, body: &str| {
        t += 5_000;
        log.fold_line(&at(t, body));
        log.server_now().map(|(id, since)| {
            // Since the join or the last other shard, not since a line that names the same one.
            assert!(since.is_some_and(|at| at <= t && at > T0));
            (shown_shard(id).unwrap().short, (t - since.unwrap()) / 1000)
        })
    };
    let join = "[Notice] <Join PU> address[203.0.113.7] port[64090] shard[mock_use1b_1_020] locationId[7] [Login]";
    let is = |s: &str| Some((s.to_owned(), 0));
    assert_eq!(say(&mut log, "FileVersion: 1.2.3"), None);
    assert_eq!(say(&mut log, join), is("USE1B \u{b7} 020"));
    // Another server, then the same one named again.
    for held in [0, 5] {
        let moved = "[Notice] <Update Shard Id> New Shard Id: mock_euw1a_2_007.";
        assert_eq!(
            say(&mut log, moved),
            Some(("EUW1A \u{b7} 007".to_owned(), held))
        );
    }
    // Dropped: gone before the menu shows.
    let drop = "[Notice] <Channel Disconnected> cause=1 reason=\"Timeout\" gamerules=\"SC_Default\" uptime_secs=125.0";
    assert_eq!(say(&mut log, drop), None);
    assert_eq!(say(&mut log, join), is("USE1B \u{b7} 020"));
    // An arena match has a server of its own.
    assert_eq!(
        say(
            &mut log,
            "Loading screen for Mock_Arena : EA_Mock closed after 1.0 seconds"
        ),
        None
    );
    assert_eq!(say(&mut log, join), is("USE1B \u{b7} 020"));
    assert_eq!(
        say(
            &mut log,
            "Loading screen for Frontend_Main : abc closed after 1.0 seconds"
        ),
        None
    );
    assert_eq!(say(&mut log, join), is("USE1B \u{b7} 020"));
    // The game started again.
    assert_eq!(
        say(&mut log, "Log started on Fri Jan 15 08:00:00 2027"),
        None
    );
}
