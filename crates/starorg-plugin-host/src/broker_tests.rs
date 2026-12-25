//! H8: broker checks, the source filter, implicit grants and the audit list. Synthetic ids,
//! values and texts only.

use std::sync::Arc;
use std::time::Duration;

use starorg_plugin_api::{PluginState, Report};
use starorg_signals::frames::{FrameClass, FramePair};
use starorg_signals::{Batch, Bus, SignalId, Source, State, Value};

use crate::testing::{Log, Scripted, manifest};
use crate::{AuditKind, Capability, GrantOrigin, Host, PluginOrigin, Registry};

const FEED: &str = "com.example.feed";
const LIGHTS: &str = "com.example.lights";
const WIDE: &str = "com.example.wide";

struct Fx {
    log: Log,
    feed: Arc<Scripted>,
    lights: Arc<Scripted>,
    wide: Arc<Scripted>,
    host: Host,
    bus: Bus,
}

fn fx() -> Fx {
    let log = Log::default();
    let feed = Scripted::new(
        manifest(
            FEED,
            "provider",
            &[],
            false,
            "[capabilities]\npublish = [\"control.*\", \"identity.*\"]\n\
             trusted = [\"game-port\"]\n",
        ),
        &log,
    );
    let lights = Scripted::new(
        manifest(
            LIGHTS,
            "sink",
            &[FEED],
            true,
            "[capabilities]\nsignals = [\"control.*\", \"ship.*\", \"identity.shard\"]\n\
             frames = [\"bridge-v1\"]\nnet = [\"api.example.com\"]\n",
        ),
        &log,
    );
    let wide = Scripted::new(
        manifest(
            WIDE,
            "sink",
            &[FEED],
            false,
            "[capabilities]\nsignals = [\"control.*\"]\nsignal_sources = [\"game\", \"replay\"]\n",
        ),
        &log,
    );
    for p in [&feed, &lights, &wide] {
        p.set_switch(true);
    }
    let mut r = Registry::new();
    for p in [&feed, &lights, &wide] {
        r.register_builtin(p.clone());
    }
    let bus = Bus::new();
    let host = Host::with_clock(r.seal().unwrap(), bus.clone(), Arc::new(|| 1_798_000_000));
    Fx {
        log,
        feed,
        lights,
        wide,
        host,
        bus,
    }
}

fn denied(f: &Fx) -> Vec<(String, String)> {
    f.host
        .audit()
        .into_iter()
        .filter(|e| e.kind == AuditKind::Denied)
        .map(|e| (e.plugin.to_string(), e.what))
        .collect()
}

#[test]
fn subscribe_is_held_to_the_manifest_the_publishers_and_identity_by_exact_id() {
    let f = fx();
    let ctx = f.lights.ctx().unwrap();
    assert!(ctx.subscribe("control.*").is_ok());
    assert!(ctx.subscribe("control.gear").is_ok());
    assert!(ctx.subscribe("identity.shard").is_ok());
    // Not listed: another identity signal, a family outside `signals`.
    assert!(ctx.subscribe("identity.handle").is_err());
    assert!(ctx.subscribe("alert.*").is_err());
    // Listed, but nobody publishes ship.*: a dependent never reads more than is published.
    assert!(ctx.subscribe("ship.hull").is_err());
    // A wildcard never reaches identity; a bad pattern is not copied into the audit.
    assert!(ctx.subscribe("identity.*").is_err());
    assert!(ctx.subscribe("Not A Pattern 12345").is_err());
    assert_eq!(
        denied(&f),
        [
            (LIGHTS.to_string(), "identity.handle".to_string()),
            (LIGHTS.to_string(), "alert.*".to_string()),
            (LIGHTS.to_string(), "ship.hull".to_string()),
            (LIGHTS.to_string(), "<not a signal pattern>".to_string()),
        ]
    );
    // The two bad patterns in a row are one entry with a count.
    assert_eq!(f.host.audit().last().unwrap().count, 2);
}

#[test]
fn publisher_only_for_families_in_publish_and_one_owner_on_the_bus() {
    let f = fx();
    let feed = f.feed.ctx().unwrap();
    let control = feed.publisher("control").unwrap();
    assert!(feed.publisher("identity.*").is_ok());
    assert!(feed.publisher("ship").is_err(), "not in publish");
    assert!(feed.publisher("weather").is_err(), "not a family");
    assert!(
        feed.publisher("control.*").is_err(),
        "the bus has an owner already"
    );
    drop(control);
    assert!(feed.publisher("control.*").is_ok());
    assert!(f.lights.ctx().unwrap().publisher("control").is_err());
    assert_eq!(
        denied(&f),
        [
            (FEED.to_string(), "ship.*".to_string()),
            (FEED.to_string(), "<not a family>".to_string()),
            (FEED.to_string(), "control.*".to_string()),
            (LIGHTS.to_string(), "control.*".to_string()),
        ]
    );
}

#[test]
fn dependency_only_for_requires_and_optional_with_no_audit_entry() {
    let f = fx();
    let ctx = f.lights.ctx().unwrap();
    assert_eq!(ctx.dependency(FEED), Ok(PluginState::Running));
    assert!(ctx.dependency(WIDE).is_err());
    assert!(denied(&f).is_empty());
}

#[test]
fn a_stopped_start_reaches_nothing() {
    let f = fx();
    let old = f.lights.ctx().unwrap();
    f.host.set_enabled(LIGHTS, false, true);
    assert!(old.subscribe("control.*").is_err());
    assert!(old.dependency(FEED).is_err());
    assert_eq!(denied(&f), [(LIGHTS.to_string(), "control.*".to_string())]);
}

#[test]
fn frame_classes_only_for_built_ins_that_list_them_and_only_while_started() {
    let f = fx();
    assert!(f.host.frame_tap(LIGHTS, FrameClass::Raw).is_err());
    assert!(f.host.frame_tap(WIDE, FrameClass::BridgeV1).is_err());
    assert!(
        f.host
            .frame_tap("com.example.nobody", FrameClass::Raw)
            .is_err()
    );
    assert_eq!(
        denied(&f),
        [
            (LIGHTS.to_string(), "frames:raw".to_string()),
            (WIDE.to_string(), "frames:bridge-v1".to_string()),
        ]
    );
    let reader = f.host.frame_tap(LIGHTS, FrameClass::BridgeV1).unwrap();
    assert_eq!(reader.class(), FrameClass::BridgeV1);
    let publisher = f
        .bus
        .publisher("test-feed", &[starorg_signals::Family::Game])
        .unwrap();
    let epoch = publisher.begin(Source::Game, 1);
    let pair = FramePair {
        raw: Arc::new(serde_json::json!({"raw": 1})),
        bridge_v1: Arc::new(serde_json::json!({"bridge": 1})),
    };
    publisher.frame(epoch, Source::Game, pair);
    let frame = reader.latest().unwrap();
    assert_eq!(*frame.value, serde_json::json!({"bridge": 1}));
    assert!(reader.next(0, Duration::from_millis(1)).is_some());
    f.host.set_enabled(LIGHTS, false, true);
    assert!(reader.latest().is_none(), "not started: nothing");
    assert!(reader.next(0, Duration::from_millis(1)).is_none());
}

#[test]
fn a_loaded_plugin_gets_no_frame_class() {
    let log = Log::default();
    let p = Scripted::new(manifest("com.example.loaded", "sink", &[], false, ""), &log);
    p.set_switch(true);
    let mut r = Registry::new();
    r.register(p, PluginOrigin::Loaded);
    let host = Host::new(r.seal().unwrap(), Bus::new());
    assert!(
        host.frame_tap("com.example.loaded", FrameClass::Raw)
            .is_err()
    );
    assert_eq!(host.audit().last().unwrap().kind, AuditKind::Denied);
}

#[test]
fn values_from_sources_a_plugin_did_not_accept_are_dropped() {
    let f = fx();
    let publisher = f.feed.ctx().unwrap().publisher("control").unwrap();
    let game_only = f.lights.ctx().unwrap().subscribe("control.gear").unwrap();
    let with_replay = f.wide.ctx().unwrap().subscribe("control.gear").unwrap();
    let gear = SignalId::of("control.gear").unwrap();
    let epoch = publisher.begin(Source::Replay, 1);
    let mut batch = Batch::new();
    batch.set(gear, Value::State(State::key("DOWN")));
    publisher.publish(epoch, Source::Replay, 2, batch);
    let read = |s: &starorg_signals::Subscription| {
        s.changes(Duration::from_millis(50))
            .into_iter()
            .find(|(id, _)| *id == gear)
            .map(|(_, sample)| sample.value)
    };
    assert_eq!(read(&game_only), Some(Value::NoData));
    assert_eq!(read(&with_replay), Some(Value::State(State::key("DOWN"))));
}

#[test]
fn grants_follow_the_switch_and_are_empty_when_off() {
    let f = fx();
    let row = |id: &str| {
        f.host
            .list()
            .plugins
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
    };
    let lights = row(LIGHTS);
    let scopes: Vec<(Capability, &str)> = lights
        .grants
        .iter()
        .map(|g| (g.capability, g.scope.as_str()))
        .collect();
    assert_eq!(
        scopes,
        [
            (Capability::Signals, "control.*"),
            (Capability::Signals, "ship.*"),
            (Capability::Signals, "identity.shard"),
            (Capability::SignalSources, "game"),
            (Capability::Net, "api.example.com"),
            (Capability::Frames, "bridge-v1"),
        ]
    );
    assert!(
        lights
            .grants
            .iter()
            .all(|g| g.origin == GrantOrigin::Implicit && g.in_use)
    );
    // Off: no grants, and each one revoked in the audit.
    f.host.set_enabled(LIGHTS, false, true);
    assert!(row(LIGHTS).grants.is_empty());
    let revoked: Vec<String> = f
        .host
        .audit()
        .into_iter()
        .filter(|e| e.kind == AuditKind::Revoked)
        .map(|e| e.what)
        .collect();
    assert_eq!(
        revoked,
        [
            "signals:control.*",
            "signals:ship.*",
            "signals:identity.shard",
            "signal_sources:game",
            "net:api.example.com",
            "frames:bridge-v1"
        ]
    );
    // On, but waiting (its provider is off): granted, not in use.
    f.host.set_enabled(FEED, false, true);
    f.host.set_enabled(LIGHTS, true, true);
    let lights = row(LIGHTS);
    assert!(matches!(lights.state, PluginState::Waiting(_)));
    assert!(!lights.grants.is_empty() && lights.grants.iter().all(|g| !g.in_use));
    let feed = row(FEED);
    assert!(feed.grants.is_empty());
}

#[test]
fn lifecycle_entries_name_where_a_failure_came_from_not_its_text() {
    let f = fx();
    f.lights
        .ctx()
        .unwrap()
        .report(Report::Failed("C:\\Users\\someone\\secret.txt".into()));
    f.host.sync();
    let entries = f.host.audit();
    let lights: Vec<(AuditKind, String)> = entries
        .iter()
        .filter(|e| e.plugin.as_str() == LIGHTS)
        .map(|e| (e.kind, e.what.clone()))
        .collect();
    assert!(lights.contains(&(AuditKind::Started, "start".into())));
    assert!(lights.contains(&(AuditKind::Failed, "report".into())));
    assert!(lights.contains(&(AuditKind::Stopped, "failed".into())));
    assert!(entries.iter().all(|e| !e.what.contains("secret")));
    assert!(entries.iter().all(|e| e.at == "2026-12-23T04:26:40Z"));
    let _ = f.log.take();
}

/// Property-style: values fed through granted and denied subscriptions never reach the audit.
#[test]
fn no_signal_value_reaches_the_audit_list() {
    let f = fx();
    let feed = f.feed.ctx().unwrap();
    let control = feed.publisher("control").unwrap();
    let identity = feed.publisher("identity").unwrap();
    let lights = f.lights.ctx().unwrap();
    let granted = lights.subscribe("identity.shard").unwrap();
    let gear = SignalId::of("control.gear").unwrap();
    let shard = SignalId::of("identity.shard").unwrap();
    let handle = SignalId::of("identity.handle").unwrap();
    let ce = control.begin(Source::Game, 1);
    let ie = identity.begin(Source::Game, 1);
    let mut values = Vec::new();
    for i in 0..50u32 {
        let shard_text = format!("SHARD-Q{i:03}X");
        let handle_text = format!("Pilot_Zq{i:03}");
        let mut b = Batch::new();
        b.set(shard, Value::Text(shard_text.as_str().into()));
        b.set(handle, Value::Text(handle_text.as_str().into()));
        identity.publish(ie, Source::Game, 2 + u64::from(i), b);
        let mut b = Batch::new();
        b.set(
            gear,
            Value::State(State::key(if i % 2 == 0 { "UP" } else { "DOWN" })),
        );
        control.publish(ce, Source::Game, 2 + u64::from(i), b);
        values.push(shard_text);
        values.push(handle_text);
        // Denied asks, with values pasted into the pattern by a careless plugin.
        let _ = lights.subscribe("identity.handle");
        let _ = lights.subscribe(&format!("identity.{}", values.last().unwrap()));
        let _ = granted.changes(Duration::from_millis(1));
    }
    let entries = f.host.audit();
    assert!(entries.iter().any(|e| e.kind == AuditKind::Denied));
    for e in &entries {
        for v in &values {
            assert!(!e.what.contains(v.as_str()), "{e:?} holds {v}");
        }
        assert!(!e.what.contains("Pilot_") && !e.what.contains("SHARD-"));
    }
}

#[test]
fn a_stop_ends_every_subscription_and_publisher_of_that_start() {
    let f = fx();
    let feed = f.feed.ctx().unwrap();
    let lights = f.lights.ctx().unwrap();
    let control = feed.publisher("control").unwrap();
    let identity = feed.publisher("identity").unwrap();
    let sub = lights.subscribe("control.gear").unwrap();
    let who = lights.subscribe("identity.shard").unwrap();
    sub.changes(Duration::ZERO);
    who.changes(Duration::ZERO);
    let e = control.begin(Source::Game, 1);
    let ie = identity.begin(Source::Game, 1);
    // The dependent is switched off: its handles read nothing more.
    f.host.set_enabled(LIGHTS, false, true);
    let mut b = Batch::new();
    b.set(
        SignalId::of("control.gear").unwrap(),
        Value::State(State::key("DOWN")),
    );
    control.publish(e, Source::Game, 2, b);
    let mut b = Batch::new();
    b.set(
        SignalId::of("identity.shard").unwrap(),
        Value::Text("synthetic-shard-7".into()),
    );
    identity.publish(ie, Source::Game, 2, b);
    assert!(sub.changes(Duration::from_millis(20)).is_empty());
    assert!(who.changes(Duration::from_millis(20)).is_empty());
    // The provider is switched off: its publishers write nothing and the claims are free.
    f.host.set_enabled(FEED, false, true);
    assert!(!control.is_live());
    let mut b = Batch::new();
    b.set(
        SignalId::of("control.gear").unwrap(),
        Value::State(State::key("UP")),
    );
    control.publish(e, Source::Game, 3, b);
    assert_ne!(
        f.bus
            .latest(
                SignalId::of("control.gear").unwrap(),
                starorg_signals::Sources::GAME
            )
            .value,
        Value::State(State::key("UP"))
    );
    f.host.set_enabled(FEED, true, true);
    let again = f.feed.ctx().unwrap();
    assert!(
        again.publisher("control.*").is_ok(),
        "the claim is free again"
    );
    assert!(again.publisher("identity.*").is_ok());
}

#[test]
fn dependency_inside_the_first_start_reads_the_pass_it_runs_in() {
    let log = Log::default();
    let feed = Scripted::plain("feed", &[], false, &log);
    let lights = Scripted::plain("lights", &["feed"], false, &log);
    feed.set_switch(true);
    lights.set_switch(true);
    lights.ask_in_start(FEED);
    let mut r = Registry::new();
    r.register_builtin(feed.clone());
    r.register_builtin(lights.clone());
    let host = Host::new(r.seal().unwrap(), Bus::new());
    let row = host
        .list()
        .plugins
        .into_iter()
        .find(|p| p.id == LIGHTS)
        .unwrap();
    assert_eq!(
        row.state,
        PluginState::Running,
        "no panic on the host thread"
    );
    assert_eq!(lights.asked(), Some(Ok(PluginState::Running)));
}

/// Review finding: a plugin alternating two refused patterns evicted its own start and its
/// grants from the audit list.
#[test]
fn a_flood_of_refusals_keeps_starts_and_grants_in_the_audit() {
    let f = fx();
    let ctx = f.lights.ctx().unwrap();
    for i in 0..600 {
        let _ = ctx.subscribe(if i % 2 == 0 { "alert.*" } else { "ship.hull" });
    }
    let a = f.host.audit();
    assert!(
        a.iter()
            .any(|e| e.kind == AuditKind::Started && e.plugin.as_str() == LIGHTS)
    );
    assert!(
        a.iter()
            .any(|e| e.kind == AuditKind::Granted && e.plugin.as_str() == LIGHTS)
    );
}

/// Review finding: `report` had no live check and an unbounded queue.
#[test]
fn reports_of_an_ended_start_are_dropped_and_the_queue_is_bounded() {
    let f = fx();
    let old = f.lights.ctx().unwrap();
    f.host.set_enabled(LIGHTS, false, true);
    old.report(Report::Failed("synthetic".into()));
    f.host.sync();
    f.host.set_enabled(LIGHTS, true, true);
    let row = |h: &Host| {
        h.list()
            .plugins
            .into_iter()
            .find(|p| p.id == LIGHTS)
            .unwrap()
            .state
    };
    assert_eq!(
        row(&f.host),
        PluginState::Running,
        "an old report fails nothing"
    );
    let ctx = f.lights.ctx().unwrap();
    for _ in 0..10 * crate::REPORTS_QUEUED {
        ctx.report(Report::ActivityChanged);
    }
    assert!(
        f.host.queued_reports(LIGHTS) <= crate::REPORTS_QUEUED,
        "bounded"
    );
    f.host.sync();
    assert_eq!(f.host.queued_reports(LIGHTS), 0);
}

/// Review finding: log lines kept bidi overrides, and one plugin could fill the whole ring.
#[test]
fn log_lines_lose_format_characters_and_each_plugin_has_a_quota() {
    let f = fx();
    let lights = f.lights.ctx().unwrap();
    let feed = f.feed.ctx().unwrap();
    feed.log(starorg_plugin_api::LogLevel::Info, "feed started");
    lights.log(
        starorg_plugin_api::LogLevel::Info,
        "abc\u{202E}fed\u{2066}x\u{200B}y",
    );
    let lines = f.host.log_lines();
    assert_eq!(lines.last().unwrap().line, "abcfedxy");
    for i in 0..2 * crate::LOG_LINES {
        lights.log(starorg_plugin_api::LogLevel::Info, &format!("line {i}"));
    }
    let lines = f.host.log_lines();
    assert!(lines.iter().any(|l| l.line == "feed started"), "kept");
    assert_eq!(
        lines.iter().filter(|l| l.plugin.as_str() == LIGHTS).count(),
        crate::LOG_LINES_PER_PLUGIN
    );
}
