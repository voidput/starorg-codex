//! Cases ported from sc-telemetry `tests/test_gamelog.py` (5.0 hub and login lines, loading
//! and login timings, the `pu` token, own ship from the telemetry vehicle and route hints,
//! typed event fields, the log age, the line hook). Synthetic lines only: fake entity ids,
//! TEST-NET addresses, `TestPilot_*` handles.

use super::mock::iso;
use super::session::{SessionState, fmt_secs, parse_shard, system_name};
use super::tail::Tail;
use super::*;
use std::io::Write;
use std::sync::{Arc, Mutex};

const T0: i64 = 1_795_000_000_000;

fn at(ms: i64, body: &str) -> String {
    format!("<{}> {body}", iso(ms))
}

/// One line through a bare [`SessionState`] -> the event kinds and details (`None`: not a
/// session line).
fn apply(st: &mut SessionState, line: &str) -> Option<Vec<(EventKind, String)>> {
    let (ts, body) = split_ts(line);
    st.apply(body, ts.and_then(parse_ts))
        .map(|evs| evs.into_iter().map(|e| (e.kind, e.detail)).collect())
}

fn kinds(evs: &[(EventKind, String)]) -> Vec<EventKind> {
    evs.iter().map(|e| e.0).collect()
}

const HUB_DOWN: &str = "[Notice] <Hub> disconnected - status[-3] [Team_GameServices][Login]";
const HUB_UP: &str = "[Notice] <Hub> connected - initiate[1] [Team_GameServices][Login]";
const HUB50_UP: &str = "[Notice] <CHubClient> connected - status[0] [Team_GameServices][Login]";
const HUB50_DOWN: &str =
    "[Notice] <CHubClient> disconnected - status[-7] [Team_GameServices][Login]";
const LOGIN_OK: &str = "[Notice] <CLoginSession> [CompleteAuthentication] {success} Fully authenticated : handle[TestPilot_Self] hub[1] in 3.25s [Team_GameServices][Login]";
const JOIN: &str = "[Notice] <Join PU> address[192.0.2.7] port[64000] shard[ptu_use1b_1_020] locationId[-123456789012345] [Team_GameServices][GIM][Matchmaking]";
const MENU: &str = "Loading screen for Frontend_Main : SC_Frontend closed after 2.34 seconds";

fn legacy_q(state: &str, pos: u32) -> String {
    format!(
        "[Notice] <CHubClient> [LegacyLoginQueue] {{{state}}} LoginQueue[{pos}] [Team_GameServices][Login]"
    )
}

fn queue(pos: u32, eta: i64) -> String {
    format!(
        "[Notice] <AccountLoginQueueStatus> Received a queue status update message with values: queue name global - position {pos} - eta (seconds) {eta} [Team_GameServices][Login]"
    )
}

fn dc(ms: i64, reason: &str, rules: &str, host: &str, up: &str) -> String {
    at(
        ms,
        &format!(
            "[Notice] <Channel Disconnected> cause=1 reason=\"{reason}\" frame=9 isRemote=1 viewState=eCVS_InGame map=\"megamap\" gamerules=\"{rules}\" hostType=\"{host}\" remoteAddr=192.0.2.7:64000 localAddr=198.51.100.2:5000 connection={{3, 0}} session=abc123 node_id=11111111-2222-3333-4444-555555555555 nickname=\"TestPilot_Self\" playerGEID=123456789 uptime_secs={up} [Team_Network][Network][Replicant]"
        ),
    )
}

// ---- session: hub, queues, timings, disconnects ------------------------------------------

#[test]
fn chubclient_hub_lines_are_the_hub_link_and_other_chubclient_lines_are_not() {
    let mut st = SessionState::default();
    assert_eq!(apply(&mut st, &at(T0, HUB50_UP)), Some(vec![]));
    let v = st.view();
    assert_eq!(
        (v.hub.as_deref(), v.hub_status, v.hub_at_ms),
        (Some("up"), Some(0), Some(T0))
    );
    let auth = at(
        T0,
        "[Notice] <CHubClient> [HubAuth] Authentication {success} : name[X] [Login]",
    );
    assert_eq!(apply(&mut st, &auth), None);
    let evs = apply(&mut st, &at(T0 + 30_000, HUB50_DOWN)).unwrap();
    assert_eq!(
        evs,
        [(EventKind::SessionHubDown, "lost (status -7)".to_owned())]
    );
    assert_eq!(st.view().hub_status, Some(-7));
}

#[test]
fn hub_first_connect_is_not_news_then_down_and_up() {
    let mut st = SessionState::default();
    assert_eq!(apply(&mut st, &at(T0, HUB_UP)), Some(vec![]));
    let mut evs = apply(&mut st, &at(T0 + 1, HUB_DOWN)).unwrap();
    evs.extend(apply(&mut st, &at(T0 + 2, HUB_DOWN)).unwrap());
    evs.extend(apply(&mut st, &at(T0 + 5000, HUB_UP)).unwrap());
    assert_eq!(
        kinds(&evs),
        [EventKind::SessionHubDown, EventKind::SessionHubUp]
    );
    assert_eq!(evs[0].1, "lost (status -3)");
    let v = st.view();
    assert_eq!(v.hub.as_deref(), Some("up"));
    assert_eq!(v.hub_status, Some(1), "initiate[1]");
    assert_eq!(v.hub_at_ms, Some(T0 + 5000));
}

#[test]
fn legacy_login_queue() {
    let mut st = SessionState::default();
    let ready = at(T0, &legacy_q("READY", 0));
    assert_eq!(apply(&mut st, &ready), Some(vec![]));
    assert_eq!(
        st.view().queue_position,
        None,
        "through the queue: nothing shown"
    );
    let mut evs = apply(&mut st, &at(T0 + 1, &legacy_q("WAITING", 12))).unwrap();
    evs.extend(apply(&mut st, &at(T0 + 2, &legacy_q("WAITING", 12))).unwrap());
    assert_eq!(evs, [(EventKind::SessionQueue, "position 12".to_owned())]);
    let v = st.view();
    assert_eq!(v.queue_name.as_deref(), Some("legacy"));
    assert_eq!(
        (v.queue_position, v.queue_eta_s, v.queue_at_ms),
        (Some(12), None, Some(T0 + 2))
    );
    apply(&mut st, &ready);
    let v = st.view();
    assert_eq!(
        (v.queue_position, v.queue_name, v.queue_at_ms),
        (None, None, None)
    );
    // Malformed: not a queue line.
    for bad in [
        "[Notice] <CHubClient> [LegacyLoginQueue] {ready} LoginQueue[1]",
        "[Notice] <CHubClient> [LegacyLoginQueue] {WAITING} LoginQueue[x]",
        "[Notice] <CHubClient> [LegacyLoginQueue] {} LoginQueue[1]",
    ] {
        assert_eq!(apply(&mut st, &at(T0, bad)), None, "{bad}");
    }
}

#[test]
fn queue_events_eta_text_and_cleared_on_join() {
    let mut st = SessionState::default();
    let mut evs = apply(&mut st, &at(T0, &queue(42, 180))).unwrap();
    evs.extend(apply(&mut st, &at(T0 + 1, &queue(42, 170))).unwrap());
    evs.extend(apply(&mut st, &at(T0 + 2, &queue(7, 30))).unwrap());
    let d: Vec<&str> = evs.iter().map(|e| e.1.as_str()).collect();
    assert_eq!(d, ["position 42, ETA 3m 00s", "position 7, ETA 30s"]);
    let v = st.view();
    assert_eq!(v.queue_name.as_deref(), Some("global"));
    assert_eq!(
        (v.queue_position, v.queue_eta_s, v.queue_at_ms),
        (Some(7), Some(30), Some(T0 + 2))
    );
    apply(&mut st, &at(T0 + 3, JOIN));
    let v = st.view();
    assert_eq!(
        (v.queue_name, v.queue_position, v.queue_eta_s, v.queue_at_ms),
        (None, None, None, None)
    );
}

#[test]
fn pu_loading_token_is_named() {
    assert_eq!(system_name("PU"), "Persistent Universe");
    assert_eq!(system_name("pu"), "Persistent Universe");
    assert_eq!(system_name("Nyx"), "Nyx");
    assert_eq!(system_name("Frontend_Main"), "Main menu");
    let mut st = SessionState::default();
    let evs = apply(
        &mut st,
        &at(
            T0,
            "Loading screen for pu : SC_Frontend closed after 12.5 seconds",
        ),
    )
    .unwrap();
    assert_eq!(
        evs,
        [(EventKind::SessionSystem, "Persistent Universe".to_owned())]
    );
    let v = st.view();
    assert_eq!(v.system.as_deref(), Some("Persistent Universe"));
    assert_eq!(v.last_load_s, Some(12.5));
}

#[test]
fn pu_is_not_recorded_as_a_system_in_the_join_history() {
    let mut log = GameLog::new(false);
    log.fold_line(&at(T0, JOIN));
    log.fold_line(&at(
        T0 + 1000,
        "Loading screen for pu : SC_Default closed after 12.5 seconds",
    ));
    log.fold_line(&at(
        T0 + 2000,
        "Loading screen for Stanton : SC_Default closed after 3 seconds",
    ));
    let stint = log.view("game_log", true, 0).stint.unwrap();
    assert_eq!(stint.systems, ["Persistent Universe", "Stanton"]);
    assert_eq!(
        stint.joined_ms, T0,
        "row identity: join time and shard unchanged"
    );
    assert_eq!(stint.shard, "ptu_use1b_1_020");
}

#[test]
fn load_time_kept_when_place_repeats() {
    let mut st = SessionState::default();
    assert_eq!(
        kinds(&apply(&mut st, &at(T0, MENU)).unwrap()),
        [EventKind::SessionSystem]
    );
    assert_eq!(st.view().last_load_s, Some(2.34));
    let again = at(
        T0 + 300_000,
        "Loading screen for Frontend_Main : SC_Frontend closed after 5.5 seconds",
    );
    assert_eq!(apply(&mut st, &again), Some(vec![]));
    assert_eq!(st.view().last_load_s, Some(5.5));
    // Without a time the last one stays.
    apply(
        &mut st,
        &at(
            T0 + 400_000,
            "Loading screen for Frontend_Main : SC_Frontend closed after",
        ),
    );
    assert_eq!(st.view().last_load_s, Some(5.5));
}

#[test]
fn menu_before_join_is_not_a_leave() {
    let mut st = SessionState::default();
    assert_eq!(
        kinds(&apply(&mut st, &at(T0, MENU)).unwrap()),
        [EventKind::SessionSystem]
    );
}

#[test]
fn leave_to_menu_ends_the_shard_session() {
    let mut st = SessionState::default();
    apply(&mut st, &at(T0, JOIN));
    apply(
        &mut st,
        &at(
            T0 + 1,
            "Loading screen for Nyx : SC_Default closed after 99.10 seconds",
        ),
    );
    let evs = apply(
        &mut st,
        &at(
            T0 + 2,
            "Loading screen for Frontend_Main : X closed after 1.0 seconds",
        ),
    )
    .unwrap();
    assert_eq!(
        kinds(&evs),
        [EventKind::SessionLeave, EventKind::SessionSystem]
    );
    assert!(evs[0].1.contains("ptu_use1b_1_020") && !evs[0].1.contains("192.0.2.7"));
    let v = st.view();
    assert_eq!(v.system.as_deref(), Some("Main menu"));
    assert_eq!(
        (
            v.shard,
            v.region_code,
            v.region_name,
            v.shard_short,
            v.joined_ms
        ),
        (None, None, None, None, None)
    );
}

#[test]
fn login_time_never_keeps_the_handle() {
    let mut st = SessionState::default();
    assert_eq!(apply(&mut st, &at(T0, LOGIN_OK)), Some(vec![]));
    assert_eq!(st.view().login_s, Some(3.25));
    let json = serde_json::to_string(&st.view()).unwrap();
    assert!(!json.contains("TestPilot"), "{json}");
    let failed = LOGIN_OK.replace("{success}", "{failure}");
    assert_eq!(apply(&mut st, &at(T0, &failed)), None);
    // An ` in ` not followed by `N.NNs` is skipped.
    let tricky = "[Notice] <CLoginSession> [CompleteAuthentication] {success} Fully authenticated : handle[TestPilot_B] hub[1] in progress in 7.5s [Login]";
    assert_eq!(apply(&mut st, &at(T0, tricky)), Some(vec![]));
    assert_eq!(st.view().login_s, Some(7.5));
    // Through the whole reader with People on: the handle goes to People only.
    let mut log = GameLog::new(true);
    log.fold_line(&at(T0, LOGIN_OK));
    let v = log.view("game_log", true, 0);
    assert_eq!(v.session.login_s, Some(3.25));
    assert!(v.events.is_empty());
}

#[test]
fn disconnects_keep_cause_time_and_uptime() {
    let mut st = SessionState::default();
    let t1 = T0 + 3_600_000;
    assert_eq!(
        apply(
            &mut st,
            &dc(t1, "Nub destroyed", "SC_Frontend", "Replicant", "3725.5")
        ),
        Some(vec![]),
        "menu channel: ignored"
    );
    let mut evs = apply(
        &mut st,
        &dc(
            t1,
            "DisconnectCmd: disconnect light ExitToMenu",
            "SC_Default",
            "Replicant",
            "3725.5",
        ),
    )
    .unwrap();
    evs.extend(
        apply(
            &mut st,
            &dc(
                t1,
                "DisconnectCmd: disconnect light ExitToMenu",
                "SC_Default",
                "GameClient",
                "3725.5",
            ),
        )
        .unwrap(),
    );
    let t2 = t1 + 3_600_000;
    evs.extend(
        apply(
            &mut st,
            &dc(
                t2,
                "Remote Disconnect - Dup Login",
                "SC_Default",
                "Replicant",
                "59",
            ),
        )
        .unwrap(),
    );
    assert_eq!(
        evs,
        [
            (
                EventKind::SessionDisconnect,
                "DisconnectCmd: disconnect light ExitToMenu (after 1h 02m)".to_owned()
            ),
            (
                EventKind::SessionDropped,
                "Remote Disconnect - Dup Login (after 59s)".to_owned()
            ),
        ]
    );
    let v = st.view();
    assert_eq!(v.disconnects, 2);
    assert_eq!(v.last_disconnect_expected, Some(false));
    assert_eq!(v.last_disconnect_cause, Some(1));
    assert_eq!(v.last_disconnect_at_ms, Some(t2));
    assert_eq!(v.last_disconnect_uptime_s, Some(59.0));
    let json = serde_json::to_string(&v).unwrap();
    for bad in [
        "TestPilot",
        "192.0.2.7",
        "198.51.100.2",
        "abc123",
        "123456789",
    ] {
        assert!(!json.contains(bad), "{bad} in {json}");
    }
}

#[test]
fn fmt_secs_table() {
    for (s, out) in [
        (-1.0, None),
        (f64::NAN, None),
        (0.0, Some("0s")),
        (59.9, Some("59s")),
        (60.0, Some("1m 00s")),
        (3725.5, Some("1h 02m")),
    ] {
        assert_eq!(fmt_secs(s).as_deref(), out, "{s}");
    }
}

#[test]
fn parse_shard_table() {
    let s = |x: &str| x.to_owned();
    for (shard, want) in [
        (
            "ptu_use1b_13248297_020",
            (Some(s("use1b")), Some(s("US East")), Some(s("USE1B · 020"))),
        ),
        (
            "pub_euw1a_1_003",
            (Some(s("euw1a")), Some(s("EU West")), Some(s("EUW1A · 003"))),
        ),
        (
            "pub_apse2c_1_9",
            (
                Some(s("apse2c")),
                Some(s("Asia-Pacific SE (Sydney)")),
                Some(s("APSE2C · 9")),
            ),
        ),
        (
            "pub_zzz9_1_001",
            (Some(s("zzz9")), Some(s("ZZZ9")), Some(s("ZZZ9 · 001"))),
        ),
        ("weird", (None, None, Some(s("WEIRD")))),
    ] {
        assert_eq!(parse_shard(shard), want, "{shard}");
    }
}

// ---- own ship: telemetry vehicle, seat release, route hints ------------------------------

fn sig(sec: i64, body: &str) -> String {
    at(
        T0 + sec * 1000,
        &format!("[Notice] {body} [Team_X][QuantumTravel]"),
    )
}

fn nav(ent: &str, sec: i64) -> String {
    sig(
        sec,
        &format!(
            "<Local Route Guard - Server Rerouted> [ItemNavigation][CL][1] | NOT AUTH | {ent}|CSCItemNavigation::PostInitialize::<lambda_1>::operator ()|FinalStop=0"
        ),
    )
}

fn route(ent: &str, sec: i64, what: &str) -> String {
    let f = if what == "Selected" {
        "OnPlayerSelectedQuantumTarget"
    } else {
        "OnPlayerRequestFuelToQuantumTarget"
    };
    let id = &ent[ent.len() - 12..];
    sig(
        sec,
        &format!(
            "<Player {what} Quantum Target - Local> [ItemNavigation][CL][1] | NOT AUTH | {ent}[{id}]|CSCItemNavigation::{f}|Player has selected point LOC_test as their destination"
        ),
    )
}

fn qt(ent: &str, sec: i64) -> String {
    sig(
        sec,
        &format!(
            "<Quantum Drive Arrived - Arrived at Final Destination> [ItemNavigation][CL][1] | NOT AUTH | {ent}|CSCItemNavigation::OnQuantumDriveArrived|Quantum Drive has arrived"
        ),
    )
}

fn seat(ent: &str, sec: i64) -> String {
    sig(
        sec,
        &format!(
            "<Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1] releasing control token for '{ent}' [1]"
        ),
    )
}

fn view(log: &GameLog) -> GameLogView {
    log.view("game_log", true, 0)
}

#[test]
fn display_name_without_id_keeps_the_class_but_learns_no_entity() {
    let mut log = GameLog::new(false);
    assert!(log.set_telemetry_vehicle(Some("Z99 RSI Perseus"), Some("RSI_Perseus")));
    assert!(
        !log.set_telemetry_vehicle(Some("Z99 RSI Perseus"), Some("RSI_Perseus")),
        "the same vehicle again is a no-op"
    );
    log.fold_line(&nav("RSI_Perseus_000000000031", 1));
    let v = view(&log);
    let own = v.signals.own_ship.unwrap();
    assert_eq!(
        (
            own.class.as_str(),
            own.display.as_str(),
            own.source.as_str()
        ),
        ("RSI_Perseus", "RSI Perseus", "telemetry")
    );
    assert_eq!(
        v.signals.nearby_count, 1,
        "without a route line the own entity cannot be told apart"
    );
}

#[test]
fn a_route_line_names_the_own_ship_when_the_class_matches() {
    for what in ["Selected", "Requested Fuel to"] {
        let mut log = GameLog::new(false);
        log.set_telemetry_vehicle(Some("Z99 RSI Perseus"), Some("RSI_Perseus"));
        log.fold_line(&nav("RSI_Perseus_000000000031", 1));
        log.fold_line(&route("RSI_Perseus_000000000031", 2, what));
        assert_eq!(
            view(&log).signals.nearby_count,
            0,
            "{what}: dropped from nearby once the route line names it"
        );
        log.fold_line(&nav("RSI_Perseus_000000000031", 3));
        log.fold_line(&qt("RSI_Perseus_000000000031[000000000031]", 4));
        let v = view(&log);
        let arrived = v
            .events
            .iter()
            .find(|e| e.kind == EventKind::QtArrived)
            .unwrap();
        assert_eq!(
            arrived.data,
            Some(EventData::QtArrived {
                class: "RSI_Perseus".into(),
                own: true
            }),
            "{what}"
        );
        assert_eq!(v.signals.nearby_count, 0, "{what}");
        assert_eq!(v.signals.own_ship.as_ref().unwrap().source, "telemetry");
        let json = serde_json::to_string(&v).unwrap();
        assert!(!json.contains("000000000031"), "{json}");
    }
}

#[test]
fn a_route_hint_before_telemetry_and_a_class_mismatch() {
    let mut log = GameLog::new(false);
    // The whole log is read before the first frame.
    log.fold_line(&route("RSI_Perseus_000000000031", 0, "Selected"));
    log.set_telemetry_vehicle(Some("Z99 RSI Perseus"), Some("RSI_Perseus"));
    log.fold_line(&nav("RSI_Perseus_000000000031", 1));
    assert_eq!(view(&log).signals.nearby_count, 0);
    let mut other = GameLog::new(false);
    other.set_telemetry_vehicle(Some("Z98 Aegis Gladius"), Some("AEGS_Gladius"));
    other.fold_line(&route("RSI_Perseus_000000000032", 0, "Selected"));
    other.fold_line(&nav("RSI_Perseus_000000000032", 1));
    let v = view(&other);
    assert_eq!(v.signals.nearby_count, 1, "another class: ignored");
    assert_eq!(v.signals.own_ship.unwrap().class, "AEGS_Gladius");
}

#[test]
fn a_route_line_alone_does_not_make_a_ship_yours() {
    let mut log = GameLog::new(false);
    log.fold_line(&route("RSI_Perseus_000000000031", 0, "Selected"));
    log.fold_line(&qt("RSI_Perseus_000000000031[000000000031]", 1));
    let v = view(&log);
    assert!(v.signals.own_ship.is_none());
    assert_eq!(v.signals.nearby_count, 1);
    let kinds: Vec<EventKind> = v.events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EventKind::QtRoute, EventKind::QtArrived]);
    assert_eq!(v.events[1].detail, "RSI Perseus arrived from quantum");
}

#[test]
fn the_newest_own_ship_source_wins_and_telemetry_outlives_a_shard() {
    let mut log = GameLog::new(false);
    // A name with an entity id (older builds) names the entity.
    log.set_telemetry_vehicle(Some("AEGS_Gladius_000000000001"), Some(""));
    log.fold_line(&nav("AEGS_Gladius_000000000001", 1));
    let v = view(&log);
    assert_eq!(v.signals.nearby_count, 0);
    let own = v.signals.own_ship.unwrap();
    assert_eq!(
        (own.class.as_str(), own.source.as_str()),
        ("AEGS_Gladius", "telemetry")
    );
    // A later seat release in another ship is newer.
    log.fold_line(&seat("DRAK_Cutlass_Black_000000000002", 2));
    let own = view(&log).signals.own_ship.unwrap();
    assert_eq!(
        (own.class.as_str(), own.source.as_str()),
        ("DRAK_Cutlass_Black", "game_log")
    );
    // Both empty (on foot): unchanged.
    assert!(!log.set_telemetry_vehicle(None, Some("")));
    assert_eq!(view(&log).signals.own_ship.unwrap().source, "game_log");
    // Telemetry changes again: newer.
    log.set_telemetry_vehicle(Some("Mock Perseus"), Some("RSI_Perseus"));
    assert_eq!(view(&log).signals.own_ship.unwrap().class, "RSI_Perseus");
    // A new shard: the seat release is history (its ship can be nearby now), telemetry still
    // names the ship.
    log.fold_line(&at(T0 + 10_000, JOIN));
    log.fold_line(&nav("DRAK_Cutlass_Black_000000000002", 11));
    let v = view(&log);
    let own = v.signals.own_ship.unwrap();
    assert_eq!(
        (own.class.as_str(), own.source.as_str()),
        ("RSI_Perseus", "telemetry")
    );
    assert_eq!(
        v.signals.nearby_count, 1,
        "the old seat's ship is nearby now"
    );
    // A new Game.log keeps the telemetry vehicle too.
    log.reset();
    assert_eq!(view(&log).signals.own_ship.unwrap().class, "RSI_Perseus");
}

// ---- typed event fields --------------------------------------------------------------------

#[test]
fn events_carry_typed_fields_without_ids() {
    let mut log = GameLog::new(false);
    log.fold_line(&seat("AEGS_Gladius_000000000001", 0));
    log.fold_line(&qt("AEGS_Gladius_000000000001[000000000001]", 1));
    log.fold_line(&qt("MISC_Freelancer_000000000014[000000000014]", 2));
    log.fold_line(&sig(
        3,
        "<SHUDEvent_OnNotification> Added notification \"Entering Armistice Zone - Combat Prohibited: \" [3] to queue.",
    ));
    for i in 0..2 {
        log.fold_line(&sig(4, &format!("<Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]> Item 'mock_{i}_00000000009{i} - Class(mock_{i})'")));
    }
    for e in [
        "DRAK_Corsair_000000000101",
        "DRAK_Corsair_000000000102",
        "ANVL_Arrow_000000000103",
    ] {
        log.fold_line(&nav(e, 5));
    }
    log.end_poll(T0);
    log.end_poll(T0 + 10);
    log.fold_line(&nav("ORIG_300i_000000000104", 6));
    log.end_poll(T0 + 2000);
    let v = view(&log);
    let data = |k: EventKind| -> Vec<EventData> {
        v.events
            .iter()
            .filter(|e| e.kind == k)
            .filter_map(|e| e.data.clone())
            .collect()
    };
    assert_eq!(
        data(EventKind::QtArrived),
        [
            EventData::QtArrived {
                class: "AEGS_Gladius".into(),
                own: true
            },
            EventData::QtArrived {
                class: "MISC_Freelancer".into(),
                own: false
            }
        ]
    );
    assert_eq!(
        data(EventKind::Zone),
        [EventData::Zone {
            kind: "armistice".into()
        }]
    );
    assert_eq!(
        data(EventKind::CorpseItems),
        [EventData::CorpseItems { count: 2 }]
    );
    assert_eq!(
        data(EventKind::NearbyShip),
        [
            EventData::NearbyShip {
                count: 4,
                class: None,
                classes: vec![
                    "MISC_Freelancer".into(),
                    "DRAK_Corsair".into(),
                    "ANVL_Arrow".into()
                ]
            },
            EventData::NearbyShip {
                count: 1,
                class: Some("ORIG_300i".into()),
                classes: vec!["ORIG_300i".into()]
            }
        ]
    );
    assert!(
        v.events
            .iter()
            .filter(|e| e.kind == EventKind::VehicleReleased)
            .all(|e| e.data.is_none())
    );
    let json = serde_json::to_string(&v.events).unwrap();
    assert!(
        json.contains(r#""data":{"type":"zone","kind":"armistice"}"#),
        "{json}"
    );
    for id in [
        "000000000001",
        "000000000014",
        "000000000101",
        "00000000009",
    ] {
        assert!(!json.contains(id), "{id} in {json}");
    }
}

// ---- the tail: log age, mid-stream restart, bad bytes ------------------------------------

fn append(path: &std::path::Path, bytes: &[u8]) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(bytes).unwrap();
}

#[test]
fn lf_only_and_bad_utf8_lines_and_the_log_age() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Game.log");
    let mut text = format!("Log started on A\n{}\n", at(T0, MENU)).into_bytes();
    text.extend_from_slice(b"<2026-01-01T10:00:15.000Z> junk \xff\xfe\xc3 bytes\n");
    text.extend_from_slice(format!("{}\n", at(T0 + 1000, JOIN)).as_bytes());
    append(&path, &text);
    let mut tail = Tail::for_file(&path);
    let mut log = GameLog::new(false);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    assert!(tail.step(&mut log, now));
    let v = view(&log);
    assert_eq!(v.session.shard.as_deref(), Some("ptu_use1b_1_020"));
    assert_eq!(v.events.last().unwrap().kind, EventKind::SessionJoin);
    assert!(v.log_written_ms.is_some());
    assert_eq!(v.log_written_ms, tail.mtime_ms);
    let age = tail.log_age_s(now + 5000).unwrap();
    assert!((0.0..600.0).contains(&age), "{age}");
    assert_eq!(tail.log_age_s(i64::MIN / 2), Some(0.0), "never negative");
    // Gone: no age, no write time.
    std::fs::remove_file(&path).unwrap();
    tail.step(&mut log, now);
    assert_eq!(tail.log_age_s(now), None);
    assert_eq!(view(&log).log_written_ms, None);
}

#[test]
fn log_started_mid_stream_starts_the_session_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Game.log");
    let lines = [
        "Log started on A".to_owned(),
        at(T0, JOIN),
        at(
            T0 + 1000,
            "Loading screen for Nyx : SC_Default closed after 9 seconds",
        ),
    ];
    append(&path, format!("{}\n", lines.join("\n")).as_bytes());
    let mut tail = Tail::for_file(&path);
    let mut log = GameLog::new(false);
    tail.step(&mut log, T0);
    assert!(view(&log).session.shard.is_some());
    append(
        &path,
        format!("{}\n", at(T0 + 7_200_000, "Log started on Y")).as_bytes(),
    );
    tail.step(&mut log, T0);
    let v = view(&log);
    assert_eq!(tail.rotations, 0, "an append, not a new file");
    assert_eq!(v.session.shard, None);
    assert_eq!(v.session.system, None);
    assert_eq!(v.session.log_started.as_deref(), Some("Y"));
}

// ---- the second-line hook ----------------------------------------------------------------

#[derive(Debug, Default)]
struct Seen {
    calls: Vec<String>,
}

#[derive(Debug)]
struct Rec(Arc<Mutex<Seen>>);

impl LineHook for Rec {
    fn line(&mut self, body: &str, t_ms: Option<i64>, own: &OwnShipTest<'_>) -> bool {
        let mine = body
            .split_once("releasing control token for '")
            .or_else(|| body.split_once("<Vehicle Destroyed> Vehicle '"))
            .and_then(|(_, r)| r.split_once('\''))
            .map(|(e, _)| own.is_own(e));
        self.0.lock().unwrap().calls.push(format!(
            "line {:?} {} own={mine:?}",
            t_ms.map(|t| t - T0),
            body.chars().take(24).collect::<String>()
        ));
        body.contains("MISSION")
    }

    fn session(&mut self, events: &[LogEvent]) -> bool {
        let k: Vec<EventKind> = events.iter().map(|e| e.kind).collect();
        self.0.lock().unwrap().calls.push(format!("session {k:?}"));
        false
    }

    fn reset(&mut self) {
        self.0.lock().unwrap().calls.push("reset".into());
    }
}

#[test]
fn the_line_hook_sees_lines_session_events_and_resets_in_order() {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(Rec(seen.clone())));
    log.fold_line("Log started on A");
    log.fold_line("FileVersion: 1.2.3");
    log.fold_line(&at(T0, JOIN));
    log.fold_line(&seat("AEGS_Gladius_000000000001", 1));
    let destroyed = "[Notice] <Vehicle Destroyed> Vehicle 'AEGS_Gladius_000000000001' [000000000001] class 'AEGS_Gladius' destroyed: reason [Combat] level [0] -> [2]";
    log.fold_line(&at(T0 + 2000, destroyed));
    let other = "[Notice] <Vehicle Destroyed> Vehicle 'ANVL_Arrow_000000000009' [000000000009] class 'ANVL_Arrow' destroyed: reason [Combat] level [0] -> [2]";
    log.fold_line(&at(T0 + 3000, other));
    let before = log.version();
    log.fold_line(&at(
        T0 + 4000,
        "[Notice] MISSION line the reader does not know",
    ));
    assert!(
        log.version() > before,
        "the hook's change moves the version"
    );
    let before = log.version();
    log.fold_line(&at(T0 + 5000, "[Notice] something else"));
    assert_eq!(log.version(), before);
    log.reset();
    let calls = seen.lock().unwrap().calls.clone();
    assert_eq!(
        calls,
        [
            "session [LogStarted]",
            "session [SessionJoin]",
            "line Some(1000) [Notice] <Vehicle Contro own=Some(false)",
            "line Some(2000) [Notice] <Vehicle Destro own=Some(true)",
            "line Some(3000) [Notice] <Vehicle Destro own=Some(false)",
            "line Some(4000) [Notice] MISSION line th own=None",
            "line Some(5000) [Notice] something else own=None",
            "reset",
        ]
    );
    // The own-ship test takes a bare id too.
    let log2 = {
        let mut l = GameLog::new(false);
        l.fold_line(&seat("AEGS_Gladius_000000000001", 1));
        l
    };
    assert!(OwnShipTest(&log2.signals).is_own("000000000001"));
    assert!(!OwnShipTest(&log2.signals).is_own("000000000002"));
}
