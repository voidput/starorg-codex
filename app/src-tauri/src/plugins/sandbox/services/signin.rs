//! The browser sign-in of a sandboxed plugin at a host its package names (spec 22.15.8).
//!
//! It begins with the user's press in the app and nowhere else: [`SignInDesk::click`] tells the
//! running plugin, which may then open the browser once, within two minutes. The host makes the
//! state, listens for the browser on this PC, keeps the code and adds it to the one exchange.
//! The plugin brings the challenge and its verifier, and sees the answer to the exchange.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use starorg_plugin_api::manifest::{SignIn, TokenBody};
use starorg_plugin_api::wasm::{
    Action, EventKind, HttpRoute, Opaque, SignInError as Code, SignInOutcome,
};
use starorg_plugin_host::sandbox::{Cx, EventSink, Outcome, Pushed, Service, StopCause};
use starorg_plugin_net::signin::CALLBACK_TIMEOUT;
use starorg_plugin_net::{
    CallbackListener, ExchangeAt, HttpAnswer, NamedService, PendingExchange, PostFailure, Secret,
    ServerAddress, SignInError, SignInStart, SignInTarget, Ticket,
};

use super::lock;
use super::net::failed;
use super::secrets::stands_in;
use super::server::{counted, told, way};
use super::usage::{Usage, today};
use crate::contract::real::Browser;
use crate::tokens::Keyring;

/// How long after the press the plugin may open the browser.
pub const OPEN_WITHIN: Duration = Duration::from_secs(120);

/// What signing in needs from the system; tests bring their own.
#[derive(Clone)]
pub struct SignInParts {
    pub keyring: Arc<dyn Keyring>,
    pub browser: Browser,
}

impl SignInParts {
    pub fn system() -> SignInParts {
        SignInParts {
            keyring: Arc::new(crate::tokens::OsKeyring),
            browser: Arc::new(|url| {
                // Only what `SignInTarget::named` makes, or a button's fixed address.
                if !url.starts_with("https://") {
                    return Err("not a web address".into());
                }
                open::that_detached(url).map_err(|e| e.to_string())
            }),
        }
    }
}

/// The longest single step of a sign-in: the press, the browser, or the exchange. A plugin that
/// does nothing for longer has given up.
const STEP: Duration = Duration::from_secs(150);

/// How far the sign-in is that the user last began, for the plugin's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignInPhase {
    /// None is under way: none was begun, or the last one is kept.
    #[default]
    None,
    Waiting,
    /// The page the user was sent to said no, or its host did.
    Refused,
    Failed,
}

#[derive(Default)]
struct State {
    /// The instance that may sign in.
    live: Option<EventSink>,
    /// Counts presses and ends: whatever belongs to an earlier one is dropped.
    turn: u64,
    /// Not used yet.
    clicked: Option<Instant>,
    /// The browser came back; the exchange was not asked for yet.
    pending: Option<PendingExchange>,
    /// The body of the 200 answer to this instance's last exchange.
    answer: Option<Secret>,
    phase: SignInPhase,
    /// When the step that `phase` waits for began.
    since: Option<Instant>,
}

impl State {
    fn next(&mut self) {
        self.turn += 1;
        self.clicked = None;
        self.pending = None;
        self.answer = None;
        self.is(SignInPhase::None);
    }

    fn is(&mut self, phase: SignInPhase) {
        self.phase = phase;
        self.since = (phase == SignInPhase::Waiting).then(Instant::now);
    }
}

/// Where the user's press and the plugin's sign-in meet. One for each slot.
#[derive(Default)]
pub struct SignInDesk(Mutex<State>);

/// Why a press did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickError {
    /// The plugin does not run, or has no sign-in it may start.
    NotRunning,
    /// Its queue is full.
    Busy,
    /// The system has no secure random numbers.
    Random,
}

impl SignInDesk {
    /// The user pressed Connect. A sign-in that is still open is given up for the new one.
    pub fn click(&self, random: Option<String>) -> Result<(), ClickError> {
        let mut s = lock(&self.0);
        let live = s.live.clone().filter(EventSink::is_open);
        let live = live.ok_or(ClickError::NotRunning)?;
        let random = random.ok_or(ClickError::Random)?;
        s.next();
        // Before the event: the plugin can answer it at once.
        s.clicked = Some(Instant::now());
        s.is(SignInPhase::Waiting);
        let told = live.push(EventKind::SignIn {
            random: Opaque(random),
        });
        let error = match told {
            Pushed::Queued | Pushed::Replaced => return Ok(()),
            Pushed::Full => ClickError::Busy,
            Pushed::Denied | Pushed::Over => ClickError::NotRunning,
        };
        s.clicked = None;
        s.is(SignInPhase::None);
        Err(error)
    }

    /// Whatever is under way comes to nothing.
    pub fn cancel(&self) {
        lock(&self.0).next();
    }

    pub fn phase(&self) -> SignInPhase {
        let s = lock(&self.0);
        match s.since {
            Some(at) if at.elapsed() > STEP => SignInPhase::Failed,
            _ => s.phase,
        }
    }

    /// What the plugin wanted to keep of the answer is kept, or could not be.
    pub fn kept(&self, done: bool) {
        let mut s = lock(&self.0);
        // Not after a newer press: that one is under way.
        if s.answer.is_some() {
            s.is(match done {
                true => SignInPhase::None,
                false => SignInPhase::Failed,
            });
        }
    }

    /// Does `token` stand in the answer to the exchange?
    pub fn answered(&self, token: &str) -> bool {
        let s = lock(&self.0);
        let answer = s.answer.as_ref();
        answer.is_some_and(|a| stands_in(a.expose_secret(), token))
    }

    /// The sign-in has failed, if `now` says that it can have.
    fn ends_if(&self, now: impl FnOnce(&mut State) -> bool) -> bool {
        let mut s = lock(&self.0);
        let ends = now(&mut s);
        if ends {
            s.is(SignInPhase::Failed);
        }
        ends
    }

    fn is_turn(&self, turn: u64) -> bool {
        lock(&self.0).turn == turn
    }

    /// Changes the state if nothing newer began. `false`: something did.
    fn if_turn(&self, turn: u64, change: impl FnOnce(&mut State)) -> bool {
        let mut s = lock(&self.0);
        let ok = s.turn == turn;
        if ok {
            change(&mut s);
        }
        ok
    }
}

/// `sign_in_open` and `http_post`.
pub struct SignInService {
    desk: Arc<SignInDesk>,
    at: SignIn,
    /// The one the user entered, when `at` is there.
    server: Option<ServerAddress>,
    browser: Browser,
    named: Arc<NamedService>,
    usage: Arc<Usage>,
    sent_per_day: u64,
    /// The page shows another [`SignInPhase`].
    changed: Arc<dyn Fn() + std::marker::Send + Sync>,
    send: Arc<Send>,
}

/// Sends the exchange. Blocking.
type Send = dyn Fn(Ticket) -> Result<HttpAnswer, PostFailure> + std::marker::Send + Sync;

impl SignInService {
    pub fn new(
        desk: Arc<SignInDesk>,
        at: SignIn,
        browser: Browser,
        named: Arc<NamedService>,
        usage: Arc<Usage>,
        sent_per_day: u64,
        changed: Arc<dyn Fn() + std::marker::Send + Sync>,
    ) -> SignInService {
        SignInService {
            desk,
            at,
            server: None,
            browser,
            named,
            usage,
            sent_per_day,
            changed,
            send: Arc::new(Ticket::send),
        }
    }

    /// With the server the user entered, for a plugin that has `user_server`.
    pub fn with_server(mut self, server: Option<ServerAddress>) -> SignInService {
        self.server = server;
        self
    }

    /// With another way to send, for tests: none of them leaves this PC.
    #[cfg(test)]
    pub fn sending(mut self, send: Arc<Send>) -> SignInService {
        self.send = send;
        self
    }

    fn open(&self, challenge: &str, turn: u64, cx: &Cx<'_>) -> Result<(), SignInError> {
        let at = &self.at;
        let to = way(&at.host, cx.granted, self.server.as_ref());
        let target = SignInTarget::named(&to.host, &at.login, &at.callback, &to.granted)
            .ok_or(SignInError::InvalidParams)?;
        let listener = CallbackListener::bind()?;
        let start = SignInStart::new(target, listener.port(), challenge)?;
        let (desk, browser, events) = (self.desk.clone(), self.browser.clone(), cx.events.clone());
        let changed = self.changed.clone();
        self.desk.if_turn(turn, |s| s.is(SignInPhase::Waiting));
        let started = std::thread::Builder::new()
            .name("plugin-sign-in".into())
            .spawn(move || {
                let over = || !desk.is_turn(turn) || !events.is_open();
                let code = if over() {
                    Err(SignInError::Cancelled)
                } else if browser(start.url()).is_err() {
                    // There is no page to come back from.
                    Err(SignInError::Listen("no browser".into()))
                } else {
                    listener.wait(&start, CALLBACK_TIMEOUT, &over)
                };
                let result = match code {
                    Ok(code) => {
                        let pending = start.into_pending(code);
                        let to_exchange = |s: &mut State| {
                            s.pending = Some(pending);
                            s.is(SignInPhase::Waiting);
                        };
                        if !desk.if_turn(turn, to_exchange) {
                            return;
                        }
                        done()
                    }
                    // The user pressed again: only the new sign-in is told of.
                    Err(_) if over() => return,
                    Err(e) => {
                        if desk.if_turn(turn, |s| s.is(phase_of(&e))) {
                            changed();
                        }
                        not_done(&e)
                    }
                };
                events.push(result);
            });
        started
            .map(drop)
            .map_err(|_| SignInError::Listen("no thread".into()))
    }

    fn exchange(&self, id: u32, verifier: &str, cx: &Cx<'_>) -> Result<(), PostFailure> {
        let (pending, turn) = {
            let mut s = lock(&self.desk.0);
            (s.pending.take(), s.turn)
        };
        let way = way(&self.at.host, cx.granted, self.server.as_ref());
        let hidden = way.hidden;
        let to = ExchangeAt {
            host: &way.host,
            path: &self.at.token,
            form: self.at.token_body == TokenBody::Form,
        };
        let ticket = self.named.begin_exchange(
            pending.ok_or(PostFailure::Refused)?,
            verifier,
            to,
            &way.granted,
            cx.now,
        )?;
        let (bytes, day) = (counted(&ticket, &self.at.host), today());
        if !self.usage.send(bytes, self.sent_per_day, day) {
            return Err(PostFailure::RateLimited);
        }
        let (desk, events, usage, send, changed) = (
            self.desk.clone(),
            cx.events.clone(),
            self.usage.clone(),
            self.send.clone(),
            self.changed.clone(),
        );
        self.desk.if_turn(turn, |s| s.is(SignInPhase::Waiting));
        let started = std::thread::Builder::new()
            .name("plugin-sign-in".into())
            .spawn(move || {
                let result = send(ticket);
                if matches!(result, Err(PostFailure::Address(_))) {
                    usage.unsent(bytes, day);
                }
                let result = told(result, hidden);
                // A good answer is not the end: the plugin has to keep something of it.
                let ended = match &result {
                    Ok(a) if a.status == 200 => None,
                    Ok(_) => Some(SignInPhase::Refused),
                    Err(_) => Some(SignInPhase::Failed),
                };
                if let Some(phase) = ended
                    && desk.if_turn(turn, |s| s.is(phase))
                {
                    changed();
                }
                let event = match result {
                    Ok(a) => {
                        let answer = (a.status == 200).then(|| Secret::new(a.body.clone()));
                        // Before the plugin can ask to keep something of it. Signed out or
                        // pressed again meanwhile: it is nobody's any more.
                        if !desk.if_turn(turn, |s| s.answer = answer) {
                            failed(id, PostFailure::Refused)
                        } else {
                            EventKind::Http {
                                id,
                                status: a.status,
                                body: Opaque(a.body),
                            }
                        }
                    }
                    Err(e) => failed(id, e),
                };
                events.push(event);
            });
        started.map(drop).map_err(|_| {
            self.usage.unsent(bytes, day);
            PostFailure::Network
        })
    }

    fn end(&self) {
        let mut s = lock(&self.desk.0);
        s.next();
        s.live = None;
    }
}

const fn phase_of(e: &SignInError) -> SignInPhase {
    match e {
        SignInError::Denied => SignInPhase::Refused,
        SignInError::Cancelled => SignInPhase::None,
        _ => SignInPhase::Failed,
    }
}

fn done() -> EventKind {
    EventKind::SignInResult {
        result: SignInOutcome::Done,
        error: None,
    }
}

fn not_done(e: &SignInError) -> EventKind {
    let code = match e {
        SignInError::Listen(_) => Code::Listen,
        SignInError::Timeout => Code::Timeout,
        SignInError::Cancelled => Code::Cancelled,
        SignInError::Denied => Code::Denied,
        SignInError::StateMismatch => Code::StateMismatch,
        SignInError::BadCallback => Code::BadCallback,
        SignInError::Random => Code::Random,
        SignInError::InvalidParams => Code::InvalidParams,
    };
    EventKind::SignInResult {
        result: SignInOutcome::Failed,
        error: Some(code),
    }
}

impl Service for SignInService {
    fn name(&self) -> &'static str {
        "sign_in"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["sign_in"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        let mut s = lock(&self.desk.0);
        s.next();
        s.live = Some(cx.events.clone());
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        match action {
            Action::SignInOpen { challenge } => {
                let (clicked, turn) = {
                    let mut s = lock(&self.desk.0);
                    (s.clicked.take(), s.turn)
                };
                match clicked {
                    None => return Outcome::Denied("no_click"),
                    Some(t) if cx.now.saturating_duration_since(t) > OPEN_WITHIN => {
                        return Outcome::Denied("click_too_old");
                    }
                    Some(_) => {}
                }
                if let Err(e) = self.open(challenge, turn, cx) {
                    if self.desk.if_turn(turn, |s| s.is(phase_of(&e))) {
                        (self.changed)();
                    }
                    cx.events.push(not_done(&e));
                }
                Outcome::Taken
            }
            Action::HttpPost {
                id,
                route,
                verifier,
            } => {
                let sent = match (route, verifier) {
                    (HttpRoute::Exchange, Some(v)) => self.exchange(*id, &v.0, cx),
                    // At a named host the user signs in again instead.
                    _ => Err(PostFailure::Refused),
                };
                let Err(e) = sent else { return Outcome::Taken };
                // It was the one exchange of this sign-in, or there is none it could be for.
                let waits = |s: &mut State| s.phase == SignInPhase::Waiting && s.clicked.is_none();
                if matches!(route, HttpRoute::Exchange) && self.desk.ends_if(waits) {
                    (self.changed)();
                }
                cx.events.push(failed(*id, e));
                match e {
                    PostFailure::Refused | PostFailure::RateLimited => Outcome::Denied(e.code()),
                    _ => Outcome::Taken,
                }
            }
            _ => Outcome::NotMine,
        }
    }

    /// The listener closes within a moment; an exchange that is under way ends by itself, and
    /// its answer goes to no one.
    fn on_stop(&mut self, _: StopCause) {
        self.end();
    }
}

impl Drop for SignInService {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
#[path = "signin_tests.rs"]
mod tests;
