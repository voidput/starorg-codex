//! What the relay plugin may ask for, through the runner: the socket, the two posts, the
//! browser, its token, the team and "help is ready". Every action is held against the mode and
//! the instance it comes from; nothing here waits.

use std::sync::Arc;
use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{
    Action, EventKind, HttpFailClass, HttpRoute, Opaque, SecretName, TeamInput,
};
use starorg_plugin_host::sandbox::{Cx, EventSink, Outcome, Service, StartProfile, StopCause};
use starorg_plugin_host::team_input::rebuild;
use starorg_plugin_net::{OpenRefused, Post, PostFailure, SendRefused, WsOpen};
use starorg_relay::{ClientToken, RelayAddress};

use super::super::services::{Rate, net};
use super::link::{Issued, Link};

/// How often what is shared is looked at.
const FEED_EVERY: Duration = Duration::from_millis(250);
/// The team is drawn at most this often.
const TEAM_EVERY: Duration = Duration::from_millis(250);
/// Threads for posts and changes of the token in a minute.
const POSTS: usize = 6;
const TOKENS: usize = 6;

pub struct RelayService {
    link: Arc<Link>,
    inst: Option<u64>,
    posts: Rate,
    tokens: Rate,
    /// This instance heard that the address and room are locked.
    told_locked: bool,
    next_feed: Option<Instant>,
    team: Option<TeamInput>,
    team_at: Option<Instant>,
}

impl RelayService {
    pub fn new(link: Arc<Link>) -> RelayService {
        RelayService {
            link,
            inst: None,
            posts: Rate::new(POSTS),
            tokens: Rate::new(TOKENS),
            told_locked: false,
            next_feed: None,
            team: None,
            team_at: None,
        }
    }

    fn open(&mut self, no: u64, cx: &Cx<'_>) -> Outcome {
        let asked = {
            let mut s = self.link.lock();
            s.serving_mut(no)
                .map(|(_, c)| (c.relay.clone(), c.room.clone(), c.ws_mode()))
        };
        let Some((relay, room, mode)) = asked else {
            return Outcome::Denied("idle");
        };
        let policy = self.link.policy(&relay);
        let rt = tauri::async_runtime::handle();
        // Under the lock: a restart meanwhile closes this socket, not the next one's.
        let mut s = self.link.lock();
        if s.serving_mut(no).is_none() {
            return Outcome::Denied("late");
        }
        let _in_runtime = rt.inner().enter();
        let opened = self.link.ws.open(WsOpen {
            relay,
            room,
            mode,
            policy,
        });
        match opened {
            Ok(mut events) => {
                let link = self.link.clone();
                rt.inner().spawn(async move {
                    while let Some(e) = events.recv().await {
                        if !link.socket_said(no, e) {
                            return;
                        }
                    }
                });
                Outcome::Taken
            }
            Err(OpenRefused::Locked(code)) => {
                // Once: a plugin that answers it with another try would go round for ever.
                if !std::mem::replace(&mut self.told_locked, true) {
                    cx.events.push(EventKind::WsClosed {
                        code: Some(code),
                        reason: Opaque(String::new()),
                    });
                }
                Outcome::Denied("final_close")
            }
            Err(OpenRefused::AlreadyOpen) => Outcome::Denied("already_open"),
            Err(OpenRefused::Idle) => Outcome::Denied("idle"),
            Err(OpenRefused::NoRuntime) => {
                cx.events.push(EventKind::WsClosed {
                    code: None,
                    reason: Opaque("the connection failed".into()),
                });
                Outcome::Taken
            }
        }
    }

    fn send(&self, no: u64, text: &str) -> Outcome {
        let mut s = self.link.lock();
        let Some((inst, conn)) = s.serving_mut(no) else {
            return Outcome::Denied("idle");
        };
        match self.link.ws.send(text.to_string()) {
            Ok(()) => {
                if std::mem::replace(&mut inst.greeted, true) {
                    conn.sent += 1;
                }
                Outcome::Taken
            }
            Err(SendRefused::NotOpen) => Outcome::Denied("not_open"),
            Err(SendRefused::TooBig) => Outcome::Denied("too_big"),
            Err(SendRefused::RateLimited) => Outcome::Denied("rate"),
            Err(SendRefused::ViewSpent) => Outcome::Denied("view_spent"),
        }
    }

    fn post(
        &mut self,
        no: u64,
        id: u32,
        route: HttpRoute,
        verifier: Option<&str>,
        cx: &Cx<'_>,
    ) -> Outcome {
        let refused = |class, code| {
            cx.events.push(EventKind::HttpFailed { id, class });
            Outcome::Denied(code)
        };
        if !self.posts.take(cx.now) {
            return refused(HttpFailClass::RateLimited, "rate");
        }
        let work = {
            let mut s = self.link.lock();
            match (route, verifier) {
                (HttpRoute::Exchange, Some(v)) => s.sign_in_of(no).and_then(|q| {
                    let pending = q.pending.take()?;
                    let verifier = v.to_string();
                    Some(Work::Exchange(q.no, q.relay.clone(), pending, verifier))
                }),
                (HttpRoute::Refresh, None) => s
                    .serving_mut(no)
                    .map(|(_, c)| Work::Refresh(c.relay.clone(), c.token.clone())),
                _ => None,
            }
        };
        let Some(work) = work else {
            return refused(HttpFailClass::Refused, "nothing_to_post");
        };
        let (link, events) = (self.link.clone(), cx.events.clone());
        let started = std::thread::Builder::new()
            .name("relay-plugin-post".into())
            .spawn(move || work.run(&link, no, id, &events));
        if started.is_err() {
            return refused(HttpFailClass::Network, "no_thread");
        }
        Outcome::Taken
    }

    /// Kept only when this instance's own post just brought it.
    fn set_token(&mut self, no: u64, value: &str, cx: &Cx<'_>) -> Outcome {
        if !self.tokens.take(cx.now) {
            return Outcome::Denied("rate");
        }
        let mut s = self.link.lock();
        let quoted = format!("\"{value}\"");
        let issued = s.inst.as_ref().filter(|i| i.no == no).and_then(|i| {
            let from = i.answers.iter().rev().find(|(_, b)| b.contains(&quoted));
            from.map(|(what, _)| what.clone())
        });
        let Some(issued) = issued else {
            return Outcome::Denied("not_issued");
        };
        if ClientToken::parse(value).is_err() {
            return Outcome::Denied("not_a_client_token");
        }
        match issued {
            Issued::SignIn(sign_in) => {
                let Some(q) = s.sign_in_of(no).filter(|q| q.no == sign_in) else {
                    return Outcome::Denied("late");
                };
                q.token = Some(ClientToken::issued(value.to_string(), &q.relay));
                self.link.changed.notify_all();
            }
            Issued::Renewal(old) => {
                let Some((_, c)) = s.serving_mut(no).filter(|(_, c)| c.token == old) else {
                    return Outcome::Denied("late");
                };
                let new = ClientToken::issued(value.to_string(), &c.relay);
                c.token = new.clone();
                let relay = c.relay.clone();
                // It may open the socket again in the same answer.
                self.link.ws.token_accepted(c.relay.origin(), &c.room);
                self.link
                    .tell_host(move |renewed, _| renewed(&new, &relay, &old));
            }
        }
        Outcome::Taken
    }

    fn forget_token(&mut self, no: u64, cx: &Cx<'_>) -> Outcome {
        if !self.tokens.take(cx.now) {
            return Outcome::Denied("rate");
        }
        let mut s = self.link.lock();
        let Some(token) = s.serving_mut(no).map(|(_, c)| c.token.clone()) else {
            return Outcome::Denied("idle");
        };
        self.link.tell_host(move |_, forgot| forgot(&token));
        Outcome::Taken
    }

    fn open_browser(&self, no: u64, challenge: &str) -> Outcome {
        let mut s = self.link.lock();
        match s.sign_in_of(no).filter(|q| q.challenge.is_none()) {
            Some(q) => {
                q.challenge = Some(challenge.to_string());
                self.link.changed.notify_all();
                Outcome::Taken
            }
            None => Outcome::Denied("no_sign_in"),
        }
    }

    /// Draws the latest team, at most four times a second.
    fn show_team(&mut self, no: u64, now: Instant) -> Outcome {
        if self.team_at.is_some_and(|t| now < t + TEAM_EVERY) {
            return Outcome::Taken;
        }
        let Some(input) = self.team.take() else {
            return Outcome::Taken;
        };
        let Ok(built) = rebuild(&input) else {
            return Outcome::Denied("team");
        };
        self.team_at = Some(now);
        if let Some((inst, conn)) = self.link.lock().serving_mut(no) {
            conn.show_team(built.team, built.pulses, &mut inst.alerts);
        }
        Outcome::Taken
    }

    fn receives(&self, no: u64) -> bool {
        let mut s = self.link.lock();
        s.serving_mut(no).is_some_and(|(_, c)| c.mode.receives())
    }

    fn over(&mut self) {
        if let Some(no) = self.inst.take() {
            self.link.ended(no);
        }
        (self.next_feed, self.team, self.team_at) = (None, None, None);
    }
}

/// One post, on a thread of its own.
enum Work {
    Exchange(
        u64,
        RelayAddress,
        starorg_plugin_net::PendingExchange,
        String,
    ),
    Refresh(RelayAddress, ClientToken),
}

impl Work {
    fn run(self, link: &Link, no: u64, id: u32, events: &EventSink) {
        let (answer, issued) = match self {
            Work::Exchange(sign_in, relay, pending, verifier) => {
                let post = Post::Exchange {
                    sign_in: pending,
                    verifier: &verifier,
                };
                let answer = link.posts.post(&relay, post, &link.policy(&relay));
                (answer, Issued::SignIn(sign_in))
            }
            Work::Refresh(relay, token) => {
                let post = Post::Refresh {
                    token: &token,
                    stored_under: token.origin().unwrap_or_default(),
                };
                let answer = link.posts.post(&relay, post, &link.policy(&relay));
                (answer, Issued::Renewal(token))
            }
        };
        let mut s = link.lock();
        if let Issued::SignIn(sign_in) = issued
            && let Some(q) = s.sign_in_of(no).filter(|q| q.no == sign_in)
        {
            q.failed = match &answer {
                Ok(a) if a.status == 200 => None,
                Ok(a) => Some(format!("the relay refused the sign-in (HTTP {})", a.status)),
                Err(PostFailure::Address(e)) => Some(e.to_string()),
                Err(e) => Some(format!("cannot reach the relay ({})", e.code())),
            };
            link.changed.notify_all();
        }
        if let Ok(a) = &answer
            && a.status == 200
            && let Some(i) = s.inst.as_mut().filter(|i| i.no == no)
        {
            // Of each kind only the last.
            i.answers.retain(|(what, _)| {
                std::mem::discriminant(what) != std::mem::discriminant(&issued)
            });
            i.answers.push((issued, a.body.clone()));
        }
        // With the lock: nothing it leads to finds the answer missing above.
        events.push(match answer {
            Ok(a) => EventKind::Http {
                id,
                status: a.status,
                body: Opaque(a.body),
            },
            Err(e) => net::failed(id, e),
        });
    }
}

impl Service for RelayService {
    fn name(&self) -> &'static str {
        "relay"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["shared", "user_origin", "sign_in", "secrets", "team"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        self.over();
        let no = self.link.began(cx.events.clone());
        self.inst = Some(no);
        self.told_locked = false;
        let mut s = self.link.lock();
        if let Some((inst, conn)) = s.serving_mut(no) {
            self.next_feed = Some(cx.now);
            if let Some(help) = conn.help_left() {
                inst.sink.push(help);
            }
        }
    }

    fn start_profile(&self) -> Option<StartProfile> {
        self.inst.map(|no| self.link.profile(no))
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        let Some(no) = self.inst else {
            return Outcome::NotMine;
        };
        match action {
            Action::WsOpen {} => self.open(no, cx),
            Action::WsSend { text } => self.send(no, &text.0),
            Action::WsClose {} => {
                let mut s = self.link.lock();
                let Some((inst, _)) = s.serving_mut(no) else {
                    return Outcome::Denied("idle");
                };
                (inst.open, inst.help_ready) = (false, false);
                self.link.ws.stop();
                Outcome::Taken
            }
            Action::HttpPost {
                id,
                route,
                verifier,
            } => self.post(no, *id, *route, verifier.as_ref().map(|v| v.0.as_str()), cx),
            Action::SignInOpen { challenge } => self.open_browser(no, challenge),
            Action::SecretSet {
                name: SecretName::Token,
                value,
            } => self.set_token(no, &value.0, cx),
            Action::SecretDelete {
                name: SecretName::Token,
            } => self.forget_token(no, cx),
            Action::Team(team) => {
                if !self.receives(no) {
                    return Outcome::Denied("not_receiving");
                }
                self.team = Some(team.clone());
                self.show_team(no, cx.now)
            }
            Action::HelpReady { ready } => {
                let mut s = self.link.lock();
                match s.serving_mut(no) {
                    Some((inst, conn)) if conn.mode.sends() => {
                        inst.help_ready = *ready;
                        Outcome::Taken
                    }
                    _ => Outcome::Denied("not_sharing"),
                }
            }
            _ => Outcome::NotMine,
        }
    }

    fn wake(&self) -> Option<Instant> {
        let team = self.team.as_ref().and(self.team_at).map(|t| t + TEAM_EVERY);
        [self.next_feed, team].into_iter().flatten().min()
    }

    fn on_wake(&mut self, cx: &mut Cx<'_>) {
        let Some(no) = self.inst else {
            return;
        };
        if self.next_feed.is_some_and(|t| t <= cx.now) {
            self.next_feed = Some(cx.now + FEED_EVERY);
            self.link.feed(no, cx.now);
        }
        self.show_team(no, cx.now);
    }

    fn on_stop(&mut self, _: StopCause) {
        self.over();
    }
}

impl Drop for RelayService {
    /// After a panic no `on_stop` came: the socket goes all the same.
    fn drop(&mut self) {
        self.over();
    }
}
