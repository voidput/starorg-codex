//! Live telemetry contract tests (experimental): samples for every telemetry command and the
//! event, the TS mirror's unions and command list, the 5.0 gate, the trigger gate and the
//! synthetic stream on the mock. No CIG data: the stream is `starorg_telemetry::mock`.

use super::Backend;
use super::mock::MockBackend;
use super::telemetry::*;
use super::tests::{app_src, ipc, names, ts_union};
use super::types::*;
use serde_json::{Value, json};
use std::sync::mpsc;
use std::time::Duration;

fn ptu() -> ChannelRef {
    ChannelRef {
        install: "inst-7f3a".into(),
        channel: "PTU".into(),
    }
}

fn live() -> ChannelRef {
    ChannelRef {
        install: "inst-7f3a".into(),
        channel: "LIVE".into(),
    }
}

fn on(triggers: bool) -> TelemetrySettings {
    TelemetrySettings {
        enabled: true,
        port: 2942,
        triggers,
        record: false,
        gamelog: false,
        people: false,
        sessions: false,
        missions: false,
    }
}

fn off() -> TelemetrySettings {
    TelemetrySettings {
        enabled: false,
        ..on(false)
    }
}

fn configure(
    b: &MockBackend,
    target: ChannelRef,
    s: TelemetrySettings,
) -> TelemetryConfigureResult {
    b.telemetry_configure(TelemetryConfigureRequest {
        target: Some(target),
        settings: s,
        replace_other: false,
    })
    .unwrap()
}

/// A sink into a channel, and the receiver.
fn sink() -> (Sink, mpsc::Receiver<TelemetryEvent>) {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let s: Sink = std::sync::Arc::new(move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    });
    (s, rx)
}

/// The next frame within 5 s (statuses before it are skipped).
fn next_frame(rx: &mpsc::Receiver<TelemetryEvent>) -> Box<starorg_telemetry::frames::Frame> {
    loop {
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("a frame");
        if let Some(f) = ev.frame {
            return f;
        }
    }
}

/// The next Game.log view within 5 s (other events are skipped).
fn next_gamelog(rx: &mpsc::Receiver<TelemetryEvent>) -> Box<GameLogView> {
    loop {
        let ev = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("a Game.log view");
        if let Some(g) = ev.gamelog {
            return g;
        }
    }
}

fn with_gamelog(people: bool) -> TelemetrySettings {
    TelemetrySettings {
        gamelog: true,
        people,
        ..on(false)
    }
}

/// The synthetic Game.log session at a fixed time, as the samples carry it.
fn gamelog_sample() -> GameLogView {
    use starorg_telemetry::gamelog::{GameLog, mock};
    let now = 1_795_123_456_789;
    let mut log = GameLog::new(true);
    for l in mock::session_lines(now, true) {
        log.fold_line(&l);
    }
    log.end_poll(now);
    log.view("mock", true, 0)
}

/// The synthetic missions at a fixed time, as the samples carry them.
fn missions_sample() -> MissionsView {
    missions_fold_sample().0
}

/// [`missions_sample`] and the payouts its fold measured.
fn missions_fold_sample() -> (MissionsView, std::collections::BTreeMap<String, i64>) {
    use starorg_telemetry::gamelog::{GameLog, missions::SharedMissions, mock};
    let now = 1_795_123_456_789;
    let m = SharedMissions::default();
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(m.clone()));
    for l in mock::session_lines(now, false)
        .into_iter()
        .chain(mock::mission_lines(now))
        .chain(mock::summary_lines(now))
    {
        log.fold_line(&l);
    }
    // Wallet samples of live frames (step M7, synthetic balances): the delivery run that
    // ended 500 s ago is paid 8 s later, then some is spent.
    for (ago_s, balance) in MISSIONS_SAMPLE_BALANCES {
        m.on_balance(balance, now - ago_s * 1000);
    }
    // The mock frame's game.debug values (package C), a second before the sample's time.
    m.on_net(
        starorg_telemetry::gamelog::missions::health::ServerNet {
            ping_ms: Some(48.0),
            packet_loss_pct: Some(0.2),
            server_fps: Some(28.5),
        },
        now - 1000,
    );
    (m.view(now), m.payouts())
}

/// Synthetic wallet balances fed to [`missions_sample`] (seconds before its time, balance):
/// none of them may appear in a sample.
const MISSIONS_SAMPLE_BALANCES: [(i64, i64); 8] = [
    // The farm (package B): the first delivery run and two courier runs paid; the third
    // courier run is not, so the farm's total includes one estimate.
    (2010, 4_033_837),
    (1990, 4_046_337),
    (1490, 4_058_837),
    (1130, 4_071_337),
    (520, 4_071_337),
    (492, 4_083_837),
    (240, 4_082_637),
    (238, 4_082_237),
];

/// The synthetic missions as `telemetry_missions` serves them with a live frame tracking the
/// open contract and game data joined (step M6): invented contract, pool and blueprints.
fn missions_joined_sample() -> MissionsView {
    use starorg_core::enhance::owned::OwnedList;
    use starorg_core::model::{
        Blueprint, BlueprintPool, BlueprintPoolEntry, BlueprintReward, Contract, CrimeStat,
        GameData, ReputationReward, Wait,
    };
    use starorg_telemetry::gamelog::missions::tracked;
    let mut v = missions_sample();
    let frame = json!({"actor": {"state": {"tracked_contract": {"revision": 1, "details": {
        "title": "Mock Salvage Job", "current_objective": {"text": "Reach the wreck near Mock Harbor"},
        "objectives_completed": 0, "objectives_total": 2,
        "ends_at_unix_ms": "1795125256789"}}}}});
    tracked::overlay(&mut v, tracked::tracked_of(&frame));
    let bp = |short: &str, id: &str, produces: &str| Blueprint {
        record_name: format!("CraftingBlueprintRecord.{short}"),
        id: id.into(),
        produces: Some(produces.into()),
        ..Blueprint::default()
    };
    let gd = GameData {
        contracts: vec![Contract {
            debug_name: "Mock_Salvage_Easy".into(),
            cooldown: Some(Wait {
                minutes: 30.0,
                variation: 5.0,
            }),
            respawn: Some(Wait {
                minutes: 5.0,
                variation: 0.0,
            }),
            crime_stat: Some(CrimeStat { min: 0.0, max: 1.0 }),
            reputation: vec![ReputationReward {
                faction: Some("FactionReputation_Mock_Salvage".into()),
                faction_name_key: None,
                amount: 150.0,
                on_success: true,
                on_failure: false,
                scope: None,
            }],
            systems: vec!["Stanton".into()],
            blueprint_rewards: vec![BlueprintReward {
                pool: "Pool_Mock_Salvage".into(),
                chance: Some(0.5),
            }],
            ..Contract::default()
        }],
        blueprints: vec![
            bp("BP_Mock_Scraper", "mock-bp-1", "Mock_Scraper_Head"),
            bp("BP_Mock_Tractor", "mock-bp-2", "Mock_Tractor_Beam"),
        ],
        blueprint_pools: vec![BlueprintPool {
            name: "Pool_Mock_Salvage".into(),
            blueprints: ["BP_Mock_Scraper", "BP_Mock_Tractor"]
                .into_iter()
                .map(|b| BlueprintPoolEntry {
                    blueprint: b.into(),
                    weight: None,
                })
                .collect(),
        }],
        ..GameData::default()
    };
    let mut owned = OwnedList::default();
    owned.ids.insert("mock-bp-1".into());
    starorg_telemetry::gamelog::missions::details::MissionsIndex::build(&gd, None)
        .annotate(&mut v, &owned);
    crate::contract::mock_telemetry::mock_places().annotate(&mut v);
    v
}

/// The mission run history of the synthetic missions, then after a Clear at the same fixed
/// time (a store in memory, as on the mock).
fn mission_history_samples() -> (TelemetryMissionHistory, TelemetryMissionHistory) {
    use starorg_telemetry::gamelog::missions::store::{MAX_ROWS, RunStore};
    let now = 1_795_123_456_789;
    let mut s = RunStore::new(None);
    s.add(missions_sample().recent.into_iter().rev().collect());
    let view = |s: &mut RunStore| TelemetryMissionHistory {
        items: s.rows(),
        max_items: MAX_ROWS as u32,
        path: None,
        revision: s.revision,
        cleared_ms: s.cleared_ms(),
        error: s.error.clone(),
    };
    let full = view(&mut s);
    s.clear(now).unwrap();
    (full, view(&mut s))
}

/// The cooldowns of the synthetic missions at the same fixed time: the mock's game data
/// timers and one user entry (`[mission_cooldowns]`).
fn mission_cooldowns_sample() -> MissionCooldowns {
    use starorg_telemetry::gamelog::missions::cooldowns::{self, CooldownTable};
    let now = 1_795_123_456_789;
    let (m, payouts) = missions_fold_sample();
    let user = cooldowns::overrides_from_json(&json!({
        "Mock_Bounty_Medium": {"cooldown_min": 30, "latest_min": 45}
    }));
    let t = CooldownTable::build(
        &cooldowns::packaged(),
        &MockBackend::default().telemetry_contract_timers(),
        &user,
    );
    crate::telemetry::mission_cooldowns_of(Vec::new(), &m, &payouts, &t, None, now)
}

/// One sample per telemetry command and both event kinds (fixed times, for the file).
pub(super) fn telemetry_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let off = b.telemetry_status().unwrap();
    let configured = configure(&b, ptu(), on(true));
    let (s, rx) = sink();
    let mut started = b.telemetry_start(ptu(), s).unwrap();
    // The stream's thread may have connected already; the answer of a start says connecting.
    started.link = starorg_telemetry::live::LinkStatus::Connecting;
    let _ = next_frame(&rx);
    let actions = b.telemetry_actions().unwrap();
    let mut typed = b
        .telemetry_passphrase(TelemetryPassphraseRequest {
            value: Some("fake typed pass".into()),
        })
        .unwrap();
    // As the page sees a refusal: the sources by name, never a value.
    typed.link = starorg_telemetry::live::LinkStatus::PassphraseRefused {
        tried: vec!["typed".into(), "USER.cfg".into()],
    };
    assert!(
        !serde_json::to_string(&typed)
            .unwrap()
            .contains("fake typed")
    );
    // The game has made no passphrase yet (it answered, so it runs).
    let mut no_pass_yet = typed.clone();
    no_pass_yet.link = starorg_telemetry::live::LinkStatus::NoPassphraseYet;
    // "Remember passphrase on this PC" on: the typed one is kept (the mock: in memory).
    let mut remembered = b
        .telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: true })
        .unwrap();
    remembered.link = starorg_telemetry::live::LinkStatus::Connecting;
    assert!(
        !serde_json::to_string(&remembered)
            .unwrap()
            .contains("fake typed")
    );
    let mut forgotten = b.telemetry_passphrase_forget().unwrap();
    forgotten.link = starorg_telemetry::live::LinkStatus::Connecting;
    b.telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: false })
        .unwrap();
    // A port of the user's own in Settings that the game's log disagrees with: the notice.
    configure(
        &b,
        ptu(),
        TelemetrySettings {
            port: 2950,
            ..on(true)
        },
    );
    let mut port_notice = b.telemetry_status().unwrap();
    port_notice.link = starorg_telemetry::live::LinkStatus::Connected;
    let mut port_kept = b
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::KeepSettings,
            log_port: 2942,
        })
        .unwrap();
    port_kept.link = starorg_telemetry::live::LinkStatus::Connecting;
    configure(&b, ptu(), on(true));
    let pressed = b
        .telemetry_trigger(TelemetryTriggerRequest {
            action: "v_lights".into(),
            hold_ms: None,
            confirmed: true,
        })
        .unwrap();
    let refused = b
        .telemetry_trigger(TelemetryTriggerRequest {
            action: "v_self_destruct".into(),
            hold_ms: None,
            confirmed: false,
        })
        .unwrap();
    let stopped = b.telemetry_stop().unwrap();
    let recordings = b.telemetry_recordings().unwrap();
    let record_on = b
        .telemetry_record(TelemetryRecordRequest { on: true })
        .unwrap();
    b.telemetry_record(TelemetryRecordRequest { on: false })
        .unwrap();
    let name = recordings.items[0].name.clone();
    let (s2, _rx2) = sink();
    let mut replaying = b
        .telemetry_replay_start(TelemetryRecordingRef { name: name.clone() }, s2)
        .unwrap();
    // The player may have moved on already; the answer of a start is at 0.
    if let Some(r) = replaying.replay.as_mut() {
        r.position_ms = 0;
    }
    b.telemetry_replay_control(TelemetryReplayControl {
        playing: Some(false),
        ..Default::default()
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(150));
    let mut controlled = b
        .telemetry_replay_control(TelemetryReplayControl {
            playing: None,
            seek_ms: Some(30_000),
            speed: Some(2.0),
        })
        .unwrap();
    if let Some(r) = controlled.replay.as_mut() {
        r.position_ms = 30_000;
    }
    let deleted = b
        .telemetry_recording_delete(TelemetryRecordingRef {
            name: recordings.items[1].name.clone(),
        })
        .unwrap();
    b.telemetry_stop().unwrap();
    let mut history = starorg_telemetry::history::History::default();
    let schema = starorg_telemetry::mock::schema();
    for i in 0..3u32 {
        let f = crate::telemetry::mock_frame(
            &schema,
            u64::from(i),
            f64::from(i),
            &starorg_telemetry::mock::MockState::default(),
        );
        history.push(1_795_123_456_000 + u64::from(i) * 1000, &f.snapshot);
    }
    let history = history.since(None, None);
    let replay_ev = TelemetryEvent {
        session: 3,
        status: None,
        frame: None,
        replay: Some(TelemetryReplayState {
            name: name.clone(),
            start_ms: 1_795_100_000_000,
            position_ms: 12_250,
            duration_ms: 240_000,
            playing: true,
            speed: 1.0,
            ended: false,
        }),
        alerts: Vec::new(),
        gamelog: None,
        context: None,
    };
    let mut frame = crate::telemetry::mock_frame(
        &schema,
        42,
        3.0,
        &starorg_telemetry::mock::MockState::default(),
    );
    frame.received_ms = 1_795_123_456_789;
    let status_ev = TelemetryEvent::of(
        1,
        starorg_telemetry::live::LiveEvent::Status(starorg_telemetry::live::LinkStatus::Connected),
    );
    let mut frame_ev = TelemetryEvent::of(
        1,
        starorg_telemetry::live::LiveEvent::Frame(Box::new(frame)),
    );
    let mut context = starorg_telemetry::context::ContextTracker::default();
    frame_ev.context = Some(
        context
            .update(
                frame_ev.frame.as_ref().map(|f| &f.raw),
                true,
                &[],
                1_795_123_456.789,
            )
            .context,
    );
    let alerts_off = b.telemetry_alerts().unwrap();
    let mut chosen = TelemetryAlertSettings {
        notifications: TelemetryNotifications::InAppSound,
        ..TelemetryAlertSettings::default()
    };
    chosen.overrides.insert(
        "hull_half".into(),
        TelemetryRuleOverride {
            value: Some(0.6),
            cooldown_s: Some(20.0),
            ..TelemetryRuleOverride::default()
        },
    );
    let watches_none = b.telemetry_log_watches().unwrap();
    let watch_saved = b
        .telemetry_log_watch_save(log_watch(1, "Added notification"))
        .unwrap();
    let watch_tested = b
        .telemetry_log_watch_test(TelemetryLogWatchTest {
            pattern: "Added notification * Armistice".into(),
        })
        .unwrap();
    let sounds_empty = b.telemetry_sounds().unwrap();
    let sound_added = b.telemetry_sound_import().unwrap();
    let fid = sound_added.files[0].id.clone();
    let sound_data = b
        .telemetry_sound_data(TelemetrySoundRef { id: fid.clone() })
        .unwrap();
    chosen.sounds.critical = TelemetrySoundChoice::File { file: fid.clone() };
    chosen.sounds.volume = 80;
    chosen.sounds.rules.insert(
        "g_load".into(),
        TelemetrySoundChoice::ToneSpeech {
            tone: "siren".into(),
        },
    );
    chosen
        .sounds
        .events
        .insert("qt_route".into(), TelemetrySoundChoice::tone("rise"));
    chosen.sounds.rules.insert(
        "missile_incoming".into(),
        TelemetrySoundChoice::ToneVoice {
            tone: "siren".into(),
            pack: "santa".into(),
        },
    );
    let alerts_on = b.telemetry_alerts_configure(chosen).unwrap();
    // The quick Mute changes that switch only.
    let muted = b
        .telemetry_alerts_mute(TelemetryAlertsMute {
            muted: true,
            critical_only: None,
        })
        .unwrap();
    assert!(muted.settings.sounds.muted);
    let mut back = muted.settings.clone();
    back.sounds.muted = false;
    assert_eq!(back, alerts_on.settings);
    let unmuted = b
        .telemetry_alerts_mute(TelemetryAlertsMute {
            muted: false,
            critical_only: None,
        })
        .unwrap();
    assert_eq!(unmuted.settings, alerts_on.settings);
    let mut tested_event = b
        .telemetry_alert_test(TelemetryAlertTestRequest {
            rule: "event:qt_route".into(),
        })
        .unwrap();
    tested_event.at_ms = 1_795_123_456_789;
    let sound_renamed = b
        .telemetry_sound_rename(TelemetrySoundRename {
            id: fid.clone(),
            name: "Klaxon".into(),
        })
        .unwrap();
    let mut tested = b
        .telemetry_alert_test(TelemetryAlertTestRequest {
            rule: "hull_half".into(),
        })
        .unwrap();
    tested.at_ms = 1_795_123_456_789;
    let mut fired = tested.clone();
    fired.test = false;
    fired.text = fired.text.trim_start_matches("TEST: ").to_owned();
    let mut alert_ev = frame_ev.clone();
    alert_ev.alerts = vec![fired];
    let gamelog = gamelog_sample();
    let gamelog_ev = TelemetryEvent::gamelog(1, gamelog.clone());
    let fresh = MockBackend::default();
    let sessions = fresh.telemetry_sessions().unwrap();
    let usage = fresh.telemetry_usage().unwrap();
    let sessions_cleared = fresh.telemetry_sessions_clear().unwrap();
    let (mission_history, mission_history_cleared) = mission_history_samples();
    let control_states = {
        // the mock ship, 0.4 s after its frame; game data says it cannot mine
        let caps = starorg_telemetry::shipcaps::ShipCaps {
            guns: true,
            scan: true,
            quantum: true,
            ..Default::default()
        };
        let raw = frame_ev.frame.as_ref().map(|f| f.raw.clone()).unwrap();
        starorg_telemetry::controls::view(
            starorg_telemetry::controls::embedded(),
            Some((&raw, 0.4)),
            Some(&caps),
        )
    };
    let bridge_off = fresh.telemetry_bridge_status().unwrap();
    let bridge_on = fresh
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: true,
            port: starorg_core::config::BRIDGE_PORT,
        })
        .unwrap();
    let bridge_keys = fresh
        .telemetry_bridge_triggers(TelemetryBridgeTriggers {
            allow_triggers: true,
            approved: vec!["v_self_destruct".into()],
        })
        .unwrap();
    vec![
        ("telemetry_bridge_status", json!(bridge_off)),
        ("telemetry_bridge_configure", json!(bridge_on)),
        ("telemetry_bridge_triggers", json!(bridge_keys)),
        ("telemetry_control_states", json!(control_states)),
        (
            "telemetry_signals",
            json!(super::signals::view(
                &super::signals::tests::seeded_bus(),
                None,
                1_795_000_000_200
            )),
        ),
        // As this PC's own windows get it: the two blocks no other answer has.
        (
            "telemetry_signals_own",
            json!(super::signals::TelemetrySignals {
                version: starorg_signals::CATALOGUE_VERSION,
                seq: 3,
                at_ms: 1_795_000_000_200,
                values: Default::default(),
                plugin_values: Some(Default::default()),
                pc_values: Some({
                    let host = crate::telemetry::TelemetryHost::default();
                    let f = super::pc_values::test_frame("Mock Station", "Mock Moon", 3200.0);
                    host.keep_for_tests(&f, std::time::Duration::ZERO, None);
                    super::pc_values::block(&host.latest_whereabouts().1)
                }),
                server_values: Some(super::server_values::sample()),
            }),
        ),
        ("telemetry_sessions", json!(sessions)),
        ("telemetry_sessions_clear", json!(sessions_cleared)),
        ("telemetry_usage", json!(usage)),
        ("telemetry_missions", json!(Some(missions_sample()))),
        (
            "telemetry_missions_joined",
            json!(Some(missions_joined_sample())),
        ),
        ("telemetry_mission_history", json!(mission_history)),
        (
            "telemetry_mission_history_clear",
            json!(mission_history_cleared),
        ),
        (
            "telemetry_mission_cooldowns",
            json!(Some(mission_cooldowns_sample())),
        ),
        ("telemetry_event", json!(TELEMETRY_EVENT)),
        ("telemetry_gamelog", json!(Some(gamelog))),
        ("telemetry_people_clear", json!(None::<GameLogView>)),
        ("telemetry_event_gamelog", json!(gamelog_ev)),
        ("telemetry_status", json!(off)),
        ("telemetry_configure", json!(configured)),
        ("telemetry_start", json!(started)),
        ("telemetry_stop", json!(stopped)),
        ("telemetry_actions", json!(actions)),
        ("telemetry_trigger", json!(pressed)),
        ("telemetry_trigger_refused", json!(refused)),
        ("telemetry_event_status", json!(status_ev)),
        ("telemetry_event_frame", json!(frame_ev)),
        ("telemetry_event_replay", json!(replay_ev)),
        ("telemetry_history", json!(history)),
        ("telemetry_record", json!(record_on)),
        ("telemetry_passphrase", json!(typed)),
        ("telemetry_no_passphrase_yet", json!(no_pass_yet)),
        ("telemetry_passphrase_remember", json!(remembered)),
        ("telemetry_passphrase_forget", json!(forgotten)),
        ("telemetry_port_notice", json!(port_notice)),
        ("telemetry_port_choice", json!(port_kept)),
        ("telemetry_recordings", json!(recordings)),
        ("telemetry_recording_delete", json!(deleted)),
        ("telemetry_replay_start", json!(replaying)),
        ("telemetry_replay_control", json!(controlled)),
        ("telemetry_event_alert", json!(alert_ev)),
        ("telemetry_alerts", json!(alerts_off)),
        ("telemetry_alerts_configure", json!(alerts_on)),
        ("telemetry_alerts_mute", json!(muted)),
        ("telemetry_alert_test", json!(tested)),
        ("telemetry_alert_test_event", json!(tested_event)),
        ("telemetry_sounds", json!(sounds_empty)),
        ("telemetry_sound_import", json!(sound_added)),
        ("telemetry_sound_rename", json!(sound_renamed)),
        ("telemetry_sound_data", json!(sound_data)),
        ("telemetry_log_watches", json!(watches_none)),
        ("telemetry_log_watch_save", json!(watch_saved)),
        ("telemetry_log_watch_test", json!(watch_tested)),
    ]
}

fn log_watch(slot: u8, pattern: &str) -> TelemetryLogWatch {
    TelemetryLogWatch {
        slot,
        name: "Mock watch".into(),
        pattern: pattern.into(),
        active_s: 10,
    }
}

#[test]
fn log_watches_are_saved_checked_and_removed() {
    let b = MockBackend::default();
    let save = |s, p| b.telemetry_log_watch_save(log_watch(s, p));
    save(3, "door * open").unwrap();
    save(1, "hangar").unwrap();
    // The same slot again replaces it.
    let v = save(3, "door shut").unwrap();
    let slots: Vec<_> = v
        .watches
        .iter()
        .map(|w| (w.slot, w.pattern.as_str()))
        .collect();
    assert_eq!(slots, [(1, "hangar"), (3, "door shut")]);
    for (s, p) in [(0, "door"), (9, "door"), (2, "a*b"), (2, "")] {
        assert_eq!(save(s, p).unwrap_err().code, ErrorCode::Invalid, "{s} {p}");
    }
    let test = |p: &str| b.telemetry_log_watch_test(TelemetryLogWatchTest { pattern: p.into() });
    assert!(test("***").is_err());
    assert!(test("Added notification").unwrap().matched > 0);
    // What Test found is nowhere else.
    let v = b
        .telemetry_log_watch_remove(TelemetryLogWatchRef { slot: 1 })
        .unwrap();
    assert_eq!(v.watches.len(), 1);
}

#[test]
fn notifications_are_off_by_default_and_their_own_choice() {
    let b = MockBackend::default();
    let a = b.telemetry_alerts().unwrap();
    assert_eq!(a.settings.notifications, TelemetryNotifications::Off);
    assert!(a.settings.overrides.is_empty());
    assert_eq!(a.settings.sounds, TelemetrySoundSettings::default());
    assert_eq!(a.tones.len(), 10);
    assert!(a.event_sounds.iter().any(|e| e.kind == "qt_route"));
    // Every rule on by default except sc-telemetry's own off one (a corpse nearby), heart rate
    // and a minor injury.
    let off_by_default = ["corpse", "heart_rate_high", "injury_minor"];
    assert!(
        a.rules.len() >= 15
            && a.rules
                .iter()
                .all(|r| r.enabled != off_by_default.contains(&r.id.as_str()))
    );
    assert!(a.active.is_empty());
    // Metrics + actions on: notifications stay off.
    configure(&b, ptu(), on(true));
    assert_eq!(
        b.telemetry_alerts().unwrap().settings.notifications,
        TelemetryNotifications::Off
    );
    let e = b
        .telemetry_alert_test(TelemetryAlertTestRequest {
            rule: "hull_half".into(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid, "no test alert while off");
    // Notifications on; Metrics off again: the choice is kept as it is.
    let r = b
        .telemetry_alerts_configure(TelemetryAlertSettings {
            notifications: TelemetryNotifications::InApp,
            ..TelemetryAlertSettings::default()
        })
        .unwrap();
    assert_eq!(r.settings.notifications, TelemetryNotifications::InApp);
    configure(&b, ptu(), off());
    assert_eq!(
        b.telemetry_alerts().unwrap().settings.notifications,
        TelemetryNotifications::InApp
    );
    assert!(
        !b.telemetry_alerts().unwrap().evaluating,
        "no stream, no evaluation"
    );
    let t = b
        .telemetry_alert_test(TelemetryAlertTestRequest {
            rule: "hull_half".into(),
        })
        .unwrap();
    assert!(
        t.test && t.sound.is_none() && t.speech.is_none(),
        "in app only"
    );
}

#[test]
fn rule_overrides_are_checked_and_kept() {
    let b = MockBackend::default();
    let mut a = TelemetryAlertSettings::default();
    a.overrides.insert(
        "boost_low".into(),
        TelemetryRuleOverride {
            rearm: Some(0.1),
            ..TelemetryRuleOverride::default()
        },
    );
    let e = b.telemetry_alerts_configure(a.clone()).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(e.message.contains("boost_low"), "{}", e.message);
    assert!(
        b.telemetry_alerts().unwrap().settings.overrides.is_empty(),
        "nothing saved"
    );
    a.overrides.insert(
        "boost_low".into(),
        TelemetryRuleOverride {
            enabled: Some(false),
            ..TelemetryRuleOverride::default()
        },
    );
    let r = b.telemetry_alerts_configure(a).unwrap();
    let rule = r.rules.iter().find(|r| r.id == "boost_low").unwrap();
    assert!(!rule.enabled && rule.default_enabled);
    assert_eq!(r.settings.overrides.len(), 1);
}

#[test]
fn the_synthetic_stream_carries_no_alerts_while_off() {
    let b = MockBackend::default();
    configure(&b, ptu(), on(false));
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    for _ in 0..5 {
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("an event");
        assert!(ev.alerts.is_empty());
    }
    b.telemetry_stop().unwrap();
}

#[test]
fn off_by_default_and_offered_for_5_0_only() {
    let b = MockBackend::default();
    let s = b.telemetry_status().unwrap();
    assert_eq!(s.settings, off());
    assert_eq!(s.endpoint, "127.0.0.1:2942");
    assert_eq!(s.discovery, None);
    assert_eq!(
        serde_json::to_value(&s.link).unwrap(),
        json!({"state": "disabled"})
    );
    let ch = |name: &str| s.channels.iter().find(|c| c.channel == name).unwrap();
    assert!(ch("PTU").offered, "PTU runs 5.0");
    assert_eq!(ch("PTU").game_version.as_deref(), Some("5.0.0"));
    for old in ["LIVE", "HOTFIX"] {
        let c = ch(old);
        assert!(!c.offered);
        assert!(
            c.reason.as_deref().unwrap().contains("4.10.0"),
            "{:?}",
            c.reason
        );
    }
    assert!(s.env_help.contains("GRPC_CLIENT_SERVER_PORT"));
    assert!(s.env_help.contains("Never set GRPC_CLIENT_SERVER_EXTERNAL"));
    assert!(s.dangerous.contains(&"v_self_destruct".to_string()));
}

#[test]
fn switching_on_needs_an_offered_channel_and_writes_the_lines() {
    let b = MockBackend::default();
    let e = b
        .telemetry_configure(TelemetryConfigureRequest {
            target: Some(live()),
            settings: on(false),
            replace_other: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(e.message.contains("4.10.0"), "{}", e.message);
    assert!(
        !b.telemetry_status().unwrap().settings.enabled,
        "nothing saved"
    );
    let e = b
        .telemetry_configure(TelemetryConfigureRequest {
            target: None,
            settings: on(false),
            replace_other: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    let e = b
        .telemetry_configure(TelemetryConfigureRequest {
            target: Some(ptu()),
            settings: TelemetrySettings {
                port: 80,
                ..on(false)
            },
            replace_other: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);

    let r = configure(&b, ptu(), on(false));
    assert_eq!(r.telemetry_line.unwrap().outcome, LineOutcome::Written);
    assert_eq!(r.triggers_line.unwrap().outcome, LineOutcome::NotOurs);
    assert_eq!(r.displayinfo_line.unwrap().outcome, LineOutcome::Written);
    let c = |s: &TelemetryStatus| {
        s.channels
            .iter()
            .find(|c| c.channel == "PTU")
            .cloned()
            .unwrap()
    };
    assert_eq!(c(&r.status).telemetry_line.state, CvarState::Set);
    assert_eq!(c(&r.status).triggers_line.state, CvarState::Missing);
    let r = configure(&b, ptu(), on(true));
    assert_eq!(r.telemetry_line.unwrap().outcome, LineOutcome::AlreadySet);
    assert_eq!(r.triggers_line.unwrap().outcome, LineOutcome::Written);
    let r = b
        .telemetry_configure(TelemetryConfigureRequest {
            target: Some(ptu()),
            settings: TelemetrySettings {
                enabled: false,
                ..on(true)
            },
            replace_other: false,
        })
        .unwrap();
    assert_eq!(r.telemetry_line.unwrap().outcome, LineOutcome::Reverted);
    assert_eq!(r.displayinfo_line.unwrap().outcome, LineOutcome::Reverted);
    assert_eq!(c(&r.status).telemetry_line.state, CvarState::Missing);
    assert_eq!(c(&r.status).triggers_line.state, CvarState::Missing);
    assert_eq!(c(&r.status).displayinfo_line.state, CvarState::Missing);
}

#[test]
fn the_stream_needs_the_switch_and_the_synthetic_one_runs_and_stops() {
    let b = MockBackend::default();
    let (s, rx) = sink();
    assert_eq!(
        b.telemetry_start(ptu(), s.clone()).unwrap_err().code,
        ErrorCode::Invalid
    );
    configure(&b, ptu(), on(false));
    assert_eq!(
        b.telemetry_start(live(), s.clone()).unwrap_err().code,
        ErrorCode::Invalid,
        "LIVE runs 4.10"
    );
    let st = b.telemetry_start(ptu(), s).unwrap();
    assert_eq!(st.streaming, Some(ptu()));
    assert_eq!(st.schema.as_ref().unwrap().origin, "synthetic");
    let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(first.session, st.session);
    assert_eq!(
        serde_json::to_value(first.status).unwrap(),
        json!({"state": "connecting"})
    );
    let f = next_frame(&rx);
    let ship = f.snapshot.ship.as_ref().expect("the mock flies a ship");
    assert_eq!(ship.lights, Some(true));
    assert!(f.raw["vehicle"]["state"].is_object());
    assert_eq!(
        serde_json::to_value(b.telemetry_status().unwrap().link).unwrap(),
        json!({"state": "connected"})
    );
    // Throttled to the UI rate: about 10 a second, never 20.
    let t0 = std::time::Instant::now();
    let mut n = 0;
    while t0.elapsed() < Duration::from_millis(1000) {
        if let Ok(ev) = rx.recv_timeout(Duration::from_millis(50))
            && ev.frame.is_some()
        {
            n += 1;
        }
    }
    assert!((5..=12).contains(&n), "{n} frames in 1 s");

    // Off stops it and releases the lines.
    let r = b
        .telemetry_configure(TelemetryConfigureRequest {
            target: None,
            settings: off(),
            replace_other: false,
        })
        .unwrap();
    assert_eq!(r.status.streaming, None);
    assert_eq!(
        serde_json::to_value(&r.status.link).unwrap(),
        json!({"state": "disabled"})
    );
    std::thread::sleep(Duration::from_millis(200));
    while rx.try_recv().is_ok() {}
    std::thread::sleep(Duration::from_millis(300));
    assert!(rx.try_recv().is_err(), "no event after the stop");
}

#[test]
fn triggers_need_their_own_switch_and_the_gate() {
    let b = MockBackend::default();
    configure(&b, ptu(), on(false));
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_frame(&rx);
    let press = |action: &str, hold_ms, confirmed| {
        b.telemetry_trigger(TelemetryTriggerRequest {
            action: action.into(),
            hold_ms,
            confirmed,
        })
        .unwrap()
    };
    let r = press("v_lights", None, true);
    assert_eq!(r.refused.unwrap().reason, "disabled");
    assert!(r.outcome.is_none());
    let a = b.telemetry_actions().unwrap();
    assert!(!a.triggers_active);
    assert_eq!(a.source, "mock");
    assert!(!a.actions.is_empty(), "listed even while presses are off");

    configure(&b, ptu(), on(true));
    let a = b.telemetry_actions().unwrap();
    assert!(a.triggers_active);
    assert!(
        a.actions
            .iter()
            .any(|x| x.action_name == "v_invoke_ping" && x.holdable)
    );
    let r = press("v_lights", None, true);
    assert_eq!(r.outcome.unwrap().status.as_str(), "OK");
    // The next frames show the lights off.
    let mut off = false;
    for _ in 0..20 {
        if next_frame(&rx).snapshot.ship.unwrap().lights == Some(false) {
            off = true;
            break;
        }
    }
    assert!(off, "a press reaches the synthetic game");
    assert_eq!(
        press("v_lights", None, true).refused.unwrap().reason,
        "debounced"
    );
    assert_eq!(
        press("nope_not_listed", None, true).refused.unwrap().reason,
        "not_listed"
    );
    assert_eq!(
        press("Bad Name", None, true).refused.unwrap().reason,
        "invalid_name"
    );
    assert_eq!(
        press("toggle_flashlight", Some(500), true)
            .refused
            .unwrap()
            .reason,
        "hold_not_allowed"
    );
    assert_eq!(
        press("v_self_destruct", None, false)
            .refused
            .unwrap()
            .reason,
        "needs_confirm"
    );
    let held = press("v_invoke_ping", Some(1500), true);
    assert_eq!(held.outcome.unwrap().status.as_str(), "OK");
    assert!(
        b.activity(10)
            .unwrap()
            .iter()
            .any(|e| e.message.contains("Game action v_lights: OK"))
    );
    b.telemetry_stop().unwrap();
    let r = press("v_lights_on", None, true);
    assert!(r.error.unwrap().contains("not running"));
}

#[test]
fn a_new_stream_replaces_the_old_one() {
    let b = MockBackend::default();
    configure(&b, ptu(), on(false));
    let (s1, rx1) = sink();
    let a = b.telemetry_start(ptu(), s1).unwrap().session;
    let _ = next_frame(&rx1);
    let (s2, rx2) = sink();
    let c = b.telemetry_start(ptu(), s2).unwrap().session;
    assert!(c > a);
    let f = rx2.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(f.session, c);
    std::thread::sleep(Duration::from_millis(250));
    while rx1.try_recv().is_ok() {}
    std::thread::sleep(Duration::from_millis(300));
    assert!(rx1.try_recv().is_err(), "the old stream is gone");
    b.telemetry_stop().unwrap();
}

#[test]
fn record_sessions_is_its_own_switch_and_replays_play_into_the_screen() {
    let b = MockBackend::default();
    // Off by default; Metrics alone never turns it on.
    assert!(!b.telemetry_status().unwrap().settings.record);
    let s = configure(&b, ptu(), on(true)).status;
    assert!(!s.settings.record && s.recording.is_none());
    // Its own command; a configure keeps it.
    assert!(
        b.telemetry_record(TelemetryRecordRequest { on: true })
            .unwrap()
            .settings
            .record
    );
    assert!(configure(&b, ptu(), on(false)).status.settings.record);
    let before = b.telemetry_recordings().unwrap().items.len();
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_frame(&rx);
    let st = b.telemetry_status().unwrap();
    let rec = st.recording.clone().expect("recording");
    let list = b.telemetry_recordings().unwrap();
    assert_eq!(list.items.len(), before + 1);
    assert_eq!(list.recording.as_deref(), Some(rec.as_str()));
    let e = b
        .telemetry_recording_delete(TelemetryRecordingRef { name: rec.clone() })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    // History over the contract: incremental within an epoch.
    let h = b
        .telemetry_history(TelemetryHistoryRequest::default())
        .unwrap();
    assert!(h.reset && !h.t_ms.is_empty());
    let more = b
        .telemetry_history(TelemetryHistoryRequest {
            epoch: Some(h.epoch),
            since_ms: h.t_ms.last().copied(),
        })
        .unwrap();
    assert!(!more.reset);
    assert!(more.t_ms.iter().all(|t| t > h.t_ms.last().unwrap()));
    // A replay replaces the stream: no channel, the replay in the status.
    let (s, rx) = sink();
    let r = b
        .telemetry_replay_start(TelemetryRecordingRef { name: rec.clone() }, s)
        .unwrap();
    assert!(r.streaming.is_none());
    assert_eq!(r.replay.as_ref().unwrap().name, rec);
    assert!(r.recording.is_none(), "the stream's recording ended");
    let f = next_frame(&rx);
    assert!(f.snapshot.ship.is_some());
    let c = b
        .telemetry_replay_control(TelemetryReplayControl {
            speed: Some(0.0),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(c.replay.unwrap().speed, 0.25);
    b.telemetry_stop().unwrap();
    assert!(b.telemetry_status().unwrap().replay.is_none());
    let e = b
        .telemetry_replay_control(TelemetryReplayControl::default())
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    b.telemetry_recording_delete(TelemetryRecordingRef { name: rec })
        .unwrap();
    assert_eq!(b.telemetry_recordings().unwrap().items.len(), before);
    // Off: recording stops with the rest, the choice is kept for next time.
    let s = configure(&b, ptu(), off()).status;
    assert!(s.settings.record && s.recording.is_none());
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("telemetry.ts")).unwrap();
    use CvarState as C;
    assert_eq!(
        ts_union(&ts, "CvarState"),
        names(&[C::NoFile, C::Missing, C::Set, C::Other])
    );
    use LineOutcome as L;
    assert_eq!(
        ts_union(&ts, "LineOutcome"),
        names(&[
            L::AlreadySet,
            L::Written,
            L::NeedsDecision,
            L::NotOurs,
            L::StillUsed,
            L::Reverted,
            L::ChangedSince,
            L::Failed,
        ])
    );
    assert_eq!(
        ts_union(&ts, "HelpOs"),
        names(&[HelpOs::Windows, HelpOs::Linux])
    );
    use starorg_telemetry::live::LinkStatus as S;
    let states: Vec<String> = [
        S::Disabled,
        S::NoSchema {
            reason: String::new(),
        },
        S::Connecting,
        S::Connected,
        S::GameNotRunning,
        S::PassphraseRefused { tried: Vec::new() },
        S::NoPassphraseYet,
        S::Unreachable {
            reason: String::new(),
        },
    ]
    .iter()
    .map(|s| {
        serde_json::to_value(s).unwrap()["state"]
            .as_str()
            .unwrap()
            .to_string()
    })
    .collect();
    assert_eq!(ts_union(&ts, "LinkState"), states);
    use starorg_telemetry::trigger::Refusal as R;
    let refusals: Vec<String> = [
        R::Disabled,
        R::InvalidName,
        R::InvalidHold,
        R::NotListed,
        R::HoldNotAllowed,
        R::NeedsConfirm,
        R::InFlight,
        R::Debounced,
    ]
    .iter()
    .map(|r| TelemetryRefusal::of(r).reason)
    .collect();
    assert_eq!(ts_union(&ts, "RefusalReason"), refusals);
    use TelemetryBridgeState as B;
    assert_eq!(
        ts_union(&ts, "TelemetryBridgeState"),
        names(&[B::Off, B::Waiting, B::Listening, B::PortInUse, B::Failed])
    );
    use TelemetryNotifications as N;
    assert_eq!(
        ts_union(&ts, "TelemetryNotifications"),
        names(&[N::Off, N::InApp, N::InAppSound])
    );
    use AlertSeverity as V;
    assert_eq!(
        ts_union(&ts, "AlertSeverity"),
        names(&[V::Info, V::Warn, V::Critical])
    );
    use AlertScope as P;
    assert_eq!(
        ts_union(&ts, "AlertScope"),
        names(&[P::Any, P::Vehicle, P::Pilot, P::OnFoot])
    );
    use starorg_telemetry::context::Mode as M;
    assert_eq!(
        ts_union(&ts, "ContextMode"),
        names(&[
            M::Offline,
            M::Loading,
            M::Menu,
            M::Onfoot,
            M::Eva,
            M::Pilot,
            M::Gunner,
            M::Crew,
        ])
    );
    use starorg_telemetry::frames::LampLevel as LL;
    assert_eq!(
        ts_union(&ts, "TelemetryLampLevel"),
        names(&[LL::Off, LL::Nominal, LL::Minor, LL::Major, LL::Unknown])
    );
    use starorg_telemetry::frames::QuantumState as Q;
    assert_eq!(
        ts_union(&ts, "TelemetryQuantumState"),
        names(&[Q::Off, Q::Idle, Q::Aligning, Q::Traveling, Q::Cooldown])
    );
    use starorg_telemetry::gamelog::EventKind as K;
    assert_eq!(
        ts_union(&ts, "GameLogEventKind"),
        names(&[
            K::LogStarted,
            K::SessionJoin,
            K::SessionShardChange,
            K::SessionLeave,
            K::SessionSystem,
            K::SessionQueue,
            K::SessionHubDown,
            K::SessionHubUp,
            K::SessionDisconnect,
            K::SessionDropped,
            K::NearbyShip,
            K::QtRoute,
            K::QtArrived,
            K::Zone,
            K::VehicleReleased,
            K::VehicleDestroyed,
            K::CorpseItems,
            K::Spawned,
            K::Respawned,
            K::RefineryDone,
            K::Injury,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PersonRelation"),
        starorg_telemetry::gamelog::people::RELATIONS
    );
    assert_eq!(ts_union(&ts, "LeftReason"), names(&LeftReason::ALL));
    assert_eq!(
        ts_union(&ts, "MissionResult"),
        names(&[
            MissionResult::Complete,
            MissionResult::Fail,
            MissionResult::Abandon,
            MissionResult::Withdrawn,
            MissionResult::Expired,
        ])
    );
    assert_eq!(
        ts_union(&ts, "MissionPlace"),
        names(&[MissionPlace::Menu, MissionPlace::Pu, MissionPlace::Arena])
    );
    assert_eq!(
        ts_union(&ts, "MissionLimitBasis"),
        names(&[
            MissionLimitBasis::Gamedata,
            MissionLimitBasis::Game,
            MissionLimitBasis::None
        ])
    );
    assert_eq!(
        ts_union(&ts, "TrackedMatch"),
        names(&[
            TrackedMatch::Title,
            TrackedMatch::IdUnverified,
            TrackedMatch::Synthesised,
        ])
    );
    assert_eq!(
        ts_union(&ts, "CooldownBasis"),
        names(&[
            CooldownBasis::Gamedata,
            CooldownBasis::Config,
            CooldownBasis::Observed,
            CooldownBasis::None,
        ])
    );
    {
        use starorg_telemetry::gamelog::missions::cooldowns::ReadyStage;
        assert_eq!(
            ts_union(&ts, "ReadyStage"),
            names(&[ReadyStage::Maybe, ReadyStage::Up])
        );
    }
    assert_eq!(
        ts_union(&ts, "HealthLevel"),
        names(&[
            HealthLevel::Ok,
            HealthLevel::Degraded,
            HealthLevel::Bad,
            HealthLevel::Unknown,
        ])
    );
    {
        use starorg_telemetry::gamelog::missions::summary::TimelineKind as K;
        assert_eq!(
            ts_union(&ts, "TimelineKind"),
            names(&[
                K::Join,
                K::Shard,
                K::Accept,
                K::End,
                K::Income,
                K::Spend,
                K::Disconnect,
                K::Blueprint,
                K::Death,
                K::Ship,
                K::Arena,
                K::Refinery,
            ])
        );
    }
    let start = ts
        .find("export const TELEMETRY_COMMANDS = [")
        .expect("telemetry.ts has TELEMETRY_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, TELEMETRY_COMMAND_NAMES);
    assert!(ts.contains(&format!("TELEMETRY_EVENT = '{TELEMETRY_EVENT}'")));
    assert!(ts.contains(&format!(
        "TELEMETRY_STATUS_EVENT = '{TELEMETRY_STATUS_EVENT}'"
    )));
}

#[test]
fn telemetry_over_ipc_takes_a_req() {
    let v = ipc("telemetry_status", json!({})).unwrap();
    assert_eq!(v["settings"]["enabled"], json!(false));
    let e = ipc(
        "telemetry_configure",
        json!({"req": {"target": {"install": "inst-7f3a", "channel": "LIVE"}, "settings": {"enabled": true, "port": 2942, "triggers": false}, "replace_other": false}}),
    )
    .unwrap_err();
    assert_eq!(e["code"], json!("invalid"));
    let e = ipc(
        "telemetry_start",
        json!({"req": {"install": "inst-7f3a", "channel": "PTU"}}),
    )
    .unwrap_err();
    assert_eq!(e["code"], json!("invalid"), "off by default");
    let v = ipc(
        "telemetry_trigger",
        json!({"req": {"action": "v_lights", "hold_ms": null, "confirmed": true}}),
    )
    .unwrap();
    assert_eq!(v["refused"]["reason"], json!("disabled"));
    let v = ipc("telemetry_alerts", json!({})).unwrap();
    assert_eq!(v["settings"]["notifications"], json!("off"));
    let v = ipc(
        "telemetry_alerts_configure",
        json!({"req": {"notifications": "in_app", "speech": false, "overrides": {"g_load": {"enabled": false, "cooldown_s": null, "value": null, "rearm": null}}}}),
    )
    .unwrap();
    assert_eq!(
        v["settings"]["overrides"]["g_load"]["enabled"],
        json!(false)
    );
    // A fresh backend: notifications off, so no test alert.
    let e = ipc("telemetry_alert_test", json!({"req": {"rule": "g_load"}})).unwrap_err();
    assert_eq!(e["code"], json!("invalid"));
}

#[test]
fn the_join_history_lists_newest_first_clears_and_is_counted_by_storage() {
    let b = MockBackend::default();
    let v = b.telemetry_sessions().unwrap();
    assert_eq!(v.items.len(), 4, "seeded");
    assert!(v.items[0].joined_ms > v.items[3].joined_ms, "newest first");
    assert!(v.items.iter().any(|r| r.dropped));
    assert_eq!(v.max_items, 2000);
    assert!(v.path.is_none(), "memory only on the mock");
    let json = serde_json::to_string(&v).unwrap();
    for bad in ["address", "port", "203.0.113", "session_id", "TestPilot"] {
        assert!(!json.contains(bad), "{bad} in {json}");
    }
    let area = |b: &MockBackend| {
        b.storage_status()
            .unwrap()
            .areas
            .into_iter()
            .find(|a| a.id == StorageAreaId::TelemetrySessions)
            .unwrap()
    };
    let a = area(&b);
    assert!(a.bytes > 0 && !a.in_cache);
    let cleared = b.telemetry_sessions_clear().unwrap();
    assert!(cleared.items.is_empty());
    assert!(cleared.revision > v.revision);
    assert_eq!(area(&b).bytes, 0);
}

#[test]
fn the_long_term_totals_are_seeded_cleared_with_the_join_history_and_counted_by_storage() {
    let b = MockBackend::default();
    let area = |b: &MockBackend| {
        b.storage_status()
            .unwrap()
            .areas
            .into_iter()
            .find(|a| a.id == StorageAreaId::TelemetrySessions)
            .unwrap()
    };
    let with_both = area(&b);
    let u = b.telemetry_usage().unwrap();
    assert!(u.path.is_none(), "memory only on the mock");
    assert_eq!((u.usage.launches, u.usage.arena_matches), (14, 3));
    assert_eq!(u.usage.ships.len(), 4);
    let json = serde_json::to_string(&u).unwrap();
    for bad in ["balance", "auec", "TestPilot", "shard"] {
        assert!(!json.contains(bad), "{bad} in {json}");
    }
    // The storage row counts the totals beside the join history.
    let sessions_only = {
        let s = b.telemetry_sessions().unwrap();
        serde_json::to_vec(&s.items).unwrap().len() as u64
    };
    assert!(with_both.bytes > sessions_only, "{with_both:?}");
    // One Clear empties both and counting starts again from then.
    b.telemetry_sessions_clear().unwrap();
    let after = b.telemetry_usage().unwrap();
    assert!(after.usage.ships.is_empty() && after.usage.launches == 0);
    assert!(after.usage.since_ms > u.usage.since_ms);
    assert!(after.revision > u.revision);
    assert_eq!(area(&b).bytes, 0);
}

#[test]
fn a_replay_needs_the_switch_and_shard_history_is_its_own() {
    let b = MockBackend::default();
    let name = b.telemetry_recordings().unwrap().items[0].name.clone();
    let e = b
        .telemetry_replay_start(TelemetryRecordingRef { name: name.clone() }, sink().0)
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid, "off: no replay either");
    configure(&b, ptu(), on(false));
    assert!(
        b.telemetry_replay_start(TelemetryRecordingRef { name }, sink().0)
            .unwrap()
            .replay
            .is_some()
    );
    b.telemetry_stop().unwrap();
    // Shard history: off with Game.log events on, and nothing without Game.log events.
    let s = configure(&b, ptu(), with_gamelog(true)).status.settings;
    assert!(!s.sessions && !s.sessions_active());
    let s = configure(
        &b,
        ptu(),
        TelemetrySettings {
            sessions: true,
            ..on(false)
        },
    )
    .status
    .settings;
    assert!(s.sessions && !s.sessions_active());
    let s = configure(
        &b,
        ptu(),
        TelemetrySettings {
            sessions: true,
            ..with_gamelog(false)
        },
    )
    .status
    .settings;
    assert!(s.sessions_active());
}

#[test]
fn game_log_events_need_their_own_switch_and_people_another() {
    let b = MockBackend::default();
    configure(&b, ptu(), on(false));
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_frame(&rx);
    assert_eq!(b.telemetry_gamelog().unwrap(), None, "off by default");
    for _ in 0..5 {
        let ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(ev.gamelog.is_none());
    }

    // On while streaming: the reader starts for the running stream; no people yet.
    let session = configure(&b, ptu(), with_gamelog(false)).status.session;
    let g = next_gamelog(&rx);
    assert_eq!(g.source, "mock");
    assert!(g.found && g.people.is_none());
    assert!(
        g.events
            .iter()
            .any(|e| e.kind == starorg_telemetry::gamelog::EventKind::Respawned)
    );
    let json = serde_json::to_string(&g).unwrap();
    assert!(
        !json.contains("TestPilot"),
        "no handle without People: {json}"
    );
    assert_eq!(
        b.telemetry_status().unwrap().session,
        session,
        "the stream kept running"
    );

    // People on: the reader starts over with the roster.
    configure(&b, ptu(), with_gamelog(true));
    let p = loop {
        if let Some(p) = next_gamelog(&rx).people {
            break p;
        }
    };
    assert!(p.counts.total >= 3, "{p:?}");
    assert_eq!(p.self_name.as_deref(), Some("TestPilot_Self"));
    let cleared = b.telemetry_people_clear().unwrap().unwrap();
    assert!(cleared.people.unwrap().people.is_empty());

    // Off again: the reader stops and holds nothing.
    configure(&b, ptu(), on(false));
    assert_eq!(b.telemetry_gamelog().unwrap(), None);
    assert_eq!(b.telemetry_people_clear().unwrap(), None);
    b.telemetry_stop().unwrap();
}

#[test]
fn the_game_log_reader_stops_with_the_stream_and_a_new_stream_starts_its_own() {
    let b = MockBackend::default();
    configure(&b, ptu(), with_gamelog(true));
    assert_eq!(b.telemetry_gamelog().unwrap(), None, "no stream, no reader");
    let (s, rx) = sink();
    let a = b.telemetry_start(ptu(), s.clone()).unwrap().session;
    let g = next_gamelog(&rx);
    assert!(g.people.is_some());
    let c = b.telemetry_start(ptu(), s).unwrap().session;
    assert!(c > a);
    let ev = loop {
        let ev = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if ev.gamelog.is_some() && ev.session == c {
            break ev;
        }
    };
    assert_eq!(ev.session, c);
    b.telemetry_stop().unwrap();
    assert_eq!(b.telemetry_gamelog().unwrap(), None);
    std::thread::sleep(Duration::from_millis(700));
    while rx.try_recv().is_ok() {}
    std::thread::sleep(Duration::from_millis(700));
    assert!(rx.try_recv().is_err(), "no Game.log view after the stop");
}

#[test]
fn control_states_follow_the_latest_frame_and_read_no_data_without_one() {
    let b = MockBackend::default();
    let none = b.telemetry_control_states().unwrap();
    assert!(none.stale && none.frame_age_s.is_none() && !none.caps_known);
    assert_eq!(none.controls.len(), 100);
    assert!(
        none.controls
            .iter()
            .all(|c| c.reason.as_deref() == Some("no data"))
    );
    assert_eq!(none.groups.len(), 35);
    configure(&b, ptu(), on(true));
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    next_frame(&rx);
    let v = b.telemetry_control_states().unwrap();
    assert!(!v.stale, "a fresh frame");
    assert!(v.frame_age_s.is_some_and(|a| a <= 3.0));
    let lights = v
        .controls
        .iter()
        .find(|c| c.action_name == "v_lights")
        .unwrap();
    assert!(lights.available && lights.verified && lights.text == "ON");
    // the mock knows no game data: nothing is gated
    let mining = v
        .controls
        .iter()
        .find(|c| c.action_name == "v_set_mining_mode")
        .unwrap();
    assert!(mining.available);
    b.telemetry_stop().unwrap();
}

#[test]
fn control_state_unions_list_every_variant() {
    use starorg_telemetry::controls::{Kind as K, Tone as T};
    let ts = std::fs::read_to_string(app_src().join("telemetry.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "TelemetryControlTone"),
        names(&[T::Lit, T::Muted, T::Na, T::Warn, T::Crit, T::Caution])
    );
    assert_eq!(
        ts_union(&ts, "TelemetryControlKind"),
        names(&[
            K::Bool,
            K::Enum,
            K::Availability,
            K::Annunciator,
            K::Value,
            K::AnyBool
        ])
    );
}

/// Wait up to 5 s for `f`.
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t0 = std::time::Instant::now();
    while !f() {
        assert!(t0.elapsed() < Duration::from_secs(5), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn bridge(enabled: bool) -> starorg_core::config::BridgePrefs {
    starorg_core::config::BridgePrefs {
        enabled,
        ..Default::default()
    }
}

#[test]
fn the_bridge_stream_runs_with_the_screen_closed_only_while_both_switches_are_on() {
    let b = MockBackend::default();
    let host = b.telemetry_host().clone();
    let hub = host.hub();
    // The bridge on, Live telemetry off: no stream.
    b.tele_set_bridge(bridge(true));
    assert!(host.target().is_none() && host.background().is_none());
    // Live telemetry on (with Game.log events), the bridge off: none either.
    b.tele_set_bridge(bridge(false));
    configure(&b, ptu(), with_gamelog(false));
    assert!(host.target().is_none());
    // Both on: the channel carrying the telemetry line streams, no screen attached.
    b.tele_set_bridge(bridge(true));
    assert_eq!(host.target(), Some(ptu()));
    assert_eq!(host.background(), Some(ptu()));
    assert!(!host.attached());
    until("frames in the hub", || {
        hub.snapshot(|_| None).frames_total > 2
    });
    until("the Game.log view in the hub", || hub.gamelog().is_some());
    let snap = hub.snapshot(|_| None);
    assert_eq!(
        (snap.status.as_str(), snap.source.as_str()),
        ("streaming", "mock")
    );
    assert!(!snap.stale && snap.frame.is_some());
    assert!(hub.gamelog().unwrap().people.is_none());
    // The screen sees no stream of its own.
    let st = b.telemetry_status().unwrap();
    assert!(st.streaming.is_none());
    assert_eq!(st.link, starorg_telemetry::live::LinkStatus::Disabled);
    // The screen opens: it takes the running stream over (same session, no restart).
    let session = host.session();
    let (s, rx) = sink();
    let st = b.telemetry_start(ptu(), s).unwrap();
    assert_eq!(st.streaming, Some(ptu()));
    assert_eq!(host.session(), session, "not started again");
    let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        first.status.is_some() && first.context.is_some(),
        "the state at once"
    );
    assert!(first.gamelog.is_some_and(|g| g.people.is_none()));
    let _ = next_frame(&rx);
    // The screen closes: the stream goes on for the bridge.
    let st = b.telemetry_stop().unwrap();
    assert!(st.streaming.is_none());
    assert_eq!(host.target(), Some(ptu()));
    assert!(!host.attached());
    let n = hub.snapshot(|_| None).frames_total;
    until("frames go on", || hub.snapshot(|_| None).frames_total > n);
    // The bridge off: the stream stops.
    b.tele_set_bridge(bridge(false));
    assert!(host.target().is_none());
    assert_eq!(hub.snapshot(|_| None).status, "stream ended");
    assert!(hub.gamelog().is_none());
    // On again, then Live telemetry off: it stops too.
    b.tele_set_bridge(bridge(true));
    assert_eq!(host.target(), Some(ptu()));
    configure(&b, ptu(), off());
    assert!(host.target().is_none() && host.background().is_none());
    // The app quits: nothing starts again.
    configure(&b, ptu(), on(false));
    assert_eq!(host.target(), Some(ptu()));
    b.telemetry_shutdown();
    assert!(host.target().is_none());
    b.telemetry_bridge_sync().unwrap();
    assert!(host.target().is_none() && host.background().is_none());
    let (s, _rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    assert!(!host.detach(), "nothing is kept for the bridge once closed");
    b.telemetry_stop().unwrap();
    assert!(host.target().is_none());
}

#[test]
fn a_sync_asked_for_just_before_the_running_one_lets_go_is_still_acted_on() {
    // The race: the running sync has taken the last request and not yet let go of the gate;
    // the bridge is switched off then and that sync finds the gate held. Its pass must run.
    let b = std::sync::Arc::new(MockBackend::default());
    let host = b.telemetry_host().clone();
    let free_port = |enabled| starorg_core::config::BridgePrefs {
        enabled,
        port: 0,
        ..Default::default()
    };
    configure(&b, ptu(), on(false));
    b.tele().bridge = free_port(true);
    let other = std::sync::Arc::clone(&b);
    let (seen_tx, seen_rx) = mpsc::channel();
    let held = host.clone();
    host.on_sync_release(move || {
        let streamed = held.target();
        other.tele().bridge = free_port(false);
        let late = std::sync::Arc::clone(&other);
        // Another thread, as a real caller: it must return at once, not wait for the gate.
        let r = std::thread::spawn(move || late.telemetry_bridge_sync())
            .join()
            .unwrap();
        let _ = seen_tx.send((streamed, r.is_ok()));
    });
    b.telemetry_bridge_sync().unwrap();
    assert_eq!(
        seen_rx.recv_timeout(Duration::from_secs(5)),
        Ok((Some(ptu()), true)),
        "the first pass started the stream; the late sync ran in the window and returned"
    );
    assert!(
        host.target().is_none() && host.background().is_none(),
        "the late request (bridge off) was acted on"
    );
    assert_eq!(b.telemetry_bridge_status().unwrap().listening_port, None);
}

#[test]
fn without_the_bridge_closing_the_screen_stops_the_stream_and_the_hub_still_hears_it() {
    let b = MockBackend::default();
    let host = b.telemetry_host().clone();
    let hub = host.hub();
    configure(&b, ptu(), on(false));
    assert!(host.target().is_none(), "no stream before the screen opens");
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_frame(&rx);
    assert!(hub.snapshot(|_| None).frames_total > 0);
    b.telemetry_stop().unwrap();
    assert!(host.target().is_none());
    assert_eq!(hub.snapshot(|_| None).status, "stream ended");
}

#[test]
fn a_replay_ends_into_the_bridge_stream_and_another_channel_hands_back() {
    let b = MockBackend::default();
    let host = b.telemetry_host().clone();
    configure(&b, ptu(), on(false));
    b.tele_set_bridge(bridge(true));
    assert_eq!(host.target(), Some(ptu()));
    // A replay replaces the stream while the screen plays it.
    let name = b.telemetry_recordings().unwrap().items[0].name.clone();
    let (s, _rx) = sink();
    b.telemetry_replay_start(TelemetryRecordingRef { name: name.clone() }, s)
        .unwrap();
    assert!(host.target().is_none() && host.replay_state().is_some());
    until("the hub serves the replay", || {
        host.hub().snapshot(|_| None).source == format!("replay {name}")
    });
    // Stopped: the bridge's stream comes back without the screen.
    b.telemetry_stop().unwrap();
    assert!(host.replay_state().is_none());
    assert_eq!(host.target(), Some(ptu()));
    assert!(!host.attached());
    // The screen on another channel that is not offered is refused; the stream stays.
    let (s, _rx) = sink();
    assert!(b.telemetry_start(live(), s).is_err());
    assert_eq!(host.target(), Some(ptu()));
}

#[test]
fn the_bridge_switch_is_off_by_default_and_saved_with_its_port() {
    let b = MockBackend::default();
    let st = b.telemetry_bridge_status().unwrap();
    assert_eq!(st.state, TelemetryBridgeState::Off);
    assert!(!st.settings.enabled);
    assert_eq!(st.settings.port, starorg_core::config::BRIDGE_PORT);
    assert_eq!(st.default_port, starorg_core::config::BRIDGE_PORT);
    assert_eq!((st.listening_port, st.streams, st.detail), (None, 0, None));
    // On with Live telemetry off: waiting, and saved with the port chosen.
    let st = b
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: true,
            port: 8766,
        })
        .unwrap();
    assert_eq!(st.state, TelemetryBridgeState::Waiting);
    assert!(st.detail.as_deref().unwrap().contains("Live telemetry"));
    let saved = b.telemetry_bridge_prefs();
    assert!(saved.enabled && saved.port == 8766);
    // Key presses from the bridge are not this command's to change.
    b.tele_set_bridge(starorg_core::config::BridgePrefs {
        allow_triggers: true,
        ..saved
    });
    b.telemetry_bridge_configure(TelemetryBridgeSettings {
        enabled: false,
        port: 8766,
    })
    .unwrap();
    let saved = b.telemetry_bridge_prefs();
    assert!(!saved.enabled && saved.allow_triggers);
}

#[test]
fn bridge_key_presses_are_off_and_approve_only_dangerous_actions() {
    let b = MockBackend::default();
    let st = b.telemetry_bridge_status().unwrap();
    assert!(!st.triggers.allow_triggers && st.triggers.approved.is_empty());
    assert!(!st.game_actions_on);
    assert_eq!(st.dangerous.len(), 9);
    // Only dangerous actions can be approved; nothing is saved otherwise.
    let e = b
        .telemetry_bridge_triggers(TelemetryBridgeTriggers {
            allow_triggers: true,
            approved: vec!["v_eject".into(), "v_lights".into()],
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(e.message.contains("v_lights"));
    assert_eq!(b.telemetry_bridge_prefs(), Default::default());
    // Saved sorted and without repeats; the bridge's switch and port stay as they were.
    b.telemetry_bridge_configure(TelemetryBridgeSettings {
        enabled: true,
        port: 8766,
    })
    .unwrap();
    let st = b
        .telemetry_bridge_triggers(TelemetryBridgeTriggers {
            allow_triggers: true,
            approved: vec!["v_self_destruct".into(), "v_eject".into(), "v_eject".into()],
        })
        .unwrap();
    assert_eq!(
        st.triggers,
        TelemetryBridgeTriggers {
            allow_triggers: true,
            approved: vec!["v_eject".into(), "v_self_destruct".into()],
        }
    );
    assert!(st.settings.enabled && st.settings.port == 8766);
    // The port command keeps them.
    let st = b
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: false,
            port: 8766,
        })
        .unwrap();
    assert!(st.triggers.allow_triggers && st.triggers.approved.len() == 2);
    // Game actions on: the status says so.
    configure(&b, ptu(), on(true));
    assert!(b.telemetry_bridge_status().unwrap().game_actions_on);
    // Activity notes the switch and the approvals, by action name only.
    let log: Vec<String> = b
        .activity(50)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .collect();
    assert!(
        log.iter()
            .any(|m| m.contains("key presses from programs on this PC allowed"))
    );
    assert!(
        log.iter()
            .any(|m| m.ends_with("dangerous actions approved: v_eject, v_self_destruct"))
    );
    // The webview still asks for its own confirmation, approvals or not.
    let (s, rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_frame(&rx);
    let r = b
        .telemetry_trigger(TelemetryTriggerRequest {
            action: "v_power_set_off".into(),
            hold_ms: None,
            confirmed: false,
        })
        .unwrap();
    assert_eq!(r.refused.unwrap().reason, "needs_confirm");
    b.telemetry_stop().unwrap();
}

#[test]
fn the_bridge_port_must_be_free_of_telemetrys_own_and_not_privileged() {
    let b = MockBackend::default();
    for port in [0, 80, 1023, starorg_core::telemetry::DEFAULT_PORT] {
        let e = b
            .telemetry_bridge_configure(TelemetryBridgeSettings {
                enabled: true,
                port,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid, "{port}");
    }
    assert!(!b.telemetry_bridge_prefs().enabled, "nothing saved");
}

#[test]
fn the_bridge_status_reads_listening_port_in_use_and_failed() {
    use crate::bridge::BridgeStatus;
    let on = starorg_core::config::BridgePrefs {
        enabled: true,
        ..Default::default()
    };
    let listening = BridgeStatus {
        port: Some(8765),
        streams: 2,
        ..Default::default()
    };
    let v = bridge_status_view(&on, &listening, true, false);
    assert_eq!(v.state, TelemetryBridgeState::Listening);
    assert_eq!(
        (v.listening_port, v.streams, v.detail),
        (Some(8765), 2, None)
    );
    let taken = BridgeStatus {
        error: Some("Port 8765 is already in use by another program.".into()),
        port_in_use: true,
        ..Default::default()
    };
    let v = bridge_status_view(&on, &taken, true, false);
    assert_eq!(v.state, TelemetryBridgeState::PortInUse);
    assert!(v.detail.unwrap().contains("already in use"));
    let other = BridgeStatus {
        error: Some("The bridge could not listen".into()),
        ..Default::default()
    };
    assert_eq!(
        bridge_status_view(&on, &other, true, false).state,
        TelemetryBridgeState::Failed
    );
    let waiting = bridge_status_view(&on, &BridgeStatus::default(), true, false);
    assert_eq!(waiting.state, TelemetryBridgeState::Waiting);
    assert!(waiting.detail.unwrap().contains("game channel"));
    // The switch off wins over a stale error.
    let off = starorg_core::config::BridgePrefs::default();
    assert_eq!(
        bridge_status_view(&off, &taken, true, false).state,
        TelemetryBridgeState::Off
    );
}

#[test]
fn missions_follow_game_log_only_with_their_own_switch() {
    let b = MockBackend::default();
    let (s, rx) = sink();
    configure(&b, ptu(), with_gamelog(false));
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_gamelog(&rx);
    assert_eq!(b.telemetry_missions().unwrap(), None, "off by default");

    // On: the reader starts over with the missions fold (memory only).
    let with_missions = TelemetrySettings {
        missions: true,
        ..with_gamelog(false)
    };
    let s = configure(&b, ptu(), with_missions).status.settings;
    assert!(s.missions && s.missions_active());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let v = loop {
        if let Some(v) = b.telemetry_missions().unwrap()
            && !v.active.is_empty()
        {
            break v;
        }
        assert!(std::time::Instant::now() < deadline, "no missions view");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(v.place, MissionPlace::Pu);
    assert!(v.recent.len() >= 2 && v.recent.iter().any(|r| r.shared));
    assert!(
        v.active
            .iter()
            .all(|a| a.expires_ms.is_none() && a.expires_basis == MissionLimitBasis::None),
        "no time limit in game data yet"
    );
    // The open contract's step names a mock place; the runs kept on disk never have one.
    let map = v
        .active
        .iter()
        .find_map(|a| a.map.clone())
        .expect("a place");
    assert_eq!(map.places[0].record, "Mock1_Harbor");
    let kept = serde_json::to_string(&b.telemetry_mission_history().unwrap()).unwrap();
    assert!(
        !kept.contains("Mock Harbor") && !kept.contains("Mock1_Harbor"),
        "{kept}"
    );
    let json = serde_json::to_string(&v).unwrap();
    assert!(!json.contains("TestPilot"), "no handle: {json}");
    assert!(!json.contains("-4000-8000-"), "no mission id: {json}");
    // M7: the mock's frames carry a steady synthetic balance: changes only, never it.
    assert!(
        !json.contains("1284550") && !json.contains("balance"),
        "{json}"
    );
    // M6: the mock's frames track no contract and the mock has no game data to join.
    assert!(!v.tracked_contract.present && !v.game_data);
    assert!(
        v.active
            .iter()
            .all(|a| a.tracked == Some(false) && a.details.is_none() && a.rewards.is_none())
    );

    // Missions ride on Game.log events: without them nothing runs.
    let s = configure(
        &b,
        ptu(),
        TelemetrySettings {
            missions: true,
            ..on(false)
        },
    )
    .status
    .settings;
    assert!(s.missions && !s.missions_active());
    assert_eq!(b.telemetry_missions().unwrap(), None);
    b.telemetry_stop().unwrap();
    assert_eq!(b.telemetry_missions().unwrap(), None);
}

/// Package B: the sample's farm (the mock lines): the courier run farmed and running, the
/// delivery run cooling, one estimate in the session's total; no toast title as a detail.
#[test]
fn the_cooldowns_sample_carries_the_farm() {
    let c = mission_cooldowns_sample();
    let f = &c.farm;
    assert!(!f.quiet);
    let rows: Vec<(&str, u32, bool)> = f
        .rows
        .iter()
        .map(|r| (r.contract.as_str(), r.runs, r.running_since_ms.is_some()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Mock_Courier_Run", 3, true),
            ("Mock_Delivery_Easy", 2, false)
        ]
    );
    assert_eq!(f.rows[0].typical_auec, Some(12_500));
    let s = f.session.as_ref().unwrap();
    assert_eq!((s.runs, s.earned), (5, Some(5 * 12_500)));
    assert!(s.estimated && !s.partial);
    assert!(s.rate_h.is_some(), "a 30 minute session has a rate");
    let m = missions_sample();
    assert_eq!(
        m.session.visit_touched, 16,
        "9 accepts and 7 ends after the join"
    );
}

/// Step M7: the samples carry the synthetic wallet's changes and the delivery run's payout,
/// and no balance in any serialized view (every sample, the run history included).
#[test]
fn wallet_samples_carry_changes_and_payouts_but_never_the_balance() {
    use starorg_telemetry::gamelog::missions::key_of;
    let v = missions_sample();
    let w = &v.wallet;
    assert_eq!(
        (w.income, w.spent, w.net),
        (Some(50_000), Some(1_600), Some(48_400))
    );
    let delivery = key_of("00000000-0000-4000-8000-00000000000a");
    assert_eq!(w.payouts.get(&delivery), Some(&12_500));
    // Two delivery runs and two courier runs; the shared bounty and courier runs never.
    assert_eq!(w.payouts.len(), 4, "the shared runs are never paid");
    let all = serde_json::to_string(&telemetry_samples()).unwrap();
    for (_, b) in MISSIONS_SAMPLE_BALANCES {
        assert!(!all.contains(&b.to_string()), "balance {b} in the samples");
    }
    let history = serde_json::to_string(&mission_history_samples()).unwrap();
    assert!(!history.contains("12500"), "no payout in the run history");
}

#[test]
fn finished_missions_go_to_the_run_history_which_clears_for_good() {
    let b = MockBackend::default();
    let empty = b.telemetry_mission_history().unwrap();
    assert!(
        empty.items.is_empty() && empty.path.is_none(),
        "memory only on the mock"
    );
    assert_eq!(empty.max_items, 2000);
    let area = |b: &MockBackend| {
        b.storage_status()
            .unwrap()
            .areas
            .into_iter()
            .find(|a| a.id == StorageAreaId::TelemetryMissions)
            .unwrap()
    };
    assert_eq!(area(&b).bytes, 0);
    assert!(!area(&b).in_cache);

    // Off: Game.log events alone write no run.
    let (s, rx) = sink();
    configure(&b, ptu(), with_gamelog(false));
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_gamelog(&rx);
    std::thread::sleep(Duration::from_millis(600));
    assert!(b.telemetry_mission_history().unwrap().items.is_empty());

    // On: the synthetic runs that ended are written once each.
    let with_missions = TelemetrySettings {
        missions: true,
        ..with_gamelog(false)
    };
    configure(&b, ptu(), with_missions);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let h = loop {
        let h = b.telemetry_mission_history().unwrap();
        if h.items.len() >= 2 {
            break h;
        }
        assert!(std::time::Instant::now() < deadline, "no runs written");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(h.items.iter().all(|r| r.ended_ms.is_some()));
    // No toast title is kept (it can name a player); the mock has no game data to fill one.
    assert!(h.items.iter().all(|r| r.title.is_none()), "{h:?}");
    assert!(
        h.items[0].ended_ms >= h.items[1].ended_ms,
        "newest end first"
    );
    let json = serde_json::to_string(&h).unwrap();
    for bad in [
        "TestPilot",
        "-4000-8000-",
        "giver",
        "Hauler",
        "shard",
        "uec",
    ] {
        assert!(!json.contains(bad), "{bad} in {json}");
    }
    assert!(area(&b).bytes > 0);

    // Clear: gone from the file and from the running fold, and the reader starting over (a
    // settings change re-reads the log from its start) brings none of them back.
    let cleared = b.telemetry_mission_history_clear().unwrap();
    assert!(cleared.items.is_empty() && cleared.cleared_ms.is_some());
    assert!(cleared.revision > h.revision);
    assert!(b.telemetry_missions().unwrap().unwrap().recent.is_empty());
    configure(&b, ptu(), with_gamelog(false));
    configure(&b, ptu(), with_missions);
    std::thread::sleep(Duration::from_millis(600));
    assert!(b.telemetry_mission_history().unwrap().items.is_empty());
    let v = b.telemetry_missions().unwrap().unwrap();
    assert!(v.recent.is_empty() && !v.active.is_empty());
    b.telemetry_stop().unwrap();
}

#[test]
fn mission_cooldowns_come_from_your_own_last_run_only_with_missions_on() {
    let b = MockBackend::default();
    assert_eq!(b.telemetry_mission_cooldowns().unwrap(), None, "no reader");
    let (s, rx) = sink();
    configure(&b, ptu(), with_gamelog(false));
    b.telemetry_start(ptu(), s).unwrap();
    let _ = next_gamelog(&rx);
    assert_eq!(b.telemetry_mission_cooldowns().unwrap(), None, "off");

    let with_missions = TelemetrySettings {
        missions: true,
        ..with_gamelog(false)
    };
    configure(&b, ptu(), with_missions);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let v = loop {
        if let Some(v) = b.telemetry_mission_cooldowns().unwrap()
            && !v.items.is_empty()
        {
            break v;
        }
        assert!(std::time::Instant::now() < deadline, "no cooldowns");
        std::thread::sleep(Duration::from_millis(20));
    };
    // The delivery run (yours, completed) has game data's timer; the bounty was shared (no
    // cooldown of yours) and the salvage job still runs.
    let [c] = v.items.as_slice() else {
        panic!("{v:?}")
    };
    assert_eq!(c.contract, "Mock_Delivery_Easy");
    assert_eq!(c.basis, CooldownBasis::Gamedata);
    assert_eq!(c.earliest_ms, Some(c.last_end_ms + 12 * 60_000));
    assert_eq!(c.latest_ms, Some(c.last_end_ms + 18 * 60_000));
    assert_eq!((v.gamedata_timers, v.config_timers), (2, 2));
    let json = serde_json::to_string(&v).unwrap();
    // (`auec` is a farm payout field; the balance's name never appears.)
    for bad in ["TestPilot", "-4000-8000-", "Hauler", "balance"] {
        assert!(!json.contains(bad), "{bad} in {json}");
    }
    b.telemetry_stop().unwrap();
    assert_eq!(b.telemetry_mission_cooldowns().unwrap(), None);
}

#[test]
fn a_typed_passphrase_is_memory_only_checked_and_forgotten_on_stop() {
    let b = MockBackend::default();
    // No stream: nothing to use it for.
    let e = b
        .telemetry_passphrase(TelemetryPassphraseRequest {
            value: Some("x".into()),
        })
        .unwrap_err();
    assert!(e.message.contains("Start Live telemetry"), "{}", e.message);
    configure(&b, ptu(), on(false));
    let (s, _rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    // Not printable ASCII: refused with the reason, never echoing the value.
    let e = b
        .telemetry_passphrase(TelemetryPassphraseRequest {
            value: Some("caf\u{e9}-secret".into()),
        })
        .unwrap_err();
    assert!(e.message.contains("printable ASCII") && !e.message.contains("secret"));
    let st = b
        .telemetry_passphrase(TelemetryPassphraseRequest {
            value: Some("ok-secret".into()),
        })
        .unwrap();
    assert!(st.discovery.as_ref().unwrap().typed);
    assert!(!serde_json::to_string(&st).unwrap().contains("ok-secret"));
    assert!(
        !format!(
            "{:?}",
            TelemetryPassphraseRequest {
                value: Some("ok-secret".into())
            }
        )
        .contains("secret")
    );
    // Stop forgets it.
    b.telemetry_stop().unwrap();
    let (s, _rx) = sink();
    let st = b.telemetry_start(ptu(), s).unwrap();
    assert!(!st.discovery.unwrap().typed);
}

#[test]
fn a_typed_passphrase_stays_with_a_stream_kept_for_the_bridge_and_goes_when_it_stops() {
    let b = MockBackend::default();
    let host = b.telemetry_host().clone();
    let k = crate::telemetry::TelemetryHost::channel_key(&ptu());
    configure(&b, ptu(), on(false));
    b.tele_set_bridge(bridge(true));
    let (s, _rx) = sink();
    b.telemetry_start(ptu(), s).unwrap();
    b.telemetry_passphrase(TelemetryPassphraseRequest {
        value: Some("ok-secret".into()),
    })
    .unwrap();
    // The screen closes; the stream goes on for the bridge and still needs the passphrase for
    // its next reconnect.
    b.telemetry_stop().unwrap();
    assert_eq!(host.target(), Some(ptu()));
    assert!(!host.attached());
    assert!(host.dial().has_typed(&k), "kept with the stream");
    // The bridge off: the stream stops, and the passphrase goes with it.
    b.tele_set_bridge(bridge(false));
    assert!(host.target().is_none());
    assert!(!host.dial().has_typed(&k));
}

#[test]
fn remember_passphrase_is_opt_in_kept_in_the_store_and_forgotten_with_the_switch() {
    let b = MockBackend::default();
    configure(&b, ptu(), on(false));
    let (s, _rx) = sink();
    let st = b.telemetry_start(ptu(), s).unwrap();
    assert_eq!(st.passphrase_memory, TelemetryPassphraseMemory::default());
    // Off (the default): a typed one stays in memory only.
    b.telemetry_passphrase(TelemetryPassphraseRequest {
        value: Some("first-secret".into()),
    })
    .unwrap();
    let tokens = b.telemetry_tokens();
    assert_eq!(
        tokens
            .get(crate::tokens::Slot::TelemetryPassphrase)
            .unwrap(),
        None
    );
    // On: the one held now is kept at once, and named as a source (never its value).
    let st = b
        .telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: true })
        .unwrap();
    assert!(st.passphrase_memory.remember && st.passphrase_memory.saved);
    assert_eq!(st.passphrase_memory.store, Some(TokenStoreKind::Keyring));
    assert!(st.discovery.as_ref().unwrap().remembered);
    let json = serde_json::to_string(&st).unwrap();
    assert!(!json.contains("first-secret"), "{json}");
    // Stop forgets the typed one; the remembered one is loaded again at the next start.
    b.telemetry_stop().unwrap();
    let (s, _rx) = sink();
    let st = b.telemetry_start(ptu(), s).unwrap();
    let d = st.discovery.unwrap();
    assert!(!d.typed && d.remembered);
    // A new typed one replaces it in the store.
    b.telemetry_passphrase(TelemetryPassphraseRequest {
        value: Some("second-secret".into()),
    })
    .unwrap();
    let (stored, _) = tokens
        .get(crate::tokens::Slot::TelemetryPassphrase)
        .unwrap()
        .unwrap();
    assert!(stored.contains("second-secret") && !stored.contains("first-secret"));
    // Forget on the page: this channel's typed and remembered one go.
    let st = b
        .telemetry_passphrase(TelemetryPassphraseRequest { value: None })
        .unwrap();
    let d = st.discovery.unwrap();
    assert!(!d.typed && !d.remembered);
    assert!(st.passphrase_memory.remember && !st.passphrase_memory.saved);
    assert_eq!(
        tokens
            .get(crate::tokens::Slot::TelemetryPassphrase)
            .unwrap(),
        None
    );
    // The Settings Forget empties the store and keeps the switch.
    b.telemetry_passphrase(TelemetryPassphraseRequest {
        value: Some("third-secret".into()),
    })
    .unwrap();
    let st = b.telemetry_passphrase_forget().unwrap();
    assert!(st.passphrase_memory.remember && !st.passphrase_memory.saved);
    assert!(!st.discovery.unwrap().remembered);
    // Switch off: everything forgotten, and a typed one is not kept again.
    b.telemetry_passphrase(TelemetryPassphraseRequest {
        value: Some("fourth-secret".into()),
    })
    .unwrap();
    let st = b
        .telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: false })
        .unwrap();
    assert_eq!(st.passphrase_memory, TelemetryPassphraseMemory::default());
    assert_eq!(
        tokens
            .get(crate::tokens::Slot::TelemetryPassphrase)
            .unwrap(),
        None
    );
    b.telemetry_passphrase(TelemetryPassphraseRequest {
        value: Some("fifth-secret".into()),
    })
    .unwrap();
    assert_eq!(
        tokens
            .get(crate::tokens::Slot::TelemetryPassphrase)
            .unwrap(),
        None
    );
    // Activity never holds a value.
    let log = serde_json::to_string(&b.activity(200).unwrap()).unwrap();
    assert!(!log.contains("secret"), "{log}");
    assert!(
        log.contains("Remember passphrase on this PC turned on"),
        "{log}"
    );
    assert!(
        log.contains("Remember passphrase on this PC turned off"),
        "{log}"
    );
}

#[test]
fn the_port_notice_asks_until_answered_and_the_answer_is_kept() {
    let b = MockBackend::default();
    // The game's or the app's own default in Settings: never asked.
    configure(&b, ptu(), on(false));
    let (s, _rx) = sink();
    let st = b.telemetry_start(ptu(), s).unwrap();
    assert_eq!(st.discovery.unwrap().port_notice, None);
    for p in [2943, 50051] {
        configure(
            &b,
            ptu(),
            TelemetrySettings {
                port: p,
                ..on(false)
            },
        );
        assert_eq!(
            b.telemetry_status().unwrap().discovery.unwrap().port_notice,
            None
        );
    }
    // A port of the user's own: asked, and the log's port is dialled meanwhile.
    configure(
        &b,
        ptu(),
        TelemetrySettings {
            port: 2950,
            ..on(false)
        },
    );
    let d = b.telemetry_status().unwrap().discovery.unwrap();
    assert_eq!(
        d.port_notice,
        Some(TelemetryPortNotice {
            log_port: 2942,
            settings_port: 2950
        })
    );
    assert_eq!(d.dialling.as_deref(), Some("127.0.0.1:2942"));
    // Keep: pinned, no notice, the Settings port dialled.
    let st = b
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::KeepSettings,
            log_port: 2942,
        })
        .unwrap();
    assert_eq!(st.port_kept_over, Some(2942));
    assert_eq!(st.settings.port, 2950);
    let d = st.discovery.unwrap();
    assert_eq!(d.port_notice, None);
    assert_eq!(d.dialling.as_deref(), Some("127.0.0.1:2950"));
    // A port typed in Settings is a new choice: the pin goes, the notice is back.
    configure(
        &b,
        ptu(),
        TelemetrySettings {
            port: 2951,
            ..on(false)
        },
    );
    let st = b.telemetry_status().unwrap();
    assert_eq!(st.port_kept_over, None);
    assert!(st.discovery.unwrap().port_notice.is_some());
    // Use the log's: saved to Settings, no pin, no notice.
    let st = b
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::UseLog,
            log_port: 2942,
        })
        .unwrap();
    assert_eq!((st.settings.port, st.port_kept_over), (2942, None));
    assert_eq!(st.discovery.unwrap().port_notice, None);
    // Keep refused when Settings holds no port of the user's own; a port below 1024 too.
    let e = b
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::KeepSettings,
            log_port: 2943,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    let e = b
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::UseLog,
            log_port: 80,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    // Activity names the ports and nothing else.
    let log = serde_json::to_string(&b.activity(200).unwrap()).unwrap();
    assert!(
        log.contains("keeping port 2950 from Settings over port 2942"),
        "{log}"
    );
    assert!(
        log.contains("port 2942 from the game's log saved to Settings"),
        "{log}"
    );
}

// ---------------------------------------------------------------------------------------
// Two windows, one stream (docs/plans/specs/telemetry-display-window.md)
// ---------------------------------------------------------------------------------------

type MockWindow = tauri::WebviewWindow<tauri::test::MockRuntime>;

/// The app on `b` with the main window and a telemetry display, and every
/// `telemetry-status` event's sender.
fn two_windows(
    b: MockBackend,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    MockWindow,
    MockWindow,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) {
    use tauri::Listener;
    use tauri::test::{mock_builder, mock_context, noop_assets};
    let app = crate::builder(
        mock_builder(),
        crate::commands::DiscoveryConfig::default(),
        super::BackendState::new(b),
    )
    .build(mock_context(noop_assets()))
    .unwrap();
    let main = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let display = tauri::WebviewWindowBuilder::new(&app, "telemetry-display", Default::default())
        .build()
        .unwrap();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    app.listen_any(TELEMETRY_STATUS_EVENT, move |e| {
        let ev: TelemetryStatusEvent = serde_json::from_str(e.payload()).unwrap();
        log.lock().unwrap().push(ev.from);
    });
    (app, main, display, seen)
}

/// The windows' labels that [`two_windows`]'s listener heard, once `done` holds for them.
///
/// Tauri runs Rust listeners under a `try_lock` of its handler map: an emit that meets
/// another thread's emit (here the mock stream's `TELEMETRY_EVENT`s) is queued, and only the
/// next emit that reaches a listener delivers it, after its own event. So a status event can
/// come late, or after the next command's. Emitting a marker (left out of the result) until
/// one is heard and `done` holds delivers the queue in order; checked after each command, the
/// order is the commands'.
fn heard(
    app: &tauri::App<tauri::test::MockRuntime>,
    seen: &std::sync::Mutex<Vec<String>>,
    done: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    const MARK: &str = "(test: deliver the queue)";
    let marks = || seen.lock().unwrap().iter().filter(|l| *l == MARK).count();
    let before = marks();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        status_changed(app.handle(), MARK);
        let got: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|l| *l != MARK)
            .cloned()
            .collect();
        if marks() > before && done(&got) {
            return got;
        }
        assert!(std::time::Instant::now() < deadline, "heard only {got:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A command invoked from window `w`.
fn invoke(w: &MockWindow, cmd: &str, body: Value) -> Value {
    try_invoke(w, cmd, body).unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

fn try_invoke(w: &MockWindow, cmd: &str, body: Value) -> Result<Value, Value> {
    use tauri::test::{INVOKE_KEY, get_ipc_response};
    get_ipc_response(
        w,
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|r| r.deserialize::<Value>().unwrap())
}

fn on_ptu() -> MockBackend {
    let b = MockBackend::default();
    configure(&b, ptu(), on(false));
    b
}

#[test]
fn a_second_window_joins_the_stream_without_restarting_it() {
    let (_app, main, display, _) = two_windows(on_ptu());
    let req = json!({ "req": ptu() });
    let a = invoke(&main, "telemetry_start", req.clone());
    assert_eq!(a["streaming"]["channel"], json!("PTU"));
    let d = invoke(&display, "telemetry_start", req.clone());
    assert_eq!(d["session"], a["session"], "joined: same session");
    // The main window leaves the Live page: the display still holds it.
    let r = invoke(&main, "telemetry_release", json!({}));
    assert_eq!(r["streaming"]["channel"], json!("PTU"));
    assert_eq!(r["session"], a["session"]);
    // It comes back: joins again, no restart.
    let a2 = invoke(&main, "telemetry_start", req.clone());
    assert_eq!(a2["session"], a["session"]);
    // Alone, a start still restarts (the Live screen's Start after "no schema", as before).
    invoke(&display, "telemetry_release", json!({}));
    let a3 = invoke(&main, "telemetry_start", req);
    assert_ne!(a3["session"], a["session"]);
}

#[test]
fn the_last_window_out_stops_the_stream() {
    let (app, main, display, _) = two_windows(on_ptu());
    let req = json!({ "req": ptu() });
    invoke(&main, "telemetry_start", req.clone());
    invoke(&display, "telemetry_start", req);
    let r = invoke(&display, "telemetry_release", json!({}));
    assert_eq!(
        r["streaming"]["channel"],
        json!("PTU"),
        "main still holds it"
    );
    let r = invoke(&main, "telemetry_release", json!({}));
    assert_eq!(r["streaming"], Value::Null, "the last one out stops it");
    use tauri::Manager;
    assert!(app.state::<ScreenHolds>().labels().is_empty());
    // A release with nothing running changes nothing.
    let r = invoke(&main, "telemetry_release", json!({}));
    assert_eq!(r["streaming"], Value::Null);
}

#[test]
fn stop_is_for_every_window_and_each_change_is_announced() {
    let (app, main, display, seen) = two_windows(on_ptu());
    // Each command's announcement is waited for before the next command (`heard`).
    let mut n = 0;
    let mut announced = || {
        n += 1;
        heard(&app, &seen, |s| s.len() >= n)
    };
    let req = json!({ "req": ptu() });
    invoke(&main, "telemetry_start", req.clone());
    announced();
    invoke(&display, "telemetry_start", req);
    announced();
    let r = invoke(&main, "telemetry_stop", json!({}));
    assert_eq!(r["streaming"], Value::Null);
    announced();
    let d = invoke(&display, "telemetry_status", json!({}));
    assert_eq!(d["streaming"], Value::Null, "stopped for the display too");
    // Recording is the main window's (the display may not call it: display.rs `guard`).
    invoke(&main, "telemetry_record", json!({ "req": { "on": true } }));
    announced();
    invoke(&display, "telemetry_release", json!({}));
    announced();
    invoke(
        &main,
        "telemetry_configure",
        json!({ "req": { "target": ptu(), "settings": on(false), "replace_other": false } }),
    );
    announced();
    // Read-only commands are not announced.
    invoke(&main, "telemetry_status", json!({}));
    let seen = heard(&app, &seen, |s| s.len() >= 6);
    assert_eq!(
        seen,
        [
            "main",
            "telemetry-display",
            "main",
            "main",
            "telemetry-display",
            "main"
        ],
        "start, start, stop, record, release, configure: each names the window"
    );
}

#[test]
fn a_closed_window_without_cleanup_is_released_in_rust() {
    // A webview closed by the user runs no JS cleanup: `release_for` is what its Destroyed
    // event runs (crate::display).
    let b = on_ptu();
    let holds = ScreenHolds::default();
    let (s, _rx) = sink();
    start_for(&b, &holds, "main", ptu(), s.clone()).unwrap();
    let first = start_for(&b, &holds, "telemetry-display", ptu(), s.clone()).unwrap();
    assert_eq!(holds.labels(), ["main", "telemetry-display"]);
    assert!(release_for(&b, &holds, "main").unwrap().streaming.is_some());
    let gone = release_for(&b, &holds, "telemetry-display").unwrap();
    assert!(gone.streaming.is_none() && first.streaming.is_some());
}

#[test]
fn a_replay_is_not_joined_by_a_channel_start() {
    let b = on_ptu();
    let holds = ScreenHolds::default();
    let name = b.telemetry_recordings().unwrap().items[0].name.clone();
    let (s, _rx) = sink();
    // The main window streams PTU, then plays a recording in its place.
    start_for(&b, &holds, "main", ptu(), s.clone()).unwrap();
    let r = replay_for(
        &b,
        &holds,
        "main",
        TelemetryRecordingRef { name },
        s.clone(),
    )
    .unwrap();
    // What keeps a start from joining it: a replay's status names no stream.
    assert!(r.replay.is_some() && r.streaming.is_none(), "{r:?}");
    let st = start_for(&b, &holds, "telemetry-display", ptu(), s).unwrap();
    assert!(
        st.replay.is_none() && st.streaming.is_some(),
        "the start runs"
    );
    assert_ne!(st.session, r.session, "a new stream, not the replay joined");
    b.telemetry_stop().unwrap();
}

#[test]
fn a_replay_is_held_by_the_window_that_plays_it() {
    let (app, main, display, _) = two_windows(on_ptu());
    use tauri::Manager;
    let req = json!({ "req": ptu() });
    invoke(&main, "telemetry_start", req.clone());
    invoke(&display, "telemetry_start", req);
    let name = invoke(&main, "telemetry_recordings", json!({}))["items"][0]["name"].clone();
    let r = invoke(
        &main,
        "telemetry_replay_start",
        json!({ "req": { "name": name } }),
    );
    assert!(r["replay"].is_object() && r["streaming"].is_null());
    assert_eq!(
        app.state::<ScreenHolds>().labels(),
        ["main"],
        "the display does not hold a replay the main window plays"
    );
    // The display closing leaves it playing; the main window leaving the Live page stops it.
    let d = invoke(&display, "telemetry_release", json!({}));
    assert!(d["replay"].is_object(), "the main window still plays it");
    let m = invoke(&main, "telemetry_release", json!({}));
    assert!(
        m["replay"].is_null(),
        "the main window's leave stops the replay"
    );
    assert!(app.state::<ScreenHolds>().labels().is_empty());
}

#[test]
fn a_window_joining_gets_the_context_and_game_log_at_once() {
    let b = MockBackend::default();
    configure(
        &b,
        ptu(),
        TelemetrySettings {
            gamelog: true,
            ..on(false)
        },
    );
    let holds = ScreenHolds::default();
    let (s, rx) = sink();
    start_for(&b, &holds, "main", ptu(), s.clone()).unwrap();
    // The main window has had them; the stream sends only changes from now on.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut seen_log = false;
    while !seen_log {
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("events");
        seen_log = ev.gamelog.is_some();
        assert!(std::time::Instant::now() < deadline, "a Game.log view");
    }
    while rx.try_recv().is_ok() {}
    start_for(&b, &holds, "telemetry-display", ptu(), s).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("events");
        if ev.status.is_some() && ev.context.is_some() && ev.gamelog.is_some() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the joiner gets link, context and Game.log at once"
        );
    }
    b.telemetry_stop().unwrap();
}

#[test]
fn the_display_window_destroyed_releases_its_hold() {
    let (app, main, display, seen) = two_windows(on_ptu());
    let req = json!({ "req": ptu() });
    // Each announcement is waited for before the next command (`heard`).
    invoke(&main, "telemetry_start", req.clone());
    heard(&app, &seen, |s| !s.is_empty());
    invoke(&display, "telemetry_start", req);
    heard(&app, &seen, |s| s.len() >= 2);
    invoke(&main, "telemetry_release", json!({}));
    heard(&app, &seen, |s| s.len() >= 3);
    let open = invoke(&main, "telemetry_display_status", json!({}));
    assert_eq!(open["open"], json!(true));
    // The user closes the display: no JS runs, Rust lets go for it.
    let window = display.as_ref().window();
    crate::display::on_window_event(&window, &tauri::WindowEvent::Destroyed);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let st = invoke(&main, "telemetry_status", json!({}));
        if st["streaming"].is_null() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the stream should stop"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = heard(&app, &seen, |s| s.len() >= 4);
    assert_eq!(
        seen.last().map(String::as_str),
        Some("telemetry-display"),
        "the release is announced: {seen:?}"
    );
}

#[test]
fn the_display_mode_switches_the_open_window_and_tells_both() {
    use tauri::Listener;
    let (app, main, _display, _seen) = two_windows(on_ptu());
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let log = told.clone();
    app.listen_any(crate::display::DISPLAY_EVENT, move |e| {
        log.lock()
            .unwrap()
            .push(serde_json::from_str(e.payload()).unwrap());
    });
    // Fullscreen never reopens (only a frame change does, under Wayland): the same on any session.
    let st = invoke(
        &main,
        "telemetry_display_mode",
        json!({ "req": { "mode": "fullscreen" } }),
    );
    assert_eq!(st, json!({ "slot": 1, "open": true, "mode": "fullscreen" }));
    // (The mock runtime keeps no fullscreen state: the reply and the event are what is checked.)
    assert_eq!(
        told.lock().unwrap().last(),
        Some(&json!({ "slot": 1, "open": true, "mode": "fullscreen" }))
    );
    // With the saved state (a reopen's size), the same reply.
    let st = invoke(
        &main,
        "telemetry_display_mode",
        json!({ "req": { "mode": "fullscreen", "saved": { "width": 2560.0, "height": 720.0, "x": null, "y": null, "fullscreen": false, "monitor": null, "frame": "borderless" } } }),
    );
    assert_eq!(st["open"], json!(true));
}

/// The frame changes over IPC's backend: live (`set_decorations`) off Wayland, by reopening the
/// window under Wayland, and a close by hand ends the reopen. The mock window is borderless
/// (`is_decorated` false) and never really closes (its run loop is not running).
#[test]
fn the_display_frame_changes_live_or_by_reopening() {
    use crate::display::{
        DisplayFrame, DisplayMode, DisplayOpenRequest, Slot, reopen_phase, set_mode_on,
    };
    use tauri::{Listener, Manager};
    let (app, _main, _display, _seen) = two_windows(on_ptu());
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let log = told.clone();
    app.listen_any(crate::display::DISPLAY_EVENT, move |e| {
        log.lock()
            .unwrap()
            .push(serde_json::from_str(e.payload()).unwrap());
    });
    let h = app.app_handle();
    let saved = DisplayOpenRequest {
        width: Some(2560.0),
        height: Some(720.0),
        frame: Some(DisplayFrame::Borderless),
        ..DisplayOpenRequest::default()
    };
    // Not Wayland: live, the new mode returned and told to both windows; no reopen.
    let st = set_mode_on(h, Slot::FIRST, DisplayMode::Windowed, &saved, false);
    assert_eq!(
        serde_json::to_value(st).unwrap(),
        json!({ "slot": 1, "open": true, "mode": "windowed" })
    );
    assert_eq!(
        told.lock().unwrap().last(),
        Some(&json!({ "slot": 1, "open": true, "mode": "windowed" }))
    );
    assert_eq!(reopen_phase(h, Slot::FIRST), "idle");
    // Wayland: the window closes to open again windowed (the new open tells the windows).
    told.lock().unwrap().clear();
    let st = set_mode_on(h, Slot::FIRST, DisplayMode::Windowed, &saved, true);
    assert_eq!(
        serde_json::to_value(st).unwrap(),
        json!({ "slot": 1, "open": true, "mode": "windowed" })
    );
    assert_eq!(reopen_phase(h, Slot::FIRST), "closing");
    assert!(
        told.lock().unwrap().is_empty(),
        "no event until the new window opens"
    );
    // The same frame: nothing to reopen.
    let st = set_mode_on(h, Slot::FIRST, DisplayMode::Borderless, &saved, true);
    assert_eq!(
        serde_json::to_value(st).unwrap(),
        json!({ "slot": 1, "open": true, "mode": "borderless" })
    );
    // Close by hand while it reopens: the reopen is dropped.
    let _ = set_mode_on(h, Slot::FIRST, DisplayMode::Windowed, &saved, true);
    assert_eq!(reopen_phase(h, Slot::FIRST), "closing");
    let _ = crate::display::close(h, Slot::FIRST);
    assert_eq!(reopen_phase(h, Slot::FIRST), "idle");
}

/// The app on `b` with the main window and every display.
fn all_displays(b: MockBackend) -> (tauri::App<tauri::test::MockRuntime>, Vec<MockWindow>) {
    let (app, main, first, _seen) = two_windows(b);
    let mut all = vec![main, first];
    for l in &crate::display::DISPLAY_LABELS[1..] {
        all.push(
            tauri::WebviewWindowBuilder::new(&app, *l, Default::default())
                .build()
                .unwrap(),
        );
    }
    (app, all)
}

/// Waits until the windows holding the stream are `want` (a release runs off the event loop).
fn wait_holds(app: &tauri::App<tauri::test::MockRuntime>, want: &[&str]) {
    use tauri::Manager;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let now = app.state::<ScreenHolds>().labels();
        if now == want {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "held by {now:?}, not {want:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn every_display_holds_one_stream_and_the_last_one_out_stops_it() {
    use crate::display::{DISPLAY_LABELS, on_window_event};
    let (app, w) = all_displays(on_ptu());
    let req = json!({ "req": ptu() });
    let a = invoke(&w[0], "telemetry_start", req.clone());
    for d in &w[1..] {
        let j = invoke(d, "telemetry_start", req.clone());
        assert_eq!(j["session"], a["session"], "{}: joined", d.label());
    }
    let mut held = vec!["main"];
    held.extend(DISPLAY_LABELS);
    wait_holds(&app, &held);
    invoke(&w[0], "telemetry_release", json!({}));
    // One closed by the user (no JS runs), one that says so itself, then the others to the last.
    on_window_event(&w[2].as_ref().window(), &tauri::WindowEvent::Destroyed);
    held.retain(|l| !["main", DISPLAY_LABELS[1]].contains(l));
    wait_holds(&app, &held);
    let r = invoke(&w[1], "telemetry_release", json!({}));
    assert_eq!(r["session"], a["session"], "the others still hold it");
    for d in &w[3..] {
        let st = invoke(&w[0], "telemetry_status", json!({}));
        assert_eq!(st["streaming"]["channel"], json!("PTU"), "{}", d.label());
        on_window_event(&d.as_ref().window(), &tauri::WindowEvent::Destroyed);
        held.retain(|l| ![DISPLAY_LABELS[0], d.label()].contains(l));
        wait_holds(&app, &held);
    }
    wait_holds(&app, &[]);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !invoke(&w[0], "telemetry_status", json!({}))["streaming"].is_null() {
        assert!(std::time::Instant::now() < deadline, "it should stop");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Each display has its own status, mode and reopen; a display switches only itself, and a
/// number that is no display is refused.
#[test]
fn a_command_names_one_display_and_a_display_only_itself() {
    use crate::display::{DisplayMode, DisplayOpenRequest, Slot, close, reopen_phase, set_mode_on};
    use tauri::Manager;
    let (app, w) = all_displays(on_ptu());
    for n in 1..=6 {
        let st = invoke(&w[0], "telemetry_display_status", json!({ "slot": n }));
        assert_eq!((&st["slot"], &st["open"]), (&json!(n), &json!(true)));
    }
    let open = invoke(&w[0], "telemetry_display_windows", json!({}));
    let slots: Vec<_> = open
        .as_array()
        .unwrap()
        .iter()
        .map(|d| &d["slot"])
        .collect();
    assert_eq!(slots, [1, 2, 3, 4, 5, 6]);
    let full = |slot: Value| json!({ "req": { "mode": "fullscreen" }, "slot": slot });
    let st = invoke(&w[0], "telemetry_display_mode", full(json!(3)));
    assert_eq!(st, json!({ "slot": 3, "open": true, "mode": "fullscreen" }));
    // From display 2: itself, named or not; never another one.
    for slot in [Value::Null, json!(2)] {
        let st = invoke(&w[2], "telemetry_display_mode", full(slot));
        assert_eq!(st["slot"], json!(2));
    }
    assert!(try_invoke(&w[2], "telemetry_display_mode", full(json!(1))).is_err());
    for bad in [json!(0), json!(7), json!("2"), json!(-1)] {
        assert!(
            try_invoke(&w[0], "telemetry_display_close", json!({ "slot": bad })).is_err(),
            "{bad}"
        );
    }
    // The main window's list and the opens are not a display's to ask for.
    for cmd in ["telemetry_display_windows", "telemetry_display_open"] {
        for d in &w[1..] {
            assert!(try_invoke(d, cmd, json!({ "req": {} })).is_err(), "{cmd}");
        }
    }
    // A reopen of one leaves the others alone, and a close of another does not cancel it.
    let h = app.app_handle();
    let second = Slot::try_from(2).unwrap();
    let saved = DisplayOpenRequest::default();
    let _ = set_mode_on(h, second, DisplayMode::Windowed, &saved, true);
    let _ = close(h, Slot::FIRST);
    assert_eq!(reopen_phase(h, second), "closing");
    assert_eq!(reopen_phase(h, Slot::FIRST), "idle");
    // A set moving an open display opens it again there; the main window's close ends it all.
    let third = Slot::try_from(3).unwrap();
    let st = crate::display::place(h, third, &saved, true).unwrap();
    assert!(st.open);
    assert_eq!(reopen_phase(h, third), "closing");
    crate::display::on_window_event(&w[0].as_ref().window(), &tauri::WindowEvent::Destroyed);
    for s in Slot::all() {
        assert_eq!(reopen_phase(h, s), "idle", "display {s:?}: closed for good");
    }
}

/// The sound library: imports are checked copies, read back by id only; deleting one makes
/// every choice naming it fall back, so no alert waits for a gone file.
#[test]
fn sound_library_round_trip_and_delete_falls_back() {
    let b = MockBackend::default();
    assert!(b.telemetry_sounds().unwrap().files.is_empty());
    let lib = b.telemetry_sound_import().unwrap();
    let f = lib.files[0].clone();
    assert_eq!((lib.max_files, lib.max_duration_ms), (32, 10_000));
    assert_eq!(f.format, TelemetrySoundFormat::Wav);
    let d = b
        .telemetry_sound_data(TelemetrySoundRef { id: f.id.clone() })
        .unwrap();
    assert_eq!(d.mime, "audio/wav");
    assert!(d.data.starts_with("UklGR"), "RIFF in base64");
    let e = b
        .telemetry_sound_data(TelemetrySoundRef {
            id: "../../etc/passwd".into(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
    // A choice may name only a sound in the library.
    let mut a = TelemetryAlertSettings {
        notifications: TelemetryNotifications::InAppSound,
        ..TelemetryAlertSettings::default()
    };
    a.sounds.rules.insert(
        "hull_half".into(),
        TelemetrySoundChoice::File {
            file: "00000000000000aa".into(),
        },
    );
    let e = b.telemetry_alerts_configure(a.clone()).unwrap_err();
    assert!(e.message.contains("not in the library"), "{}", e.message);
    a.sounds.rules.insert(
        "hull_half".into(),
        TelemetrySoundChoice::File { file: f.id.clone() },
    );
    a.sounds.warn = TelemetrySoundChoice::File { file: f.id.clone() };
    b.telemetry_alerts_configure(a).unwrap();
    let t = b
        .telemetry_alert_test(TelemetryAlertTestRequest {
            rule: "hull_half".into(),
        })
        .unwrap();
    let p = t.plan.unwrap();
    assert_eq!(
        (p.file.as_deref(), p.fallback_tone.as_str()),
        (Some(f.id.as_str()), "warn")
    );
    // Bad choices are refused whole.
    let mut bad = b.telemetry_alerts().unwrap().settings;
    bad.sounds
        .events
        .insert("zone".into(), TelemetrySoundChoice::Speech);
    assert!(
        b.telemetry_alerts_configure(bad).is_err(),
        "a rule watches zone"
    );
    b.telemetry_sound_delete(TelemetrySoundRef { id: f.id.clone() })
        .unwrap();
    let s = b.telemetry_alerts().unwrap().settings.sounds;
    assert_eq!(s.warn, TelemetrySoundChoice::tone("warn"));
    assert!(s.rules.is_empty());
    assert!(
        b.telemetry_sound_delete(TelemetrySoundRef { id: f.id })
            .is_err()
    ); // A recorded voice is a rule's own choice: refused on a severity or an event.
    let santa = TelemetrySoundChoice::Voice {
        pack: "santa".into(),
    };
    let mut bad = b.telemetry_alerts().unwrap().settings;
    bad.sounds.info = santa.clone();
    let e = b.telemetry_alerts_configure(bad).unwrap_err();
    assert!(e.message.contains("chosen per rule"), "{}", e.message);
    let mut bad = b.telemetry_alerts().unwrap().settings;
    bad.sounds.events.insert("qt_route".into(), santa.clone());
    assert!(b.telemetry_alerts_configure(bad).is_err());
    // On a rule it plays that pack's line, whatever the callout voice; a pack that is gone is
    // kept and plays the rule's default.
    let mut ok = b.telemetry_alerts().unwrap().settings;
    ok.sounds.voice = Some("butler".into());
    ok.sounds.rules.insert("missile_locked".into(), santa);
    ok.sounds.rules.insert(
        "hull_half".into(),
        TelemetrySoundChoice::Voice {
            pack: "gone_pack".into(),
        },
    );
    b.telemetry_alerts_configure(ok).unwrap();
    let test = |rule: &str| {
        b.telemetry_alert_test(TelemetryAlertTestRequest { rule: rule.into() })
            .unwrap()
            .plan
    };
    let p = test("missile_locked").unwrap();
    assert_eq!((p.tone, p.voice.unwrap().pack), (None, "santa".to_string()));
    // The default (fresh: the warn tone alone), not the gone pack's speech.
    let p = test("hull_half").unwrap();
    assert_eq!(
        (p.tone.as_deref(), p.speech.as_deref(), p.voice),
        (Some("warn"), None, None)
    );
    assert!(
        b.telemetry_alerts().unwrap().settings.sounds.rules["hull_half"].pack()
            == Some("gone_pack")
    );
}
