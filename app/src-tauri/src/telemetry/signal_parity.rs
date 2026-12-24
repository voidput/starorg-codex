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
