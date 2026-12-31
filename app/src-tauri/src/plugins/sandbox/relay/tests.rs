//! The relay host with a hostile or a well-behaved plugin behind it. The guests are scripts in
//! this file, run by the real runner beside the real service; the relay is a small server on
//! 127.0.0.1. No keyring, no browser, no other address. Every value is made up.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use starorg_core::config::{Config, RelayOnStart, RelayPrefs, RelayResume};
use starorg_core::relay_plugin::{
    relay_plugin_prefs, relay_plugin_secrets, update_relay_plugin_prefs,
};
use starorg_plugin_api::Manifest;
use starorg_plugin_api::wasm::{
    Action, Event, EventKind, HttpFailClass, HttpRoute, Mode, Opaque, SecretName, SignInOutcome,
    StopReason as Reason,
};
use starorg_plugin_host::sandbox::{
    Answered, Control, Ended, Failure, Fault, Granted, Guest, Interrupt, Runner, RunnerParts,
    StatusBoard, SystemClock, Totals, run,
};
use starorg_relay::{ClientToken, Group, MyRooms, RelayAddress, Selection, Status, TeamLink};
use tungstenite::protocol::CloseFrame;
use tungstenite::{Message, WebSocket};

use super::service::RelayService;
use super::*;
use crate::contract::relay::{RelayAnswer, RelaySettings, RelaySettingsRequest, RelayTokenRequest};
use crate::contract::types::LogLevel;
use crate::relay::fake::{EXPIRED, TOKEN};
use crate::telemetry::RelayFeed;
use crate::tokens::{DeleteError, MemoryStore, Slot};

const ROOM_ID: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "made-up-room-pass";
const LONG: Duration = Duration::from_secs(20);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + LONG;
    while !done() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// [`TOKEN`] with another made-up signature: a new sign-in of the same account.
pub(in crate::plugins::sandbox) fn another_token() -> String {
    let (head, _) = TOKEN.rsplit_once('.').unwrap();
    format!("{head}.b3RoZXItc3ludGhldGlj")
}

/// Long enough for what must not happen.
fn a_while() {
    std::thread::sleep(Duration::from_millis(400));
}

// --- The relay ---------------------------------------------------------------------------------

pub(in crate::plugins::sandbox) enum Say {
    Text(String),
    Close(u16, &'static str),
}

#[derive(Default)]
struct Told {
    /// Sockets that were upgraded, and how many of them are gone.
    conns: AtomicUsize,
    gone: AtomicUsize,
    /// Every text, with the number of its connection.
    texts: Mutex<Vec<(usize, String)>>,
    /// Head and body of every other request.
    requests: Mutex<Vec<String>>,
    /// Status and body for the next ones.
    answer: Mutex<(u16, String)>,
    say: Mutex<VecDeque<Say>>,
    /// Requests are read and not answered yet.
    held: AtomicBool,
    over: AtomicBool,
}

pub(in crate::plugins::sandbox) struct Relay {
    pub(in crate::plugins::sandbox) port: u16,
    told: Arc<Told>,
}

impl Relay {
    pub(in crate::plugins::sandbox) fn new() -> Relay {
        Self::on(0)
    }

    /// At this port, as a relay that comes back; 0: any.
    pub(in crate::plugins::sandbox) fn on(port: u16) -> Relay {
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let told = Arc::new(Told::default());
        *lock(&told.answer) = (404, "{}".into());
        let t = told.clone();
        std::thread::spawn(move || {
            while !t.over.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let t = t.clone();
                        std::thread::spawn(move || serve(stream, &t));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(3)),
                }
            }
        });
        Relay { port, told }
    }

    pub(in crate::plugins::sandbox) fn address(&self) -> String {
        format!("ws://127.0.0.1:{}", self.port)
    }

    pub(in crate::plugins::sandbox) fn conns(&self) -> usize {
        self.told.conns.load(Ordering::SeqCst)
    }

    pub(in crate::plugins::sandbox) fn open(&self) -> usize {
        self.conns() - self.told.gone.load(Ordering::SeqCst)
    }

    pub(in crate::plugins::sandbox) fn texts(&self) -> Vec<String> {
        lock(&self.told.texts)
            .iter()
            .map(|(_, t)| t.clone())
            .collect()
    }

    pub(in crate::plugins::sandbox) fn texts_of(&self, no: usize) -> Vec<String> {
        let texts = lock(&self.told.texts);
        let of = texts.iter().filter(|(n, _)| *n == no);
        of.map(|(_, t)| t.clone()).collect()
    }

    /// The relay is gone, its connections with it.
    pub(in crate::plugins::sandbox) fn end(&self) {
        self.told.over.store(true, Ordering::SeqCst);
    }

    pub(in crate::plugins::sandbox) fn say(&self, what: Say) {
        lock(&self.told.say).push_back(what);
    }

    pub(in crate::plugins::sandbox) fn requests(&self) -> Vec<String> {
        lock(&self.told.requests).clone()
    }

    pub(in crate::plugins::sandbox) fn answer(&self, status: u16, body: &str) {
        *lock(&self.told.answer) = (status, body.into());
    }

    /// Whether the answers wait.
    fn hold(&self, on: bool) {
        self.told.held.store(on, Ordering::SeqCst);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.end();
    }
}

fn serve(stream: TcpStream, told: &Told) {
    stream.set_nonblocking(false).unwrap();
    let mut head = [0u8; 4];
    let end = Instant::now() + LONG;
    while stream.peek(&mut head).unwrap_or(0) < 4 {
        if Instant::now() > end {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut line = [0u8; 8];
    let n = stream.peek(&mut line).unwrap_or(0);
    if line[..n].starts_with(b"GET /ws ") {
        let Ok(ws) = tungstenite::accept(stream) else {
            return;
        };
        let no = told.conns.fetch_add(1, Ordering::SeqCst) + 1;
        talk(ws, no, told);
        told.gone.fetch_add(1, Ordering::SeqCst);
        return;
    }
    let mut stream = stream;
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    let whole = |got: &[u8]| {
        let text = String::from_utf8_lossy(got).to_string();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return false;
        };
        let len = head.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())?
        });
        body.len() >= len.unwrap_or(0)
    };
    while !whole(&got) {
        match stream.read(&mut buf) {
            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
            _ => return,
        }
    }
    lock(&told.requests).push(String::from_utf8_lossy(&got).to_string());
    while told.held.load(Ordering::SeqCst) && !told.over.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(3));
    }
    let (status, body) = lock(&told.answer).clone();
    let _ = write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn talk(mut ws: WebSocket<TcpStream>, no: usize, told: &Told) {
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(5)))
        .unwrap();
    while !told.over.load(Ordering::SeqCst) {
        let next = lock(&told.say).pop_front();
        let sent = match next {
            Some(Say::Text(t)) => ws.send(Message::text(t)),
            Some(Say::Close(code, reason)) => ws.close(Some(CloseFrame {
                code: code.into(),
                reason: reason.into(),
            })),
            None => Ok(()),
        };
        if sent.is_err() {
            return;
        }
        match ws.read() {
            Ok(Message::Text(t)) => lock(&told.texts).push((no, t.as_str().into())),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
    }
}

// --- The plugin --------------------------------------------------------------------------------

type Handler = Box<dyn FnMut(&EventKind) -> Vec<Action> + Send>;

/// A plugin as a script: what it does at an event, and what the test has it do.
#[derive(Default)]
struct Script {
    starts: AtomicUsize,
    /// Every event but its timer, with the number of the instance.
    seen: Mutex<Vec<(usize, EventKind)>>,
    todo: Mutex<VecDeque<Vec<Action>>>,
    on: Mutex<Option<Handler>>,
}

struct ScriptGuest(Arc<Script>);

struct NoInterrupt;
impl Interrupt for NoInterrupt {
    fn raise(&self) {}
}

impl ScriptGuest {
    fn take(&self, kind: &EventKind) -> Vec<Action> {
        let mut out = match kind {
            EventKind::Timer { .. } => lock(&self.0.todo).pop_front().unwrap_or_default(),
            _ => {
                let no = self.0.starts.load(Ordering::SeqCst);
                lock(&self.0.seen).push((no, kind.clone()));
                match &mut *lock(&self.0.on) {
                    Some(on) => on(kind),
                    None => Vec::new(),
                }
            }
        };
        out.push(Action::TimerSet {
            slot: 0,
            after_ms: 50,
        });
        out
    }
}

impl Guest for ScriptGuest {
    fn arm(&mut self, _: &Granted) -> Result<Arc<dyn Interrupt>, Failure> {
        Ok(Arc::new(NoInterrupt))
    }
    fn start(&mut self, event: &Event) -> Result<Answered, Fault> {
        // What a plugin would be given: the event passes the interface's own rules.
        event.head_json().expect("a start the plugin can read");
        self.0.starts.fetch_add(1, Ordering::SeqCst);
        Ok(Ok(self.take(&event.kind)))
    }
    fn send(&mut self, event: &Event) -> Result<Answered, Fault> {
        event.head_json().expect("an event the plugin can read");
        Ok(Ok(self.take(&event.kind)))
    }
    fn end(&mut self) {}
}

fn text(t: &str) -> Action {
    Action::WsSend {
        text: Opaque(t.into()),
    }
}

fn status(s: &str) -> Action {
    let json = format!("{{\"t\":\"status\",{s}}}");
    Action::parse(json.as_bytes()).unwrap()
}

/// The renewal failed, as the plugin says it.
fn status_failed() -> Action {
    status(r#""state":"needs_sign_in","reason":"rejected""#)
}

fn post(id: u32, route: HttpRoute, verifier: Option<&str>) -> Action {
    Action::HttpPost {
        id,
        route,
        verifier: verifier.map(|v| Opaque(v.to_string())),
    }
}

fn keep(value: &str) -> Action {
    Action::SecretSet {
        name: SecretName::Token,
        value: Opaque(value.into()),
    }
}

/// Connects at its start, greets, and is connected with the relay's first text.
fn well_behaved(kind: &EventKind) -> Vec<Action> {
    match kind {
        EventKind::Start { mode, .. } if *mode != Some(Mode::Idle) => vec![Action::WsOpen {}],
        EventKind::WsOpen {} => vec![text("hello")],
        EventKind::WsText { .. } => {
            vec![status(r#""state":"connected","member":"Test Pilot""#)]
        }
        EventKind::Frame { body } => vec![text(&body.0)],
        _ => Vec::new(),
    }
}

// --- The app -----------------------------------------------------------------------------------

/// A keyring in memory that counts who asks.
#[derive(Default)]
struct Keyring {
    kept: MemoryStore,
    reads: AtomicUsize,
}

impl TokenStore for Keyring {
    fn get(
        &self,
        slot: Slot,
    ) -> Result<Option<(String, crate::contract::types::TokenStoreKind)>, String> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.kept.get(slot)
    }
    fn set(
        &self,
        slot: Slot,
        token: &str,
    ) -> Result<crate::contract::types::TokenStoreKind, String> {
        self.kept.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        self.kept.delete(slot)
    }
}

struct App {
    dir: tempfile::TempDir,
    host: RelayHost,
    keyring: Arc<Keyring>,
    /// What the browser was asked to open.
    browser: Arc<Mutex<Vec<String>>>,
}

impl App {
    fn new() -> App {
        Self::over(tempfile::tempdir().unwrap(), Arc::new(SystemResolver))
    }

    fn over(dir: tempfile::TempDir, resolver: Arc<dyn Resolve>) -> App {
        let keyring = Arc::new(Keyring::default());
        let browser = Arc::new(Mutex::new(Vec::new()));
        let opened = browser.clone();
        let dirs = AppDirs::under(dir.path());
        let host = host_over(
            &dirs,
            dir.path().join("tokens"),
            keyring.clone(),
            Arc::new(move |url| {
                lock(&opened).push(url.to_string());
                Ok(())
            }),
            resolver,
        );
        App {
            dir,
            host,
            keyring,
            browser,
        }
    }

    fn dirs(&self) -> AppDirs {
        AppDirs::under(self.dir.path())
    }

    fn prefs(&self) -> RelayPrefs {
        relay_plugin_prefs(&Config::load(&self.dirs()).unwrap())
    }

    /// As the plugin's slot says it when the plugin may run.
    fn gate(&self, open: bool) {
        self.host.set_gate(PackageState::Ready, open);
        self.host.join_starts();
    }

    fn live(&self) {
        self.host.note_telemetry_on(true);
        self.host.feed(RelayFeed::Link(true));
        self.host.join_starts();
    }

    fn save(&self, s: &RelaySettings, password: Option<&str>) {
        self.host
            .set_settings(RelaySettingsRequest {
                settings: s.clone(),
                password: password.map(str::to_string),
            })
            .unwrap();
    }

    fn sign_in(&self, token: &str) {
        let token = token.to_string();
        self.host.paste_token(RelayTokenRequest { token }).unwrap();
    }

    fn status(&self) -> Status {
        // As the page reads it: the watcher looks five times a second.
        self.host.settled_status().publisher
    }

    fn frame(&self, ship: &str) {
        let f = json!({"vehicle": {"state": {"class_name": ship, "health": 0.75}},
            "player": {"handle": "Canary_Handle"}});
        self.host.feed(RelayFeed::Frame(Arc::new(f)));
    }
}

pub(in crate::plugins::sandbox) fn sharing(relay: &str) -> RelaySettings {
    RelaySettings {
        enabled: true,
        address: relay.into(),
        room: "alpha".into(),
        groups: Selection::none().with(Group::Ship).with(Group::Pilot),
        ..RelaySettings::default()
    }
}

/// The app with the plugin running.
struct Rig {
    app: App,
    relay: Relay,
    script: Arc<Script>,
    control: Control,
    denied: Arc<Mutex<Vec<String>>>,
    thread: Option<std::thread::JoinHandle<Ended>>,
}

impl Rig {
    fn new(on: impl FnMut(&EventKind) -> Vec<Action> + Send + 'static) -> Rig {
        let app = App::new();
        let script = Arc::new(Script::default());
        *lock(&script.on) = Some(Box::new(on));
        let denied = Arc::new(Mutex::new(Vec::new()));
        let d = denied.clone();
        let stub = Manifest::parse(include_str!("plugin.toml")).unwrap();
        let link = app.host.slot().unwrap().clone();
        let board = StatusBoard::new(|| {});
        let (runner, control) = Runner::new(RunnerParts {
            rank: 0,
            totals: Totals::new(),
            granted: Granted::parse(&Granted::asked(&stub)).unwrap(),
            guest: Box::new(ScriptGuest(script.clone())),
            services: vec![Box::new(RelayService::new(link.clone()))],
            status: board.clone(),
            clock: Arc::new(SystemClock),
            random: Box::new(super::super::plugin::random),
            app_version: "2.3.0".into(),
            options: std::collections::BTreeMap::default(),
            on_denied: Arc::new(move |scope, what| lock(&d).push(format!("{scope} {what}"))),
        })
        .unwrap();
        let no = link.attach(control.clone(), board);
        let thread = std::thread::spawn(move || {
            let ended = run(runner);
            link.detach(no);
            ended
        });
        app.gate(true);
        Rig {
            app,
            relay: Relay::new(),
            script,
            control,
            denied,
            thread: Some(thread),
        }
    }

    /// Sharing with the relay on this PC, everything set.
    fn sharing(on: impl FnMut(&EventKind) -> Vec<Action> + Send + 'static) -> Rig {
        let r = Rig::new(on);
        r.app.live();
        r.app.save(&sharing(&r.relay.address()), Some(PASSWORD));
        r.app.host.confirm_address(false, true).unwrap();
        r.app.sign_in(TOKEN);
        r
    }

    /// [`Self::sharing`], and the relay let it in.
    fn connected() -> Rig {
        let r = Rig::sharing(well_behaved);
        r.let_in(1);
        r
    }

    /// [`Self::connected`], then See my team on too: the second connection.
    fn receiving() -> Rig {
        let r = Rig::connected();
        let s = RelaySettings {
            team: true,
            ..sharing(&r.relay.address())
        };
        r.app.save(&s, None);
        until("it receives", || r.last_start().0 == Mode::PublishReceive);
        // The first may still be open for a moment.
        until("the second socket alone", || {
            r.relay.conns() == 2 && r.relay.open() == 1
        });
        r.let_in(2);
        r
    }

    /// The relay welcomes connection `n`.
    fn let_in(&self, n: usize) {
        until("the hello", || {
            lock(&self.relay.told.texts).iter().any(|(c, _)| *c == n)
        });
        self.relay.say(Say::Text(
            json!({"op": "welcome", "caps": ["room_id"], "room_id": ROOM_ID}).to_string(),
        ));
        until("connected", || {
            matches!(self.app.status(), Status::Connected { .. })
        });
    }

    fn act(&self, actions: Vec<Action>) {
        lock(&self.script.todo).push_back(actions);
        until("the plugin did it", || lock(&self.script.todo).is_empty());
        // And the runner carried it out: its next event comes after that.
        let events = self.control.counts().events;
        until("carried out", || self.control.counts().events > events);
    }

    fn denied(&self, what: &str) -> bool {
        lock(&self.denied).iter().any(|d| d == what)
    }

    fn starts(&self) -> usize {
        self.script.starts.load(Ordering::SeqCst)
    }

    /// The events of instance `no`.
    fn seen(&self, no: usize) -> Vec<EventKind> {
        let seen = lock(&self.script.seen);
        let of = seen.iter().filter(|(n, _)| *n == no);
        of.map(|(_, k)| k.clone()).collect()
    }

    /// Mode, room id and token of the last start.
    fn last_start(&self) -> (Mode, Option<String>, Option<String>) {
        let seen = lock(&self.script.seen);
        let last = seen.iter().rev().find_map(|(_, k)| match k {
            EventKind::Start {
                mode,
                settings,
                secrets,
                ..
            } => Some((
                mode.unwrap(),
                settings.as_ref().and_then(|s| Some(s.room_id.clone()?.0)),
                secrets.as_ref().and_then(|s| Some(s.token.clone()?.0)),
            )),
            _ => None,
        });
        last.unwrap()
    }

    /// The reasons of the stops so far.
    fn stops(&self) -> Vec<Reason> {
        let seen = lock(&self.script.seen);
        let stops = seen.iter().filter_map(|(_, k)| match k {
            EventKind::Stop { reason } => Some(*reason),
            _ => None,
        });
        stops.collect()
    }

    fn log(&self) -> String {
        let lines = self.app.host.take_log();
        lines.into_iter().map(|(_, l)| l + "\n").collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.control.stop(Reason::AppExit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const A_TEAM: &str = r#"{"t":"team","link":"live","me":"Test Pilot","count":1,
    "members":[],"fleet":[],"squads":[],"pulses":{"downs":0,"deads":0,"helps":0}}"#;

fn a_team() -> Action {
    Action::parse(A_TEAM.as_bytes()).unwrap()
}

// --- A share -----------------------------------------------------------------------------------

/// Start sharing to a frame at the relay: only the chosen groups leave, and the plugin itself
/// never had the rest.
#[test]
fn a_share_goes_through_the_plugin() {
    let r = Rig::connected();
    let (mode, room_id, token) = r.last_start();
    assert_eq!((mode, room_id), (Mode::Publish, None));
    assert_eq!(token.as_deref(), Some(TOKEN));
    assert_eq!(
        r.app.status(),
        Status::Connected {
            room: "alpha".into(),
            member: Some("Test Pilot".into()),
            members: None
        }
    );
    let raw = starorg_share::filter::tests::stuffed_frame();
    r.app.host.feed(RelayFeed::Frame(Arc::new(raw)));
    r.app.host.feed(RelayFeed::GameLog(
        json!({"own_ship": {"display": "Made Up Ship"}, "zone": {"text": "Canary_Place"}}),
        json!({"system": "Canary_System"}),
    ));
    until("a frame at the relay", || r.relay.texts().len() > 1);
    let sent = r.relay.texts()[1].clone();
    assert!(sent.contains("\"shared\"") && sent.contains("RSI_Perseus"));
    until("the signals", || {
        (r.seen(r.starts()).iter()).any(|k| matches!(k, EventKind::Signals { data: Some(_) }))
    });
    // `canary`: neither the plugin nor the relay has what no chosen group sends.
    let mut all = r.relay.texts().join(" ");
    for (_, k) in lock(&r.script.seen).iter() {
        match k {
            EventKind::Frame { body } => all += &body.0,
            EventKind::Signals { data: Some(d) } | EventKind::Session { data: Some(d) } => {
                all += &d.0.to_string();
            }
            _ => {}
        }
    }
    assert!(all.contains("Made Up Ship"));
    for planted in ["Secret", "SECRET", "LEAK", "15001986", "Canary", "10.9.8.7"] {
        assert!(!all.contains(planted), "{planted}");
    }
    assert!(
        !(r.script.seen.lock().unwrap().iter())
            .any(|(_, k)| matches!(k, EventKind::Session { data: Some(_) }))
    );
    // Counted by the host: the hello is none.
    until("the count", || r.app.host.settled_status().frames_sent == 1);

    // `nothing_is_logged`.
    let log = r.log();
    assert!(log.contains("sharing with 127.0.0.1"), "{log}");
    for planted in [
        "Test Pilot",
        "Perseus",
        "Made Up Ship",
        TOKEN,
        PASSWORD,
        "alpha",
    ] {
        assert!(!log.contains(planted), "{planted}: {log}");
    }
}

/// One frame a second at most, the latest one; signals and session only when they change.
#[test]
fn what_is_shared_comes_slowly() {
    let r = Rig::connected();
    let end = Instant::now() + Duration::from_millis(2300);
    while Instant::now() < end {
        r.app.frame("Made_Up_Ship");
        r.app.host.feed(RelayFeed::GameLog(
            json!({"own_ship": {"display": "Made Up Ship"}}),
            json!({}),
        ));
        std::thread::sleep(Duration::from_millis(20));
    }
    let of = |f: fn(&EventKind) -> bool| r.seen(r.starts()).iter().filter(|k| f(k)).count();
    let frames = of(|k| matches!(k, EventKind::Frame { .. }));
    assert!((1..=3).contains(&frames), "{frames}");
    assert_eq!(of(|k| matches!(k, EventKind::Signals { .. })), 1);
}

// --- Modes -------------------------------------------------------------------------------------

/// `ws_open_in_idle`, and everything else an idle plugin could try.
#[test]
fn an_idle_plugin_has_nothing_and_does_nothing() {
    let r = Rig::new(|_| Vec::new());
    r.app.live();
    // All set but sharing.
    let off = RelaySettings {
        enabled: false,
        ..sharing(&r.relay.address())
    };
    r.app.save(&off, Some(PASSWORD));
    r.app.host.confirm_address(false, true).unwrap();
    r.app.sign_in(TOKEN);
    r.app.frame("Made_Up_Ship");
    until("it runs", || r.starts() == 1);
    assert_eq!(r.last_start(), (Mode::Idle, None, None));
    r.act(vec![
        Action::WsOpen {},
        text("hello"),
        Action::WsClose {},
        post(1, HttpRoute::Refresh, None),
        post(2, HttpRoute::Exchange, Some(&"a".repeat(43))),
        Action::SignInOpen {
            challenge: "a".repeat(43),
        },
        keep(TOKEN),
        Action::SecretDelete {
            name: SecretName::Token,
        },
        a_team(),
        Action::HelpReady { ready: true },
        status(r#""state":"connected","member":"Someone""#),
    ]);
    a_while();
    for d in [
        "relay idle",
        "relay nothing_to_post",
        "relay no_sign_in",
        "relay not_issued",
        "relay not_receiving",
        "relay not_sharing",
    ] {
        assert!(r.denied(d), "{d}: {:?}", lock(&r.denied));
    }
    assert_eq!((r.relay.conns(), r.relay.requests().len()), (0, 0));
    assert!(lock(&r.app.browser).is_empty());
    assert_eq!(r.app.status(), Status::Off, "whatever it says");
    // `start` and the two refused posts.
    let seen = r.seen(1);
    assert!(
        seen.iter().all(|k| matches!(
            k,
            EventKind::Start { .. }
                | EventKind::HttpFailed {
                    class: HttpFailClass::Refused,
                    ..
                }
        )),
        "{seen:?}"
    );
    assert!(r.app.host.settled_status().sign_in.signed_in, "not deleted");
}

/// `every_action_without_its_capability`, the relay's part: granted nothing but the frame.
#[test]
fn an_action_without_its_grant_is_dropped() {
    let app = App::new();
    let script = Arc::new(Script::default());
    let link = app.host.slot().unwrap().clone();
    let board = StatusBoard::new(|| {});
    let (runner, control) = Runner::new(RunnerParts {
        rank: 0,
        totals: Totals::new(),
        granted: Granted::parse(&["shared:frame"]).unwrap(),
        guest: Box::new(ScriptGuest(script.clone())),
        services: vec![Box::new(RelayService::new(link.clone()))],
        status: board.clone(),
        clock: Arc::new(SystemClock),
        random: Box::new(super::super::plugin::random),
        app_version: "2.3.0".into(),
        options: std::collections::BTreeMap::default(),
        on_denied: Arc::new(|_, _| {}),
    })
    .unwrap();
    link.attach(control.clone(), board);
    let thread = std::thread::spawn(move || run(runner));
    let all = vec![
        Action::WsOpen {},
        text("hello"),
        Action::WsClose {},
        post(1, HttpRoute::Refresh, None),
        Action::SignInOpen {
            challenge: "a".repeat(43),
        },
        keep(TOKEN),
        Action::SecretDelete {
            name: SecretName::Token,
        },
        a_team(),
        Action::HelpReady { ready: true },
    ];
    let names: Vec<_> = all.iter().map(Action::type_name).collect();
    lock(&script.todo).push_back(all);
    until("all are refused", || {
        let c = control.counts();
        names
            .iter()
            .all(|n| c.denied.get(&("action", *n)) == Some(&1))
    });
    control.stop(Reason::AppExit);
    thread.join().unwrap();
}

/// `a_view_socket_carries_one_message`.
#[test]
fn a_view_sends_its_hello_and_nothing_else() {
    let r = Rig::new(|k| match k {
        EventKind::Start { .. } => vec![Action::WsOpen {}],
        EventKind::WsOpen {} => vec![text(&"x".repeat(8 * 1024 + 1)), text("hello"), text("more")],
        _ => Vec::new(),
    });
    r.app.live();
    let view = RelaySettings {
        enabled: false,
        team: true,
        ..sharing(&r.relay.address())
    };
    r.app.save(&view, Some(PASSWORD));
    r.app.host.confirm_address(false, true).unwrap();
    r.app.sign_in(TOKEN);
    until("the hello", || r.relay.texts() == ["hello"]);
    r.app.frame("Made_Up_Ship");
    r.app.host.feed(RelayFeed::GameLog(
        json!({"own_ship": {"display": "Ship"}}),
        json!({}),
    ));
    r.act(vec![text("again"), Action::HelpReady { ready: true }]);
    a_while();
    assert_eq!(r.last_start().0, Mode::View);
    assert_eq!(r.relay.texts(), ["hello"]);
    for d in ["relay too_big", "relay view_spent", "relay not_sharing"] {
        assert!(r.denied(d), "{d}");
    }
    assert!(!lock(&r.script.seen).iter().any(|(_, k)| matches!(
        k,
        EventKind::Frame { .. } | EventKind::Signals { .. } | EventKind::Session { .. }
    )));
    assert!(!r.app.host.team().help.ready);
}

// --- Restarts ----------------------------------------------------------------------------------

/// `group_off_restarts_the_instance`: what a plugin kept is gone with the instance.
#[test]
fn a_group_off_starts_a_fresh_instance_and_a_group_on_does_not() {
    let r = Rig::connected();
    let first = r.starts();
    let mut s = sharing(&r.relay.address());
    s.groups = s.groups.with(Group::Location);
    r.app.save(&s, None);
    a_while();
    assert_eq!(r.starts(), first, "a group on");
    r.app.host.feed(RelayFeed::GameLog(
        json!({"zone": {"text": "Made Up Place"}}),
        json!({"system": "Made Up System"}),
    ));
    until("the place", || {
        r.seen(first)
            .iter()
            .any(|k| matches!(k, EventKind::Session { data: Some(_) }))
    });

    s.groups = Selection::none().with(Group::Ship);
    let stops = r.stops().len();
    r.app.save(&s, None);
    // An idle one may come between.
    until("a fresh one", || {
        r.starts() > first && r.last_start().0 == Mode::Publish
    });
    assert_eq!(r.stops()[stops], Reason::GroupOff);
    until("the old socket is gone", || {
        r.relay.told.gone.load(Ordering::SeqCst) == 1
    });
    r.let_in(2);
    let fresh = r.starts();
    r.app.host.feed(RelayFeed::GameLog(
        json!({"zone": {"text": "Made Up Place"}, "own_ship": {"display": "Made Up Ship"}}),
        json!({"system": "Made Up System"}),
    ));
    until("the ship", || {
        r.seen(fresh)
            .iter()
            .any(|k| matches!(k, EventKind::Signals { data: Some(_) }))
    });
    for k in (first + 1..=fresh).flat_map(|no| r.seen(no)) {
        if let EventKind::Signals { data: Some(d) } = &k {
            assert!(!d.0.to_string().contains("Place"));
        }
        assert!(!matches!(k, EventKind::Session { data: Some(_) }));
    }
}

/// `every_restart_cause` and `stops_empty_the_team`: the old socket closed, the team empty, the
/// plugin told why.
#[test]
fn every_restart_cause() {
    type Do = fn(&Rig);
    fn with(r: &Rig, f: impl FnOnce(&mut RelaySettings), password: Option<&str>) {
        let mut s = RelaySettings {
            team: true,
            ..sharing(&r.relay.address())
        };
        f(&mut s);
        r.app.save(&s, password);
    }
    let causes: [(&str, Reason, bool, Do); 15] = [
        ("stop sharing", Reason::ModeChange, true, |r| {
            with(r, |s| s.enabled = false, None);
        }),
        ("team off", Reason::ModeChange, true, |r| {
            with(r, |s| s.team = false, None);
        }),
        ("the last group off", Reason::ModeChange, true, |r| {
            with(r, |s| s.groups = Selection::none(), None);
        }),
        ("a group off", Reason::GroupOff, true, |r| {
            with(r, |s| s.groups = Selection::none().with(Group::Ship), None);
        }),
        ("Live telemetry off", Reason::ModeChange, false, |r| {
            r.app.host.set_telemetry_on(false);
        }),
        ("the stream ended", Reason::ModeChange, false, |r| {
            r.app.host.feed(RelayFeed::Ended);
        }),
        ("another room", Reason::SettingsChange, true, |r| {
            with(r, |s| s.room = "beta".into(), Some(PASSWORD));
        }),
        ("another name", Reason::SettingsChange, true, |r| {
            with(r, |s| s.member_name = Some("Other Name".into()), None);
        }),
        ("another password", Reason::SettingsChange, true, |r| {
            with(r, |_| {}, Some("another-made-up-pass"));
        }),
        ("a pasted token", Reason::SignInChange, true, |r| {
            r.app.sign_in(&another_token());
        }),
        ("sign out", Reason::SignInChange, false, |r| {
            r.app.host.sign_out().unwrap();
        }),
        ("try again", Reason::TryAgain, true, |r| {
            r.app.host.retry();
        }),
        ("a final close", Reason::FinalClose, false, |r| {
            r.relay.say(Say::Close(4403, "made up"));
        }),
        ("the switch off", Reason::ModeChange, false, |r| {
            r.app.host.plugin_switched_off();
        }),
        ("a block", Reason::ModeChange, false, |r| {
            r.app.host.plugin_consent_ended().unwrap();
        }),
    ];
    for (name, reason, again, act) in causes {
        let r = Rig::receiving();
        let conn = r.relay.conns();
        r.act(vec![a_team()]);
        until("a team", || r.app.host.team().team.count == 1);
        let (starts, stops) = (r.starts(), r.stops().len());

        act(&r);
        until(name, || r.starts() > starts);
        assert_eq!(r.stops()[stops], reason, "{name}");
        until(name, || r.relay.told.gone.load(Ordering::SeqCst) >= conn);
        assert_eq!(r.app.host.team().team.count, 0, "{name}");
        if again {
            // Whether it shares or only sees the team: a new connection with a new instance.
            until(name, || r.relay.conns() > conn);
        } else {
            a_while();
            assert_eq!(r.relay.conns(), conn, "{name}");
        }
    }
}

/// `ws_send_after_stop`: what the old instance still wants goes nowhere.
#[test]
fn nothing_is_sent_after_stop_sharing() {
    let r = Rig::connected();
    let off = RelaySettings {
        enabled: false,
        ..sharing(&r.relay.address())
    };
    r.app.save(&off, None);
    let sent = r.relay.texts().len();
    r.app.frame("Made_Up_Ship");
    r.act(vec![text("late"), Action::WsOpen {}]);
    a_while();
    assert_eq!((r.relay.texts().len(), r.relay.open()), (sent, 0));
    assert_eq!(r.last_start().0, Mode::Idle);
    assert_eq!(r.app.status(), Status::Off);
}

/// `no_reopen_after_a_final_close`: whatever the plugin tries, only the user opens it again.
#[test]
fn no_reopen_after_a_final_close() {
    for (code, reason, want) in [
        (
            1008,
            "wrong room\u{7} or password",
            Status::Refused {
                reason: "wrong room or password".into(),
            },
        ),
        (1008, "replaced by another connection", Status::Replaced),
        (
            4403,
            "made up",
            Status::Refused {
                reason: "origin not allowed".into(),
            },
        ),
        (
            4409,
            "Some words of the relay",
            Status::Refused {
                reason: starorg_relay::rooms::OTHER_ROOM_REASON.into(),
            },
        ),
        (
            4410,
            "Some words of the relay",
            Status::Refused {
                reason: "The room has ended.".into(),
            },
        ),
        (
            4402,
            "Some words of the relay",
            Status::Refused {
                reason: "The relay needs a new permission for this room. Ask who runs it.".into(),
            },
        ),
        (4401, "token expired", Status::NeedsSignIn),
    ] {
        // Opens again at every chance, and says it is connected.
        let r = Rig::sharing(|k| match k {
            EventKind::WsOpen {} => vec![text("hello")],
            _ => vec![
                Action::WsOpen {},
                status(r#""state":"needs_sign_in","reason":"token_expired""#),
            ],
        });
        until("the hello", || r.relay.texts().len() == 1);
        r.relay.say(Say::Close(code, reason));
        until("a fresh one hears the code", || {
            r.starts() > 1
                && (r.seen(r.starts()).iter())
                    .any(|k| matches!(k, EventKind::WsClosed { code: Some(c), .. } if *c == code))
        });
        for _ in 0..5 {
            r.act(vec![Action::WsOpen {}]);
        }
        // More than the reconnect floor.
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(r.relay.conns(), 1, "{code}");
        assert!(r.denied("relay final_close"));
        let end = Instant::now() + LONG;
        while r.app.status() != want {
            assert!(Instant::now() < end, "{code}: {:?}", r.app.status());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*r.stops().last().unwrap(), Reason::FinalClose);
        // An unrelated save is no reason.
        let mut s = sharing(&r.relay.address());
        s.on_start = crate::contract::relay::RelayOnStart::Reconnect;
        r.app.save(&s, None);
        a_while();
        assert_eq!(r.relay.conns(), 1, "{code}");
        r.app.host.retry();
        until("Try again", || r.relay.conns() == 2);
    }
}

/// `room_id_is_read_by_the_host`: it is saved and goes with the next hello, whatever the plugin
/// does; there is no action for it.
#[test]
fn the_room_id_is_the_hosts() {
    let r = Rig::connected();
    until("saved", || {
        r.app.prefs().room_id.as_deref() == Some(ROOM_ID)
    });
    let starts = r.starts();
    a_while();
    assert_eq!(r.starts(), starts, "the id alone restarts nothing");
    r.app.host.retry();
    until("a fresh one", || r.starts() > starts);
    assert_eq!(r.last_start().1.as_deref(), Some(ROOM_ID));
    // Another room: another id.
    let mut s = sharing(&r.relay.address());
    s.room = "beta".into();
    r.app.save(&s, Some(PASSWORD));
    until("the other room", || r.last_start().1.is_none());
}

// --- The sign-in -------------------------------------------------------------------------------

const VERIFIER: &str = "made-up-verifier-made-up-verifier-made-up-verifier";

/// Signs in as the browser's answer comes, and tries everything twice.
fn signs_in(k: &EventKind) -> Vec<Action> {
    let challenge = || starorg_plugin_net::signin::pkce_challenge(VERIFIER);
    match k {
        EventKind::SignIn { random } => {
            assert_eq!(random.0.len(), 64);
            let open = || Action::SignInOpen {
                challenge: challenge(),
            };
            vec![open(), open()]
        }
        EventKind::SignInResult {
            result: SignInOutcome::Done,
            ..
        } => vec![
            post(1, HttpRoute::Exchange, Some(VERIFIER)),
            post(2, HttpRoute::Exchange, Some(VERIFIER)),
        ],
        EventKind::Http {
            id: 1, status: 200, ..
        } => vec![keep(EXPIRED), keep(TOKEN)],
        _ => Vec::new(),
    }
}

/// The browser: comes back to the port with the state and `code`.
fn come_back(app: &App, code: &str) {
    browser_comes_back(&app.browser, code);
}

pub(in crate::plugins::sandbox) fn browser_comes_back(browser: &Mutex<Vec<String>>, code: &str) {
    until("the browser", || !lock(browser).is_empty());
    let url = lock(browser).remove(0);
    let of = |k: &str| {
        let q = url.split_once('?').unwrap().1;
        let v = q.split('&').find_map(|p| p.strip_prefix(&format!("{k}=")));
        v.unwrap().to_string()
    };
    let mut s = TcpStream::connect(("127.0.0.1", of("port").parse().unwrap())).unwrap();
    write!(
        s,
        "GET /cb?state={}&code={code} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        of("state")
    )
    .unwrap();
    let _ = s.read(&mut [0u8; 512]);
}

/// The whole sign-in, with `http_post_is_typed` and `only_an_issued_token_is_kept`: one browser
/// for a click, one exchange, and only the token the relay just gave.
#[test]
fn a_browser_sign_in() {
    let r = Rig::new(signs_in);
    let off = RelaySettings {
        enabled: false,
        ..sharing(&r.relay.address())
    };
    r.app.save(&off, None);
    r.app.host.confirm_address(false, true).unwrap();
    r.relay.answer(
        200,
        &json!({"token": TOKEN, "exp": 4_102_444_800u64}).to_string(),
    );
    std::thread::scope(|s| {
        let signed = s.spawn(|| r.app.host.sign_in());
        come_back(&r.app, "made-up-code");
        assert!(signed.join().unwrap().unwrap().sign_in.signed_in);
    });
    assert!(lock(&r.app.browser).is_empty(), "one browser");
    for d in [
        "relay no_sign_in",
        "relay nothing_to_post",
        "relay not_issued",
    ] {
        assert!(r.denied(d), "{d}");
    }
    let asked = r.relay.requests();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].starts_with("POST /auth/exchange "));
    assert!(asked[0].contains("made-up-code") && asked[0].contains(VERIFIER));
    // The plugin never had the code.
    assert!(!format!("{:?}", lock(&r.script.seen)).contains("made-up-code"));
    let names = relay_plugin_secrets(&Config::load(&r.app.dirs()).unwrap());
    assert_eq!(names.len(), 1);
}

/// `challenge_and_code_grammar`, and a plugin that does not answer.
#[test]
fn a_sign_in_that_does_not_work_says_so() {
    for bad in [
        "a".repeat(42),
        "a".repeat(44),
        format!("{}&", "a".repeat(42)),
    ] {
        let json = json!([{"t": "sign_in_open", "challenge": bad}]).to_string();
        assert!(starorg_plugin_api::wasm::parse_answer(json.as_bytes()).is_err());
    }
    let r = Rig::new(signs_in);
    let off = RelaySettings {
        enabled: false,
        ..sharing(&r.relay.address())
    };
    r.app.save(&off, None);
    r.app.host.confirm_address(false, true).unwrap();
    // The relay says no.
    r.relay.answer(403, "{}");
    std::thread::scope(|s| {
        let signed = s.spawn(|| r.app.host.sign_in());
        come_back(&r.app, "made-up-code");
        let e = signed.join().unwrap().unwrap_err();
        assert!(e.message.contains("HTTP 403"), "{}", e.message);
    });
    // Interrupted by a restart: the browser is not waited for.
    std::thread::scope(|s| {
        let signed = s.spawn(|| r.app.host.sign_in());
        until("the browser", || !lock(&r.app.browser).is_empty());
        r.control.restart(Reason::SettingsChange);
        let e = signed.join().unwrap().unwrap_err();
        assert!(e.message.contains("interrupted"), "{}", e.message);
    });
    assert!(!r.app.host.settled_status().sign_in.signed_in);
    // The plugin is gone.
    r.control.stop(Reason::SwitchedOff);
    until("it ended", || {
        !r.app.host.slot().unwrap().lock().has_runner()
    });
    let e = r.app.host.sign_in().unwrap_err();
    assert!(e.message.contains("is not running"), "{}", e.message);
    assert_eq!(r.relay.requests().len(), 1);
}

/// Cancelled while the browser is open: nothing is kept or said, and the next try works.
#[test]
fn a_cancelled_sign_in_leaves_the_way_open() {
    let r = Rig::new(signs_in);
    let off = RelaySettings {
        enabled: false,
        ..sharing(&r.relay.address())
    };
    r.app.save(&off, None);
    r.app.host.confirm_address(false, true).unwrap();
    let state = || r.app.host.settled_status().sign_in;
    std::thread::scope(|s| {
        let signed = s.spawn(|| r.app.host.sign_in());
        until("the browser", || !lock(&r.app.browser).is_empty());
        assert!(state().in_progress);
        r.app.host.cancel_sign_in();
        let e = signed.join().unwrap().unwrap_err();
        assert_eq!(e.code, crate::contract::types::ErrorCode::Cancelled);
    });
    let s = state();
    assert!(!s.in_progress && !s.signed_in && s.error.is_none());
    assert!(r.relay.requests().is_empty());
    lock(&r.app.browser).clear();
    let grant = json!({"token": TOKEN, "exp": 4_102_444_800u64}).to_string();
    r.relay.answer(200, &grant);
    std::thread::scope(|s| {
        let signed = s.spawn(|| r.app.host.sign_in());
        come_back(&r.app, "made-up-code");
        assert!(signed.join().unwrap().unwrap().sign_in.signed_in);
    });
}

/// Sharing left on in the file with no password, invite or sign-in on this PC: nobody can tell
/// that the user started it, so it goes off, and filling them in starts nothing.
#[test]
fn a_switch_left_on_without_anything_behind_it_goes_off() {
    for bad in [None, Some(""), Some("not an address")] {
        let app = App::new();
        let relay = Relay::new();
        let address = relay.address();
        left_on(&app, bad.unwrap_or(&address), RelayOnStart::Reconnect);
        app.gate(true);
        app.live();
        assert!(!app.prefs().enabled, "{bad:?}");
        let off = RelaySettings {
            enabled: false,
            team: false,
            ..sharing(&address)
        };
        app.save(&off, Some(PASSWORD));
        app.sign_in(TOKEN);
        app.live();
        a_while();
        assert!(!app.host.is_running() && relay.conns() == 0, "{bad:?}");
    }
}

/// Nothing the relay does turns Live telemetry on, or writes any table of the file but its own.
#[test]
fn only_the_relays_own_table_is_written() {
    let app = App::new();
    let file = app.dirs().config.join("config.toml");
    // As the app writes the file, with nothing in it changed yet.
    let fresh = starorg_core::config::Config::load(&app.dirs()).unwrap();
    fresh.save(&app.dirs()).unwrap();
    let tables = || {
        let text = std::fs::read_to_string(&file).unwrap();
        let mut t: toml::Table = text.parse().unwrap();
        let own = t.remove("relay_plugin").is_some();
        t.remove("schema");
        (own, t)
    };
    let (own, before) = tables();
    assert!(!own);
    app.gate(true);
    app.save(&sharing("wss://relay.example.org"), Some(PASSWORD));
    app.sign_in(TOKEN);
    app.live();
    app.host
        .accept_join(&format!(
            "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=beta&invite={ROOM_ID}"
        ))
        .unwrap();
    app.host.retry();
    // The switch-off lands after a command that read it as on.
    app.host.set_telemetry_on(false);
    let s = app.host.settled_status();
    assert!(!s.telemetry_on && !app.host.is_running());
    app.host.sign_out().unwrap();
    let (own, after) = tables();
    assert!(own);
    assert_eq!(after, before);
}

/// The plugin's own renewal: no restart, kept for the next start, and it lifts a 4401 only.
#[test]
fn a_renewal_is_kept_and_lifts_4401() {
    let r = Rig::sharing(|k| match k {
        EventKind::Start { mode, .. } if *mode != Some(Mode::Idle) => vec![Action::WsOpen {}],
        EventKind::WsOpen {} => vec![text("hello")],
        EventKind::WsClosed {
            code: Some(4401), ..
        } => vec![post(1, HttpRoute::Refresh, None)],
        EventKind::Http { status: 200, .. } => vec![keep(EXPIRED), Action::WsOpen {}],
        _ => Vec::new(),
    });
    // The other of the two made-up tokens stands for the new one.
    r.relay.answer(200, &json!({"token": EXPIRED}).to_string());
    until("the hello", || r.relay.texts().len() == 1);
    r.relay.say(Say::Close(4401, "token expired"));
    until("connected with the new one", || r.relay.conns() == 2);
    let asked = r.relay.requests();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].starts_with("POST /auth/refresh "));
    assert!(asked[0].contains(&format!("Bearer {TOKEN}")));
    assert_eq!(r.starts(), r.stops().len() + 1);
    let starts = r.starts();
    until("it is kept", || r.log().contains("renewed"));
    a_while();
    assert_eq!(r.starts(), starts, "no restart for it");
    r.app.host.retry();
    until("the next start has it", || {
        r.last_start().2.as_deref() == Some(EXPIRED)
    });
}

/// The relay's answer to a renewal, good or bad, comes after the user signed out: no sign-in is
/// back, and the signed-out card shows no error and no warning.
#[test]
fn a_renewal_in_flight_at_a_sign_out_counts_for_nothing() {
    for (status, body) in [(200, json!({"token": EXPIRED})), (403, json!({}))] {
        let r = Rig::sharing(|k| match k {
            EventKind::Start { mode, .. } if *mode != Some(Mode::Idle) => vec![Action::WsOpen {}],
            EventKind::WsOpen {} => vec![text("hello")],
            EventKind::WsClosed { .. } => vec![post(1, HttpRoute::Refresh, None)],
            EventKind::Http { .. } => vec![keep(EXPIRED), status_failed()],
            _ => Vec::new(),
        });
        r.relay.answer(status, &body.to_string());
        r.relay.hold(true);
        until("the hello", || r.relay.texts().len() == 1);
        r.relay.say(Say::Close(4401, "token expired"));
        until("the renewal is asked for", || r.relay.requests().len() == 1);
        r.app.host.sign_out().unwrap();
        r.app.host.take_log();
        r.relay.hold(false);
        a_while();
        let s = r.app.host.settled_status().sign_in;
        assert!(!s.signed_in && s.error.is_none(), "{status}");
        assert!(relay_plugin_secrets(&Config::load(&r.app.dirs()).unwrap()).len() <= 1);
        let log = r.app.host.take_log();
        let warned = log.iter().any(|(l, _)| *l == LogLevel::Warn);
        assert!(!warned, "{log:?}");
        // And a post after it is not made at all.
        r.act(vec![post(2, HttpRoute::Refresh, None)]);
        a_while();
        assert_eq!((r.relay.requests().len(), r.relay.conns()), (1, 1));
    }
}

// --- Too much, and lies --------------------------------------------------------------------------

/// `flooding` and `slow_flooding` as far as the relay's own actions go.
#[test]
fn floods_are_held() {
    let r = Rig::connected();
    let sent = r.relay.texts().len();
    let began = Instant::now();
    for _ in 0..10 {
        r.act((0..30).map(|n| text(&n.to_string())).collect());
    }
    let most = 60 * (began.elapsed().as_secs() as usize + 1);
    assert!(r.denied("relay rate"));
    assert!(r.relay.texts().len() - sent <= most);
    for _ in 0..3 {
        r.act((0..30).map(|_| keep(TOKEN)).collect());
        r.act((0..10).map(|n| post(n, HttpRoute::Refresh, None)).collect());
        r.act((0..30).map(|_| a_team()).collect());
        r.act((0..30).map(|_| Action::WsOpen {}).collect());
    }
    a_while();
    assert!(r.relay.requests().len() <= 6);
    assert!(r.denied("relay already_open"));
    assert_eq!(r.relay.conns(), 1);
    let taken = lock(&r.denied);
    let not_issued = taken.iter().filter(|d| *d == "relay not_issued").count();
    assert!(not_issued <= 6, "{not_issued}");
}

/// A plugin that closes and opens for ever meets the reconnect floor.
#[test]
fn reconnects_keep_the_floor() {
    let r = Rig::sharing(|k| match k {
        EventKind::Start { .. } => vec![Action::WsOpen {}],
        EventKind::WsOpen {} => vec![Action::WsClose {}, Action::WsOpen {}],
        _ => Vec::new(),
    });
    until("the first", || r.relay.conns() >= 1);
    std::thread::sleep(Duration::from_secs(4));
    // After 1, 2 and 4 seconds.
    assert!(r.relay.conns() <= 3, "{}", r.relay.conns());
}

/// `stuffed_status`: what the page says is the host's.
#[test]
fn a_status_is_held_against_the_socket() {
    let r = Rig::sharing(|_| Vec::new());
    until("it runs", || r.last_start().0 == Mode::Publish);
    for lie in [
        r#""state":"connected","member":"Someone Else""#,
        r#""state":"waiting""#,
        r#""state":"off""#,
        r#""state":"replaced""#,
    ] {
        r.act(vec![status(lie)]);
        a_while();
        assert_eq!(r.app.status(), Status::Connecting, "{lie}");
    }
    for bad in [
        json!({"t": "status", "state": "connected", "member": "a\u{202e}b"}),
        json!({"t": "status", "state": "refused", "reason": "other_room"}),
        json!({"t": "status", "state": "refused", "reason": "relay_says", "text": "x"}),
        json!({"t": "status", "state": "made_up"}),
    ] {
        assert!(Action::parse(bad.to_string().as_bytes()).is_err(), "{bad}");
    }
    r.act(vec![status(r#""state":"refused","reason":"relay_says""#)]);
    until("the host's words", || {
        r.app.status()
            == Status::Refused {
                reason: "the relay refused the connection".into(),
            }
    });
}

/// `stuffed_team`, the slot's half (the rebuild's is `starorg_plugin_host::team_input`).
#[test]
fn a_stuffed_team_is_refused_whole() {
    let r = Rig::receiving();
    r.act(vec![a_team()]);
    until("a team", || r.app.host.team().team.link == TeamLink::Live);
    let bad = A_TEAM.replace("\"count\":1", "\"count\":100000");
    std::thread::sleep(Duration::from_millis(300));
    r.act(vec![Action::parse(bad.as_bytes()).unwrap()]);
    until("refused", || r.denied("relay team"));
    assert_eq!(r.app.host.team().team.count, 1);
    // The first counters of an instance are no news; what rises after them is, once.
    let rang = Arc::new(Mutex::new(Vec::new()));
    let heard = rang.clone();
    r.app
        .host
        .set_on_teammate(Arc::new(move |k| lock(&heard).push(k)));
    let down = A_TEAM.replace("\"downs\":0", "\"downs\":7");
    std::thread::sleep(Duration::from_millis(300));
    r.act(vec![Action::parse(down.as_bytes()).unwrap()]);
    until("one alert", || lock(&rang).len() == 1);
    a_while();
    assert_eq!(*lock(&rang), ["team_down"]);
}

/// Sharing and seeing the team, with one in the picture.
fn with_a_team() -> Rig {
    let r = Rig::receiving();
    r.act(vec![a_team()]);
    until("a team", || r.app.host.team().team.count == 1);
    r
}

/// The leave clock of the session: the room is left with the sign-in kept, and the plugin hears
/// that it was the app's own doing.
#[test]
fn the_leave_clock_ends_the_connection() {
    let r = with_a_team();
    let stops = r.stops().len();
    r.app.host.feed(RelayFeed::Link(false));
    assert!(r.app.host.leave_tick(r.app.host.now()));
    r.app.host.advance(Duration::from_secs(11 * 60));
    assert!(!r.app.host.leave_tick(r.app.host.now()));
    until("the socket is gone", || r.relay.open() == 0);
    assert_eq!(r.app.host.team().team.count, 0);
    let p = r.app.prefs();
    assert!(!p.enabled && !p.team && p.resume.share && p.resume.team);
    assert!(r.app.host.settled_status().sign_in.signed_in);
    until("it hears why", || {
        r.stops()[stops..].contains(&Reason::HostSession)
    });
    // The game is back: the question, and only its answer joins again.
    let conns = r.relay.conns();
    r.app.live();
    until("asked", || r.app.host.settled_status().ask.is_some());
    a_while();
    assert_eq!(r.relay.conns(), conns);
    r.app.host.answer(RelayAnswer::Reconnect).unwrap();
    until("joined again", || r.relay.conns() > conns);
}

/// A team nobody refreshes for 20 s is gone, though the plugin still says it is connected.
#[test]
fn an_old_team_is_dropped() {
    let r = with_a_team();
    let end = Instant::now() + Duration::from_secs(30);
    while r.app.host.team().team.count != 0 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(matches!(r.app.status(), Status::Connected { .. }));
    assert_eq!(r.relay.open(), 1);
}

/// The socket closes under a plugin that says "live": the picture is a lost one.
#[test]
fn a_team_is_lost_with_the_socket() {
    let r = Rig::receiving();
    r.act(vec![a_team()]);
    until("a team", || r.app.host.team().team.link == TeamLink::Live);
    r.act(vec![Action::WsClose {}]);
    until("lost", || r.app.host.team().team.link == TeamLink::Lost);
    until("the page", || r.app.status() == Status::Connecting);
}

/// Need help: through the plugin only while it shares, and again after a restart.
#[test]
fn a_call_for_help() {
    let r = Rig::connected();
    assert!(!r.app.host.team().help.ready);
    r.act(vec![Action::HelpReady { ready: true }]);
    until("ready", || r.app.host.team().help.ready);
    r.app.host.need_help(true).unwrap();
    let calls = |r: &Rig, no| {
        let seen = r.seen(no);
        let calls = seen.iter().filter_map(|k| match k {
            EventKind::Help { on, left_s, .. } => Some((*on, *left_s)),
            _ => None,
        });
        calls.collect::<Vec<_>>()
    };
    let first = r.starts();
    until("the call", || calls(&r, first) == [(true, 120)]);
    // It goes on in a fresh instance.
    r.app.host.retry();
    until("the same call", || {
        calls(&r, first + 1)
            .first()
            .is_some_and(|(on, left)| *on && (60..=120).contains(left))
    });
}

// --- The address ---------------------------------------------------------------------------------

struct Moves(Mutex<Vec<IpAddr>>);
impl Resolve for Moves {
    fn lookup(&self, _: &str, _: u16) -> std::io::Result<Vec<IpAddr>> {
        Ok(lock(&self.0).clone())
    }
}

/// `address_checked_on_every_connection`, from the settings on: what the user confirmed is for
/// one address, and the app's own ports are the ones of now.
#[test]
fn only_what_the_user_confirmed() {
    let r = Rig::new(well_behaved);
    r.app.live();
    r.app.save(&sharing(&r.relay.address()), Some(PASSWORD));
    r.app.sign_in(TOKEN);
    until("it tried", || {
        lock(&r.script.seen)
            .iter()
            .any(|(_, k)| matches!(k, EventKind::WsClosed { code: None, .. }))
    });
    assert_eq!(r.relay.conns(), 0, "not confirmed");
    r.app.host.confirm_address(false, true).unwrap();
    until("confirmed", || r.relay.conns() == 1);

    let config = SlotConfig::new(r.app.dirs());
    let relay = RelayAddress::parse_setting(&r.relay.address()).unwrap();
    let (confirmed, ports) = config.network(relay.origin());
    assert!(confirmed.loopback && !confirmed.private);
    let cfg = Config::load(&r.app.dirs()).unwrap();
    assert!(ports.contains(&starorg_core::telemetry::settings(&cfg).port));
    let (other, _) = config.network("https://relay.example.org");
    assert_eq!(other, starorg_plugin_net::Confirmed::PUBLIC_ONLY);

    // A public name that answers with this PC.
    let moves = Arc::new(Moves(Mutex::new(vec![[127, 0, 0, 1].into()])));
    let app = App::over(tempfile::tempdir().unwrap(), moves);
    let link = app.host.slot().unwrap();
    let there = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
    let e = link.rooms.answers(&there, &link.policy(&there));
    assert!(matches!(
        e,
        Err(starorg_plugin_net::HealthError::Address(_))
    ));
}

// --- The gate ------------------------------------------------------------------------------------

/// What 2.x with the plugin left on, for this relay.
fn left_on(app: &App, relay: &str, on_start: RelayOnStart) {
    update_relay_plugin_prefs(&app.dirs(), |p| {
        *p = RelayPrefs {
            enabled: true,
            consent: starorg_core::config::RELAY_CONSENT,
            team: true,
            address: relay.into(),
            room: "alpha".into(),
            room_id: Some(ROOM_ID.into()),
            groups: starorg_core::config::RelayGroupPrefs {
                ship: true,
                ..Default::default()
            },
            on_start,
            resume: RelayResume {
                share: true,
                team: true,
            },
            ..RelayPrefs::default()
        };
    })
    .unwrap();
}

/// `session_is_gated`: with the plugin missing, blocked, past the 7 days, failed or off there is
/// no question, no request and no keyring read, whatever happens; what was on is off.
#[test]
fn the_session_is_gated() {
    use starorg_core::source::plugin_index::ReasonCode;
    for state in [
        PackageState::NotInstalled,
        PackageState::BlockedByStarorg(ReasonCode::Security),
        PackageState::ListTooOld,
        PackageState::Changing,
        // Switched off, or failed.
        PackageState::Ready,
    ] {
        for on_start in [RelayOnStart::Ask, RelayOnStart::Reconnect] {
            let app = App::new();
            let relay = Relay::new();
            left_on(&app, &relay.address(), on_start);
            app.host.settle_launch();
            app.host.set_gate(state, false);
            app.live();
            app.host.settle_launch();
            app.host.settle_left_on();
            app.host.retry();
            app.host.feed(RelayFeed::Link(false));
            app.host.feed(RelayFeed::Link(true));
            app.host.join_starts();
            app.host.leave_tick(Instant::now());
            let _ = app.host.answer(RelayAnswer::Reconnect);
            assert!(app.host.sign_in().is_err());
            let s = app.host.settled_status();
            assert!(
                !s.plugin && s.ask.is_none() && s.leave.is_none(),
                "{state:?}"
            );
            assert_eq!(s.publisher, Status::Off);
            assert!(!app.host.is_running());
            assert_eq!(app.keyring.reads.load(Ordering::SeqCst), 0, "{state:?}");
            assert_eq!((relay.conns(), relay.requests().len()), (0, 0));
            assert!(lock(&app.browser).is_empty());
            let p = app.prefs();
            assert!(!p.enabled && !p.team, "{state:?}");
            assert!(!p.resume.any(), "{state:?}");

            // It may run after all: nothing is asked and nothing starts, now or at a launch
            // after it.
            app.gate(true);
            app.host.leave_tick(Instant::now());
            app.host.feed(RelayFeed::Link(false));
            app.host.feed(RelayFeed::Link(true));
            app.host.join_starts();
            assert!(app.host.settled_status().ask.is_none(), "{state:?}");
            assert!(!app.host.is_running(), "{state:?}");
            let app = App::over(app.dir, Arc::new(SystemResolver));
            app.gate(true);
            app.live();
            assert!(app.host.settled_status().ask.is_none(), "{state:?}");
            let p = app.prefs();
            assert!(!p.enabled && !p.team && !p.resume.any(), "{state:?}");
            assert_eq!(relay.conns(), 0);
        }
    }
}

/// "Reconnect by myself", the room left by the clock, the plugin switched off: switching it on is
/// no Start sharing, not in this run and not in the next.
#[test]
fn switching_the_plugin_on_starts_no_sharing() {
    for restarted in [false, true] {
        let app = App::new();
        let relay = Relay::new();
        left_on(&app, &relay.address(), RelayOnStart::Reconnect);
        update_relay_plugin_prefs(&app.dirs(), |p| {
            *p = RelayPrefs {
                team: false,
                ..p.clone().switched(false)
            };
        })
        .unwrap();
        // The launch as a run that has the room left behind it: no gate was opened yet.
        assert!(app.prefs().resume.share);
        app.host.plugin_switched_off();
        assert!(!app.prefs().resume.any(), "nothing to come back to");
        let app = if restarted {
            App::over(app.dir, Arc::new(SystemResolver))
        } else {
            app
        };
        app.host.set_gate(PackageState::Ready, false);
        app.live();
        app.gate(true);
        app.host.feed(RelayFeed::Link(false));
        app.host.feed(RelayFeed::Link(true));
        app.host.join_starts();
        assert!(!app.prefs().enabled && !app.prefs().team);
        assert!(!app.host.is_running() && relay.conns() == 0);
    }
}

/// The normal launch keeps both choices: the plugin is there and on at the first look.
#[test]
fn a_launch_with_the_plugin_on_reconnects_by_itself() {
    let app = App::new();
    left_on(&app, "wss://relay.example.org", RelayOnStart::Reconnect);
    update_relay_plugin_prefs(&app.dirs(), |p| {
        *p = RelayPrefs {
            team: false,
            ..p.clone().switched(false)
        };
    })
    .unwrap();
    app.gate(true);
    // Of what was on; without a sign-in on this PC sharing goes off again.
    assert!(app.prefs().team && !app.prefs().resume.any());
}

/// The gate opens: the question of the launch, once, and the app's own two requests.
#[test]
fn the_question_waits_for_the_plugin() {
    let app = App::new();
    let relay = Relay::new();
    left_on(&app, &relay.address(), RelayOnStart::Ask);
    app.gate(true);
    until("asked", || app.host.settled_status().ask.is_some());
    assert!(!app.prefs().enabled, "nothing joins until the answer");
    app.live();
    a_while();
    assert_eq!(relay.conns(), 0);
    // It closes: the question goes with it.
    app.gate(false);
    assert!(app.host.settled_status().ask.is_none());
    app.gate(true);
    a_while();
    assert!(app.host.settled_status().ask.is_none(), "once a launch");
}

/// `room_check_is_the_hosts`: the plugin starts neither request and hears of neither.
#[test]
fn the_room_check_is_the_hosts() {
    let r = Rig::connected();
    let events = lock(&r.script.seen).len();
    let relay = RelayAddress::parse_setting(&r.relay.address()).unwrap();
    let other = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
    let auth = auth::PluginAuth(r.app.host.slot().unwrap().clone());
    use crate::relay::RelayAuth;
    let token = ClientToken::parse(TOKEN).unwrap().for_relay(&relay);
    assert_eq!(auth.answers(&relay), Ok(()));
    let asked = r.relay.requests();
    assert!(asked[0].starts_with("GET /healthz "));
    for planted in [TOKEN, "alpha", "Authorization", "Cookie"] {
        assert!(!asked[0].contains(planted), "{planted}");
    }
    assert_eq!(auth.my_rooms(&relay, &token), MyRooms::NotSupported);
    assert!(r.relay.requests()[1].starts_with("GET /rooms "));
    // Not to another one.
    assert_eq!(auth.my_rooms(&other, &token), MyRooms::SignIn);
    r.relay.answer(302, "");
    assert!(matches!(
        auth.my_rooms(&relay, &token),
        MyRooms::Unreachable(_)
    ));
    assert_eq!(lock(&r.script.seen).len(), events);
}

/// `no_plugin_no_relay`: a full `[relay]` of 2.2, and no package.
#[test]
fn no_plugin_no_relay() {
    let relay = Relay::new();
    let app = App::new();
    let dirs = app.dirs();
    starorg_core::config::update_relay_prefs(&dirs, |p| {
        *p = RelayPrefs {
            plugin: true,
            enabled: true,
            consent: starorg_core::config::RELAY_CONSENT,
            team: true,
            address: relay.address(),
            room: "alpha".into(),
            groups: starorg_core::config::RelayGroupPrefs {
                ship: true,
                ..Default::default()
            },
            on_start: RelayOnStart::Reconnect,
            resume: RelayResume {
                share: true,
                team: true,
            },
            ..RelayPrefs::default()
        };
    })
    .unwrap();
    let before = Config::load(&dirs).unwrap().extra.get("relay").cloned();
    app.host.set_gate(PackageState::NotInstalled, false);
    app.live();
    app.host.retry();
    a_while();
    let s = app.host.settled_status();
    assert!(!s.plugin && s.ask.is_none() && s.settings.address.is_empty());
    assert!(!app.host.is_running());
    assert_eq!((relay.conns(), relay.requests().len()), (0, 0));
    assert_eq!(app.keyring.reads.load(Ordering::SeqCst), 0);
    let cfg = Config::load(&dirs).unwrap();
    assert_eq!(
        cfg.extra.get("relay").cloned(),
        before,
        "[relay] is not touched"
    );
    // The installed plugin does not start from it either (the import is a task of its own).
    app.gate(true);
    assert!(!app.prefs().enabled && app.prefs().address.is_empty());
}

/// A command that was on its way when the gate closed switches nothing on.
#[test]
fn a_late_save_starts_nothing() {
    let r = Rig::connected();
    r.app.gate(false);
    until("closed", || r.relay.open() == 0);
    let _ = r.app.host.set_settings(RelaySettingsRequest {
        settings: sharing(&r.relay.address()),
        password: None,
    });
    let config = SlotConfig::new(r.app.dirs());
    use crate::relay::RelayConfigStore;
    config
        .save(&RelayPrefs {
            enabled: true,
            team: true,
            consent: starorg_core::config::RELAY_CONSENT,
            ..r.app.prefs()
        })
        .unwrap();
    assert!(!r.app.prefs().enabled && !r.app.prefs().team);
}

/// `update_block_and_uninstall_end_sharing`, the relay's side.
#[test]
fn what_ends_sharing() {
    // The switch off: sharing off, See my team and the sign-in stay.
    let r = Rig::connected();
    let mut s = sharing(&r.relay.address());
    s.team = true;
    r.app.save(&s, None);
    r.app.host.plugin_switched_off();
    until("closed", || r.relay.open() == 0);
    let p = r.app.prefs();
    assert!(!p.enabled && p.team && p.address == s.address.replace("ws://", "http://"));
    let names = || relay_plugin_secrets(&Config::load(&r.app.dirs()).unwrap());
    assert_eq!(names().len(), 2, "the token and the door");

    // An approved update, a block, a changed file: nothing to reconnect to.
    r.app.gate(true);
    r.app.save(&s, None);
    until("again", || r.app.host.is_running());
    r.app.host.plugin_consent_ended().unwrap();
    until("closed", || r.relay.open() == 0);
    let p = r.app.prefs();
    assert!(!p.enabled && !p.team && !p.resume.any());
    assert_eq!(names().len(), 2);
    let before = std::fs::read(r.app.dirs().config.join("config.toml")).unwrap();
    r.app.host.plugin_consent_ended().unwrap();
    let after = std::fs::read(r.app.dirs().config.join("config.toml")).unwrap();
    assert_eq!(before, after, "said again it writes nothing");

    // Removed: the secrets of every address and the room id; the settings stay.
    r.app.gate(true);
    let mut other = s.clone();
    (other.address, other.enabled) = ("wss://relay.example.org".into(), false);
    r.app.save(&other, Some("other-made-up-pass"));
    r.app.sign_in(&another_token());
    assert_eq!(names().len(), 4);
    r.app.host.plugin_removed().unwrap();
    assert_eq!(names(), [""; 0]);
    let p = r.app.prefs();
    assert_eq!((p.room.as_str(), p.room_id), ("alpha", None));
    r.app.gate(true);
    assert!(!r.app.host.settled_status().sign_in.signed_in);
}

/// `config.toml` cannot be written.
#[cfg(unix)]
struct ReadOnly(std::path::PathBuf);

#[cfg(unix)]
impl ReadOnly {
    fn new(dirs: &AppDirs) -> ReadOnly {
        Self::mode(&dirs.config, 0o555);
        ReadOnly(dirs.config.clone())
    }
    fn mode(at: &std::path::Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

#[cfg(unix)]
impl Drop for ReadOnly {
    fn drop(&mut self) {
        Self::mode(&self.0, 0o755);
    }
}

/// The end of the consent that cannot be saved is told, so nothing takes the plugin's place, and
/// this run shares nothing all the same.
#[cfg(unix)]
#[test]
fn a_consent_that_cannot_be_ended_is_told() {
    let r = Rig::connected();
    let locked = ReadOnly::new(&r.app.dirs());
    assert!(r.app.host.plugin_consent_ended().is_err());
    until("closed", || r.relay.open() == 0);
    assert!(r.app.host.plugin_removed().is_err());
    drop(locked);
    assert!(r.app.prefs().enabled, "the file still has it");
    r.app.gate(true);
    a_while();
    assert!(!r.app.host.is_running());
    r.app.host.plugin_consent_ended().unwrap();
    assert!(!r.app.prefs().enabled);
}

/// A removal goes on after a failure: every other secret and the room id go, and it is told.
#[cfg(unix)]
#[test]
fn removing_the_secrets_does_not_stop_half_way() {
    /// Makes the settings unwritable with its first delete, for as many deletes as said.
    struct Locks {
        dirs: AppDirs,
        kept: MemoryStore,
        lock: Mutex<Option<ReadOnly>>,
        /// This one is refused by the keyring.
        refuses: Option<usize>,
        deletes: AtomicUsize,
    }
    impl TokenStore for Locks {
        fn get(
            &self,
            slot: Slot,
        ) -> Result<Option<(String, crate::contract::types::TokenStoreKind)>, String> {
            self.kept.get(slot)
        }
        fn set(
            &self,
            slot: Slot,
            token: &str,
        ) -> Result<crate::contract::types::TokenStoreKind, String> {
            self.kept.set(slot, token)
        }
        fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
            let n = self.deletes.fetch_add(1, Ordering::SeqCst);
            if self.refuses == Some(n) {
                let kept = crate::tokens::KeptIn::Unknown;
                return Err(DeleteError::new(kept, "refused"));
            }
            // Writable again from the second on.
            let mut lock = lock(&self.lock);
            *lock = (n == 0).then(|| ReadOnly::new(&self.dirs));
            self.kept.delete(slot)
        }
    }

    for refuses in [None, Some(1)] {
        let app = App::new();
        app.gate(true);
        for (address, room) in [
            ("wss://relay.example.org", "alpha"),
            ("wss://b.example.org", "b"),
        ] {
            let mut s = sharing(address);
            (s.enabled, s.room) = (false, room.into());
            app.save(&s, Some(PASSWORD));
            app.sign_in(TOKEN);
        }
        update_relay_plugin_prefs(&app.dirs(), |p| p.room_id = Some(ROOM_ID.into())).unwrap();
        let names = || relay_plugin_secrets(&Config::load(&app.dirs()).unwrap());
        let slots: Vec<Slot> = (names().iter())
            .map(|n| Slot::PluginSecret(u128::from_str_radix(n, 16).unwrap()))
            .collect();
        assert_eq!(slots.len(), 4);
        let store = Locks {
            dirs: app.dirs(),
            kept: MemoryStore::default(),
            lock: Mutex::default(),
            refuses,
            deletes: AtomicUsize::default(),
        };
        for slot in &slots {
            store.kept.set(*slot, "made up").unwrap();
        }
        let why = SlotConfig::new(app.dirs()).forget_all(&store).unwrap_err();
        assert!(why.starts_with("config.toml not saved"), "the first: {why}");
        let left = slots.iter().filter(|s| store.kept.get(**s) != Ok(None));
        assert_eq!(left.count(), usize::from(refuses.is_some()));
        assert_eq!(app.prefs().room_id, None);
        // What is still named goes with the next removal.
        assert_eq!(names().len(), 1 + usize::from(refuses.is_some()));
        SlotConfig::new(app.dirs()).forget_all(&store).unwrap();
        assert!(names().is_empty() && slots.iter().all(|s| store.kept.get(*s) == Ok(None)));
    }
}

/// `secret_names_are_closed`: a secret is one address's (and a door one room's), under names
/// that say nothing, and never the built-in relay's.
#[test]
fn secrets_are_kept_per_address() {
    let bad = r#"[{"t":"secret_set","name":"door","value":"a.b.c"}]"#;
    assert!(starorg_plugin_api::wasm::parse_answer(bad.as_bytes()).is_err());

    let app = App::new();
    app.gate(true);
    let mut s = sharing("wss://relay.example.org");
    s.enabled = false;
    app.save(&s, Some(PASSWORD));
    app.sign_in(TOKEN);
    let state = |app: &App| {
        let s = app.host.settled_status();
        (s.sign_in.signed_in, s.door.is_some())
    };
    assert_eq!(state(&app), (true, true));
    s.address = "wss://other.example.org".into();
    app.save(&s, None);
    assert_eq!(state(&app), (false, false), "another address");
    s.address = "wss://relay.example.org".into();
    s.room = "beta".into();
    app.save(&s, None);
    assert_eq!(state(&app), (true, false), "another room");
    s.room = "alpha".into();
    app.save(&s, None);
    assert_eq!(state(&app), (true, true), "back");
    for slot in [Slot::RelayToken, Slot::RelayDoor] {
        assert_eq!(app.keyring.kept.get(slot), Ok(None));
    }
    app.host.sign_out().unwrap();
    assert_eq!(state(&app), (false, true));
    let text = std::fs::read_to_string(app.dirs().config.join("config.toml")).unwrap();
    assert!(!text.contains(PASSWORD) && !text.contains(TOKEN));
}

// --- Join links ----------------------------------------------------------------------------------

/// A link without the plugin says which plugin it needs and waits; with it, it is a link.
#[test]
fn a_join_link_names_the_plugin_it_needs() {
    let link = format!(
        "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite={ROOM_ID}"
    );
    let app = App::new();
    app.host.set_gate(PackageState::NotInstalled, false);
    let refused = app.host.parse_link(&link).refused.unwrap();
    assert_eq!(refused.reason, "needs_plugin");
    assert!(refused.message.contains("Telemetry relay plugin"));
    app.host.set_gate(PackageState::ListTooOld, false);
    let refused = app.host.parse_link(&link).refused.unwrap();
    assert_eq!(refused.reason, "plugin_not_ready");
    assert!(refused.message.contains("connect to the internet once"));
    // Installed, its switch off: accepting it does nothing by itself.
    app.host.set_gate(PackageState::Ready, false);
    let join = app.host.parse_link(&link).join.unwrap();
    assert!(join.turns_plugin_on);
    assert!(app.host.accept_join(&link).is_err());
    assert_eq!(app.prefs(), RelayPrefs::default());
    app.gate(true);
    app.host.accept_join(&link).unwrap();
    let p = app.prefs();
    assert_eq!(
        (p.room.as_str(), p.enabled, p.team),
        ("alpha", false, false)
    );
    assert!(app.host.settled_status().door.is_some());
    assert_eq!(app.keyring.kept.get(Slot::RelayDoor), Ok(None));
}
