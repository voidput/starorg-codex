//! The runner with scripted guests and a clock the test moves. No thread but where the test
//! says so. Every value is made up.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use starorg_core::source::plugin_index::{
    AtBuild, BuildBlock, Index, IndexEntry, IndexId, IndexState, IndexVersion, ReasonCode,
    StateError, VersionRange,
};
use starorg_plugin_api::wasm::{
    Action, Event, EventKind, HttpFailClass, LinkValue, LogItem, LogLevel, Mode, Opaque,
    StatusState, StopReason, StoreFailClass, WasmError, parse_answer,
};
use starorg_plugin_api::{Manifest, PluginId, Readiness};

use super::gate::{self, Need};
use super::*;
use crate::host::lock;
use crate::installed::{Installed, InstalledError};
use crate::package::KeyId;

const RANDOM: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn granted(list: &[&str]) -> Granted {
    Granted::parse(list).unwrap()
}

fn actions(json: &str) -> Answered {
    parse_answer(json.as_bytes())
}

struct TestClock(Mutex<Instant>);

impl TestClock {
    fn new() -> Arc<TestClock> {
        Arc::new(TestClock(Mutex::new(Instant::now())))
    }
    fn pass(&self, d: Duration) {
        *lock(&self.0) += d;
    }
}

impl Clock for TestClock {
    fn now(&self) -> Instant {
        *lock(&self.0)
    }
    fn wall_ms(&self) -> u64 {
        1_767_225_600_000
    }
}

#[derive(Default)]
struct Flag(AtomicBool);

impl Interrupt for Flag {
    fn raise(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

const NOT_ASKED: Failure = Failure::Load("a made-up reason");

/// What a guest saw, by event type; a start with its grants.
type Seen = Arc<Mutex<Vec<String>>>;

type Handler = Box<dyn FnMut(&Event) -> Result<Answered, Fault> + Send>;

struct Script {
    seen: Seen,
    flag: Arc<Flag>,
    /// The grants its package asks for; `None`: all.
    asks: Option<Granted>,
    on: Handler,
    alive: bool,
}

impl Script {
    fn call(&mut self, event: &Event) -> Result<Answered, Fault> {
        event.head_json().map_err(|_| Fault::BadEvent)?;
        if self.flag.0.load(Ordering::SeqCst) {
            self.alive = false;
            return Err(Fault::Interrupted);
        }
        lock(&self.seen).push(match &event.kind {
            EventKind::Start { grants, .. } => {
                let grants: Vec<_> = grants.iter().map(|g| g.0.as_str()).collect();
                format!("start {}", grants.join(" "))
            }
            EventKind::Stop { reason } => format!("stop {reason:?}"),
            EventKind::Timer { slot } => format!("timer {slot}"),
            kind => kind.type_name().to_string(),
        });
        let answer = (self.on)(event);
        if self.flag.0.load(Ordering::SeqCst) {
            self.alive = false;
            return Err(Fault::Interrupted);
        }
        answer
    }
}

impl Guest for Script {
    fn arm(&mut self, granted: &Granted) -> Result<Arc<dyn Interrupt>, Failure> {
        if self.asks.as_ref().is_some_and(|a| a != granted) {
            return Err(NOT_ASKED);
        }
        self.flag = Arc::default();
        Ok(self.flag.clone())
    }
    fn start(&mut self, event: &Event) -> Result<Answered, Fault> {
        self.alive = true;
        self.call(event)
    }
    fn send(&mut self, event: &Event) -> Result<Answered, Fault> {
        if !self.alive {
            return Err(Fault::BadEvent);
        }
        self.call(event)
    }
    fn end(&mut self) {
        self.alive = false;
    }
}

/// Serves the kinds it is told and hands its sink to the test.
struct Probe {
    grants: &'static [&'static str],
    sink: Arc<Mutex<Option<EventSink>>>,
    log: Arc<Mutex<Vec<String>>>,
    outcome: Outcome,
    panics: bool,
}

impl Service for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }
    fn grants(&self) -> &'static [&'static str] {
        self.grants
    }
    fn on_start(&mut self, cx: &mut Cx<'_>) {
        *lock(&self.sink) = Some(cx.events.clone());
        lock(&self.log).push("start".into());
    }
    fn on_action(&mut self, action: &Action, _: &mut Cx<'_>) -> Outcome {
        assert!(!self.panics, "a made-up host error");
        lock(&self.log).push(action.type_name().into());
        self.outcome
    }
    fn on_stop(&mut self, cause: StopCause) {
        lock(&self.log).push(format!("{cause:?}"));
    }
}

const ALL_KINDS: &[&str] = &[
    "links",
    "shared",
    "user_origin",
    "sign_in",
    "secrets",
    "team",
    "net",
    "log",
    "storage",
    "values",
];

struct Setup {
    runner: Runner,
    control: Control,
    seen: Seen,
    sink: Arc<Mutex<Option<EventSink>>>,
    log: Arc<Mutex<Vec<String>>>,
    denied: Arc<Mutex<Vec<String>>>,
    status: Arc<StatusBoard>,
}

struct Options {
    rank: usize,
    grants: Vec<&'static str>,
    outcome: Outcome,
    panics: bool,
    asks: Option<Granted>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            rank: 0,
            grants: Vec::new(),
            outcome: Outcome::Taken,
            panics: false,
            asks: None,
        }
    }
}

fn setup(
    clock: &Arc<TestClock>,
    totals: &Arc<Totals>,
    options: Options,
    on: impl FnMut(&Event) -> Result<Answered, Fault> + Send + 'static,
) -> Setup {
    let seen: Seen = Arc::default();
    let sink = Arc::new(Mutex::new(None));
    let log = Arc::new(Mutex::new(Vec::new()));
    let denied = Arc::new(Mutex::new(Vec::new()));
    let status = StatusBoard::new(|| {});
    let audit = denied.clone();
    let (runner, control) = Runner::new(RunnerParts {
        rank: options.rank,
        totals: totals.clone(),
        granted: granted(&options.grants),
        guest: Box::new(Script {
            seen: seen.clone(),
            flag: Arc::default(),
            asks: options.asks,
            on: Box::new(on),
            alive: false,
        }),
        services: vec![Box::new(Probe {
            grants: ALL_KINDS,
            sink: sink.clone(),
            log: log.clone(),
            outcome: options.outcome,
            panics: options.panics,
        })],
        status: status.clone(),
        clock: clock.clone(),
        random: Box::new(|| Some(RANDOM.into())),
        app_version: "2.3.0".into(),
        on_denied: Arc::new(move |scope, what| lock(&audit).push(format!("{scope}:{what}"))),
        options: Default::default(),
    })
    .unwrap();
    Setup {
        runner,
        control,
        seen,
        sink,
        log,
        denied,
        status,
    }
}

impl Setup {
    /// Steps until there is nothing to do now.
    fn settle(&mut self) -> Step {
        for _ in 0..10_000 {
            match self.runner.step() {
                Step::Busy => {}
                other => return other,
            }
        }
        panic!("never settles");
    }
    fn sink(&self) -> EventSink {
        lock(&self.sink).clone().expect("started with a grant")
    }
    fn seen(&self) -> Vec<String> {
        lock(&self.seen).clone()
    }
}

fn quiet(_: &Event) -> Result<Answered, Fault> {
    Ok(Ok(vec![]))
}

fn text(len: usize) -> EventKind {
    EventKind::WsText {
        body: Opaque("x".repeat(len)),
    }
}

fn frame(body: &str) -> EventKind {
    EventKind::Frame {
        body: Opaque(body.into()),
    }
}

// --- Grants ----------------------------------------------------------------------------------

#[test]
fn grant_strings() {
    let g = granted(&[
        "storage:65536",
        "log:redacted",
        "net:hooks.example.com/in/abc/",
        "net:api.example.org",
        "shared:frame",
        "user_origin:ws",
        "sign_in",
        "secrets:token",
        "team",
        "data:10737418240",
        "values:32",
        "content:looks+panels+mfds",
        "memory:67108864",
        "links",
        "opens",
    ]);
    assert_eq!(g.log(), Some(LogGrant::Redacted));
    assert!(LogGrant::Events < LogGrant::Redacted && LogGrant::Redacted < LogGrant::Raw);
    assert_eq!(g.storage(), Some(65536));
    let net: Vec<_> = g.net().map(|n| (n.host, n.prefix)).collect();
    assert_eq!(
        net,
        [
            ("api.example.org", None),
            ("hooks.example.com", Some("/in/abc/"))
        ]
    );
    assert!(g.has_way_out() && !granted(&["log:raw", "storage:1"]).has_way_out());
    let own = ["data:1", "values:1", "content:looks+mfds", "memory:1"];
    assert!(!granted(&own).has_way_out());
    assert_eq!(granted(&[]), Granted::default());
    // What `start` carries reads back as the same grants.
    assert_eq!(Granted::parse(&g.to_strings()), Ok(g.clone()));
    assert!(!format!("{g:?}").contains("example"));

    let longest = format!(
        "net:{}/{}/",
        vec!["a".repeat(61); 4].join("."),
        "p".repeat(126)
    );
    assert!(longest.len() <= 400);
    granted(&[&longest]);
}

/// A name nobody built, or nobody knows, is refused whole; the good grants beside it start
/// nothing.
#[test]
fn unknown_and_later_grants_are_refused() {
    use GrantError as E;
    for (text, want) in [
        ("database:52428800", E::Unknown),
        ("files:1", E::Unknown),
        ("", E::Unknown),
        ("Log:events", E::Unknown),
        (" log:events", E::Unknown),
        ("net_ws:live.example.org", E::NotYet("net_ws")),
        ("signals:ship.*", E::NotYet("signals")),
        ("publish:gauge", E::NotYet("publish")),
        ("publish", E::NotYet("publish")),
        ("hid:1", E::NotYet("hid")),
        ("screen", E::NotYet("screen")),
        ("frames:raw", E::NotYet("frames")),
        ("trusted:press", E::NotYet("trusted")),
        ("actions", E::NotYet("actions")),
        ("log", E::BadValue("log")),
        ("log:", E::BadValue("log")),
        ("log:all", E::BadValue("log")),
        ("log:events:raw", E::BadValue("log")),
        ("team:yes", E::BadValue("team")),
        ("sign_in:", E::BadValue("sign_in")),
        ("shared:raw", E::BadValue("shared")),
        ("user_origin:http", E::BadValue("user_origin")),
        ("secrets:other", E::BadValue("secrets")),
        ("data", E::BadValue("data")),
        ("data:0", E::BadValue("data")),
        ("data:50MiB", E::BadValue("data")),
        ("data:10737418241", E::BadValue("data")),
        ("values:0", E::BadValue("values")),
        ("values:33", E::BadValue("values")),
        ("content:", E::BadValue("content")),
        ("content:sounds", E::BadValue("content")),
        ("content:looks+", E::BadValue("content")),
        ("content:looks+looks", E::BadValue("content")),
        ("content:mfds+looks", E::BadValue("content")),
        ("memory:0", E::BadValue("memory")),
        ("memory:67108865", E::BadValue("memory")),
        ("storage:0", E::BadValue("storage")),
        ("storage:064", E::BadValue("storage")),
        ("storage:+64", E::BadValue("storage")),
        ("storage:64KiB", E::BadValue("storage")),
        ("storage:16777217", E::BadValue("storage")),
        ("storage:99999999999999999999999", E::BadValue("storage")),
        ("net:", E::BadValue("net")),
        ("net:127.0.0.1", E::BadValue("net")),
        ("net:localhost", E::BadValue("net")),
        ("net:*.example.org", E::BadValue("net")),
        ("net:example.org:8080", E::BadValue("net")),
        ("net:https://example.org", E::BadValue("net")),
        ("net:example.org/", E::BadValue("net")),
        ("net:example.org//", E::BadValue("net")),
        ("net:example.org/in", E::BadValue("net")),
        ("net:example.org/a//b/", E::BadValue("net")),
        ("net:example.org/a/../b/", E::BadValue("net")),
        ("net:example.org/a..b/", E::BadValue("net")),
        ("net:example.org/./", E::BadValue("net")),
        ("net:example.org/%2e/", E::BadValue("net")),
        ("net:example.org/a?b/", E::BadValue("net")),
        ("net:example.org/a#b/", E::BadValue("net")),
        ("net:example.org/a\\b/", E::BadValue("net")),
        ("net:example.org/a\"b/", E::BadValue("net")),
        ("net:example.org/a b/", E::BadValue("net")),
    ] {
        assert_eq!(Granted::parse(&["team", text]), Err(want), "{text:?}");
    }
    let long = format!("net:example.org/{}/", "p".repeat(127));
    assert_eq!(Granted::parse(&[long]), Err(E::BadValue("net")));
    assert_eq!(Granted::parse(&["x".repeat(401)]), Err(E::TooLong));
    assert_eq!(Granted::parse(&["team"; 65]), Err(E::TooMany));
    assert_eq!(Granted::parse(&["team", "team"]), Err(E::Twice("team")));
    assert_eq!(
        Granted::parse(&["log:events", "log:raw"]),
        Err(E::Twice("log"))
    );
    assert_eq!(
        Granted::parse(&["net:a.example.org", "net:a.example.org"]),
        Err(E::Twice("net"))
    );
}

#[test]
fn a_grant_the_package_does_not_ask_for() {
    let m = Manifest::parse(
        "[plugin]\nid = \"com.example.a\"\nname = \"A\"\ndescription = \"A.\"\n\
         version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n\
         net = [\"api.example.org\", \"hooks.example.com/in/abc/\"]\nlog = \"redacted\"\n\
         storage = \"64KiB\"\nshared = [\"frame\"]\n\
         user_origin = [\"ws\"]\nsecrets = [\"token\"]\nteam = true\n",
    )
    .unwrap();
    for ok in [
        "net:api.example.org",
        "net:hooks.example.com/in/abc/",
        "log:events",
        "log:redacted",
        "storage:65536",
        "storage:1",
        "shared:frame",
        "user_origin:ws",
        "secrets:token",
        "team",
    ] {
        assert_eq!(granted(&[ok]).asked_by(&m), Ok(()), "{ok}");
    }
    for (more, name) in [
        ("net:other.example.org", "net"),
        ("net:api.example.org/a/", "net"),
        ("net:hooks.example.com", "net"),
        ("net:hooks.example.com/in/", "net"),
        ("storage:65537", "storage"),
        ("shared:help", "shared"),
        ("user_origin:auth", "user_origin"),
        ("secrets:door", "secrets"),
        ("sign_in", "sign_in"),
        ("log:raw", "log"),
        ("data:1", "data"),
        ("values:1", "values"),
        ("content:looks", "content"),
        ("memory:1", "memory"),
    ] {
        assert_eq!(
            granted(&["team", more]).asked_by(&m),
            Err(GrantError::NotAsked(name)),
            "{more}"
        );
    }
}

/// A known grant without a service is refused before anything starts, at the start and later.
#[test]
fn a_grant_nobody_serves_starts_nothing() {
    let parts = |list: &[&str]| RunnerParts {
        rank: 0,
        totals: Totals::new(),
        granted: granted(list),
        guest: Box::new(Script {
            seen: Arc::default(),
            flag: Arc::default(),
            asks: None,
            on: Box::new(|_| panic!("never called")),
            alive: false,
        }),
        services: vec![],
        status: StatusBoard::new(|| {}),
        clock: TestClock::new(),
        random: Box::new(|| Some(RANDOM.into())),
        app_version: "2.3.0".into(),
        on_denied: Arc::new(|_, _| {}),
        options: Default::default(),
    };
    assert_eq!(
        Runner::new(parts(&["log:events"])).unwrap_err(),
        GrantError::NoService("log")
    );
    for (text, name) in [("data:52428800", "data"), ("values:4", "values")] {
        let e = Runner::new(parts(&[text])).unwrap_err();
        assert_eq!(e, GrantError::NoService(name));
    }
    // These two gate nothing, so nobody has to serve them.
    assert!(Runner::new(parts(&["content:looks", "memory:67108864"])).is_ok());
    let (_runner, control) = Runner::new(parts(&[])).unwrap();
    assert_eq!(
        control.regrant(granted(&["net:api.example.org"])),
        Err(GrantError::NoService("net"))
    );
    assert!(!control.inbox.has_command());
}

// --- The gate --------------------------------------------------------------------------------

/// One of each action, and the grants that let it through, each by itself.
fn every_action() -> Vec<(&'static str, &'static [&'static str])> {
    vec![
        (r#"{"t":"ws_open"}"#, &["user_origin:ws"]),
        (r#"{"t":"ws_send","text":"x"}"#, &["user_origin:ws"]),
        (r#"{"t":"ws_close"}"#, &["user_origin:ws"]),
        (
            r#"{"t":"http_post","id":1,"route":"refresh"}"#,
            // At a host the package names it is the sign-in's own.
            &["user_origin:auth", "sign_in"],
        ),
        (
            r#"{"t":"sign_in_open","challenge":"E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"}"#,
            &["sign_in"],
        ),
        (
            r#"{"t":"secret_set","name":"token","value":"YQ.Yg.Yw"}"#,
            &["secrets:token"],
        ),
        (
            r#"{"t":"secret_delete","name":"token"}"#,
            &["secrets:token"],
        ),
        (r#"{"t":"timer_set","slot":0,"after_ms":50}"#, &[]),
        (r#"{"t":"timer_clear","slot":0}"#, &[]),
        (r#"{"t":"status","state":"waiting"}"#, &[]),
        (
            r#"{"t":"team","link":"off","count":0,"members":[],"fleet":[],"squads":[],"pulses":{"downs":0,"deads":0,"helps":0}}"#,
            &["team"],
        ),
        (r#"{"t":"help_ready","ready":true}"#, &["shared:help"]),
        (
            r#"{"t":"net_request","id":1,"host":"api.example.org","method":"GET","path":"/"}"#,
            &["net:api.example.org"],
        ),
        (
            r#"{"t":"store_set","key":"a","value":"b"}"#,
            &["storage:1024"],
        ),
        (r#"{"t":"store_delete","key":"a"}"#, &["storage:1024"]),
        (r#"{"t":"store_get","id":1,"key":"a"}"#, &["storage:1024"]),
        (r#"{"t":"store_list","id":1}"#, &["storage:1024"]),
        (
            r#"{"t":"value_set","values":[{"name":"a","v":1}]}"#,
            &["values:1"],
        ),
    ]
}

#[test]
fn action_without_its_grant_is_dropped_and_counted() {
    const EVERY: [&str; 12] = [
        "shared:frame",
        "shared:signals",
        "shared:session",
        "shared:help",
        "user_origin:ws",
        "user_origin:auth",
        "sign_in",
        "secrets:token",
        "team",
        "net:api.example.org",
        "storage:1024",
        "values:1",
    ];
    let clock = TestClock::new();
    for (json, needs) in every_action() {
        let name = Action::parse(json.as_bytes()).unwrap().type_name();
        let run = |grants: Vec<&'static str>| {
            let mut s = setup(
                &clock,
                &Totals::new(),
                Options {
                    grants,
                    ..Options::default()
                },
                move |_| Ok(actions(&format!("[{json}]"))),
            );
            s.settle();
            let reached = lock(&s.log).iter().any(|l| l == name);
            (reached, lock(&s.denied).clone(), s.control.counts())
        };
        // Every other grant is on: only its own counts.
        let others = EVERY.into_iter().filter(|g| !needs.contains(g)).collect();
        let (reached, denied, counts) = run(others);
        if needs.is_empty() {
            assert!(denied.is_empty(), "{name}: {denied:?}");
            continue;
        }
        assert!(!reached, "{name}");
        assert_eq!(denied, [format!("action:{name}")]);
        assert_eq!(counts.denied[&("action", name)], 1);
        for grant in needs {
            let (reached, denied, _) = run(vec![grant]);
            assert!(reached && denied.is_empty(), "{name} with {grant}");
        }
    }
}

#[test]
fn a_service_refusal_and_an_action_nobody_takes_are_counted() {
    let clock = TestClock::new();
    for (outcome, want) in [
        (Outcome::Denied("rate_limited"), "probe:rate_limited"),
        (Outcome::NotMine, "action:ws_close"),
    ] {
        let mut s = setup(
            &clock,
            &Totals::new(),
            Options {
                grants: vec!["user_origin:ws"],
                outcome,
                ..Options::default()
            },
            |_| Ok(actions(r#"[{"t":"ws_close"}]"#)),
        );
        s.settle();
        assert_eq!(*lock(&s.denied), [want]);
    }
}

#[test]
fn event_without_its_grant_is_never_sent() {
    let http = || EventKind::Http {
        id: 1,
        status: 200,
        body: Opaque(String::new()),
    };
    let lines = |level| EventKind::LogLines {
        level,
        seq: 1,
        lines: 1,
        dropped: 0,
        cut: 0,
        held_back: 0,
        body: Opaque("x".into()),
    };
    let rows: Vec<(EventKind, &[&'static str])> = vec![
        (
            EventKind::LogEvents {
                seq: 1,
                dropped: 0,
                items: vec![LogItem {
                    kind: "zone".into(),
                    t_ms: None,
                    data: None,
                }],
            },
            &["log:events", "log:redacted", "log:raw"],
        ),
        // `game_event_needs_log`.
        (
            EventKind::Game { running: true },
            &["log:events", "log:redacted", "log:raw"],
        ),
        (lines(LogLevel::Redacted), &["log:redacted", "log:raw"]),
        // `log:redacted` is among the others here.
        (lines(LogLevel::Raw), &["log:raw"]),
        (
            EventKind::StoreValue {
                id: 1,
                key: Opaque("a".into()),
                value: None,
            },
            &["storage:1024"],
        ),
        (
            EventKind::StoreKeys {
                id: 1,
                keys: Vec::new(),
            },
            &["storage:1024"],
        ),
        (
            EventKind::StoreFailed {
                id: None,
                class: StoreFailClass::Io,
            },
            &["storage:1024"],
        ),
        (
            EventKind::Link {
                name: "show".into(),
                values: Default::default(),
            },
            &["links"],
        ),
        (frame("{}"), &["shared:frame"]),
        (EventKind::Signals { data: None }, &["shared:signals"]),
        (EventKind::Session { data: None }, &["shared:session"]),
        (
            EventKind::Help {
                on: false,
                place: None,
                system: None,
                left_s: 0,
            },
            &["shared:help"],
        ),
        (EventKind::WsOpen {}, &["user_origin:ws"]),
        (text(1), &["user_origin:ws"]),
        (
            EventKind::WsClosed {
                code: None,
                reason: Opaque(String::new()),
            },
            &["user_origin:ws"],
        ),
        (http(), &["user_origin:auth", "net:api.example.org"]),
        (
            EventKind::HttpFailed {
                id: 1,
                class: HttpFailClass::Timeout,
            },
            &["user_origin:auth", "net:api.example.org"],
        ),
        (
            EventKind::SignIn {
                random: Opaque(RANDOM.into()),
            },
            &["sign_in"],
        ),
    ];
    const EVERY: [&str; 11] = [
        "links",
        "shared:frame",
        "shared:signals",
        "shared:session",
        "shared:help",
        "user_origin:ws",
        "user_origin:auth",
        "sign_in",
        "net:api.example.org",
        "log:redacted",
        "storage:1024",
    ];
    let clock = TestClock::new();
    for (kind, needs) in rows {
        let name = kind.type_name();
        let run = |grants: Vec<&'static str>| {
            let mut s = setup(
                &clock,
                &Totals::new(),
                Options {
                    grants,
                    ..Options::default()
                },
                quiet,
            );
            s.settle();
            let pushed = s.sink().push(kind.clone());
            s.settle();
            (
                pushed,
                s.seen().iter().any(|e| e == name),
                s.control.counts(),
            )
        };
        let (pushed, seen, counts) =
            run(EVERY.into_iter().filter(|g| !needs.contains(g)).collect());
        assert_eq!((pushed, seen), (Pushed::Denied, false), "{name}");
        assert_eq!(counts.denied[&("event", name)], 1);
        for grant in needs {
            let (pushed, seen, _) = run(vec![grant]);
            assert_eq!(
                (pushed, seen),
                (Pushed::Queued, true),
                "{name} with {grant}"
            );
        }
    }
    // The runner's own events come from nobody else, whatever is granted.
    let mut s = setup(
        &clock,
        &Totals::new(),
        Options {
            grants: EVERY.to_vec(),
            ..Options::default()
        },
        quiet,
    );
    s.settle();
    for kind in [
        EventKind::Timer { slot: 0 },
        EventKind::Stop {
            reason: StopReason::Blocked,
        },
    ] {
        assert_eq!(gate::event(&kind), Need::RunnerOnly);
        assert_eq!(s.sink().push(kind), Pushed::Denied);
    }
    s.settle();
    assert_eq!(s.seen().len(), 1);
}

// --- The queue -------------------------------------------------------------------------------

fn with_socket() -> Options {
    Options {
        grants: vec!["user_origin:ws", "shared:frame"],
        ..Options::default()
    }
}

#[test]
fn a_full_queue_drops_and_counts() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), quiet);
    s.settle();
    let sink = s.sink();
    for _ in 0..QUEUE {
        assert_eq!(sink.push(text(1)), Pushed::Queued);
    }
    assert_eq!(sink.push(text(1)), Pushed::Full);
    assert_eq!(s.control.counts().dropped_events, 1);
    s.settle();
    assert_eq!(s.control.counts().events, 1 + QUEUE as u64);
    // By size as well, and the room comes back.
    for _ in 0..2 {
        assert_eq!(sink.push(text(4 << 20)), Pushed::Queued);
        assert_eq!(sink.push(text(4 << 20)), Pushed::Queued);
        assert_eq!(sink.push(text(1)), Pushed::Full);
        s.settle();
    }
    assert_eq!(s.control.counts().dropped_events, 3);
}

/// What stands in an event's head counts like a body.
/// A place that is kept is nobody else's, and is free again when it is used, dropped, or its
/// instance is over.
#[test]
fn a_place_is_kept_for_an_answer() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), quiet);
    s.settle();
    let sink = s.sink();
    let room = sink.reserve(4 << 20).unwrap();
    assert_eq!(sink.push(text(4 << 20)), Pushed::Queued);
    assert_eq!(sink.push(text(1)), Pushed::Full);
    assert!(sink.reserve(1).is_none());
    assert_eq!(room.push(text(4 << 20)), Pushed::Queued);
    assert_eq!(sink.push(text(1)), Pushed::Full);
    s.settle();

    // By number, and a smaller answer than was thought gives the rest back.
    assert_eq!(sink.push(frame("{}")), Pushed::Queued);
    let rooms: Vec<_> = (1..QUEUE).map(|_| sink.reserve(9).unwrap()).collect();
    assert!(sink.reserve(0).is_none());
    assert_eq!(sink.push(text(1)), Pushed::Full);
    assert_eq!(sink.push(frame("{}")), Pushed::Replaced);
    let mut rooms = rooms.into_iter();
    assert_eq!(rooms.next().unwrap().push(text(1)), Pushed::Queued);
    // Not granted: nothing is sent and the place is free.
    let denied = EventKind::StoreKeys {
        id: 1,
        keys: vec![],
    };
    assert_eq!(rooms.next().unwrap().push(denied), Pushed::Denied);
    assert_eq!(sink.push(text(1)), Pushed::Queued);
    drop(rooms);
    let all = sink.reserve(MAX_QUEUED_BYTES - 4).unwrap();
    assert!(sink.reserve(1).is_none());

    // The next instance starts with all of it, whatever an old place does.
    s.control.regrant(granted(&with_socket().grants)).unwrap();
    s.settle();
    let new = s.sink();
    assert!(sink.reserve(0).is_none());
    let room = new.reserve(MAX_QUEUED_BYTES).unwrap();
    assert_eq!(all.push(text(1)), Pushed::Over);
    assert!(new.reserve(1).is_none());
    drop(room);
    drop(new.reserve(MAX_QUEUED_BYTES).unwrap());
}

#[test]
fn a_queue_of_big_heads_is_full_by_size() {
    let mib = "x".repeat(1 << 20);
    let value = EventKind::StoreValue {
        id: 1,
        key: Opaque("k".into()),
        value: Some(Opaque(mib.clone())),
    };
    let keys = EventKind::StoreKeys {
        id: 1,
        keys: (0..1 << 14).map(|n| Opaque(format!("{n:064}"))).collect(),
    };
    let items = EventKind::LogEvents {
        seq: 1,
        dropped: 0,
        items: vec![LogItem {
            kind: "zone".into(),
            t_ms: None,
            data: Some(Opaque(serde_json::json!({ "list": [mib] }))),
        }],
    };
    let signals = EventKind::Signals {
        data: Some(Opaque(serde_json::json!({ "a": mib }))),
    };
    let link = EventKind::Link {
        name: "add".into(),
        values: [("note".into(), Opaque(LinkValue::Text("x".repeat(1 << 20))))].into(),
    };
    for big in [value, keys, items, signals, link] {
        let clock = TestClock::new();
        let options = Options {
            grants: vec!["storage:1048576", "log:events", "shared:signals", "links"],
            ..Options::default()
        };
        let mut s = setup(&clock, &Totals::new(), options, quiet);
        s.settle();
        let sink = s.sink();
        // The room comes back, whole.
        for _ in 0..2 {
            let took = (0..QUEUE)
                .filter(|_| sink.push(big.clone()) == Pushed::Queued)
                .count();
            assert!((5..=8).contains(&took), "{took} of {}", big.type_name());
            assert_eq!(sink.push(big.clone()), Pushed::Full);
            s.settle();
        }
    }
}

#[test]
fn the_newest_frame_replaces_a_waiting_one() {
    let clock = TestClock::new();
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let got = bodies.clone();
    let mut s = setup(&clock, &Totals::new(), with_socket(), move |e| {
        lock(&got).push(e.body().len());
        Ok(Ok(vec![]))
    });
    s.settle();
    let sink = s.sink();
    assert_eq!(sink.push(frame("{}")), Pushed::Queued);
    assert_eq!(sink.push(text(1)), Pushed::Queued);
    for _ in 0..1000 {
        assert_eq!(sink.push(frame("{\"a\":1}")), Pushed::Replaced);
    }
    s.settle();
    // In the place of the first, before the text.
    assert_eq!(*lock(&bodies), [0, 7, 1]);
    assert_eq!(s.control.counts().dropped_events, 0);
}

#[test]
fn a_bad_event_and_no_room_drop_one_event() {
    let clock = TestClock::new();
    let mut n = 0;
    let mut s = setup(&clock, &Totals::new(), with_socket(), move |_| {
        n += 1;
        if n == 2 {
            Err(Fault::NoRoom)
        } else {
            Ok(Err(WasmError::TooManyActions))
        }
    });
    s.settle();
    s.sink().push(text(1));
    s.sink().push(EventKind::WsClosed {
        code: Some(1),
        reason: Opaque(String::new()),
    });
    s.sink().push(text(1));
    assert!(matches!(s.settle(), Step::Idle(None)));
    let c = s.control.counts();
    assert_eq!((c.no_room, c.bad_events, c.events), (1, 1, 2));
    assert_eq!((c.dropped_answers, c.starts), (2, 1));
}

// --- Life ------------------------------------------------------------------------------------

#[test]
fn a_start_carries_the_grants_and_no_relay_profile() {
    let clock = TestClock::new();
    let started = Arc::new(Mutex::new(None));
    let got = started.clone();
    let mut s = setup(
        &clock,
        &Totals::new(),
        Options {
            grants: vec!["net:api.example.org", "log:events"],
            ..Options::default()
        },
        move |e| {
            *lock(&got) = Some(e.head_json().unwrap());
            Ok(Ok(vec![]))
        },
    );
    s.settle();
    let head: serde_json::Value = serde_json::from_str(lock(&started).as_ref().unwrap()).unwrap();
    assert_eq!(
        head["grants"],
        serde_json::json!(["log:events", "net:api.example.org"])
    );
    for absent in ["mode", "settings", "secrets"] {
        assert!(head.get(absent).is_none(), "{absent}");
    }
}

#[test]
fn a_grant_change_restarts_the_instance_and_drops_its_queues() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), |e| match e.kind {
        EventKind::Start { .. } => Ok(actions(r#"[{"t":"timer_set","slot":1,"after_ms":50}]"#)),
        _ => Ok(Ok(vec![])),
    });
    s.settle();
    let old = s.sink();
    old.push(text(1));
    old.push(frame("{}"));
    clock.pass(ms(40));
    s.control.regrant(granted(&["shared:frame"])).unwrap();
    // From the call on, before the runner has noticed.
    assert!(!old.is_open());
    assert_eq!(old.push(text(1)), Pushed::Over);
    s.settle();
    assert_eq!(
        s.seen(),
        ["start shared:frame user_origin:ws", "start shared:frame"]
    );
    assert_eq!(*lock(&s.log), ["start", "Regranted", "start"]);
    // A late worker of the old instance reaches nothing, not even what is still granted.
    assert_eq!(old.push(frame("{}")), Pushed::Over);
    assert_eq!(s.sink().push(text(1)), Pushed::Denied);
    // The old instance's timer (due at 50) is gone; the new one's is due at 90.
    clock.pass(ms(15));
    s.settle();
    assert_eq!(s.seen().len(), 2);
    clock.pass(ms(40));
    s.settle();
    assert_eq!(s.seen()[2..], ["timer 1"]);
    assert_eq!(s.control.counts().starts, 2);
}

/// Another switch: the instance is told, and a fresh one gets the new values.
#[test]
fn an_option_change_restarts_with_the_new_value() {
    let clock = TestClock::new();
    let given: Arc<Mutex<Vec<BTreeMap<String, bool>>>> = Arc::default();
    let sink = given.clone();
    let mut s = setup(&clock, &Totals::new(), with_socket(), move |e| {
        if let EventKind::Start { options, .. } = &e.kind {
            lock(&sink).push(options.clone());
        }
        Ok(actions(r#"[{"t":"ws_close"}]"#))
    });
    s.settle();
    let sharing = |on| BTreeMap::from([("sharing".to_string(), on)]);
    s.sink().push(text(1));
    let old = s.sink();
    s.control.set_options(sharing(false));
    // From the call on.
    assert_eq!(old.push(text(1)), Pushed::Over);
    s.settle();
    let start = "start shared:frame user_origin:ws";
    assert_eq!(s.seen(), [start, "stop SettingsChange", start]);
    assert_eq!(*lock(&given), [BTreeMap::new(), sharing(false)]);
    assert_eq!(
        *lock(&s.log),
        [
            "start",
            "ws_close",
            "Restarted(SettingsChange)",
            "start",
            "ws_close"
        ]
    );

    // Neither is lost to a change of the grants, in either order.
    s.control.set_options(sharing(true));
    s.control.regrant(granted(&["shared:frame"])).unwrap();
    s.control.set_options(sharing(false));
    s.settle();
    assert_eq!(s.seen()[3..], ["start shared:frame"]);
    assert_eq!(lock(&given)[2..], [sharing(false)]);
    // A stop is a stop.
    s.control.set_options(sharing(true));
    s.control.stop(StopReason::SwitchedOff);
    s.control.set_options(sharing(true));
    assert_eq!(
        s.settle(),
        Step::Ended(Ended::Stopped(StopReason::SwitchedOff))
    );
    assert_eq!(lock(&given).len(), 3);
}

/// Signed out: the instance is told, and a fresh one starts without what was kept. Only a
/// plugin with `secrets:token` is handed it at all.
#[test]
fn a_sign_in_change_restarts_with_what_is_kept_then() {
    struct Keeper(Arc<Mutex<Option<&'static str>>>);
    impl Service for Keeper {
        fn name(&self) -> &'static str {
            "keeper"
        }
        fn grants(&self) -> &'static [&'static str] {
            &["secrets", "sign_in"]
        }
        fn start_token(&mut self) -> Option<Opaque<String>> {
            lock(&self.0).map(|t| Opaque(t.into()))
        }
        fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
            Outcome::NotMine
        }
        fn on_stop(&mut self, _: StopCause) {}
    }
    let kept = Arc::new(Mutex::new(Some("YQ.Yg.Yw")));
    let given: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let run = |grants: &[&'static str]| {
        let (seen, sink): (Seen, _) = (Arc::default(), given.clone());
        let on = move |e: &Event| {
            if let EventKind::Start { secrets, .. } = &e.kind {
                let token = secrets.as_ref().and_then(|s| s.token.clone());
                lock(&sink).push(token.map(|t| t.0));
            }
            Ok(Ok(vec![]))
        };
        let (runner, control) = Runner::new(RunnerParts {
            rank: 0,
            totals: Totals::new(),
            granted: granted(grants),
            guest: Box::new(Script {
                seen: seen.clone(),
                flag: Arc::default(),
                asks: None,
                on: Box::new(on),
                alive: false,
            }),
            services: vec![Box::new(Keeper(kept.clone()))],
            status: StatusBoard::new(|| {}),
            clock: TestClock::new(),
            random: Box::new(|| Some(RANDOM.into())),
            app_version: "2.3.0".into(),
            on_denied: Arc::new(|_, _| {}),
            options: Default::default(),
        })
        .unwrap();
        (runner, control, seen)
    };
    let settle = |r: &mut Runner| while r.step() == Step::Busy {};

    let (mut runner, control, seen) = run(&["secrets:token"]);
    settle(&mut runner);
    *lock(&kept) = None;
    control.sign_in_changed();
    settle(&mut runner);
    let start = "start secrets:token";
    assert_eq!(*lock(&seen), [start, "stop SignInChange", start]);
    assert_eq!(*lock(&given), [Some("YQ.Yg.Yw".to_string()), None]);
    // With a switch at the same time there is still one restart.
    control.set_options(BTreeMap::from([("sharing".to_string(), true)]));
    control.sign_in_changed();
    settle(&mut runner);
    assert_eq!(lock(&seen)[3..], ["stop SignInChange", start]);
    // A stop is a stop.
    control.sign_in_changed();
    control.stop(StopReason::SwitchedOff);
    assert_eq!(
        runner.step(),
        Step::Ended(Ended::Stopped(StopReason::SwitchedOff))
    );

    *lock(&kept) = Some("YQ.Yg.Yw");
    lock(&given).clear();
    for grants in [&["sign_in"][..], &["secrets:door"]] {
        settle(&mut run(grants).0);
    }
    assert_eq!(*lock(&given), [None, None]);
}

/// New grants are held to the package like the first ones: one it does not ask for ends the
/// plugin before a service or an instance sees it.
#[test]
fn a_grant_change_beyond_the_package_starts_nothing() {
    let clock = TestClock::new();
    let options = Options {
        asks: Some(granted(&with_socket().grants)),
        ..with_socket()
    };
    let mut s = setup(&clock, &Totals::new(), options, quiet);
    s.settle();
    s.control
        .regrant(granted(&["net:other.example.org"]))
        .unwrap();
    assert_eq!(s.settle(), Step::Ended(Ended::Failed(NOT_ASKED)));
    assert_eq!(s.seen().len(), 1);
    assert_eq!(*lock(&s.log), ["start", "Regranted"]);
    assert_eq!(s.control.counts().starts, 1);
}

/// Without a stop an interrupt does nothing: no instance is lost and none restarts uncounted.
#[test]
fn an_interrupt_needs_a_stop() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), quiet);
    s.settle();
    s.control.interrupt();
    s.sink().push(text(1));
    s.settle();
    assert_eq!(s.seen()[1..], ["ws_text"]);
    assert_eq!(s.control.counts().starts, 1);

    // An engine that says so all the same does not go round for ever.
    let mut s = setup(&clock, &Totals::new(), with_socket(), |e| match e.kind {
        EventKind::WsText { .. } => Err(Fault::Interrupted),
        _ => Ok(Ok(vec![])),
    });
    s.settle();
    s.sink().push(text(1));
    assert_eq!(s.settle(), Step::Ended(Ended::Failed(Failure::Host)));
}

/// The grants change while the plugin answers: nothing of that answer is carried out.
#[test]
fn a_change_during_a_call_drops_its_answer() {
    let clock = TestClock::new();
    let control: Arc<Mutex<Option<Control>>> = Arc::default();
    let inner = control.clone();
    let mut s = setup(&clock, &Totals::new(), with_socket(), move |e| {
        if matches!(e.kind, EventKind::WsText { .. }) {
            let c = lock(&inner).clone().unwrap();
            c.regrant(granted(&[])).unwrap();
        }
        Ok(actions(r#"[{"t":"ws_close"}]"#))
    });
    *lock(&control) = Some(s.control.clone());
    s.settle();
    assert_eq!(*lock(&s.log), ["start", "ws_close"]);
    s.sink().push(text(1));
    s.settle();
    // The new instance has no grant: the service is not even started.
    assert_eq!(*lock(&s.log), ["start", "ws_close", "Regranted"]);
    assert_eq!(s.seen()[2..], ["start "]);
    assert_eq!(*lock(&s.denied), ["action:ws_close"]);
}

#[test]
fn a_stop_closes_the_services_then_tells_the_plugin() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), |e| match e.kind {
        EventKind::Stop { .. } => Ok(actions(r#"[{"t":"ws_send","text":"bye"}]"#)),
        _ => Ok(Ok(vec![])),
    });
    s.settle();
    s.sink().push(text(1));
    s.control.stop(StopReason::SwitchedOff);
    // The first reason stands, and grants do not bring it back.
    s.control.stop(StopReason::AppExit);
    s.control.regrant(granted(&[])).unwrap();
    assert_eq!(
        s.settle(),
        Step::Ended(Ended::Stopped(StopReason::SwitchedOff))
    );
    assert_eq!(s.seen()[1..], ["stop SwitchedOff"]);
    assert_eq!(*lock(&s.log), ["start", "Stopped(SwitchedOff)"]);
    assert_eq!(s.control.counts().late_actions, 1);

    // Stopped before it started: nothing runs.
    let mut s = setup(&clock, &Totals::new(), with_socket(), quiet);
    s.control.stop(StopReason::Blocked);
    assert_eq!(s.settle(), Step::Ended(Ended::Stopped(StopReason::Blocked)));
    assert!(s.seen().is_empty() && lock(&s.log).is_empty());
}

/// A restart: the queue goes, the services close, the plugin is told why, and a fresh instance
/// of the same grants gets the profile of now.
#[test]
fn a_restart_tells_the_old_instance_and_starts_a_fresh_one() {
    struct Relay(Arc<Mutex<Mode>>, Arc<Mutex<Vec<StopCause>>>);
    impl Service for Relay {
        fn name(&self) -> &'static str {
            "relay"
        }
        fn grants(&self) -> &'static [&'static str] {
            &["user_origin", "shared"]
        }
        fn start_profile(&self) -> Option<StartProfile> {
            Some(StartProfile {
                mode: *lock(&self.0),
                settings: None,
                secrets: None,
            })
        }
        fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
            Outcome::NotMine
        }
        fn on_stop(&mut self, cause: StopCause) {
            lock(&self.1).push(cause);
        }
    }
    let clock = TestClock::new();
    let modes: Arc<Mutex<Vec<Option<Mode>>>> = Arc::default();
    let got = modes.clone();
    let mut s = setup(&clock, &Totals::new(), with_socket(), move |e| {
        if let EventKind::Start { mode, .. } = &e.kind {
            lock(&got).push(*mode);
        }
        Ok(actions(r#"[{"t":"ws_close"}]"#))
    });
    let mode = Arc::new(Mutex::new(Mode::Publish));
    let causes = Arc::new(Mutex::new(Vec::new()));
    s.runner
        .services
        .push(Box::new(Relay(mode.clone(), causes.clone())));
    s.settle();
    let old = s.sink();
    old.push(text(1));
    *lock(&mode) = Mode::Idle;
    s.control.restart(StopReason::GroupOff);
    assert_eq!(old.push(text(1)), Pushed::Over);
    // The first reason stands; a stop takes its place, and it never takes a stop's.
    s.control.restart(StopReason::TryAgain);
    s.settle();
    assert_eq!(*lock(&modes), [Some(Mode::Publish), Some(Mode::Idle)]);
    assert_eq!(s.seen()[1], "stop GroupOff");
    assert_eq!(s.seen().len(), 3);
    assert_eq!(*lock(&causes), [StopCause::Restarted(StopReason::GroupOff)]);
    // What the old one answered to its `stop` was not carried out.
    let closes = lock(&s.log).iter().filter(|l| *l == "ws_close").count();
    assert_eq!((closes, s.control.counts().late_actions), (2, 1));

    s.control.restart(StopReason::TryAgain);
    s.control.stop(StopReason::SwitchedOff);
    s.control.restart(StopReason::TryAgain);
    assert_eq!(
        s.settle(),
        Step::Ended(Ended::Stopped(StopReason::SwitchedOff))
    );
    assert_eq!(s.seen()[3..], ["stop SwitchedOff"]);
}

/// Before the first instance and after a hang, a restart is one fresh start and no more.
#[test]
fn a_restart_without_an_instance_is_one_start() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), quiet);
    s.control.restart(StopReason::ModeChange);
    s.settle();
    assert_eq!(s.seen(), ["start shared:frame user_origin:ws"]);
    assert_eq!(*lock(&s.log), ["start"]);
}

/// A stop that comes while actions are being carried out counts from the next action on.
#[test]
fn the_stop_is_looked_at_before_each_action() {
    struct Stops(Arc<Mutex<Option<Control>>>, Arc<AtomicUsize>);
    impl Service for Stops {
        fn name(&self) -> &'static str {
            "stops"
        }
        fn grants(&self) -> &'static [&'static str] {
            &["user_origin"]
        }
        fn on_action(&mut self, action: &Action, _: &mut Cx<'_>) -> Outcome {
            if !matches!(action, Action::WsClose {}) {
                return Outcome::NotMine;
            }
            self.1.fetch_add(1, Ordering::SeqCst);
            lock(&self.0)
                .as_ref()
                .unwrap()
                .stop(StopReason::SwitchedOff);
            Outcome::Taken
        }
        fn on_stop(&mut self, _: StopCause) {}
    }
    let slot = Arc::new(Mutex::new(None));
    let done = Arc::new(AtomicUsize::new(0));
    let (mut runner, control) = Runner::new(RunnerParts {
        rank: 0,
        totals: Totals::new(),
        granted: granted(&["user_origin:ws"]),
        guest: Box::new(Script {
            seen: Arc::default(),
            flag: Arc::default(),
            asks: None,
            on: Box::new(|_| Ok(actions(r#"[{"t":"ws_close"},{"t":"ws_close"}]"#))),
            alive: false,
        }),
        services: vec![Box::new(Stops(slot.clone(), done.clone()))],
        status: StatusBoard::new(|| {}),
        clock: TestClock::new(),
        random: Box::new(|| Some(RANDOM.into())),
        app_version: "2.3.0".into(),
        on_denied: Arc::new(|_, _| {}),
        options: Default::default(),
    })
    .unwrap();
    *lock(&slot) = Some(control.clone());
    assert_eq!(runner.step(), Step::Busy);
    assert_eq!(done.load(Ordering::SeqCst), 1);
    assert_eq!(control.counts().late_actions, 1);
}

#[test]
fn an_overrun_starts_a_fresh_instance() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), |e| match e.kind {
        EventKind::WsText { .. } => Err(Fault::Overrun),
        _ => Ok(Ok(vec![])),
    });
    s.settle();
    let old = s.sink();
    old.push(text(1));
    old.push(text(1));
    s.settle();
    let c = s.control.counts();
    assert_eq!((c.starts, c.overruns), (2, 1), "the queue went with it");
    assert_eq!(*lock(&s.log), ["start", "Overrun", "start"]);
    assert_eq!(old.push(text(1)), Pushed::Over);
}

#[test]
fn a_start_that_cannot_go_through_fails() {
    let clock = TestClock::new();
    for fault in [Fault::NoRoom, Fault::BadEvent] {
        let mut s = setup(&clock, &Totals::new(), with_socket(), move |_| Err(fault));
        assert_eq!(s.settle(), Step::Ended(Ended::Failed(Failure::Start)));
        assert_eq!(*lock(&s.log), ["start", "Failed"]);
    }
}

// --- Timers and status -----------------------------------------------------------------------

#[test]
fn timers_run_out_once_in_their_slot() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), Options::default(), |e| {
        match e.kind {
            EventKind::Start { .. } => Ok(actions(
                r#"[{"t":"timer_set","slot":0,"after_ms":100},
                    {"t":"timer_set","slot":7,"after_ms":50},
                    {"t":"timer_set","slot":3,"after_ms":50},
                    {"t":"timer_clear","slot":3},
                    {"t":"timer_set","slot":0,"after_ms":200}]"#,
            )),
            _ => Ok(Ok(vec![])),
        }
    });
    let t0 = clock.now();
    assert_eq!(s.settle(), Step::Idle(Some(t0 + ms(50))));
    clock.pass(ms(49));
    s.settle();
    assert_eq!(s.seen().len(), 1);
    clock.pass(ms(1));
    assert_eq!(s.settle(), Step::Idle(Some(t0 + ms(200))));
    clock.pass(ms(1_000));
    assert_eq!(s.settle(), Step::Idle(None));
    assert_eq!(s.seen()[1..], ["timer 7", "timer 0"]);
}

/// "As soon as you can" is a time that a service reads itself. With the real clock that is always
/// a moment after the step began: it was never due, and the thread turned without a pause.
#[test]
fn a_service_that_wants_to_be_woken_now_is_woken() {
    struct Now(Arc<AtomicUsize>);
    impl Service for Now {
        fn name(&self) -> &'static str {
            "now"
        }
        fn grants(&self) -> &'static [&'static str] {
            &["storage"]
        }
        fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
            Outcome::NotMine
        }
        fn on_stop(&mut self, _: StopCause) {}
        fn wake(&self) -> Option<Instant> {
            (self.0.load(Ordering::SeqCst) == 0).then(Instant::now)
        }
        fn on_wake(&mut self, _: &mut Cx<'_>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let woken = Arc::new(AtomicUsize::new(0));
    let (mut runner, _control) = Runner::new(RunnerParts {
        rank: 0,
        totals: Totals::new(),
        granted: granted(&["storage:1024"]),
        guest: Box::new(Script {
            seen: Arc::default(),
            flag: Arc::default(),
            asks: None,
            on: Box::new(quiet),
            alive: false,
        }),
        services: vec![Box::new(Now(woken.clone()))],
        status: StatusBoard::new(|| {}),
        clock: Arc::new(SystemClock),
        random: Box::new(|| Some(RANDOM.into())),
        app_version: "2.3.0".into(),
        on_denied: Arc::new(|_, _| {}),
        options: Default::default(),
    })
    .unwrap();
    assert_eq!(runner.step(), Step::Busy);
    assert_eq!(runner.step(), Step::Idle(None));
    assert_eq!(woken.load(Ordering::SeqCst), 1);
}

#[test]
fn the_newest_status_is_shown_four_times_a_second() {
    let clock = TestClock::new();
    let mut s = setup(&clock, &Totals::new(), with_socket(), |e| match e.kind {
        EventKind::WsText { .. } => Ok(actions(
            r#"[{"t":"status","state":"connecting"},{"t":"status","state":"waiting"},
                {"t":"status","state":"connecting"},{"t":"status","state":"waiting"},
                {"t":"status","state":"connecting"},{"t":"status","state":"connected"}]"#,
        )),
        _ => Ok(Ok(vec![])),
    });
    s.settle();
    assert_eq!(s.status.get(), None);
    let state = |s: &Setup| s.status.get().map(|x| x.state);
    s.sink().push(text(1));
    assert_eq!(s.settle(), Step::Idle(Some(clock.now() + ms(1_000))));
    assert_eq!(state(&s), Some(StatusState::Waiting));
    clock.pass(ms(1_000));
    assert_eq!(s.settle(), Step::Idle(None));
    assert_eq!(state(&s), Some(StatusState::Connected));
    s.control.stop(StopReason::SwitchedOff);
    s.settle();
    assert_eq!(state(&s), None);
}

// --- Several plugins -------------------------------------------------------------------------

#[test]
fn two_plugins_share_nothing() {
    let clock = TestClock::new();
    let totals = Totals::new();
    let mut a = setup(&clock, &totals, with_socket(), |_| {
        Ok(actions(
            r#"[{"t":"status","state":"waiting"},{"t":"timer_set","slot":0,"after_ms":50},
                {"t":"team","link":"off","count":0,"members":[],"fleet":[],"squads":[],"pulses":{"downs":0,"deads":0,"helps":0}}]"#,
        ))
    });
    let mut b = setup(
        &clock,
        &totals,
        Options {
            rank: 1,
            ..with_socket()
        },
        quiet,
    );
    a.settle();
    b.settle();
    let (to_a, to_b) = (a.sink(), b.sink());
    for _ in 0..QUEUE {
        to_a.push(text(1));
    }
    assert_eq!(to_a.push(text(1)), Pushed::Full);
    assert_eq!(to_b.push(text(1)), Pushed::Queued);
    clock.pass(ms(50));
    b.settle();
    assert_eq!(b.seen()[1..], ["ws_text"]);
    let c = b.control.counts();
    assert_eq!((c.events, c.dropped_events), (2, 0));
    assert!(c.denied.is_empty() && b.status.get().is_none());
    // One stops; the other's instance, queue and grants stay.
    a.control.stop(StopReason::Uninstall);
    a.settle();
    assert_eq!(to_b.push(text(1)), Pushed::Queued);
    b.settle();
    assert_eq!(b.control.counts().starts, 1);
}

#[test]
fn a_trap_fails_one_plugin() {
    let clock = TestClock::new();
    let totals = Totals::new();
    let failure = Failure::Trap("panicked");
    let mut a = setup(&clock, &totals, with_socket(), move |e| match e.kind {
        EventKind::WsText { .. } => Err(Fault::Failed(failure)),
        _ => Ok(Ok(vec![])),
    });
    let mut b = setup(
        &clock,
        &totals,
        Options {
            rank: 1,
            ..with_socket()
        },
        quiet,
    );
    a.settle();
    b.settle();
    let to_a = a.sink();
    to_a.push(text(1));
    b.sink().push(text(1));
    assert_eq!(a.settle(), Step::Ended(Ended::Failed(failure)));
    // No `stop` is sent to it, its services are closed and its queue is dead.
    assert_eq!(a.seen()[1..], ["ws_text"]);
    assert_eq!(*lock(&a.log), ["start", "Failed"]);
    assert_eq!(to_a.push(text(1)), Pushed::Over);
    assert_eq!(b.settle(), Step::Idle(None));
    assert_eq!(b.seen()[1..], ["ws_text"]);
}

/// On real threads: the panic ends its own runner, the other goes on.
#[test]
fn a_host_panic_fails_one_plugin() {
    let clock = TestClock::new();
    let totals = Totals::new();
    let a = setup(
        &clock,
        &totals,
        Options {
            panics: true,
            ..with_socket()
        },
        |_| Ok(actions(r#"[{"t":"ws_close"}]"#)),
    );
    let b = setup(
        &clock,
        &totals,
        Options {
            rank: 1,
            ..with_socket()
        },
        quiet,
    );
    let (runner, control) = (a.runner, a.control);
    let ended = std::thread::spawn(move || run(runner)).join().unwrap();
    assert_eq!(ended, Ended::Failed(Failure::Host));
    assert!(control.has_ended());
    assert!(a.status.get().is_none());

    let (runner, control, sink) = (b.runner, b.control, b.sink);
    let thread = std::thread::spawn(move || run(runner));
    let until = Instant::now() + ms(10_000);
    let wait = |done: &dyn Fn() -> bool| {
        while !done() {
            assert!(Instant::now() < until, "in time");
            std::thread::sleep(ms(1));
        }
    };
    wait(&|| lock(&sink).is_some());
    let to_b = lock(&sink).clone().unwrap();
    // It sleeps by now, or will look before it does.
    assert_eq!(to_b.push(text(1)), Pushed::Queued);
    wait(&|| control.counts().events == 2);
    control.stop(StopReason::AppExit);
    assert_eq!(thread.join().unwrap(), Ended::Stopped(StopReason::AppExit));
}

/// A guest that runs `each` for every text.
fn busy(
    clock: &Arc<TestClock>,
    totals: &Arc<Totals>,
    rank: usize,
    each: Duration,
    order: &Arc<Mutex<Vec<usize>>>,
) -> Setup {
    let (tick, order) = (clock.clone(), order.clone());
    let mut s = setup(
        clock,
        totals,
        Options {
            rank,
            ..with_socket()
        },
        move |e| {
            if matches!(e.kind, EventKind::WsText { .. } | EventKind::Stop { .. }) {
                tick.pass(each);
                lock(&order).push(rank);
            }
            Ok(Ok(vec![]))
        },
    );
    s.settle();
    s
}

#[test]
fn total_budget_holds_delivery_and_fails_nobody() {
    let clock = TestClock::new();
    let totals = Totals::new();
    let order = Arc::default();
    // Two plugins use 1.9 s each, inside their own 2 s; the third wants a little.
    let mut a = busy(&clock, &totals, 0, ms(190), &order);
    let mut b = busy(&clock, &totals, 1, ms(190), &order);
    let mut c = busy(&clock, &totals, 2, ms(100), &order);
    let t0 = clock.now();
    for _ in 0..10 {
        a.sink().push(text(1));
        b.sink().push(text(1));
    }
    for _ in 0..4 {
        c.sink().push(text(1));
    }
    assert_eq!(a.settle(), Step::Idle(None));
    assert_eq!(b.settle(), Step::Idle(None));
    // 3.8 s are used: two more calls fit, then the third waits with its events.
    let Step::Idle(Some(room)) = c.settle() else {
        panic!("held back, not failed");
    };
    assert_eq!(c.control.counts().events, 3);
    assert_eq!(clock.now() - t0, ms(4_000));
    // It sleeps until the first run leaves the window; events still queue, a start still runs.
    assert_eq!(room, t0 + ms(190) + TOTAL_WINDOW);
    assert_eq!(c.sink().push(text(1)), Pushed::Queued);
    assert_eq!(c.settle(), Step::Idle(Some(room)));
    busy(&clock, &totals, 3, ms(0), &order);
    clock.pass(room - clock.now());
    assert_eq!(c.runner.step(), Step::Busy);
    clock.pass(TOTAL_WINDOW);
    assert_eq!(c.settle(), Step::Idle(None));
    let counts = c.control.counts();
    assert_eq!((counts.events, counts.dropped_events), (6, 0));
    assert_eq!((counts.starts, counts.overruns), (1, 0));
}

#[test]
fn a_stop_is_delivered_whatever_the_total() {
    let clock = TestClock::new();
    let totals = Totals::new();
    let order = Arc::default();
    let mut a = busy(&clock, &totals, 0, ms(4_000), &order);
    let mut b = busy(&clock, &totals, 1, ms(1), &order);
    a.sink().push(text(1));
    a.settle();
    b.sink().push(text(1));
    assert!(matches!(b.settle(), Step::Idle(Some(_))));
    b.control.stop(StopReason::SwitchedOff);
    b.settle();
    assert_eq!(b.seen()[1..], ["stop SwitchedOff"]);
}

#[test]
fn earlier_row_goes_first() {
    let clock = TestClock::new();
    let totals = Totals::new();
    let order: Arc<Mutex<Vec<usize>>> = Arc::default();
    let mut hog = busy(&clock, &totals, 5, ms(4_000), &order);
    let mut first = busy(&clock, &totals, 0, ms(1), &order);
    let mut second = busy(&clock, &totals, 1, ms(1), &order);
    let mut third = busy(&clock, &totals, 2, ms(1), &order);
    hog.sink().push(text(1));
    hog.settle();
    lock(&order).clear();
    // The later rows ask first.
    for s in [&mut third, &mut second, &mut first] {
        s.sink().push(text(1));
        assert!(matches!(s.settle(), Step::Idle(Some(_))));
    }
    clock.pass(TOTAL_WINDOW);
    // There is room, but not before the earlier rows had theirs.
    assert!(matches!(third.settle(), Step::Idle(Some(_))));
    assert!(matches!(second.settle(), Step::Idle(Some(_))));
    first.settle();
    assert!(matches!(third.settle(), Step::Idle(Some(_))));
    second.settle();
    third.settle();
    assert_eq!(*lock(&order), [0, 1, 2]);

    // A waiting row that is gone holds nobody up.
    hog.sink().push(text(1));
    hog.settle();
    first.sink().push(text(1));
    second.sink().push(text(1));
    first.settle();
    second.settle();
    drop(first.runner);
    clock.pass(TOTAL_WINDOW);
    assert_eq!(second.settle(), Step::Idle(None));
}

// --- The package state -----------------------------------------------------------------------

#[test]
fn package_states() {
    let id = PluginId::parse("tools.starorg.example").unwrap();
    let hash = "0".repeat(64);
    // Installed on 2001-09-09T01:00:00Z, 2,800 s before `now`.
    let entry = |caps: &str, listed: bool| {
        Installed::parse(&format!(
            "format = 3\n[seen.\"{id}\"]\nversion = \"1.2.0\"\nsha256 = \"{hash}\"\nlisted = false\n\
             [plugin.\"{id}\"]\nversion = \"1.2.0\"\nsha256 = \"{hash}\"\n\
             signer = \"0123456789ABCDEF\"\norigin = \"file\"\nlisted = {listed}\n\
             installed_at = \"2001-09-09T01:00:00Z\"\ncapabilities = [{caps}]\noff = []\n"
        ))
        .unwrap()
    };
    let list = |caps: &str| entry(caps, true);
    let file = entry("\"storage:64\"", false);
    let (quiet, sends) = (list("\"storage:64\""), list("\"net:api.example.org\""));
    let odd = list("\"database:1\"");
    let none = Installed::default();
    let keys = [KeyId::parse("0123456789ABCDEF").unwrap()];
    let now = 1_000_000_000;
    let mut fresh = IndexState::default();
    fresh.last_good_read = Some(now - 60);
    let old = IndexState::default();
    let open = AtBuild {
        min: &[],
        blocked: &[],
        lifted: &[],
    };
    let blocks = [BuildBlock {
        block: 1,
        plugin: "tools.starorg.example",
        versions: VersionRange::Span {
            from: IndexVersion::new(1, 0, 0),
            to: IndexVersion::new(1, 2, 0),
        },
        reason: ReasonCode::Security,
    }];
    let blocked = AtBuild {
        blocked: &blocks,
        ..open
    };
    // What a read listed: versions with a hash each.
    let index_id = IndexId::parse(id.as_str()).unwrap();
    let listing = |read_at: u64, versions: &[(u64, &str)]| {
        let mut index = Index::default();
        let versions = versions.iter().map(|(minor, hash)| IndexEntry {
            version: IndexVersion::new(1, *minor, 0),
            sha256: (*hash).to_string(),
            size: 1,
            key_id: "0123456789ABCDEF".into(),
            min_app: IndexVersion::ZERO,
            yanked: false,
        });
        index.plugins.insert(index_id.clone(), versions.collect());
        let mut state = IndexState::default();
        state.take_index(&index, now - 60).unwrap();
        state
            .take_listing(&index, std::slice::from_ref(&index_id), read_at)
            .unwrap();
        state
    };
    let other = "1".repeat(64);
    let same = listing(now - 60, &[(2, &hash)]);
    let another = listing(now - 60, &[(2, &other)]);
    let without = listing(now - 60, &[(1, &other)]);
    let before = listing(now - 9000, &[(1, &other)]);
    use PackageState as S;
    let stop = S::BlockedByStarorg(ReasonCode::Security);
    let held = S::HeldNotListed;
    for (n, (installed, index, at_build, developer, want)) in [
        (Some(&sends), Some(&fresh), &open, false, S::Ready),
        (Some(&none), Some(&fresh), &open, false, S::NotInstalled),
        (None, Some(&fresh), &open, false, S::InstalledListUnreadable),
        (Some(&sends), Some(&old), &open, false, S::ListTooOld),
        // No way out: it goes on without a list, but not past a block.
        (Some(&quiet), Some(&old), &open, false, S::Ready),
        (Some(&quiet), Some(&old), &blocked, false, stop),
        (Some(&odd), Some(&old), &open, false, S::ListTooOld),
        // A damaged stop list stops all.
        (Some(&quiet), None, &open, false, S::StopListUnreadable),
        // From a file, and no read has named it.
        (Some(&file), Some(&fresh), &open, false, held),
        (Some(&file), Some(&before), &open, false, held),
        (Some(&file), Some(&fresh), &open, true, S::Ready),
        (Some(&file), Some(&fresh), &blocked, true, stop),
        (Some(&file), Some(&same), &open, false, S::Ready),
        // The list has the plugin without this version: Developer tools run it all the same.
        (
            Some(&file),
            Some(&without),
            &open,
            false,
            S::NotThePublished,
        ),
        (Some(&file), Some(&without), &open, true, S::Ready),
        // Another file under this version: nothing runs it.
        (Some(&file), Some(&another), &open, true, S::NotThePublished),
        (
            Some(&quiet),
            Some(&another),
            &open,
            true,
            S::NotThePublished,
        ),
        (Some(&quiet), Some(&same), &open, false, S::Ready),
        // A version that left the list is not blocked by that.
        (Some(&quiet), Some(&without), &open, false, S::Ready),
    ]
    .into_iter()
    .enumerate()
    {
        let facts = PackageFacts {
            private: None,
            installed: installed.ok_or(&InstalledError::Corrupt),
            index: index.ok_or(&StateError::Damaged),
            at_build,
            app: IndexVersion::new(2, 3, 0),
            keys: &keys,
            now,
            developer,
        };
        let state = package_state(&id, &facts);
        assert_eq!(state, want, "row {n}");
        match state.readiness(None) {
            Readiness::Ready => assert_eq!(state, S::Ready),
            Readiness::Blocked(r) => {
                assert_eq!((r.code.as_str(), r.text), (state.code(), state.text()))
            }
        }
    }
    // Lists that are not damaged and cannot be used either: no repair is promised.
    let with = |installed, index| PackageFacts {
        private: None,
        installed,
        index,
        at_build: &open,
        app: IndexVersion::new(2, 3, 0),
        keys: &keys,
        now,
        developer: false,
    };
    let state = package_state(&id, &with(Ok(&quiet), Err(&StateError::Newer)));
    assert_eq!(state, S::StopListNewer);
    assert!(state.text().contains("update the app"));
    let shut = InstalledError::Io(std::io::ErrorKind::PermissionDenied);
    let state = package_state(&id, &with(Err(&shut), Ok(&fresh)));
    assert_eq!(state, S::InstalledListNotOpened);
}

/// With planted values in events, grants and actions, nothing the runner can print has one.
#[test]
fn debug_prints_no_value() {
    const PLANTED: &str = "planted-value";
    let clock = TestClock::new();
    let mut s = setup(
        &clock,
        &Totals::new(),
        Options {
            grants: vec!["net:planted-value.example.org", "user_origin:ws"],
            ..Options::default()
        },
        |_| {
            Ok(actions(
                r#"[{"t":"ws_send","text":"planted-value"},{"t":"help_ready","ready":true}]"#,
            ))
        },
    );
    s.settle();
    s.sink().push(EventKind::WsText {
        body: Opaque(PLANTED.into()),
    });
    let shown = format!(
        "{:?} {:?} {:?} {:?} {:?} {:?}",
        s.runner,
        s.control,
        s.sink(),
        s.control.counts(),
        granted(&["net:planted-value.example.org"]).net().next(),
        lock(&s.denied),
    );
    assert!(!shown.contains(PLANTED), "{shown}");
}
