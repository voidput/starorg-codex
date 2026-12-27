//! Synthetic Game.log lines for the mock backend, the UI preview and tests: the line shapes of
//! the real log (sc-telemetry `mock_signals` / `mock_people`) with fake entity ids
//! (`_0000000000NN`), a TEST-NET address and obviously fake handles (`TestPilot_*`). No line
//! from a real log.

/// Unix ms -> `2026-11-21T12:34:56.789Z`.
pub fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, sod) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        sod / 3600,
        sod / 60 % 60,
        sod % 60,
        ms.rem_euclid(1000)
    )
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

const NAV: &str = "[Notice] <Local Route Guard - Server Rerouted> [ItemNavigation][CL][1] | NOT AUTH | {e}[{e}]|CSCItemNavigation::PostInitialize::<lambda_1>::operator ()|FinalStop=0 [Team_CoreGameplayFeatures][Navigation]";
const HUD: &str = "[Notice] <SHUDEvent_OnNotification> Added notification \"{t}: \" [1] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][UI]";
const TAIL: &str = ": \" [1] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][UI]";

/// The mock shard's node id (fake): only its hash is kept ([`super::stints::node_hash`]).
pub const MOCK_NODE: &str = "4d4f434b-0000-4000-8000-000000000001";

fn nav(e: &str) -> String {
    NAV.replace("{e}", e)
}

fn hud(t: &str) -> String {
    HUD.replace("{t}", t)
}

/// A whole synthetic session, the last line `now_ms`: (seconds before now, body). The join
/// comes before every line of [`mission_lines`] (its first is 2300 s before now), so "this
/// session" covers the farm runs and their payouts as a real log would.
fn script(people: bool) -> Vec<(i64, String)> {
    let mut v: Vec<(i64, String)> = vec![
        (2500, "Log started on Mon Nov 23 10:00:00 2026".into()),
        (2500, "FileVersion: 0.0.0.0".into()),
        (
            2500,
            "Executable: C:\\Program Files\\Roberts Space Industries\\StarCitizen\\PTU\\Bin64\\StarCitizen.exe"
                .into(),
        ),
        (
            2490,
            "[Notice] <CHubClient> connected - status[0] [Team_GameServices][Login]".into(),
        ),
        (
            2485,
            "[Notice] <CHubClient> [LegacyLoginQueue] {READY} LoginQueue[0] [Team_GameServices][Login]"
                .into(),
        ),
        (
            2482,
            "[Notice] <CLoginSession> [CompleteAuthentication] {success} Fully authenticated : handle[TestPilot_Self] hub[1] in 3.25s [Team_GameServices][Login]"
                .into(),
        ),
        (
            2480,
            "[Notice] <Legacy login response> [CIG-net] User Login Success - Handle[TestPilot_Self] - Time[1] [Team_GameServices][Login]"
                .into(),
        ),
        (
            2460,
            "[Notice] <Join PU> address[203.0.113.10] port[64000] shard[mock_use1b_0_001] locationId[0] [Team_GameServices][Login]"
                .into(),
        ),
        // The shard's node (sc-telemetry's test line shape; a fake uuid): kept as a hash only.
        (
            2458,
            format!(
                "[Notice] <ContextEstablisher Remote Change State Success> x node_id={MOCK_NODE} playerGEID=1 [Team_Network][Network]"
            ),
        ),
        (2440, "Loading screen for Stanton : Mock closed after 12.0 seconds".into()),
        (2430, "[Notice] [CSessionManager::OnClientSpawned] Spawned! [Team_GameServices]".into()),
        // Into the seat and out again at the pad: Game.log's own-ship source (route lines are
        // only a hint for the telemetry vehicle).
        (
            820,
            "[Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1] releasing control token for 'AEGS_Gladius_000000000001' [1] [Team_CoreGameplayFeatures][Vehicle]"
                .into(),
        ),
        (800, hud("Entered Monitored Space")),
        (790, hud("Entering Armistice Zone - Combat Prohibited")),
        (700, nav("DRAK_Cutlass_Black_000000000011")),
        (690, nav("AEGS_Avenger_Titan_000000000012")),
        (680, nav("DRAK_Cutlass_Black_000000000013")),
        (600, hud("Leaving Armistice Zone - Caution Advised")),
        (
            420,
            "[Notice] <Player Selected Quantum Target - Local> [ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]|CSCItemNavigation::OnPlayerSelectedQuantumTarget|Player has selected point Mock_Station_Alpha as their destination, routing locally [Team_CoreGameplayFeatures][Navigation]"
                .into(),
        ),
        (
            419,
            "[Notice] <Calculate Route> [ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]|CSCItemNavigation::CalculateRoute|Successfully calculated route to Mock_Station_Alpha fuel estimate 412.5 [Team_CoreGameplayFeatures][Navigation]"
                .into(),
        ),
        (
            419,
            "[Notice] <Calculate Route> [ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]|CSCItemNavigation::CalculateRoute|Projected Start Location is Mock Planet One for route to destination Mock_Station_Alpha [Team_CoreGameplayFeatures][Navigation]"
                .into(),
        ),
        (
            360,
            "[Notice] <Quantum Drive Arrived - Arrived at Final Destination> [ItemNavigation][CL][1] | NOT AUTH | AEGS_Gladius_000000000001[000000000001]|CSCItemNavigation::OnQuantumDriveArrived|Quantum Drive has arrived at final destination [Team_CoreGameplayFeatures][Navigation]"
                .into(),
        ),
        (
            300,
            "[Notice] <Quantum Drive Arrived - Arrived at Final Destination> [ItemNavigation][CL][1] | NOT AUTH | MISC_Freelancer_000000000014[000000000014]|CSCItemNavigation::OnQuantumDriveArrived|Quantum Drive has arrived at final destination [Team_CoreGameplayFeatures][Navigation]"
                .into(),
        ),
        (
            240,
            "[Notice] <Vehicle Destroyed> Vehicle 'AEGS_Gladius_000000000031' [000000000031] class 'AEGS_Gladius' (owner player [000000000041], driver [0]) destroyed: reason [Combat] level [0] -> [2] flags [0] killer 'TestPilot_D' [000000000042] authority [0] [Team_X][Vehicle]"
                .into(),
        ),
        (
            200,
            "[Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1] releasing control token for 'AEGS_Gladius_000000000001' [1] [Team_CoreGameplayFeatures][Vehicle]"
                .into(),
        ),
    ];
    for i in 0..3 {
        v.push((
            150,
            format!(
                "[Notice] <Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]> Item 'mock_item_{i}_00000000005{i} - Class(mock_item_{i})', Recorded data is: Port Name 'Body_ItemPort' [Team_X][Inventory]"
            ),
        ));
    }
    v.push((
        110,
        "[Notice] [CSessionManager::OnClientSpawned] Spawned! [Team_GameServices]".into(),
    ));
    v.push((30, nav("RSI_Constellation_Andromeda_000000000015")));
    // Two injury notices after the respawn (the real text, spacing and trailing " : ").
    v.push((
        75,
        hud("Severe Injury Detected - Torso - Tier 1 Treatment Required "),
    ));
    v.push((
        70,
        hud("Minor Injury Detected - Left arm - Tier 3 Treatment Required "),
    ));
    // A refinery notice and an ATC call (the real line shapes; a fake station, module and ids).
    v.push((
        90,
        hud("A Refinery Work Order has been Completed at Mock Refinery Station"),
    ));
    v.push((
        60,
        "[Notice] <Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon: Update bubble created for communication connection '000000000071' on channel '0' for TestPilot_Self [000000000072] to track their communication partner AImodule_ATC_MockPortATC01_000000000073 [000000000073] [Team_CoreGameplayFeatures][Comms]"
            .into(),
    ));
    if people {
        let note = "[Notice] <SHUDEvent_OnNotification> Added notification \"";
        v.extend([
            (500, format!("{note}You have joined")),
            (500, format!("TestPilot_Lead{TAIL}")),
            (480, format!("{note}New Member Joined")),
            (480, format!("TestPilot_B has joined the party.{TAIL}")),
            (
                460,
                format!(
                    "{note}You have joined channel 'Drake Cutlass Black : TestPilot_Lead'.{TAIL}"
                ),
            ),
            (
                430,
                format!("{note}Quantum Travel Calibration Started By TestPilot_C{TAIL}"),
            ),
        ]);
    }
    v.sort_by_key(|(ago, _)| -ago);
    v
}

/// The synthetic session as Game.log lines, the last one at `now_ms`.
pub fn session_lines(now_ms: i64, people: bool) -> Vec<String> {
    script(people)
        .into_iter()
        .map(|(ago, body)| {
            // Header lines carry no time stamp in the real log.
            let header = ["Log started", "FileVersion", "Executable"]
                .iter()
                .any(|h| body.starts_with(h));
            if header {
                body
            } else {
                format!("<{}> {body}", iso(now_ms - ago * 1000))
            }
        })
        .collect()
}

/// A line now and then while the mock runs (`i` counts up): ships and zone notices.
pub fn ambient_line(i: u64, now_ms: i64) -> String {
    const SHIPS: [&str; 4] = [
        "ANVL_Arrow",
        "MISC_Prospector",
        "CRUS_Starlifter_C2",
        "ORIG_300i",
    ];
    let body = match i % 6 {
        2 => hud("Entering Armistice Zone - Combat Prohibited"),
        5 => hud("Leaving Armistice Zone - Caution Advised"),
        _ => nav(&format!(
            "{}_{:012}",
            SHIPS[(i % SHIPS.len() as u64) as usize],
            100 + i
        )),
    };
    format!("<{}> {body}", iso(now_ms))
}

/// Synthetic mission lines for the missions fold (`[experimental] telemetry_missions`), the
/// last one at `now_ms`, to fold after [`session_lines`]: one contract completed, one shared
/// by someone else and completed, one still open. For the farm (package B): the delivery run
/// done twice, a courier run done three times 6 minutes apart and accepted a fourth time, and
/// one courier run someone else shared (it must not count). Fake mission ids and handles only.
pub fn mission_lines(now_ms: i64) -> Vec<String> {
    const A: &str = "00000000-0000-4000-8000-00000000000a";
    const B: &str = "00000000-0000-4000-8000-00000000000b";
    const C: &str = "00000000-0000-4000-8000-00000000000c";
    // The farm: an earlier delivery run, a shared courier run, four courier runs.
    const D: &str = "00000000-0000-4000-8000-00000000000d";
    const S: &str = "00000000-0000-4000-8000-00000000000e";
    const E1: &str = "00000000-0000-4000-8000-00000000000f";
    const E2: &str = "00000000-0000-4000-8000-000000000010";
    const E3: &str = "00000000-0000-4000-8000-000000000011";
    const E4: &str = "00000000-0000-4000-8000-000000000012";
    let toast = |text: &str, mid: &str, oid: &str| {
        format!(
            "[Notice] <SHUDEvent_OnNotification> Added notification \"{text}: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [{oid}] [Team_CoreGameplayFeatures][Missions]"
        )
    };
    let marker = |mid: &str, contract: &str| {
        format!(
            "[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Mock_Generator], contract [{contract}], contractDefinitionId[mock], objectiveId [mock] [Team_CoreGameplayFeatures][Missions]"
        )
    };
    let comms = |mid: &str, giver: &str, kind: &str| {
        format!(
            "[Notice] <CommsNotifications> SendCommsNotification +Missions.Organization.Mock.{giver},Missions.MissionType.{kind},Missions.CommsNotifications.MissionAccept - [mock] - Mission: [{mid}], Player: TestPilot_Self[1] [Team_CoreGameplayFeatures][Missions]"
        )
    };
    let upsert = |mid: &str, oid: &str, state: &str| {
        format!(
            "[Notice] <ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {mid} - objective_id {oid} - state MISSION_OBJECTIVE_STATE_{state} - created 1 - flags=ShowInLog [Team_CoreGameplayFeatures][Missions]"
        )
    };
    let end = |mid: &str, ct: &str| {
        format!(
            "[Notice] <EndMission> Ending mission for player. MissionId[{mid}] Player[TestPilot_Self] PlayerId[1] CompletionType[{ct}] Reason[Mission Ended] [Team_CoreGameplayFeatures][Missions]"
        )
    };
    let inventory = |result: &str| {
        format!(
            "[Notice] <Player Inventory Request Complete> Request[1] for 'TestPilot_Self' [1] Type[Store] Result[{result}] Item[0] [Team_CoreGameplayFeatures][Inventory]"
        )
    };
    let courier = |ago: i64, mid: &str| {
        vec![
            (ago, toast("Contract Accepted:  Mock Courier Run", mid, "")),
            (ago, marker(mid, "Mock_Courier_Run_1")),
            (ago, comms(mid, "Hauler", "Delivery")),
        ]
    };
    let mut v: Vec<(i64, String)> = vec![
        (2300, toast("Contract Accepted:  Mock Delivery Run", D, "")),
        (2300, marker(D, "Mock_Delivery_Easy_2")),
        (2300, comms(D, "Hauler", "Delivery")),
        (2000, end(D, "Complete")),
        (1900, toast("Contract Shared:  Mock Courier Run", S, "")),
    ];
    v.extend(courier(1895, S));
    v.push((1700, end(S, "Complete")));
    for (acc, done, mid) in [(1620, 1500, E1), (1260, 1140, E2), (900, 780, E3)] {
        v.extend(courier(acc, mid));
        v.push((done, end(mid, "Complete")));
    }
    v.extend([
        (700, toast("Contract Accepted:  Mock Delivery Run", A, "")),
        (700, marker(A, "Mock_Delivery_Easy_3")),
        (700, comms(A, "Hauler", "Delivery")),
        (
            690,
            toast("New Objective: Pick up the crates", A, "mock_o1"),
        ),
        (690, upsert(A, "mock_o1", "COMPLETED")),
        (690, upsert(A, "mock_o2", "INPROGRESS")),
        (520, inventory("Succeed")),
        (500, end(A, "Complete")),
        (460, toast("Contract Shared:  Mock Bounty", B, "")),
        (455, toast("Contract Accepted:  Mock Bounty", B, "")),
        (455, marker(B, "Mock_Bounty_Medium_1")),
        (455, comms(B, "Security", "Bounty")),
        (300, end(B, "Complete")),
        (
            200,
            toast(
                "Contract Accepted:  <EM4>[BP]</EM4> Mock Salvage Job",
                C,
                "",
            ),
        ),
        (200, marker(C, "Mock_Salvage_Easy_0")),
        (200, comms(C, "Salvage", "Salvage")),
        (
            190,
            toast(
                "New Objective: Reach the wreck near Mock Harbor",
                C,
                "mock_o3",
            ),
        ),
        (190, upsert(C, "mock_o3", "INPROGRESS")),
        (120, inventory("Failed")),
    ]);
    // The fourth courier run, still open (between the bounty's accept and its end).
    let fourth = courier(420, E4);
    let at = v.iter().position(|(ago, _)| *ago < 420).unwrap_or(v.len());
    v.splice(at..at, fourth);
    v.into_iter()
        .map(|(ago, body)| format!("<{}> {body}", iso(now_ms - ago * 1000)))
        .collect()
}

/// Synthetic lines for the session summary (package C), the last one at `now_ms`, to fold
/// after [`mission_lines`]: two blueprint toasts of one name, a location inventory and your
/// own ship disabled then destroyed. Fake names and ids only.
pub fn summary_lines(now_ms: i64) -> Vec<String> {
    let blueprint = |name: &str| {
        format!(
            "[Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [3] to queue. New queue size: 1, MissionId: [], ObjectiveId: [] [Team_CoreGameplayFeatures][UI]"
        )
    };
    let destroyed = |a: u32, b: u32| {
        format!(
            "[Notice] <Vehicle Destroyed> Vehicle 'AEGS_Gladius_000000000001' [000000000001] class 'AEGS_Gladius' (owner player [000000000040], driver [0]) destroyed: reason [Combat] level [{a}] -> [{b}] flags [0] killer 'TestPilot_D' [000000000042] authority [0] [Team_X][Vehicle]"
        )
    };
    let v: Vec<(i64, String)> = vec![
        (
            480,
            "[Notice] <RequestLocationInventory> Player[TestPilot_Self] requested inventory for Location[Mock_Outpost] [Team_CoreGameplayFeatures][Inventory]".into(),
        ),
        (290, blueprint("Mock Blueprint A")),
        (288, blueprint("Mock Blueprint A")),
        (236, destroyed(0, 1)),
        (234, destroyed(1, 2)),
    ];
    v.into_iter()
        .map(|(ago, body)| format!("<{}> {body}", iso(now_ms - ago * 1000)))
        .collect()
}

/// A second scene: an Arena Commander match (its loading screen names the mode and the map),
/// the last line at `now_ms`. Fake mode and map names.
pub fn arena_lines(now_ms: i64) -> Vec<String> {
    [
        (60, "Log started on Mon Nov 23 11:00:00 2026".to_owned()),
        (
            30,
            "Loading screen for EA_MockArena_MockMode : EA_MockMode closed after 3.2 seconds"
                .into(),
        ),
    ]
    .into_iter()
    .map(|(ago, body)| format!("<{}> {body}", iso(now_ms - ago * 1000)))
    .collect()
}
