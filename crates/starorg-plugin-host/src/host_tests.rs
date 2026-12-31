//! H6 and H7: the transition table, catch_unwind, reasons passed through, exit order, holds
//! and demand. Scripted plugins with synthetic ids only.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use starorg_plugin_api::{
    Availability, Plugin, PluginState, ProviderState, Report, SetupTarget, Unavailable, WaitCause,
};
use starorg_signals::Bus;

use crate::reconcile::PANIC_TEXT;
use crate::testing::{Log, OnStart, OnSwitch, Scripted};
use crate::{Host, PluginList, Registry, SetOutcome};

const FEED: &str = "com.example.feed";
const LIGHTS: &str = "com.example.lights";

/// A provider (`feed`) and a dependent that holds it (`lights`), both off.
struct Fx {
    log: Log,
    feed: Arc<Scripted>,
    lights: Arc<Scripted>,
    host: Host,
}

impl Fx {
    fn new(pre: fn(&Fx0)) -> Fx {
        let log = Log::default();
        let feed = Scripted::plain("feed", &[], false, &log);
        let lights = Scripted::plain("lights", &["feed"], true, &log);
        pre(&Fx0 {
            feed: feed.clone(),
            lights: lights.clone(),
        });
        let mut r = Registry::new();
        // Registered dependent first: start order must still put the provider first.
        r.register_builtin(lights.clone());
        r.register_builtin(feed.clone());
        let host = Host::with_clock(r.seal().unwrap(), Bus::new(), Arc::new(|| 1_798_000_000));
        Fx {
            log,
            feed,
            lights,
            host,
        }
    }

    fn on(&self, id: &str) {
        let r = self.host.set_enabled(id, true, true);
        assert_eq!(r.outcome, SetOutcome::Done, "{id} on");
    }

    fn off(&self, id: &str) {
        let r = self.host.set_enabled(id, false, true);
        assert_eq!(r.outcome, SetOutcome::Done, "{id} off");
    }

    fn state(&self, id: &str) -> PluginState {
        row(&self.host.list(), id).state.clone()
    }
}

struct Fx0 {
    feed: Arc<Scripted>,
    lights: Arc<Scripted>,
}

fn row<'a>(list: &'a PluginList, id: &str) -> &'a crate::PluginStatus {
    list.plugins.iter().find(|p| p.id == id).unwrap()
}

fn none(_: &Fx0) {}

fn both_running(f: &Fx) {
    f.on(FEED);
    f.on(LIGHTS);
    assert_eq!(f.state(LIGHTS), PluginState::Running);
}

fn lights_failed_by_report(f: &Fx) {
    both_running(f);
    f.lights
        .ctx()
        .unwrap()
        .report(Report::Failed("worker died".into()));
    f.host.sync();
    assert_eq!(f.state(LIGHTS).name(), "failed");
}

fn lights_failed_at_start(f: &Fx) {
    f.on(FEED);
    f.lights.set_on_start(OnStart::Err("port bind failed"));
    f.on(LIGHTS);
    f.lights.set_on_start(OnStart::Ok);
}

fn waiting_on(state: &PluginState, provider: ProviderState, code: Option<&str>) -> bool {
    matches!(state, PluginState::Waiting(WaitCause::Provider { id, name, state, reason })
        if id.as_str() == FEED
            && name == "feed"
            && *state == provider
            && reason.as_ref().map(|r| r.code.as_str()) == code)
}

fn waiting_own(state: &PluginState, code: &str) -> bool {
    matches!(state, PluginState::Waiting(WaitCause::Own(r)) if r.code == code)
}

struct Case {
    row: &'static str,
    pre: fn(&Fx0),
    setup: fn(&Fx),
    event: fn(&Fx),
    want: fn(&PluginState) -> bool,
    calls: &'static [&'static str],
}

/// One case per row of the table in spec section 5 (plus the three ways to fail).
const CASES: &[Case] = &[
    Case {
        row: "Off | switch on, providers running, ready -> Running | start",
        pre: none,
        setup: |f| f.on(FEED),
        event: |f| f.on(LIGHTS),
        want: |s| *s == PluginState::Running,
        calls: &[
            "lights:set_enabled(true)",
            "lights:start",
            "feed:demand(true)",
        ],
    },
    Case {
        row: "Off | switch on, a provider not running -> Waiting(Provider) | nothing",
        pre: none,
        setup: |_| {},
        event: |f| f.on(LIGHTS),
        want: |s| waiting_on(s, ProviderState::Off, None),
        calls: &["lights:set_enabled(true)"],
    },
    Case {
        row: "Off | switch on, own condition unmet -> Waiting(Own) | nothing",
        pre: none,
        setup: |f| {
            f.on(FEED);
            f.lights.set_blocked("port_in_use", "port 8765 is in use");
        },
        event: |f| f.on(LIGHTS),
        want: |s| waiting_own(s, "port_in_use"),
        calls: &["lights:set_enabled(true)"],
    },
    Case {
        row: "Waiting | cause cleared -> Running | start",
        pre: none,
        setup: |f| f.on(LIGHTS),
        event: |f| f.on(FEED),
        want: |s| *s == PluginState::Running,
        calls: &[
            "feed:set_enabled(true)",
            "feed:start",
            "lights:start",
            "feed:demand(true)",
        ],
    },
    Case {
        row: "Waiting | cause changed -> Waiting (new cause) | event to the UI",
        pre: none,
        setup: |f| {
            f.feed.set_blocked("pick_channel", "pick a channel");
            f.on(FEED);
            f.on(LIGHTS);
            assert!(waiting_on(
                &f.state(LIGHTS),
                ProviderState::Waiting,
                Some("pick_channel")
            ));
        },
        event: |f| {
            let events = Arc::new(AtomicUsize::new(0));
            let seen = events.clone();
            f.host.set_sink(Arc::new(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
            }));
            f.feed
                .set_blocked("game_too_old", "the game is older than 5.0");
            f.host.refresh();
            assert_eq!(events.load(Ordering::SeqCst), 1);
        },
        want: |s| waiting_on(s, ProviderState::Waiting, Some("game_too_old")),
        calls: &[],
    },
    Case {
        row: "Waiting | switch off -> Off | nothing",
        pre: none,
        setup: |f| f.on(LIGHTS),
        event: |f| f.off(LIGHTS),
        want: |s| *s == PluginState::Off,
        calls: &["lights:set_enabled(false)"],
    },
    Case {
        row: "Running | switch off -> Off | stop(SwitchedOff)",
        pre: none,
        setup: both_running,
        event: |f| f.off(LIGHTS),
        want: |s| *s == PluginState::Off,
        calls: &[
            "lights:set_enabled(false)",
            "lights:stop(SwitchedOff)",
            "feed:demand(false)",
        ],
    },
    Case {
        row: "Running | a provider leaves Running -> Waiting(Provider) | stop(ProviderPaused)",
        pre: none,
        setup: both_running,
        event: |f| {
            f.off(FEED);
            assert!(row(&f.host.list(), LIGHTS).enabled, "switch untouched");
        },
        want: |s| waiting_on(s, ProviderState::Off, None),
        calls: &[
            "lights:stop(ProviderPaused)",
            "feed:set_enabled(false)",
            "feed:stop(SwitchedOff)",
        ],
    },
    Case {
        row: "Running | ReadinessChanged, now blocked -> Waiting(Own) | stop(Blocked)",
        pre: none,
        setup: both_running,
        event: |f| {
            f.lights.set_blocked("port_in_use", "port 8765 is in use");
            f.lights.ctx().unwrap().report(Report::ReadinessChanged);
            f.host.sync();
        },
        want: |s| waiting_own(s, "port_in_use"),
        calls: &["lights:stop(Blocked)", "feed:demand(false)"],
    },
    Case {
        row: "Running | start error -> Failed | stop(Failed)",
        pre: none,
        setup: |f| {
            f.on(FEED);
            f.lights.set_on_start(OnStart::Err("port bind failed"));
        },
        event: |f| f.on(LIGHTS),
        want: |s| {
            *s == PluginState::Failed {
                text: "port bind failed".into(),
            }
        },
        calls: &[
            "lights:set_enabled(true)",
            "lights:start",
            "lights:stop(Failed)",
        ],
    },
    Case {
        row: "Running | panic in start -> Failed | stop(Failed)",
        pre: none,
        setup: |f| {
            f.on(FEED);
            f.lights.set_on_start(OnStart::Panic);
        },
        event: |f| f.on(LIGHTS),
        want: |s| {
            *s == PluginState::Failed {
                text: PANIC_TEXT.into(),
            }
        },
        calls: &[
            "lights:set_enabled(true)",
            "lights:start",
            "lights:stop(Failed)",
        ],
    },
    Case {
        row: "Running | Report::Failed -> Failed | stop(Failed)",
        pre: none,
        setup: both_running,
        event: |f| {
            f.lights
                .ctx()
                .unwrap()
                .report(Report::Failed("worker died".into()));
            f.host.sync();
        },
        want: |s| {
            *s == PluginState::Failed {
                text: "worker died".into(),
            }
        },
        calls: &["lights:stop(Failed)", "feed:demand(false)"],
    },
    Case {
        row: "Failed | switch off -> Off | nothing",
        pre: none,
        setup: lights_failed_by_report,
        event: |f| f.off(LIGHTS),
        want: |s| *s == PluginState::Off,
        calls: &["lights:set_enabled(false)"],
    },
    Case {
        row: "Failed | Try again -> re-evaluated | start",
        pre: none,
        setup: lights_failed_at_start,
        event: |f| {
            f.host.retry(LIGHTS);
        },
        want: |s| *s == PluginState::Running,
        calls: &["lights:start", "feed:demand(true)"],
    },
    Case {
        row: "Failed | a provider change -> re-evaluated | start",
        pre: none,
        setup: lights_failed_by_report,
        event: |f| {
            f.off(FEED);
            f.on(FEED);
        },
        want: |s| *s == PluginState::Running,
        calls: &[
            "feed:set_enabled(false)",
            "feed:stop(SwitchedOff)",
            "feed:set_enabled(true)",
            "feed:start",
            "lights:start",
            "feed:demand(true)",
        ],
    },
    Case {
        row: "Failed | a readiness change -> re-evaluated | start",
        pre: none,
        setup: lights_failed_by_report,
        event: |f| {
            f.lights.set_blocked("port_in_use", "port 8765 is in use");
            f.host.refresh();
            assert!(waiting_own(&f.state(LIGHTS), "port_in_use"));
            f.lights.set_ready();
            f.host.refresh();
        },
        want: |s| *s == PluginState::Running,
        calls: &["lights:start", "feed:demand(true)"],
    },
    Case {
        row: "any | app exit -> gone | stop(AppExit) in reverse order",
        pre: none,
        setup: both_running,
        event: |f| f.host.shutdown(),
        want: |_| true,
        calls: &["lights:stop(AppExit)", "feed:stop(AppExit)"],
    },
    Case {
        row: "Unavailable | anything -> Unavailable | nothing; the switch is disabled",
        pre: |f| {
            f.feed
                .set_availability(Availability::Unavailable(Unavailable::StoreBuild));
            f.feed.set_switch(true);
            f.lights.set_switch(true);
        },
        setup: |_| {},
        event: |f| {
            for id in [FEED, LIGHTS] {
                for on in [true, false] {
                    let r = f.host.set_enabled(id, on, true);
                    assert!(matches!(r.outcome, SetOutcome::Refused(_)), "{id} {on}");
                }
            }
            assert_eq!(
                f.state(FEED),
                PluginState::Unavailable(Unavailable::StoreBuild)
            );
        },
        want: |s| matches!(s, PluginState::Unavailable(Unavailable::Provider(p)) if p.id.as_str() == FEED),
        calls: &[],
    },
];

#[test]
fn every_row_of_the_transition_table() {
    for case in CASES {
        let f = Fx::new(case.pre);
        (case.setup)(&f);
        f.log.take();
        (case.event)(&f);
        assert_eq!(f.log.take(), case.calls, "{}", case.row);
        assert!(
            (case.want)(&f.state(LIGHTS)),
            "{}: {:?}",
            case.row,
            f.state(LIGHTS)
        );
    }
}

#[test]
fn a_panicking_plugin_leaves_the_others_running() {
    let log = Log::default();
    let a = Scripted::plain("a", &[], false, &log);
    let bad = Scripted::plain("bad", &[], false, &log);
    let c = Scripted::plain("c", &["a"], false, &log);
    for p in [&a, &bad, &c] {
        p.set_switch(true);
    }
    bad.set_on_start(OnStart::Panic);
    let mut r = Registry::new();
    for p in [&a, &bad, &c] {
        r.register_builtin(p.clone());
    }
    let host = Host::new(r.seal().unwrap(), Bus::new());
    let list = host.list();
    assert_eq!(row(&list, "com.example.a").state, PluginState::Running);
    assert_eq!(row(&list, "com.example.c").state, PluginState::Running);
    assert_eq!(
        row(&list, "com.example.bad").state,
        PluginState::Failed {
            text: PANIC_TEXT.into()
        }
    );
    // A panic in readiness on a later pass fails only that plugin, once.
    bad.set_on_start(OnStart::Ok);
    host.retry("com.example.bad");
    assert_eq!(
        row(&host.list(), "com.example.bad").state,
        PluginState::Running
    );
    c.set_panic_in_readiness(true);
    host.refresh();
    host.refresh();
    let list = host.list();
    assert_eq!(row(&list, "com.example.a").state, PluginState::Running);
    assert_eq!(row(&list, "com.example.bad").state, PluginState::Running);
    assert_eq!(row(&list, "com.example.c").state.name(), "failed");
    let stops: Vec<String> = log
        .take()
        .into_iter()
        .filter(|l| l.starts_with("c:stop"))
        .collect();
    assert_eq!(stops, ["c:stop(Failed)"]);
}

#[test]
fn a_provider_reason_reaches_its_dependent_and_is_never_empty() {
    // Provider off.
    let f = Fx::new(none);
    f.on(LIGHTS);
    assert!(waiting_on(&f.state(LIGHTS), ProviderState::Off, None));
    // Provider waiting on its own reason.
    f.feed.set_blocked("pick_channel", "pick a channel");
    f.on(FEED);
    let PluginState::Waiting(WaitCause::Provider {
        reason: Some(r), ..
    }) = f.state(LIGHTS)
    else {
        panic!("{:?}", f.state(LIGHTS))
    };
    assert_eq!(r.text, "pick a channel");
    // Provider failed.
    f.feed.set_ready();
    f.feed
        .set_on_start(OnStart::Err("the game port did not answer"));
    f.host.refresh();
    let PluginState::Waiting(WaitCause::Provider {
        state: ProviderState::Failed,
        reason: Some(r),
        ..
    }) = f.state(LIGHTS)
    else {
        panic!("{:?}", f.state(LIGHTS))
    };
    assert_eq!(r.text, "the game port did not answer");
    // A provider's provider: the reason passes through two hops.
    let log = Log::default();
    let a = Scripted::plain("a", &[], false, &log);
    let b = Scripted::plain("b", &["a"], false, &log);
    let c = Scripted::plain("c", &["b"], false, &log);
    for p in [&a, &b, &c] {
        p.set_switch(true);
    }
    a.set_blocked("pick_channel", "pick a channel");
    let mut r = Registry::new();
    for p in [&a, &b, &c] {
        r.register_builtin(p.clone());
    }
    let host = Host::new(r.seal().unwrap(), Bus::new());
    let PluginState::Waiting(WaitCause::Provider {
        id,
        reason: Some(r),
        ..
    }) = row(&host.list(), "com.example.c").state.clone()
    else {
        panic!()
    };
    assert_eq!(id.as_str(), "com.example.b");
    assert_eq!(r.code, "pick_channel");
    // Provider unavailable: the dependent is unavailable with the provider named.
    let f = Fx::new(|f| {
        f.feed
            .set_availability(Availability::Unavailable(Unavailable::NotInThisBuild))
    });
    assert!(matches!(
        f.state(LIGHTS),
        PluginState::Unavailable(Unavailable::Provider(p)) if p.name == "feed"
    ));
}

#[test]
fn exit_stops_in_reverse_start_order_each_once() {
    let log = Log::default();
    let d = Scripted::plain("d", &["b", "c"], false, &log);
    let c = Scripted::plain("c", &["a"], false, &log);
    let b = Scripted::plain("b", &["a"], false, &log);
    let a = Scripted::plain("a", &[], false, &log);
    let off = Scripted::plain("off", &[], false, &log);
    for p in [&a, &b, &c, &d] {
        p.set_switch(true);
    }
    let mut r = Registry::new();
    for p in [&d, &c, &b, &a, &off] {
        r.register_builtin(p.clone());
    }
    let host = Host::new(r.seal().unwrap(), Bus::new());
    assert_eq!(log.take(), ["a:start", "c:start", "b:start", "d:start"]);
    host.shutdown();
    host.shutdown();
    assert_eq!(
        log.take(),
        [
            "d:stop(AppExit)",
            "b:stop(AppExit)",
            "c:stop(AppExit)",
            "a:stop(AppExit)"
        ]
    );
    drop(host);
    assert!(log.take().is_empty());
}

#[test]
fn switching_a_provider_off_asks_first_and_names_what_pauses() {
    let f = Fx::new(none);
    both_running(&f);
    f.log.take();
    let r = f.host.set_enabled(FEED, false, false);
    let SetOutcome::NeedsConfirm { pauses } = r.outcome else {
        panic!("{:?}", r.outcome)
    };
    assert_eq!(pauses.len(), 1);
    assert_eq!(pauses[0].id.as_str(), LIGHTS);
    assert_eq!(pauses[0].name, "lights");
    assert!(f.log.take().is_empty(), "nothing changed");
    assert_eq!(row(&r.list, FEED).state, PluginState::Running);
    // A waiting dependent with its switch on is paused too; one that is off is not asked about.
    f.lights.set_blocked("port_in_use", "port 8765 is in use");
    f.host.refresh();
    assert!(matches!(
        f.host.set_enabled(FEED, false, false).outcome,
        SetOutcome::NeedsConfirm { .. }
    ));
    f.off(LIGHTS);
    assert_eq!(
        f.host.set_enabled(FEED, false, false).outcome,
        SetOutcome::Done
    );
}

#[test]
fn needs_setup_changes_nothing_and_errors_are_refusals() {
    let f = Fx::new(none);
    f.feed
        .set_on_switch(OnSwitch::NeedsSetup("settings-live-telemetry"));
    let r = f.host.set_enabled(FEED, true, false);
    assert_eq!(
        r.outcome,
        SetOutcome::NeedsSetup(SetupTarget::new("settings-live-telemetry"))
    );
    assert_eq!(row(&r.list, FEED).state, PluginState::Off);
    f.feed
        .set_on_switch(OnSwitch::Err("could not save the setting"));
    assert_eq!(
        f.host.set_enabled(FEED, true, false).outcome,
        SetOutcome::Refused("could not save the setting".into())
    );
    assert!(matches!(
        f.host
            .set_enabled("com.example.nobody", true, false)
            .outcome,
        SetOutcome::Refused(_)
    ));
}

#[test]
fn session_only_plugins_start_off() {
    let log = Log::default();
    let text = Scripted::plain("server", &[], false, &log)
        .manifest()
        .replace(
            "kind = [\"provider\"]",
            "kind = [\"server\"]\nsession_only = true",
        );
    let server = Scripted::new(text, &log);
    server.set_switch(true);
    let mut r = Registry::new();
    r.register_builtin(server.clone());
    let host = Host::new(r.seal().unwrap(), Bus::new());
    assert_eq!(log.take(), ["server:set_enabled(false)"]);
    let row = &host.list().plugins[0];
    assert!(row.session_only && !row.enabled);
    assert_eq!(row.state, PluginState::Off);
}

#[test]
fn a_report_from_an_earlier_start_is_ignored() {
    let f = Fx::new(none);
    both_running(&f);
    let old = f.lights.ctx().unwrap();
    f.off(LIGHTS);
    f.on(LIGHTS);
    old.report(Report::Failed("late".into()));
    f.host.sync();
    assert_eq!(f.state(LIGHTS), PluginState::Running);
    assert!(
        old.dependency(FEED).is_err(),
        "a stale context reaches nothing"
    );
    let now = f.lights.ctx().unwrap();
    assert_eq!(now.dependency(FEED), Ok(PluginState::Running));
    assert!(now.dependency("com.example.other").is_err());
}

#[test]
fn activity_and_used_by_are_in_the_rows() {
    let f = Fx::new(none);
    f.lights.set_activity(Some("Lit"));
    both_running(&f);
    let list = f.host.list();
    assert_eq!(row(&list, LIGHTS).activity.as_deref(), Some("Lit"));
    assert_eq!(row(&list, FEED).used_by[0].id.as_str(), LIGHTS);
    assert_eq!(row(&list, LIGHTS).requires[0].name, "feed");
    assert_eq!(
        list.plugins
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        [FEED, LIGHTS],
        "start order"
    );
    f.lights.set_activity(Some("Dim"));
    f.lights.ctx().unwrap().report(Report::ActivityChanged);
    f.host.sync();
    assert_eq!(row(&f.host.list(), LIGHTS).activity.as_deref(), Some("Dim"));
    f.off(LIGHTS);
    assert_eq!(row(&f.host.list(), LIGHTS).activity, None);
}

/// What the app shows beside the rows changes without a row that reads different.
#[test]
fn a_list_that_reads_the_same_is_given_again_when_asked() {
    let f = Fx::new(none);
    f.on(FEED);
    let given = Arc::new(AtomicUsize::new(0));
    let n = given.clone();
    f.host.set_sink(Arc::new(move |_| {
        n.fetch_add(1, Ordering::SeqCst);
    }));
    let times = || {
        f.host.sync();
        given.load(Ordering::SeqCst)
    };
    f.host.refresh();
    f.feed.ctx().unwrap().report(Report::ActivityChanged);
    assert_eq!(times(), 0);
    f.feed.ctx().unwrap().report(Report::PageChanged);
    assert_eq!(times(), 1);
    f.host.refresh();
    assert_eq!(times(), 1, "once");
    f.host.republisher()();
    assert_eq!(times(), 2);
}

#[test]
fn a_sink_that_calls_back_in_does_not_deadlock() {
    let f = Fx::new(none);
    let host_list: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = host_list.clone();
    f.host.set_sink(Arc::new(move |list| {
        seen.lock()
            .unwrap()
            .push(list.plugins[0].state.name().to_string());
    }));
    f.on(FEED);
    assert_eq!(*host_list.lock().unwrap(), ["running"]);
}

#[test]
fn a_failed_seal_runs_nothing_and_shows_why() {
    let log = Log::default();
    let a = Scripted::plain("a", &["ghost"], false, &log);
    a.set_switch(true);
    let mut r = Registry::new();
    r.register_builtin(a);
    let host = Host::from_registry(r, Bus::new());
    let list = host.list();
    assert!(list.plugins.is_empty());
    assert!(list.error.unwrap().contains("com.example.ghost"));
    assert!(log.take().is_empty());
    assert!(matches!(
        host.set_enabled("com.example.a", true, false).outcome,
        SetOutcome::Refused(_)
    ));
}

// H7: holds and demand.

#[test]
fn a_waiting_holder_holds_nothing() {
    let f = Fx::new(none);
    f.on(FEED);
    f.lights.set_blocked("port_in_use", "port 8765 is in use");
    f.on(LIGHTS);
    assert!(row(&f.host.list(), FEED).held_by.is_empty());
    assert!(!f.log.take().iter().any(|l| l.contains("demand")));
    f.lights.set_ready();
    f.host.refresh();
    assert_eq!(row(&f.host.list(), FEED).held_by, [LIGHTS]);
    assert_eq!(f.log.take(), ["lights:start", "feed:demand(true)"]);
}

#[test]
fn two_holders_one_leaves() {
    let log = Log::default();
    let feed = Scripted::plain("feed", &[], false, &log);
    let a = Scripted::plain("a", &["feed"], true, &log);
    let b = Scripted::plain("b", &["feed"], true, &log);
    let plain = Scripted::plain("plain", &["feed"], false, &log);
    for p in [&feed, &a, &b, &plain] {
        p.set_switch(true);
    }
    let mut r = Registry::new();
    for p in [&feed, &a, &b, &plain] {
        r.register_builtin(p.clone());
    }
    let host = Host::new(r.seal().unwrap(), Bus::new());
    assert_eq!(
        row(&host.list(), FEED).held_by,
        ["com.example.a", "com.example.b"]
    );
    assert_eq!(
        log.take()
            .into_iter()
            .filter(|l| l.contains("demand"))
            .collect::<Vec<_>>(),
        ["feed:demand(true)"]
    );
    host.set_enabled("com.example.a", false, true);
    assert_eq!(row(&host.list(), FEED).held_by, ["com.example.b"]);
    assert!(
        !log.take().iter().any(|l| l.contains("demand")),
        "still held"
    );
    host.set_enabled("com.example.b", false, true);
    assert!(row(&host.list(), FEED).held_by.is_empty());
    assert_eq!(
        log.take()
            .into_iter()
            .filter(|l| l.contains("demand"))
            .collect::<Vec<_>>(),
        ["feed:demand(false)"]
    );
}

#[test]
fn a_hold_never_starts_an_off_provider_or_changes_a_switch() {
    let f = Fx::new(none);
    f.on(LIGHTS);
    f.host.set_hold(FEED, "host:bindings", true).unwrap();
    let list = f.host.list();
    assert_eq!(row(&list, FEED).state, PluginState::Off);
    assert!(!row(&list, FEED).enabled);
    assert_eq!(row(&list, FEED).held_by, ["host:bindings"]);
    assert_eq!(f.log.take(), ["lights:set_enabled(true)"]);
    // Switched on by the user, the provider starts and learns it is held.
    f.on(FEED);
    assert_eq!(
        f.log.take(),
        [
            "feed:set_enabled(true)",
            "feed:start",
            "lights:start",
            "feed:demand(true)"
        ]
    );
    f.host.set_hold(FEED, "host:bindings", false).unwrap();
    f.off(LIGHTS);
    assert_eq!(
        f.log.take(),
        [
            "lights:set_enabled(false)",
            "lights:stop(SwitchedOff)",
            "feed:demand(false)"
        ]
    );
    assert!(f.host.set_hold(FEED, "bindings", true).is_err());
    assert!(
        f.host
            .set_hold("com.example.nobody", "host:x", true)
            .is_err()
    );
}

#[test]
fn the_row_carries_the_setup_anchor_and_the_pause_note() {
    let f = Fx::new(|p| {
        p.feed
            .set_setup(Some("feed-settings"), Some("A line\nis removed."));
        p.lights.set_setup(Some("lights-settings"), None);
    });
    let list = f.host.list();
    assert_eq!(
        row(&list, FEED).setup,
        Some(SetupTarget::new("feed-settings"))
    );
    // Control characters are dropped from the note.
    assert_eq!(row(&list, FEED).note.as_deref(), Some("A lineis removed."));
    assert_eq!(
        row(&list, LIGHTS).setup,
        Some(SetupTarget::new("lights-settings"))
    );
    assert_eq!(row(&list, LIGHTS).note, None);
    // Read once: later changes do not reach the row.
    f.feed.set_setup(None, None);
    f.on(FEED);
    assert_eq!(
        row(&f.host.list(), FEED).setup,
        Some(SetupTarget::new("feed-settings"))
    );
}
