//! H15: the action service. Synthetic ids and action names only.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use starorg_signals::Bus;

use crate::testing::{Log, Scripted, manifest};
use crate::{
    ActionProvider, ActionService, AuditKind, Host, OriginKind, PluginOrigin, Press, PressError,
    PressOutcome, Registry,
};

const FEED: &str = "com.example.feed";
const BRIDGE: &str = "com.example.bridge";
const PLAIN: &str = "com.example.plain";
const LOADED: &str = "com.example.loaded";

#[derive(Debug, PartialEq)]
struct Answer(&'static str);

impl PressOutcome for Answer {
    fn audit_word(&self) -> String {
        if self.0 == "word_panics" {
            panic!("scripted audit word panic");
        }
        self.0.to_string()
    }
}

/// Records every press it gets: origin kind, window or plugin, action, flags.
#[derive(Default)]
struct Recorder {
    calls: AtomicUsize,
    seen: Mutex<Vec<String>>,
    panic: AtomicBool,
    /// Answer with an outcome whose audit word panics.
    word_panics: AtomicBool,
}

impl ActionProvider for Recorder {
    type Actions = Vec<&'static str>;
    type Outcome = Answer;

    fn list(&self, armed: bool) -> Vec<&'static str> {
        if armed { vec!["v_example"] } else { vec![] }
    }

    fn press(&self, press: &Press) -> Answer {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.panic.load(Ordering::SeqCst) {
            panic!("scripted provider panic");
        }
        let who = match press.origin().kind() {
            OriginKind::Ui => format!("ui:{}", press.origin().window().unwrap()),
            OriginKind::ApiClient => format!("api:{}", press.origin().plugin().unwrap()),
        };
        self.seen.lock().unwrap().push(format!(
            "{who} {} {:?} confirmed={} armed={}",
            press.action(),
            press.hold_ms(),
            press.confirmed(),
            press.armed()
        ));
        if self.word_panics.load(Ordering::SeqCst) {
            return Answer("word_panics");
        }
        Answer("ok")
    }
}

struct Fx {
    feed: Arc<Scripted>,
    bridge: Arc<Scripted>,
    host: Host,
    triggers: Arc<AtomicBool>,
    service: ActionService<Recorder>,
    provider: Arc<Recorder>,
}

fn fx() -> Fx {
    let log = Log::default();
    let feed = Scripted::new(
        manifest(
            FEED,
            "provider",
            &[],
            false,
            "[capabilities]\npublish = [\"control.*\"]\ntrusted = [\"game-port\"]\n",
        ),
        &log,
    );
    let bridge = Scripted::new(
        manifest(
            BRIDGE,
            "server",
            &[FEED],
            true,
            "[capabilities]\ntrusted = [\"press\", \"listen-loopback\"]\n",
        ),
        &log,
    );
    let plain = Scripted::new(manifest(PLAIN, "sink", &[FEED], false, ""), &log);
    let loaded = Scripted::new(manifest(LOADED, "sink", &[FEED], false, ""), &log);
    for p in [&feed, &bridge, &plain, &loaded] {
        p.set_switch(true);
    }
    let mut r = Registry::new();
    for p in [&feed, &bridge, &plain] {
        r.register_builtin(p.clone());
    }
    r.register(loaded.clone(), PluginOrigin::Loaded);
    let host = Host::with_clock(r.seal().unwrap(), Bus::new(), Arc::new(|| 1_798_000_000));
    let triggers = Arc::new(AtomicBool::new(true));
    let t = triggers.clone();
    let service: ActionService<Recorder> = host
        .action_service(FEED, Arc::new(move || t.load(Ordering::SeqCst)))
        .unwrap();
    let provider = Arc::new(Recorder::default());
    service.set_provider(Some(provider.clone()));
    Fx {
        feed,
        bridge,
        host,
        triggers,
        service,
        provider,
    }
}

fn presses(host: &Host) -> Vec<(String, String, u32)> {
    host.audit()
        .into_iter()
        .filter(|e| e.kind == AuditKind::Press)
        .map(|e| (e.plugin.to_string(), e.what, e.count))
        .collect()
}

#[test]
fn a_ui_press_reaches_the_provider_with_a_host_built_origin() {
    let f = fx();
    let r = f.service.press_ui("main", "v_example", Some(250), true);
    assert_eq!(r, Ok(Answer("ok")));
    assert_eq!(
        f.provider.seen.lock().unwrap().as_slice(),
        ["ui:main v_example Some(250) confirmed=true armed=true"]
    );
    assert_eq!(
        presses(&f.host),
        [(FEED.to_string(), "ui v_example ok".to_string(), 1)]
    );
}

#[test]
fn a_press_with_the_switch_off_is_refused_before_the_provider_is_called() {
    let f = fx();
    f.triggers.store(false, Ordering::SeqCst);
    assert_eq!(
        f.service.press_ui("main", "v_example", None, true),
        Err(PressError::TriggersOff)
    );
    let port = f.service.port(BRIDGE).unwrap();
    assert_eq!(
        port.press("v_example", None, true),
        Err(PressError::TriggersOff)
    );
    assert_eq!(f.provider.calls.load(Ordering::SeqCst), 0);
    // The switch is read per press: on again, the next press goes through.
    f.triggers.store(true, Ordering::SeqCst);
    assert_eq!(port.press("v_example", None, false), Ok(Answer("ok")));
    assert_eq!(f.provider.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        presses(&f.host),
        [
            (
                FEED.to_string(),
                "ui v_example refused_triggers_off".to_string(),
                1
            ),
            (
                BRIDGE.to_string(),
                "api v_example refused_triggers_off".to_string(),
                1
            ),
            (BRIDGE.to_string(), "api v_example ok".to_string(), 1),
        ]
    );
    // The list reads the switch too.
    assert_eq!(f.service.list(), Some(vec!["v_example"]));
    f.triggers.store(false, Ordering::SeqCst);
    assert_eq!(f.service.list(), Some(vec![]));
}

#[test]
fn every_press_is_one_audit_entry_and_equal_ones_merge() {
    let f = fx();
    let port = f.service.port(BRIDGE).unwrap();
    for _ in 0..3 {
        port.press("v_example", None, false).unwrap();
    }
    f.service
        .press_ui("display", "v_other", None, false)
        .unwrap();
    // A name that is not an action name is not copied into the list.
    port.press("../../etc\npasswd", None, false).unwrap();
    assert_eq!(
        presses(&f.host),
        [
            (BRIDGE.to_string(), "api v_example ok".to_string(), 3),
            (FEED.to_string(), "ui v_other ok".to_string(), 1),
            (
                BRIDGE.to_string(),
                "api <not an action name> ok".to_string(),
                1
            ),
        ]
    );
    assert_eq!(
        f.provider.seen.lock().unwrap()[0],
        format!("api:{BRIDGE} v_example None confirmed=false armed=true")
    );
}

#[test]
fn a_port_needs_press_in_trusted_and_a_built_in() {
    let f = fx();
    assert!(f.service.port(BRIDGE).is_ok());
    assert!(f.service.port(PLAIN).is_err());
    assert!(f.service.port(LOADED).is_err());
    assert!(f.service.port("com.example.nobody").is_err());
    let denied: Vec<(String, String)> = f
        .host
        .audit()
        .into_iter()
        .filter(|e| e.kind == AuditKind::Denied)
        .map(|e| (e.plugin.to_string(), e.what))
        .collect();
    assert_eq!(
        denied,
        [
            (PLAIN.to_string(), "trusted:press".to_string()),
            (LOADED.to_string(), "trusted:press".to_string()),
        ]
    );
    // A loaded plugin cannot be a provider either.
    let r: Result<ActionService<Recorder>, _> = f.host.action_service(LOADED, Arc::new(|| true));
    assert!(r.is_err());
}

#[test]
fn nothing_is_pressed_or_queued_while_the_provider_or_the_presser_is_not_running() {
    let f = fx();
    let port = f.service.port(BRIDGE).unwrap();
    // The presser switched off: refused at the port.
    f.host.set_enabled(BRIDGE, false, true);
    assert_eq!(
        port.press("v_example", None, false),
        Err(PressError::NotRunning)
    );
    f.host.set_enabled(BRIDGE, true, true);
    // The provider paused: refused, and nothing arrives when it is back.
    f.host.set_enabled(FEED, false, true);
    assert_eq!(
        f.service.press_ui("main", "v_example", None, false),
        Err(PressError::NoProvider)
    );
    assert_eq!(f.service.list(), None);
    f.host.set_enabled(FEED, true, true);
    assert!(f.feed.ctx().is_some() && f.bridge.ctx().is_some());
    assert_eq!(f.provider.calls.load(Ordering::SeqCst), 0);
    // No provider registered: refused.
    f.service.set_provider(None);
    assert_eq!(
        port.press("v_example", None, false),
        Err(PressError::NoProvider)
    );
    assert_eq!(f.provider.calls.load(Ordering::SeqCst), 0);
    let words: Vec<String> = presses(&f.host).into_iter().map(|p| p.1).collect();
    assert_eq!(
        words,
        [
            "api v_example refused_not_running",
            "ui v_example refused_no_provider",
            "api v_example refused_no_provider",
        ]
    );
}

#[test]
fn a_provider_panic_is_an_unknown_outcome_and_is_not_retried() {
    let f = fx();
    f.provider.panic.store(true, Ordering::SeqCst);
    assert_eq!(
        f.service.press_ui("main", "v_example", None, true),
        Err(PressError::Unknown)
    );
    assert_eq!(f.provider.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        presses(&f.host),
        [(FEED.to_string(), "ui v_example unknown".to_string(), 1)]
    );
}

/// Review finding: `audit_word` ran outside catch_unwind, so a provider whose outcome panicked
/// there left a press with no audit entry.
#[test]
fn a_press_is_audited_even_when_the_outcome_word_panics() {
    let f = fx();
    f.provider.word_panics.store(true, Ordering::SeqCst);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.service.press_ui("main", "v_example", None, false)
    }));
    assert!(r.is_ok(), "the press itself returns");
    assert_eq!(
        presses(&f.host),
        [(FEED.to_string(), "ui v_example other".to_string(), 1)]
    );
}
