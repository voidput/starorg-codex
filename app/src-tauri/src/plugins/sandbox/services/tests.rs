//! The services under a real runner, with a scripted plugin and a clock the test moves. Made-up
//! values; no connection is opened and no real log is read.

use std::sync::atomic::{AtomicUsize, Ordering};

use starorg_plugin_api::manifest::ValueKind;
use starorg_plugin_api::wasm::{
    Action, Event, EventKind, HttpFailClass, HttpMethod, Opaque, StartData, StopReason,
    StoreFailClass, ValueEntry,
};
use starorg_plugin_host::sandbox::values::{PluginValue, Reading};
use starorg_plugin_host::sandbox::{
    Answered, Clock, Control, Ended, Failure, Fault, Granted, Guest, Interrupt, Runner,
    RunnerParts, StatusBoard, Step, Totals,
};
use starorg_plugin_net::{CheckError, HttpAnswer, PostFailure, Refusal};

use super::super::slots::{DEFAULT_MEMORY, DEFAULT_SENT_PER_DAY, DEFAULT_WASM};
use super::*;

pub const ID: &str = "tools.starorg.sandboxtest";
/// 2026-01-02T03:04:05Z
pub const T0: i64 = 1_767_323_045_000;

pub fn slot(id: &'static str, sent_per_day: u64) -> SlotDef {
    SlotDef {
        id,
        stub: "",
        source: Some(starorg_core::source::plugin_index::PluginSource {
            id,
            owner: "example",
            repo: "example",
        }),
        keys: &[],
        memory: DEFAULT_MEMORY,
        wasm: DEFAULT_WASM,
        sent_per_day,
    }
}

/// Both clocks, moved by hand.
struct TestClock(Mutex<(Instant, i64)>);

impl Clock for TestClock {
    fn now(&self) -> Instant {
        lock(&self.0).0
    }
    fn wall_ms(&self) -> u64 {
        lock(&self.0).1 as u64
    }
}

struct NoInterrupt;

impl Interrupt for NoInterrupt {
    fn raise(&self) {}
}

#[derive(Clone, Default)]
struct Script {
    seen: Arc<Mutex<Vec<EventKind>>>,
    say: Arc<Mutex<Vec<Action>>>,
    data: Arc<Mutex<Option<StartData>>>,
    game: Arc<Mutex<Option<bool>>>,
    token: Arc<Mutex<Option<String>>>,
    /// Everything the plugin was ever told, `start` too.
    told: Arc<Mutex<Vec<String>>>,
}

impl Script {
    /// Asks to be called again soon, so that a test can have it say something.
    fn answer(&self, e: &Event) -> Result<Answered, Fault> {
        e.validate().expect("the host makes valid events only");
        lock(&self.told).push(serde_json::to_string(&e.kind).unwrap());
        if !matches!(e.kind, EventKind::Timer { .. } | EventKind::Start { .. }) {
            lock(&self.seen).push(e.kind.clone());
        }
        if let EventKind::Start {
            data,
            game_running,
            secrets,
            ..
        } = &e.kind
        {
            let token = secrets.as_ref().and_then(|s| s.token.clone());
            *lock(&self.token) = token.map(|t| t.0);
            *lock(&self.data) = *data;
            *lock(&self.game) = *game_running;
        }
        let mut say = std::mem::take(&mut *lock(&self.say));
        say.push(Action::TimerSet {
            slot: 7,
            after_ms: 50,
        });
        Ok(Ok(say))
    }
}

impl Guest for Script {
    fn arm(&mut self, _: &Granted) -> Result<Arc<dyn Interrupt>, Failure> {
        Ok(Arc::new(NoInterrupt))
    }
    fn start(&mut self, e: &Event) -> Result<Answered, Fault> {
        self.answer(e)
    }
    fn send(&mut self, e: &Event) -> Result<Answered, Fault> {
        self.answer(e)
    }
    fn end(&mut self) {}
}

/// One plugin with its services.
pub struct Rig {
    runner: Runner,
    pub control: Control,
    clock: Arc<TestClock>,
    script: Script,
    pub audit: Arc<Mutex<Vec<String>>>,
    pub changed: Arc<AtomicUsize>,
}

impl Rig {
    pub fn new(services: &Services, slot: &SlotDef, grants: &[&str]) -> Rig {
        Rig::with(services, slot, grants, |s| s)
    }

    pub fn with(
        services: &Services,
        slot: &SlotDef,
        grants: &[&str],
        change: impl FnOnce(Vec<Box<dyn Service>>) -> Vec<Box<dyn Service>>,
    ) -> Rig {
        Rig::signing_in(services, slot, grants, None, change)
    }

    /// For a package that signs in at a host it names.
    pub fn signing_in(
        services: &Services,
        slot: &SlotDef,
        grants: &[&str],
        sign_in: Option<SignIn>,
        change: impl FnOnce(Vec<Box<dyn Service>>) -> Vec<Box<dyn Service>>,
    ) -> Rig {
        // As a start of the plugin reads it.
        let server = (grants.contains(&"user_server")).then(|| services.server(slot));
        let audit: Arc<Mutex<Vec<String>>> = Arc::default();
        let changed = Arc::new(AtomicUsize::new(0));
        let (a, c) = (audit.clone(), changed.clone());
        let start = Start {
            audit: Arc::new(move |scope, n| lock(&a).push(format!("{scope}: {n:?}"))),
            changed: Arc::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }),
            data: (grants.iter().any(|g| g.starts_with("data:"))).then_some(DataStart {
                limit: 1 << 20,
                schema: 3,
            }),
            values: declared(),
            slug: Some("sandboxtest".into()),
            sign_in,
            server: server.flatten(),
        };
        let clock = Arc::new(TestClock(Mutex::new((Instant::now(), T0))));
        let script = Script::default();
        let a = audit.clone();
        let (runner, control) = Runner::new(RunnerParts {
            rank: 0,
            totals: Totals::new(),
            granted: Granted::parse(grants).unwrap(),
            guest: Box::new(script.clone()),
            services: change(services.for_slot(slot, start)),
            status: StatusBoard::new(|| {}),
            clock: clock.clone(),
            random: Box::new(|| Some("0".repeat(64))),
            app_version: "2.3.0".into(),
            options: Default::default(),
            on_denied: Arc::new(move |scope, what| lock(&a).push(format!("{scope}:{what}"))),
        })
        .unwrap();
        let mut rig = Rig {
            runner,
            control,
            clock,
            script,
            audit,
            changed,
        };
        rig.settle();
        rig
    }

    /// Runs until nothing is to be done at this time.
    pub fn settle(&mut self) {
        while self.runner.step() == Step::Busy {}
    }

    /// Moves both clocks, in steps short enough for every wake.
    pub fn pass(&mut self, time: Duration) {
        let step = Duration::from_millis(50);
        for _ in 0..time.as_millis().div_ceil(step.as_millis()) {
            {
                let mut c = lock(&self.clock.0);
                *c = (c.0 + step, c.1 + step.as_millis() as i64);
            }
            self.settle();
        }
    }

    pub fn seen(&mut self) -> Vec<EventKind> {
        self.settle();
        std::mem::take(&mut *lock(&self.script.seen))
    }

    /// The plugin asks for these, and what it is told within the next 50 ms.
    pub fn act(&mut self, actions: Vec<Action>) -> Vec<EventKind> {
        lock(&self.script.say).extend(actions);
        self.pass(Duration::from_millis(50));
        self.seen()
    }

    /// What `start` said of its database.
    pub fn data(&self) -> Option<StartData> {
        *lock(&self.script.data)
    }

    /// Everything it was told, as it reads it.
    pub fn told(&self) -> String {
        lock(&self.script.told).join("\n")
    }

    /// The sign-in `start` handed it.
    pub fn token(&self) -> Option<String> {
        lock(&self.script.token).clone()
    }

    /// What `start` said of the game.
    pub fn game(&self) -> Option<bool> {
        *lock(&self.script.game)
    }

    pub fn stop(&mut self) {
        self.control.stop(StopReason::SwitchedOff);
        assert_eq!(
            self.runner.step(),
            Step::Ended(Ended::Stopped(StopReason::SwitchedOff))
        );
    }
}

/// What every package here declares.
fn declared() -> Vec<ValueDecl> {
    let decl = |name: &str, kind| ValueDecl {
        name: name.into(),
        kind,
        stale_after: None,
    };
    vec![
        decl("done", ValueKind::Count),
        decl("note", ValueKind::Text { max_chars: 12 }),
    ]
}

fn services(data: &std::path::Path) -> Services {
    Services::new(Some(data.to_path_buf()), BackendLink::default())
}

// --- Storage ---------------------------------------------------------------------------------

fn set(key: &str, value: &str) -> Action {
    Action::StoreSet {
        key: Opaque(key.into()),
        value: Opaque(value.into()),
    }
}

fn get(key: &str) -> Action {
    Action::StoreGet {
        id: 1,
        key: Opaque(key.into()),
    }
}

fn value(v: Option<&str>) -> impl Fn(&EventKind) -> bool {
    let v = v.map(str::to_string);
    move |e| matches!(e, EventKind::StoreValue { id: 1, value, .. } if value.as_ref().map(|o| &o.0) == v.as_ref())
}

fn store_failed(class: StoreFailClass) -> EventKind {
    EventKind::StoreFailed { id: None, class }
}

#[test]
fn storage_is_per_id_and_capped() {
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    let (a, b) = (
        slot(ID, DEFAULT_SENT_PER_DAY),
        slot("tools.starorg.othertest", DEFAULT_SENT_PER_DAY),
    );
    let mut one = Rig::new(&s, &a, &["storage:128"]);
    let mut two = Rig::new(&s, &b, &["storage:128"]);
    assert!(one.act(vec![set("k", "one"), set("l", "x")]).is_empty());
    let seen = two.act(vec![get("k"), Action::StoreList { id: 2 }]);
    assert!(value(None)(&seen[0]), "{seen:?}");
    assert!(matches!(&seen[1], EventKind::StoreKeys { id: 2, keys } if keys.is_empty()));
    let seen = one.act(vec![get("k"), Action::StoreList { id: 2 }]);
    assert!(value(Some("one"))(&seen[0]));
    assert!(matches!(&seen[1], EventKind::StoreKeys { keys, .. } if keys.len() == 2));
    // Over the grant: refused, and what was there stays. Smaller always goes.
    let big = "v".repeat(128);
    assert_eq!(
        one.act(vec![set("k", &big)]),
        [store_failed(StoreFailClass::Full)]
    );
    assert!(value(Some("one"))(&one.act(vec![get("k")])[0]));
    for bad in [set("", "v"), set("A B", "v"), set("k", "a\nb")] {
        assert_eq!(one.act(vec![bad]), [store_failed(StoreFailClass::BadKey)]);
    }
    assert!(matches!(
        one.act(vec![get("../x")])[..],
        [EventKind::StoreFailed {
            id: Some(1),
            class: StoreFailClass::BadKey
        }]
    ));
    let gone = Action::StoreDelete {
        key: Opaque("l".into()),
    };
    assert!(one.act(vec![gone]).is_empty());
    // Kept over a stop, in the file of its id only.
    one.stop();
    two.stop();
    let mut one = Rig::new(&s, &a, &["storage:128"]);
    assert!(value(Some("one"))(&one.act(vec![get("k")])[0]));
    assert!(value(None)(&one.act(vec![get("l")])[0]));
    assert!(data.path().join(format!("plugins/{ID}.kv")).is_file());
    assert!(
        !data
            .path()
            .join("plugins/tools.starorg.othertest.kv")
            .exists()
    );
    // A file of another form fails every call and stays.
    one.stop();
    let file = data.path().join(format!("plugins/{ID}.kv"));
    std::fs::write(&file, "other").unwrap();
    let mut one = Rig::new(&s, &a, &["storage:128"]);
    assert_eq!(
        one.act(vec![set("k", "v")]),
        [store_failed(StoreFailClass::Io)]
    );
    one.stop();
    assert_eq!(std::fs::read(&file).unwrap(), b"other");
}

/// A plugin that asks for its biggest value again and again does not fill the app's memory.
#[test]
fn answers_that_wait_are_bounded_by_size() {
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    let mut one = Rig::new(&s, &slot(ID, DEFAULT_SENT_PER_DAY), &["storage:1048576"]);
    let big = "v".repeat(1_000_000);
    assert!(one.act(vec![set("k", &big)]).is_empty());
    let seen = one.act(vec![get("k"); 31]);
    let came = seen.iter().filter(|e| value(Some(&big))(e)).count();
    assert_eq!(came, 8);
    let refused = EventKind::StoreFailed {
        id: Some(1),
        class: StoreFailClass::RateLimited,
    };
    assert_eq!(seen.iter().filter(|e| **e == refused).count(), 31 - 8);
    // There is room again.
    assert!(value(Some(&big))(&one.act(vec![get("k")])[0]));
}

#[test]
fn storage_writes_are_held() {
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    let a = slot(ID, DEFAULT_SENT_PER_DAY);
    let file = data.path().join(format!("plugins/{ID}.kv"));
    let usage = s.kept(&a).usage;
    let writes = || {
        let left = (0..).find(|n| !usage.write_file(*n, usage::today()));
        left.unwrap()
    };
    // `write_file(n)` counts when fewer than n were made: ask with a cap that is reached.
    assert_eq!(writes(), 0);
    let mut one = Rig::new(&s, &a, &["storage:1024"]);
    let on_disk = |text: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while std::fs::read_to_string(&file).is_ok_and(|t| t.contains(text)) == text.is_empty() {
            assert!(Instant::now() < end, "{text}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let _ = one.act(vec![set("k", "first")]);
    on_disk("k=first");
    // The next ones wait for the 5 s, and are one write.
    for v in ["b", "c", "d"] {
        let _ = one.act(vec![set("k", v)]);
    }
    one.pass(Duration::from_secs(4));
    on_disk("k=first");
    one.pass(Duration::from_secs(1));
    on_disk("k=d");
    // The same value writes nothing.
    std::fs::remove_file(&file).unwrap();
    let _ = one.act(vec![set("k", "d")]);
    one.pass(Duration::from_secs(6));
    assert!(!file.exists());
    // A stop writes at once.
    let _ = one.act(vec![set("k", "e")]);
    one.pass(Duration::from_secs(6));
    let _ = one.act(vec![set("k", "f")]);
    one.stop();
    on_disk("k=f");
    // 30 changes a minute, a restart in between or not: 7 were asked for.
    let mut one = Rig::new(&s, &a, &["storage:1024"]);
    let now = Instant::now();
    let rate = s.kept(&a).changes;
    while lock(&rate).take(now) {}
    assert_eq!(
        one.act(vec![set("k", "g")]),
        [store_failed(StoreFailClass::RateLimited)]
    );
    assert!(value(Some("f"))(&one.act(vec![get("k")])[0]), "reads go on");
    one.pass(Duration::from_secs(60));
    // 512 writes a day.
    while usage.write_file(storage::WRITES_PER_DAY, usage::today()) {}
    assert_eq!(
        one.act(vec![set("k", "g")]),
        [store_failed(StoreFailClass::RateLimited)]
    );
    assert!(value(Some("f"))(&one.act(vec![get("k")])[0]));
}

// --- Requests --------------------------------------------------------------------------------

fn request(id: u32, host: &str, path: &str) -> Action {
    Action::NetRequest {
        id,
        host: Opaque(host.into()),
        method: HttpMethod::Get,
        path: Opaque(path.into()),
        content_type: None,
        authorization: None,
        body: None,
    }
}

fn answers(t: starorg_plugin_net::Ticket) -> Result<HttpAnswer, PostFailure> {
    drop(t);
    Ok(HttpAnswer {
        status: 200,
        body: "made up".into(),
    })
}

fn refused_address(t: starorg_plugin_net::Ticket) -> Result<HttpAnswer, PostFailure> {
    drop(t);
    Err(PostFailure::Address(CheckError::Refused(
        Refusal::NotPublic,
    )))
}

type Send = fn(starorg_plugin_net::Ticket) -> Result<HttpAnswer, PostFailure>;

fn net_rig(s: &Services, slot: &SlotDef, grants: &[&str], send: Send) -> Rig {
    Rig::with(s, slot, grants, |mut all| {
        let kept = s.kept(slot);
        all.retain(|s| s.name() != "net");
        let net = NetService::new(kept.net, kept.usage, slot.sent_per_day);
        all.insert(0, Box::new(net.with_server(s.server(slot)).sending(send)));
        all
    })
}

/// Waits for the answers of the threads.
pub fn next(rig: &mut Rig, n: usize) -> Vec<EventKind> {
    let end = Instant::now() + Duration::from_secs(20);
    let mut seen = Vec::new();
    while seen.len() < n {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
        seen.extend(rig.seen());
    }
    seen
}

fn http_failed(id: u32, class: HttpFailClass) -> EventKind {
    EventKind::HttpFailed { id, class }
}

#[test]
fn a_request_needs_its_grant_and_brings_one_answer() {
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    let a = slot(ID, DEFAULT_SENT_PER_DAY);
    let grants = ["net:api.example.org", "net:hooks.example.com/in/abc/"];
    let mut rig = net_rig(&s, &a, &grants, answers);
    lock(&rig.script.say).push(request(1, "api.example.org", "/x"));
    rig.pass(Duration::from_millis(50));
    assert_eq!(
        next(&mut rig, 1),
        [EventKind::Http {
            id: 1,
            status: 200,
            body: Opaque("made up".into())
        }]
    );
    for (host, path) in [
        ("other.example.org", "/x"),
        ("hooks.example.com", "/in/abd/"),
        ("hooks.example.com", "/in/abc/../x"),
    ] {
        assert_eq!(
            rig.act(vec![request(2, host, path)]),
            [http_failed(2, HttpFailClass::Refused)]
        );
    }
    assert_eq!(rig.control.counts().denied[&("net", "refused")], 3);
    // Only the first one counts as sent.
    let sent = s.sent_today(&a).0;
    assert!((80..200).contains(&sent), "{sent}");
    rig.stop();
    // Nothing connected, nothing sent.
    let mut rig = net_rig(&s, &a, &grants, refused_address);
    lock(&rig.script.say).push(request(3, "api.example.org", "/x"));
    rig.pass(Duration::from_millis(50));
    assert_eq!(
        next(&mut rig, 1),
        [http_failed(3, HttpFailClass::AddressRefused)]
    );
    assert_eq!(s.sent_today(&a).0, sent);
    // Without the grant no service sees it.
    rig.stop();
    let mut rig = net_rig(&s, &a, &["storage:64"], answers);
    assert!(
        rig.act(vec![request(4, "api.example.org", "/x")])
            .is_empty()
    );
    assert_eq!(rig.control.counts().denied[&("action", "net_request")], 1);
}

/// Says which host it went to: a test's answer, as no server would know the plugin does not.
fn echoes(t: starorg_plugin_net::Ticket) -> Result<HttpAnswer, PostFailure> {
    Ok(HttpAnswer {
        status: 200,
        body: t.request().host.clone(),
    })
}

fn redirects(t: starorg_plugin_net::Ticket) -> Result<HttpAnswer, PostFailure> {
    drop(t);
    Err(PostFailure::Redirect)
}

const STAND_IN: &str = "user-server.invalid";

/// Spec 22.15.13: the stand-in goes to the address the user entered and to nowhere else, named
/// hosts work beside it, and the plugin cannot find the address out.
#[test]
fn a_request_to_the_stand_in_goes_to_the_users_server() {
    const MINE: &str = "a-quite-long-name.users.example.org";
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    let a = slot(ID, DEFAULT_SENT_PER_DAY);
    let grants = ["net:api.example.org", "user_server"];
    let refused = |id| [http_failed(id, HttpFailClass::Refused)];
    let body = |e: &[EventKind]| match e {
        [EventKind::Http { body, .. }] => body.0.clone(),
        other => panic!("{other:?}"),
    };
    // No address yet: it runs, its named host works, and nothing goes to the stand-in.
    let mut rig = net_rig(&s, &a, &grants, echoes);
    assert_eq!(rig.act(vec![request(1, STAND_IN, "/x")]), refused(1));
    rig.act(vec![request(2, "api.example.org", "/x")]);
    rig.stop();
    let named = s.sent_today(&a).0;

    let mine = ServerAddress::parse(MINE).unwrap();
    s.set_server(&a, Some(&mine)).unwrap();
    let mut rig = net_rig(&s, &a, &grants, echoes);
    let ask = |rig: &mut Rig, id, host| {
        let told = rig.act(vec![request(id, host, "/x")]);
        if told.is_empty() { next(rig, 1) } else { told }
    };
    assert_eq!(body(&ask(&mut rig, 3, STAND_IN)), MINE);
    // The count does not say how long the address is.
    let more = (STAND_IN.len() - "api.example.org".len()) as u64;
    assert_eq!(s.sent_today(&a).0 - named, named + more);
    assert_eq!(
        body(&ask(&mut rig, 4, "api.example.org")),
        "api.example.org"
    );
    // Its real name is refused like any other: a guess that is right reads as a wrong one.
    for host in [MINE, "other.example.org"] {
        assert_eq!(rig.act(vec![request(5, host, "/x")]), refused(5));
    }
    rig.stop();
    // Not without the grant, whatever address is kept.
    let mut rig = net_rig(&s, &a, &grants[..1], echoes);
    assert_eq!(rig.act(vec![request(6, STAND_IN, "/x")]), refused(6));
    rig.stop();

    // What failed says nothing of the address, nor that its name leads into a local network.
    let sent = s.sent_today(&a).0;
    let mut rig = net_rig(&s, &a, &grants, refused_address);
    assert_eq!(
        ask(&mut rig, 7, STAND_IN),
        [http_failed(7, HttpFailClass::Network)]
    );
    assert_eq!(s.sent_today(&a).0, sent, "nothing was sent");
    assert_eq!(
        ask(&mut rig, 8, "api.example.org"),
        [http_failed(8, HttpFailClass::AddressRefused)]
    );
    rig.stop();
    let mut end = net_rig(&s, &a, &grants, redirects);
    assert_eq!(
        ask(&mut end, 9, STAND_IN),
        [http_failed(9, HttpFailClass::Redirect)]
    );
    end.stop();
    for rig in [&rig, &end] {
        let log = lock(&rig.audit).join("\n");
        for text in [rig.told(), log, format!("{:?}", rig.control.counts())] {
            assert!(!text.contains("users.example.org"), "{text}");
        }
    }
}

/// The file holds one host name; anything else in it is no address.
#[test]
fn a_kept_address_is_checked_again() {
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    let (a, b) = (slot(ID, 1000), slot("tools.starorg.othertest", 1000));
    let mine = ServerAddress::parse("https://Me.Example.org/a?b=c").unwrap();
    s.set_server(&a, Some(&mine)).unwrap();
    let file = data.path().join(format!("plugins/servers/{ID}.txt"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "me.example.org");
    assert_eq!(s.server(&a), Some(mine));
    assert_eq!(s.server(&b), None);
    for bad in [
        "",
        "192.0.2.7",
        "localhost",
        "Me.example.org",
        "me.example.org\n",
        STAND_IN,
    ] {
        std::fs::write(&file, bad).unwrap();
        assert_eq!(s.server(&a), None, "{bad:?}");
    }
    s.set_server(&a, None).unwrap();
    assert!(!file.exists());
    s.forget_server(&a).unwrap();
}

#[test]
fn sent_count_survives_a_restart() {
    let data = tempfile::tempdir().unwrap();
    let a = slot(ID, 250);
    let grants = ["net:api.example.org"];
    let ask = |rig: &mut Rig| {
        lock(&rig.script.say).push(request(1, "api.example.org", "/x"));
        rig.pass(Duration::from_millis(50));
        next(rig, 1).remove(0)
    };
    let limited = http_failed(1, HttpFailClass::RateLimited);
    let s = services(data.path());
    let mut rig = net_rig(&s, &a, &grants, answers);
    assert!(matches!(ask(&mut rig), EventKind::Http { .. }));
    let sent = s.sent_today(&a);
    assert_eq!(sent.1, 250);
    // A change of the grants.
    rig.control
        .regrant(Granted::parse(&["net:api.example.org", "storage:64"]).unwrap())
        .unwrap();
    rig.settle();
    assert!(matches!(ask(&mut rig), EventKind::Http { .. }));
    assert_eq!(ask(&mut rig), limited, "a third is over the 250 bytes");
    rig.stop();
    // Another start, and another run of the app.
    let mut rig = net_rig(&s, &a, &grants, answers);
    assert_eq!(ask(&mut rig), limited);
    rig.stop();
    drop((rig, s));
    let s = services(data.path());
    assert_eq!(s.sent_today(&a).0, 2 * sent.0);
    let mut rig = net_rig(&s, &a, &grants, answers);
    assert_eq!(ask(&mut rig), limited);
    rig.stop();
    // What an uninstall takes away is not this file.
    let file = data.path().join(format!("plugins/usage/{ID}.json"));
    std::fs::write(&file, "damaged").unwrap();
    drop((rig, s));
    let s = services(data.path());
    assert_eq!(s.sent_today(&a), (250, 250), "used up for today");
    let mut rig = net_rig(&s, &a, &grants, answers);
    assert_eq!(ask(&mut rig), limited);
}

#[test]
fn a_new_day_starts_a_new_count_and_an_older_one_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("u/x.json");
    let u = Usage::new(Some(path.clone()));
    assert!(u.send(60, 100, 10));
    assert!(!u.send(60, 100, 10));
    assert!(!u.send(60, 100, 9), "the clock was set back");
    assert_eq!(u.sent(10), 60);
    u.unsent(10, 10);
    assert_eq!(u.sent(10), 50);
    u.save();
    assert_eq!(Usage::new(Some(path.clone())).sent(10), 50);
    assert_eq!(Usage::new(Some(path.clone())).sent(11), 0);
    // A day the clock was once wrong on does not lock the plugin out until then.
    std::fs::write(&path, r#"{"day":90000,"sent":70,"writes":1}"#).unwrap();
    let u = Usage::new(Some(path.clone()));
    assert_eq!((u.sent(10), u.sent(11), u.sent(12)), (70, 70, 0));
    // Not readable: used up today, free tomorrow.
    for bad in [
        "",
        "{}",
        r#"{"day":10,"sent":-1,"writes":0}"#,
        r#"{"day":10,"sent":1,"writes":0,"x":1}"#,
    ] {
        std::fs::write(&path, bad).unwrap();
        let u = Usage::new(Some(path.clone()));
        assert!(!u.send(1, 100, 10), "{bad}");
        assert!(!u.write_file(512, 10));
        assert!(u.send(1, 100, 11));
    }
    // Held by another program for a moment: waited for, not a day used up.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::write(&path, r#"{"day":10,"sent":70,"writes":1}"#).unwrap();
        let mut how = std::fs::OpenOptions::new();
        let held = how.read(true).share_mode(0).open(&path).unwrap();
        let free = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(held);
        });
        assert_eq!(Usage::new(Some(path.clone())).sent(10), 70);
        free.join().unwrap();
    }
    // At most one write in 10 s.
    let u = Usage::new(Some(dir.path().join("u/y.json")));
    assert_eq!(u.due(), None);
    assert!(u.send(1, 100, 10_000));
    assert!(u.due().unwrap() <= Instant::now());
    u.save();
    assert!(u.send(1, 100, 10_000));
    assert!(u.due().unwrap() > Instant::now() + Duration::from_secs(9));
}

#[test]
fn a_rate_is_per_minute() {
    let t = Instant::now();
    let mut r = Rate::new(2);
    assert!(r.take(t) && r.take(t) && !r.take(t + Duration::from_secs(59)));
    assert!(r.take(t + Duration::from_secs(60)));
}

// --- Live values -----------------------------------------------------------------------------

fn value_set(values: &[(&str, serde_json::Value)]) -> Action {
    let entry = |(name, v): &(&str, serde_json::Value)| ValueEntry {
        name: Opaque((*name).into()),
        v: Opaque(v.clone()),
    };
    Action::ValueSet {
        values: values.iter().map(entry).collect(),
    }
}

/// Every way an instance ends takes its values away before another starts.
#[test]
fn values_clear_when_the_instance_ends() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let s1 = slot(ID, 1000);
    let done = |n: u64| Some(Reading::Value(PluginValue::Count(n)));
    let read = |name: &str| {
        let id = format!("plugin.sandboxtest.{name}");
        s.values().latest().1.get(&id).cloned()
    };
    assert_eq!(read("done"), None);

    // A stop: switched off, blocked and updated are all one.
    let mut r = Rig::new(&s, &s1, &["values:2"]);
    assert_eq!(read("done"), Some(Reading::NotSet));
    let v = json!("made\u{200b} up");
    assert!(
        r.act(vec![value_set(&[("done", json!(3)), ("note", v)])])
            .is_empty()
    );
    assert_eq!(read("done"), done(3));
    assert_eq!(
        read("note"),
        Some(Reading::Value(PluginValue::Text("made up".into())))
    );
    r.stop();
    assert!(s.values().latest().1.is_empty());

    // Other grants: a fresh instance, whose values are not set.
    let mut r = Rig::new(&s, &s1, &["values:2"]);
    r.act(vec![value_set(&[("done", json!(4))])]);
    assert_eq!(read("done"), done(4));
    let more = Granted::parse(&["values:2", "storage:1024"]).unwrap();
    r.control.regrant(more).unwrap();
    r.settle();
    assert_eq!(read("done"), Some(Reading::NotSet));

    // A runner that is dropped without a stop, as after a panic.
    r.act(vec![value_set(&[("done", json!(5))])]);
    assert_eq!(read("done"), done(5));
    drop(r);
    assert!(s.values().latest().1.is_empty());

    // Fewer than the package declares were agreed to: the rest is not there.
    let r = Rig::new(&s, &s1, &["values:1"]);
    assert_eq!(s.values().latest().1.len(), 1);
    drop(r);
    // And without the grant there is none.
    let mut r = Rig::new(&s, &s1, &["storage:1024"]);
    r.act(vec![value_set(&[("done", json!(1))])]);
    assert!(s.values().latest().1.is_empty());
    assert!(lock(&r.audit).iter().any(|l| l == "action:value_set"));
    r.stop();
}

/// More than 20 in a second, more than 16 in one, unknown names and wrong values: dropped or
/// N/A, counted, and the plugin goes on.
#[test]
fn value_sets_beyond_the_rate_are_counted() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let mut r = Rig::new(&s, &slot(ID, 1000), &["values:2"]);
    let sets = |from: u64, n: u64| -> Vec<Action> {
        (from..from + n)
            .map(|n| value_set(&[("done", json!(n))]))
            .collect()
    };
    r.act(sets(0, 25));
    let read = || {
        s.values()
            .latest()
            .1
            .get("plugin.sandboxtest.done")
            .cloned()
    };
    assert_eq!(read(), Some(Reading::Value(PluginValue::Count(19))));
    let over = lock(&r.audit)
        .iter()
        .filter(|l| *l == "values:rate")
        .count();
    assert_eq!(over, 5);
    r.pass(Duration::from_secs(1));
    let many: Vec<_> = (0..18).map(|n| ("done", json!(n))).collect();
    r.act(vec![
        value_set(&many),
        value_set(&[("other", json!(1)), ("done", json!("x"))]),
    ]);
    assert_eq!(read(), Some(Reading::NotAvailable));
    r.stop();
    let counts = "values: [(\"undeclared\", 1), (\"refused\", 1), (\"over\", 2)]";
    assert!(lock(&r.audit).iter().any(|l| l == counts), "{:?}", r.audit);
}
