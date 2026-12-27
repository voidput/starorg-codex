//! The signal bus says what the 1.x consumers say (docs/plans/specs/v2-signals.md, tasks S8
//! and S9): control states, alert levels, the two frame classes, the link. On the golden
//! harness's mock frames; synthetic data only.

use super::golden::{FRAMES, begin_mock, fixed_frame, pin_alert_clock};
use super::*;
use crate::contract::mock::MockBackend;
use crate::contract::telemetry::TelemetryBackend;
use starorg_signals::frames::FrameClass;
use starorg_signals::{Class, Family, Kind, SignalId, Sources, SubOptions, Value as Sig};
use starorg_telemetry::controls::{self, mode_cap};
use starorg_telemetry::publish::{CONTROL_SIGNALS, label_key};

fn backend(notifications: Notifications) -> Arc<MockBackend> {
    let b = Arc::new(MockBackend::default());
    b.telemetry_alerts_configure(AlertSettings {
        notifications,
        ..AlertSettings::default()
    })
    .expect("alert settings");
    b
}

fn sink() -> Sink {
    Arc::new(|_| {})
}

fn get(host: &TelemetryHost, id: &str) -> Sig {
    let id = SignalId::of(id).unwrap_or_else(|| panic!("{id}"));
    host.signal_bus().latest(id, Sources::ALL).value
}

fn link(host: &TelemetryHost) -> &'static str {
    match get(host, "game.link") {
        Sig::State(s) => s.key,
        other => panic!("game.link: {other:?}"),
    }
}

/// The group signal of every mapped action gives the text `/api/control-states` gives.
fn controls_agree(host: &TelemetryHost, raw: &serde_json::Value) {
    let index = controls::embedded();
    for c in controls::control_states(index, Some(raw), None) {
        if mode_cap(&c.action_name).is_some() {
            continue;
        }
        let (_, id) = CONTROL_SIGNALS
            .iter()
            .find(|(g, _)| *g == c.group)
            .unwrap_or_else(|| panic!("{} has no signal", c.group));
        match (get(host, id), c.reason.as_deref()) {
            (Sig::State(s), None) => {
                let (key, flashing) = label_key(&c.text);
                assert_eq!(s.key, key, "{id}");
                assert_eq!(s.on, c.on, "{id}");
                assert_eq!(s.pending, flashing || c.text.contains(" · "), "{id}");
            }
            (Sig::Number(_), None) => {}
            (Sig::NoShip, Some(controls::reason::NO_SHIP))
            | (Sig::NotAvailable, Some(controls::reason::ABSENT)) => {}
            (value, reason) => panic!("{id}: {value:?} against {reason:?} ({})", c.text),
        }
    }
}

fn alerts_agree(host: &TelemetryHost) {
    let r = lock(&host.state);
    let holding = r.alerts.engine.active_now();
    for id in SignalId::all() {
        let def = id.def();
        if !matches!(def.kind, Kind::AlertLevel { .. }) {
            continue;
        }
        let name = &def.id["alert.".len()..];
        let enabled = r
            .alerts
            .engine
            .rules()
            .iter()
            .any(|x| x.id == name && x.enabled);
        let want = if enabled {
            Sig::Alert {
                active: holding.iter().any(|h| h == name),
                value: None,
            }
        } else {
            Sig::NotAvailable
        };
        assert_eq!(
            host.signal_bus().latest(id, Sources::ALL).value,
            want,
            "{}",
            def.id
        );
    }
}

#[test]
fn the_bus_agrees_with_the_bridge_and_the_engine() {
    let b = backend(Notifications::InApp);
    let host = b.telemetry_host();
    let bus = host.signal_bus();
    assert_eq!(link(host), "off");

    let session = begin_mock(host, &sink());
    assert_eq!(link(host), "starting");
    host.forward(session, LiveEvent::Status(LinkStatus::Connecting));
    assert_eq!(link(host), "connecting");
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    assert_eq!(link(host), "waiting");
    assert_eq!(get(host, "game.running"), Sig::Bool(false));
    assert_eq!(get(host, "game.channel"), Sig::Text("LIVE".into()));

    let schema = mock::schema();
    let frames = bus.frames();
    let mut pulses = 0u64;
    let mut held = false;
    for k in 1..=FRAMES {
        let (t, f) = fixed_frame(&schema, k);
        let raw = f.raw.clone();
        pin_alert_clock(host, t);
        assert!(host.forward(session, LiveEvent::Frame(Box::new(f))));

        assert_eq!(link(host), "streaming");
        controls_agree(host, &raw);
        alerts_agree(host);
        held |= !lock(&host.state).alerts.engine.active_now().is_empty();

        // `Raw` is the frame the sink and the relay get.
        let got = frames.latest(FrameClass::Raw).expect("a raw frame");
        assert_eq!(*got.value, raw);
        // `BridgeV1` is `/api/snapshot`'s `frame`, byte for byte.
        let snap = host.hub.snapshot(|_| None);
        let mut served = serde_json::to_value(&snap.frame).expect("json");
        crate::bridge::mask_frame(&mut served);
        let v1 = frames.latest(FrameClass::BridgeV1).expect("a bridge frame");
        assert_eq!(
            serde_json::to_string(&*v1.value).unwrap(),
            serde_json::to_string(&served).unwrap(),
            "frame {k}"
        );
        if let Sig::Pulse { count } = get(host, "alert.fired") {
            pulses = count;
        }
    }
    // The run fires frame alerts (the golden pins which) and holds some.
    assert!(pulses >= 3, "alert.fired counted {pulses}");
    assert!(held, "no rule ever held");
    assert_eq!(get(host, "game.running"), Sig::Bool(true));
    assert_eq!(bus.rejected(), 0, "a value of the wrong kind or family");

    // The mock lights nothing for a reader that did not ask for it.
    let gear = SignalId::of("control.gear").unwrap();
    assert_eq!(bus.latest(gear, Sources::GAME).value, Sig::NoData);
    assert_ne!(bus.latest(gear, Sources::ALL).value, Sig::NoData);

    // Privacy canary: the mock frame carries a handle and a balance.
    let raw = frames.latest(FrameClass::Raw).unwrap().value;
    let v1 = frames.latest(FrameClass::BridgeV1).unwrap().value;
    let at = |v: &serde_json::Value, key: &str| v.pointer(&format!("/actor/state/{key}")).is_some();
    assert!(
        crate::bridge::MASKED.iter().any(|k| at(&raw, k)),
        "the mock frame has a masked field"
    );
    for key in crate::bridge::MASKED {
        assert!(!at(&v1, key), "{key}");
    }
    let private: Vec<String> = [
        raw.pointer("/actor/state/player_name"),
        raw.pointer("/vehicle/state/name"),
        raw.pointer("/game/debug/shard_id"),
    ]
    .into_iter()
    .flatten()
    .filter_map(|v| v.as_str().map(str::to_lowercase))
    .filter(|s| !s.is_empty())
    .collect();
    assert!(!private.is_empty());
    for id in SignalId::all() {
        let def = id.def();
        let value = bus.latest(id, Sources::ALL).value;
        if def.class == Class::Identity {
            assert_eq!(value, Sig::NoData, "{}", def.id);
        }
        if let Sig::Text(t) = &value {
            let t = t.to_lowercase();
            assert!(
                private.iter().all(|p| !t.contains(p)),
                "{} holds {t}",
                def.id
            );
        }
    }

    // Stop: everything back to its first value, the link ended, a late frame dropped.
    host.stop();
    assert_eq!(link(host), "ended");
    assert_eq!(bus.latest(gear, Sources::ALL).value, Sig::NoData);
    assert!(frames.latest(FrameClass::Raw).is_none());
    let (_, late) = fixed_frame(&schema, FRAMES + 1);
    assert!(!host.forward(session, LiveEvent::Frame(Box::new(late))));
    assert_eq!(bus.latest(gear, Sources::ALL).value, Sig::NoData);
    assert_eq!(bus.dropped(), 0);
}

#[test]
fn alerts_read_not_available_with_notifications_off() {
    let b = backend(Notifications::Off);
    let host = b.telemetry_host();
    let session = begin_mock(host, &sink());
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    let (_, f) = fixed_frame(&mock::schema(), 1);
    host.forward(session, LiveEvent::Frame(Box::new(f)));
    for id in SignalId::all() {
        let def = id.def();
        if def.family == Family::Alert && !def.kind.is_pulse() {
            assert_eq!(get(host, def.id), Sig::NotAvailable, "{}", def.id);
        }
    }
}

#[test]
fn a_lost_link_clears_the_frame_signals() {
    let b = backend(Notifications::Off);
    let host = b.telemetry_host();
    let session = begin_mock(host, &sink());
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    let (_, f) = fixed_frame(&mock::schema(), 1);
    host.forward(session, LiveEvent::Frame(Box::new(f)));
    assert_ne!(get(host, "ship.hull"), Sig::NoData);
    // A status that repeats "connected" takes nothing back.
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    assert_eq!(link(host), "streaming");
    host.forward(session, LiveEvent::Status(LinkStatus::GameNotRunning));
    assert_eq!(link(host), "connecting");
    assert_eq!(get(host, "ship.hull"), Sig::NoData);
    assert_eq!(get(host, "game.channel"), Sig::Text("LIVE".into()));
}

/// A new session's begin wins over a frame of the old one that was still on its way.
#[test]
fn an_old_sessions_frame_is_dropped() {
    let b = backend(Notifications::Off);
    let host = b.telemetry_host();
    let old = begin_mock(host, &sink());
    let new = begin_mock(host, &sink());
    assert_ne!(old, new);
    let (_, f) = fixed_frame(&mock::schema(), 1);
    // Past `forward`'s own session check, as a frame that raced the begin would be.
    host.signals.frame(
        old,
        Arc::new(f.raw.clone()),
        crate::bridge::mask_frame,
        starorg_signals::Batch::new(),
        None,
        f.received_ms,
    );
    assert_eq!(link(host), "starting");
    assert!(host.signal_bus().frames().latest(FrameClass::Raw).is_none());
}

/// A subscriber that takes the host's state lock on every wake does not hold up `forward`,
/// and `forward` does not hold it up.
#[test]
fn a_subscriber_that_takes_the_state_lock_does_not_deadlock() {
    let b = backend(Notifications::InApp);
    let host = b.telemetry_host();
    let session = begin_mock(host, &sink());
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    let sub = host
        .signal_bus()
        .subscribe(
            &starorg_signals::Selector::parse(&["control.*"]).unwrap(),
            SubOptions {
                sources: Sources::ALL,
                ..SubOptions::default()
            },
            &starorg_signals::AllowAll,
        )
        .expect("subscribed");
    let state = host.state.clone();
    let done = Arc::new(AtomicBool::new(false));
    let (d, (tx, rx)) = (done.clone(), std::sync::mpsc::channel());
    let reader = std::thread::spawn(move || {
        let mut seen = 0usize;
        while !d.load(Ordering::Relaxed) {
            seen += sub.changes(Duration::from_millis(20)).len();
            let _session = lock(&state).session;
        }
        let _ = tx.send(seen);
    });
    let schema = mock::schema();
    let started = Instant::now();
    for k in 1..=1000 {
        let (_, f) = fixed_frame(&schema, k);
        assert!(host.forward(session, LiveEvent::Frame(Box::new(f))));
    }
    done.store(true, Ordering::Relaxed);
    let seen = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the subscriber finished");
    reader.join().expect("the subscriber did not panic");
    assert!(seen > 0);
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// The mock frame `k` with the missile annunciator at `misl`.
fn missile_frame(k: u64, misl: &str) -> (f64, Frame) {
    let (t, mut f) = fixed_frame(&mock::schema(), k);
    f.raw["vehicle"]["state"]["annunciators"]["misl"] = misl.into();
    f.snapshot = Snapshot::from_json(&f.raw);
    (t, f)
}

const INBOUND: &str = "ANNUNCIATOR_STATE_MAJOR_FLASHING";
const QUIET: &str = "ANNUNCIATOR_STATE_NOMINAL";

fn wire(b: &MockBackend, id: &str) -> serde_json::Value {
    b.telemetry_signals().unwrap().values[id].clone()
}

/// A default install (nothing saved): the user's own screens say "missile inbound", and nobody
/// else hears of it: no toast, sound or callout, not the Alerts panel, the bridge, the stream
/// overlay, a device, a plugin or a light.
#[test]
fn a_default_install_shows_alerts_on_its_screens_and_tells_nobody() {
    let b = Arc::new(MockBackend::default());
    assert_eq!(
        AlertSettings::default().notifications,
        Notifications::Off,
        "the default"
    );
    b.telemetry_alerts_configure(AlertSettings::default())
        .unwrap();
    let host = b.telemetry_host();
    let got: Arc<Mutex<Vec<TelemetryEvent>>> = Arc::default();
    let to = got.clone();
    let sink: Sink = Arc::new(move |e| to.lock().unwrap().push(e));
    let session = begin_mock(host, &sink);
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    // What a plugin and a light read.
    let sel = starorg_signals::Selector::parse(&["alert.*"]).unwrap();
    let opts = SubOptions {
        sources: Sources::ALL,
        ..SubOptions::default()
    };
    let light = host
        .signal_bus()
        .subscribe(&sel, opts, &starorg_signals::PlainOnly)
        .unwrap();
    let seq = b.telemetry_signals().unwrap().seq;
    let mut told = Vec::new();
    for k in 1..=60 {
        let (t, mut f) = missile_frame(k, if k < 40 { QUIET } else { INBOUND });
        if k == 50 {
            f.raw["events"] =
                serde_json::json!({"events": [{"type": "GAME_EVENT_TYPE_ACTOR_DEAD"}]});
        }
        pin_alert_clock(host, t);
        assert!(host.forward(session, LiveEvent::Frame(Box::new(f))));
        told.extend(light.changes(Duration::ZERO));
        if k == 39 {
            assert_eq!(
                wire(&b, "alert.missile_incoming"),
                serde_json::json!({"active": false, "value": null})
            );
        }
    }
    // The user's own screens.
    assert_eq!(
        wire(&b, "alert.missile_incoming"),
        serde_json::json!({"active": true, "value": null})
    );
    assert_eq!(wire(&b, "alert.active.severity")["key"], "critical");
    assert!(wire(&b, "alert.active.count").as_u64().unwrap() >= 1);
    assert!(wire(&b, "alert.fired")["count"].as_u64().unwrap() >= 2);
    assert_eq!(wire(&b, "alert.you_died")["count"], 1);
    assert!(b.telemetry_signals().unwrap().seq > seq);

    // Nobody else.
    let events = got.lock().unwrap();
    assert!(events.len() > 50);
    assert!(events.iter().all(|e| e.alerts.is_empty()), "window and LAN");
    assert!(host.hub.alerts().is_empty(), "bridge and stream overlay");
    assert_eq!(host.hub.alert_last_id(), 0);
    let v = b.telemetry_alerts().unwrap();
    assert!(!v.evaluating && v.active.is_empty() && v.recent.is_empty());
    for (id, s) in &told {
        assert!(
            matches!(
                s.value,
                Sig::NotAvailable | Sig::NoData | Sig::Pulse { count: 0 }
            ),
            "{}: {:?}",
            id.as_str(),
            s.value
        );
    }
    let served = b.telemetry_signals_served().unwrap().values;
    for id in SignalId::all().filter(|i| i.def().family == Family::Alert) {
        let v = &served[id.as_str()];
        if id.def().kind.is_pulse() {
            assert!(v.is_null() || v["count"] == 0, "{}: {v}", id.as_str());
        } else {
            assert_eq!(v["special"], "na", "{}", id.as_str());
        }
    }
    // Every other signal is the same to both.
    let own = b.telemetry_signals().unwrap().values;
    for (id, v) in own.iter().filter(|(i, _)| !i.starts_with("alert.")) {
        assert_eq!(v, &served[id], "{id}");
    }
}

/// Notifications switched on while a missile is on its way: its screens go on saying so, and
/// nobody is told of what already held. The next one is told.
#[test]
fn turning_notifications_on_brings_no_old_alerts() {
    let b = backend(Notifications::Off);
    let host = b.telemetry_host();
    let session = begin_mock(host, &sink());
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    let send = |k: u64, misl: &str| {
        let (t, f) = missile_frame(k, misl);
        pin_alert_clock(host, t);
        assert!(host.forward(session, LiveEvent::Frame(Box::new(f))));
    };
    let told = || {
        let mut v: Vec<String> = host.hub.alerts().into_iter().map(|a| a.rule).collect();
        v.retain(|r| r.starts_with("missile"));
        v
    };
    for k in 1..=60 {
        send(k, if k < 40 { QUIET } else { INBOUND });
    }
    b.telemetry_alerts_configure(AlertSettings {
        notifications: Notifications::InAppSound,
        ..AlertSettings::default()
    })
    .unwrap();
    assert_eq!(
        wire(&b, "alert.missile_incoming")["active"],
        true,
        "at once"
    );
    for k in 61..=120 {
        send(k, INBOUND);
        assert_eq!(wire(&b, "alert.missile_incoming")["active"], true, "{k}");
    }
    assert!(host.hub.alerts().is_empty(), "a burst: {:?}", told());
    // Now the bus says it too.
    assert_eq!(
        get(host, "alert.missile_incoming"),
        Sig::Alert {
            active: true,
            value: None
        }
    );
    for k in 121..=180 {
        send(k, if k < 150 { QUIET } else { INBOUND });
    }
    assert_eq!(told(), ["missile_incoming"]);
}

/// A rule the user switched off is `N/A` on the screens too, with Notifications on and off.
#[test]
fn a_rule_switched_off_stays_not_available_on_the_screens() {
    for notifications in [Notifications::Off, Notifications::InApp] {
        let b = backend(notifications);
        let mut a = AlertSettings {
            notifications,
            ..AlertSettings::default()
        };
        a.overrides.insert(
            "missile_incoming".into(),
            alerts::RuleOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
        b.telemetry_alerts_configure(a).unwrap();
        let host = b.telemetry_host();
        let session = begin_mock(host, &sink());
        host.forward(session, LiveEvent::Status(LinkStatus::Connected));
        let (_, f) = missile_frame(1, INBOUND);
        host.forward(session, LiveEvent::Frame(Box::new(f)));
        assert_eq!(wire(&b, "alert.missile_incoming")["special"], "na");
        assert_eq!(wire(&b, "alert.missile_locked")["active"], false);
        // A lost link and a stop take the screens' alerts back.
        host.forward(session, LiveEvent::Status(LinkStatus::GameNotRunning));
        assert!(wire(&b, "alert.missile_locked").is_null());
        host.stop();
        assert!(wire(&b, "alert.missile_incoming").is_null());
    }
}

/// What the rules cost on every frame now that they always run. `cargo test --release` for the
/// number (`-- --ignored --nocapture the_rules_cost`).
#[test]
#[ignore = "prints a time"]
fn the_rules_cost_little_per_frame() {
    use starorg_telemetry::publish::{AlertInput, alert_batch};
    let schema = mock::schema();
    let frames: Vec<Frame> = (1..=600).map(|k| fixed_frame(&schema, k).1).collect();
    let feed = crate::signal_feed::SignalFeed::default();
    let epoch_pub = |b| {
        feed.frame(
            1,
            Arc::default(),
            |_| {},
            starorg_signals::Batch::new(),
            b,
            1,
        )
    };
    feed.begin(1, starorg_signals::Source::Mock, None, 0);
    let run = |with: bool| {
        let mut h = AlertHub::default();
        let t = Instant::now();
        for r in 0..10u64 {
            for (i, f) in frames.iter().enumerate() {
                let batch = with.then(|| {
                    let fired = h.frame_at(f, (r * 600 + i as u64) as f64 * 0.1);
                    alert_batch(AlertInput {
                        rules: h.engine.rules(),
                        holding: h.engine.active_now(),
                        fired: &fired.seen,
                    })
                });
                epoch_pub(batch);
            }
        }
        t.elapsed().as_secs_f64() * 1e6 / 6000.0
    };
    let (without, with) = (run(false), run(true));
    println!("rules and their signals: {:.1} us a frame", with - without);
}

/// Counters of alerts that only Game.log raises say nothing while it is not read ("0" would read
/// "none yet"); a recording has no Game.log and no missions, whatever the switches say.
#[test]
fn what_game_log_would_tell_is_not_a_zero_while_it_is_not_read() {
    use crate::contract::signals::{OwnScreens, view};
    let b = backend(Notifications::Off);
    let host = b.telemetry_host();
    let session = begin_mock(host, &sink());
    host.forward(session, LiveEvent::Status(LinkStatus::Connected));
    let (_, f) = fixed_frame(&mock::schema(), 1);
    host.forward(session, LiveEvent::Frame(Box::new(f)));
    // `begin_mock` starts no reader: as with "Read Game.log events" off.
    for id in ["alert.refinery_done", "alert.contract_ready"] {
        assert!(wire(&b, id).is_null(), "{id}");
    }
    assert_eq!(wire(&b, "alert.you_died")["count"], 0, "from the frames");
    let mut log = starorg_signals::Batch::new();
    log.set(SignalId::of("game.log.disconnects").unwrap(), Sig::Count(0));
    let stop = std::sync::atomic::AtomicBool::new(false);
    host.signals.log(session, &stop, log, now_ms());
    for id in ["alert.refinery_done", "game.log.quantum_arrived"] {
        assert_eq!(wire(&b, id)["count"], 0, "{id}: read, none yet");
    }
    assert!(
        wire(&b, "alert.contract_ready").is_null(),
        "Missions is off"
    );
    // The stream overlay's panels too: nothing yet, not "switch it on".
    let served = b.telemetry_signals_served().unwrap().values;
    assert_eq!(served["alert.refinery_done"]["count"], 0);
    assert_eq!(served["game.log.quantum_arrived"]["count"], 0);
    let own = |replay| {
        let alerts = host.screen_alerts();
        view(
            host.signal_bus(),
            Some(OwnScreens {
                alerts,
                replay,
                position: false,
            }),
            1,
        )
        .values
    };
    assert!(own(false)["mission.active.count"].is_null());
    assert_eq!(own(true)["mission.active.count"]["special"], "na");
    assert_eq!(own(true)["game.log.place"]["special"], "na");
    assert_eq!(own(true)["alert.contract_ready"]["special"], "na");
}
