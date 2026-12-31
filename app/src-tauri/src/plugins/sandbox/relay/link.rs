//! The relay connection as the host wants it, and the plugin's instance that serves it.
//!
//! [`crate::relay::RelayHost`] starts and drops a connection as it does with the built-in
//! publisher ([`Link::spawner`]). Each one is a [`Conn`]; the instance that runs serves the one
//! that was wanted when it started, or none (mode `idle`). Whatever must not carry over ends the
//! instance ([`Restart`]): the socket closes, the team empties, a fresh one starts.
//!
//! Lock order: the relay host's state, then this link's. The relay host is never called with the
//! link locked.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde_json::Value;
use starorg_plugin_api::wasm::{
    EventKind, HELP_LEFT_MAX_S, MAX_PLACE, Mode as WireMode, Opaque, Secrets, SignInError,
    SignInOutcome, StartSettings, StatusAction, StatusReason, StatusState, StopReason as Reason,
};
use starorg_plugin_host::sandbox::{Control, EventSink, Pushed, StartProfile, StatusBoard};
use starorg_plugin_net::{
    CheckError, PendingExchange, Policy, PostService, Resolve, RoomCheck, WsEvent, WsMode,
    WsService, check_target,
};
use starorg_relay::filter::HELP_TTL_S;
use starorg_relay::rooms::final_reason;
use starorg_relay::team::Pulses;
use starorg_relay::{
    ClientToken, Door, HelpCall, Mode, PublisherConfig, RelayAddress, RoomId, Selection, Status,
    Team, TeamLink, WelcomeRoom, frame_data, session_data, signals_data,
};
use starorg_share::team::{AlertBaseline, TeamAlert, aged};

use crate::relay::{PublisherPort, Spawn};

/// A frame at most this often.
pub(super) const FRAME_EVERY: Duration = Duration::from_secs(1);
/// After 4401 the plugin gets this long to renew before the page asks for a sign-in.
const RENEW_WITHIN: Duration = Duration::from_secs(10);
/// A reason said before a change that never came is forgotten after this long.
const HINT_FOR: Duration = Duration::from_secs(60);
/// What a dropped connection was replaced for also goes for the one that follows at once.
const PAIR_FOR: Duration = Duration::from_secs(10);

/// For a lookup of the relay's name that the window waits for.
const LOOKUP: Duration = Duration::from_secs(5);

const LOST: &str = "connection lost";
const REFUSED: &str = "the relay refused the connection";

type Renewed = Box<dyn Fn(&ClientToken, &RelayAddress, &ClientToken) + Send + Sync>;
type Forgot = Box<dyn Fn(&ClientToken) + Send + Sync>;
type PolicyOf = Box<dyn Fn(&RelayAddress) -> Policy + Send + Sync>;

pub struct Link {
    me: Weak<Link>,
    policy: PolicyOf,
    resolver: Arc<dyn Resolve>,
    pub(super) ws: WsService,
    pub(super) posts: PostService,
    pub(super) rooms: RoomCheck,
    shared: Mutex<Shared>,
    /// Something of [`Shared::sign_in`] or [`Shared::inst`] changed.
    pub(super) changed: Condvar,
    host: OnceLock<(Renewed, Forgot)>,
}

#[derive(Default)]
pub(super) struct Shared {
    /// The connection the host wants; `None`: none.
    pub wanted: Option<Conn>,
    conns: u64,
    runner: Option<Running>,
    runs: u64,
    pub inst: Option<Inst>,
    insts: u64,
    hint: Option<(Reason, Instant)>,
    pair: Option<(Reason, Instant)>,
    /// The user did something that may try a relay again that had refused for good.
    lift: bool,
    /// The relay's words at a close that holds, per address and room.
    finals: HashMap<(String, String), (String, Instant)>,
    pub sign_in: Option<SignIn>,
    pub sign_ins: u64,
    /// A connection waits for the browser sign-in to end.
    waits: bool,
}

struct Running {
    no: u64,
    control: Control,
    board: Arc<StatusBoard>,
}

/// One connection the host wants.
pub(super) struct Conn {
    pub no: u64,
    pub relay: RelayAddress,
    pub room: String,
    member: Option<String>,
    door: Door,
    pub mode: Mode,
    room_id: Option<RoomId>,
    pub token: ClientToken,
    selection: Selection,
    /// Unfiltered, from the game; only what [`Shared::due`] picks goes to the plugin.
    frame: Option<Value>,
    frame_no: u64,
    signals: Option<Value>,
    session: Option<Value>,
    help: Option<(HelpCall, Instant)>,
    /// Messages taken by the socket after each hello.
    pub sent: u64,
    close_code: Option<u16>,
    /// The end of the last connection, in the host's words or the relay's cleaned ones.
    ended: Option<String>,
    welcomed: Option<WelcomeRoom>,
    team: Option<(Team, Instant)>,
    /// Rises with every change of [`Self::team`].
    team_no: u64,
    pulses: Pulses,
}

impl Conn {
    fn key(&self) -> (String, String) {
        (self.relay.origin().to_string(), self.room.clone())
    }

    fn clear_team(&mut self) {
        if self.team.take().is_some() {
            self.team_no += 1;
        }
    }
}

/// The instance that runs.
pub(super) struct Inst {
    pub no: u64,
    /// The [`Conn::no`] it serves; `None`: idle.
    pub conn: Option<u64>,
    pub sink: EventSink,
    pub open: bool,
    /// The hello went out on the open socket.
    pub greeted: bool,
    /// A close that found no room in the queue; delivered first.
    owed: Option<EventKind>,
    frame: (u64, Option<Instant>),
    signals: Option<Value>,
    session: Option<Value>,
    pub help_ready: bool,
    pub alerts: AlertBaseline,
    /// The bodies of the 200 answers to its own posts, and what each was for.
    pub answers: Vec<(Issued, String)>,
}

/// Whose token an answer may carry.
#[derive(Clone)]
pub(super) enum Issued {
    /// The browser sign-in with this number.
    SignIn(u64),
    /// The renewal of this one.
    Renewal(ClientToken),
}

/// A browser sign-in under way ([`super::auth`]).
pub(super) struct SignIn {
    pub no: u64,
    /// The instance it was started with: another one cannot finish it.
    pub inst: u64,
    pub relay: RelayAddress,
    pub challenge: Option<String>,
    /// The code from the browser, for the one exchange.
    pub pending: Option<PendingExchange>,
    pub token: Option<ClientToken>,
    pub failed: Option<String>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Link {
    pub fn new(
        resolver: Arc<dyn Resolve>,
        policy: impl Fn(&RelayAddress) -> Policy + Send + Sync + 'static,
    ) -> Arc<Link> {
        Arc::new_cyclic(|me| Link {
            me: me.clone(),
            policy: Box::new(policy),
            ws: WsService::new(resolver.clone(), Arc::default()),
            posts: PostService::new(resolver.clone()),
            rooms: RoomCheck::new(resolver.clone()),
            resolver,
            shared: Mutex::default(),
            changed: Condvar::new(),
            host: OnceLock::new(),
        })
    }

    /// What the relay host does with a token the plugin renewed, and with one it gives up.
    pub fn set_host(&self, renewed: Renewed, forgot: Forgot) {
        let _ = self.host.set((renewed, forgot));
    }

    /// What may be connected to at `relay` now; reads the settings.
    pub(super) fn policy(&self, relay: &RelayAddress) -> Policy {
        (self.policy)(relay)
    }

    /// `(private, loopback)`: what the user has to allow before anything connects to `relay`.
    /// Looks its name up and connects to nothing. `Err`: it is refused whatever they allow.
    pub fn needs(&self, relay: &RelayAddress) -> Result<(bool, bool), String> {
        match check_target(&self.resolver, relay, &self.policy(relay), LOOKUP) {
            Err(CheckError::NotConfirmed(c)) => Ok((c.private, c.loopback)),
            Ok(_) | Err(CheckError::Lookup) => Ok((false, false)),
            Err(CheckError::Refused(why)) => Err(why.to_string()),
        }
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }

    pub(super) fn arc(&self) -> Option<Arc<Link>> {
        self.me.upgrade()
    }

    /// Tells the relay host, on a thread of its own: it may wait for the keyring.
    pub(super) fn tell_host(&self, f: impl FnOnce(&Renewed, &Forgot) + Send + 'static) {
        let Some(me) = self.arc() else {
            return;
        };
        super::super::services::in_background(move || {
            if let Some((renewed, forgot)) = me.host.get() {
                f(renewed, forgot);
            }
        });
    }

    /// The runner of a start; its first instance has not begun yet.
    pub fn attach(&self, control: Control, board: Arc<StatusBoard>) -> u64 {
        let mut s = self.lock();
        s.runs += 1;
        let no = s.runs;
        s.runner = Some(Running { no, control, board });
        no
    }

    /// The runner is over, however it ended.
    pub fn detach(&self, run: u64) {
        let mut s = self.lock();
        if s.runner.as_ref().is_some_and(|r| r.no == run) {
            s.runner = None;
            self.end_instance(&mut s);
        }
    }

    /// Said before a change ([`crate::relay::Why`]).
    pub fn about_to(&self, reason: Reason, by_user: bool) {
        let mut s = self.lock();
        s.hint = Some((reason, Instant::now()));
        s.lift |= by_user;
    }

    /// The relay host's way to start a connection.
    pub fn spawner(self: &Arc<Self>) -> Spawn {
        let me = Arc::downgrade(self);
        Arc::new(move |config, token, selection| {
            let link = me.upgrade().expect("the relay host holds its link");
            Box::new(link.start(config, token, selection))
        })
    }

    fn start(
        self: Arc<Self>,
        config: PublisherConfig,
        token: ClientToken,
        selection: Selection,
    ) -> SlotPort {
        let mut s = self.lock();
        s.conns += 1;
        let conn = Conn {
            no: s.conns,
            relay: config.relay,
            room: config.room,
            member: config.member_name,
            door: config.door,
            mode: config.mode,
            room_id: config.room_id,
            token,
            selection,
            frame: None,
            frame_no: 0,
            signals: None,
            session: None,
            help: None,
            sent: 0,
            close_code: None,
            ended: None,
            welcomed: None,
            team: None,
            team_no: 0,
            pulses: Pulses::default(),
        };
        let (no, (origin, room)) = (conn.no, conn.key());
        if std::mem::take(&mut s.lift) {
            self.ws.user_action(&origin, &room);
        }
        let paired = s.pair.take().filter(|(_, t)| t.elapsed() < PAIR_FOR);
        let reason = paired.map_or_else(|| s.take_reason(), |(r, _)| r);
        s.wanted = Some(conn);
        if s.signs_in() {
            // It only adds something: the browser is waited for.
            s.waits = true;
        } else {
            self.restart(&mut s, reason);
        }
        drop(s);
        SlotPort {
            link: self,
            no,
            shown: None,
            team_no: 0,
            team_there: false,
        }
    }

    /// Ends the running instance; a fresh one starts and serves what is wanted then. Nothing
    /// runs yet: the start that is on its way does.
    pub(super) fn restart(&self, s: &mut Shared, reason: Reason) {
        if s.inst.is_none() {
            return;
        }
        // First: from here on nothing of it is carried out.
        if let Some(r) = &s.runner {
            r.control.restart(reason);
        }
        self.end_instance(s);
    }

    /// The socket, the team and the sign-in of the instance end with it.
    fn end_instance(&self, s: &mut Shared) {
        self.ws.stop();
        s.inst = None;
        s.waits = false;
        if let Some(c) = &mut s.wanted {
            c.clear_team();
        }
        self.changed.notify_all();
    }

    /// The service's: a fresh instance begins.
    pub(super) fn began(&self, sink: EventSink) -> u64 {
        let mut s = self.lock();
        self.end_instance(&mut s);
        s.insts += 1;
        let no = s.insts;
        let conn = s.wanted.as_ref().map(|c| c.no);
        s.inst = Some(Inst {
            no,
            conn,
            sink,
            open: false,
            greeted: false,
            owed: None,
            frame: (0, None),
            signals: None,
            session: None,
            help_ready: false,
            alerts: AlertBaseline::default(),
            answers: Vec::new(),
        });
        self.changed.notify_all();
        no
    }

    /// The service's: instance `no` is over.
    pub(super) fn ended(&self, no: u64) {
        let mut s = self.lock();
        if s.inst.as_ref().is_some_and(|i| i.no == no) {
            self.end_instance(&mut s);
        }
    }

    /// What `start` says to instance `no`. An idle one gets no settings and no secret.
    pub(super) fn profile(&self, no: u64) -> StartProfile {
        let s = self.lock();
        let Some((_, c)) = s.serving(no) else {
            return StartProfile {
                mode: WireMode::Idle,
                settings: None,
                secrets: None,
            };
        };
        // A token of another relay is not handed out, whoever stored it.
        let token = c.token.is_for(&c.relay);
        let (pass, invite) = match &c.door {
            Door::Password(p) if !p.is_empty() => (Some(p.expose_secret().to_string()), None),
            Door::Password(_) => (None, None),
            Door::Invite(i) => (None, Some(i.expose_secret().to_string())),
        };
        StartProfile {
            mode: match c.mode {
                Mode::Publish => WireMode::Publish,
                Mode::PublishReceive => WireMode::PublishReceive,
                Mode::View => WireMode::View,
            },
            settings: Some(StartSettings {
                room: Opaque(c.room.clone()),
                name: c.member.clone().map(Opaque),
                room_id: c.room_id.as_ref().map(|r| Opaque(r.as_str().to_string())),
            }),
            secrets: Some(Secrets {
                token: token.then(|| Opaque(c.token.expose_secret().to_string())),
                pass: pass.map(Opaque),
                invite: invite.map(Opaque),
            }),
        }
    }

    /// One event of the socket instance `no` opened; `false`: nobody listens any more.
    pub(super) fn socket_said(&self, no: u64, event: WsEvent) -> bool {
        let mut s = self.lock();
        let Some((inst, conn)) = s.serving_mut(no) else {
            return false;
        };
        let kind = match event {
            WsEvent::Open => {
                (inst.open, inst.greeted) = (true, false);
                (conn.close_code, conn.ended) = (None, None);
                EventKind::WsOpen {}
            }
            WsEvent::RoomId(id) => {
                // The id goes with this room from now on, into a fresh instance too.
                conn.room_id = Some(id.clone());
                conn.welcomed = Some(WelcomeRoom {
                    cap: true,
                    id: Some(id),
                });
                return true;
            }
            WsEvent::Text(text) => EventKind::WsText { body: Opaque(text) },
            WsEvent::Closed {
                code,
                reason,
                locked,
            } => {
                conn.close_code = code;
                conn.ended = Some(reason.clone());
                if locked {
                    let key = conn.key();
                    s.finals.insert(key, (reason, Instant::now()));
                    s.lift = false;
                    self.restart(&mut s, Reason::FinalClose);
                    return false;
                }
                closed(code, reason)
            }
            WsEvent::Failed(why) => {
                let locked = match why {
                    starorg_plugin_net::WsFailure::Locked(code) => Some(code),
                    _ => None,
                };
                conn.close_code = None;
                conn.ended = Some(why.to_string());
                closed(locked, why.to_string())
            }
        };
        let over = matches!(kind, EventKind::WsClosed { .. });
        if over {
            (inst.open, inst.help_ready) = (false, false);
        }
        match inst.sink.push(kind.clone()) {
            Pushed::Full if over => inst.owed = Some(kind),
            Pushed::Full => {
                // It does not keep up with the relay: the connection goes, it hears of that.
                (inst.open, inst.help_ready) = (false, false);
                conn.ended = Some(LOST.into());
                inst.owed = Some(closed(None, LOST.into()));
                self.ws.stop();
                return false;
            }
            _ => {}
        }
        !over
    }

    /// The service's, a few times a second: what the plugin is owed and has room for.
    pub(super) fn feed(&self, no: u64, now: Instant) {
        let mut s = self.lock();
        let Some((inst, conn)) = s.serving_mut(no) else {
            return;
        };
        if let Some(kind) = inst.owed.take()
            && inst.sink.push(kind.clone()) == Pushed::Full
        {
            inst.owed = Some(kind);
            return;
        }
        if conn.mode.sends() {
            share(inst, conn, now);
        }
    }

    fn status_in(&self, s: &Shared, no: u64) -> Status {
        let Some(c) = s.wanted.as_ref().filter(|c| c.no == no) else {
            return Status::Off;
        };
        if !c.token.is_for(&c.relay) {
            return Status::NeedsSignIn;
        }
        // Only of an instance that serves this connection: the board may still hold the words of
        // the one before.
        let serves = s.inst.as_ref().is_some_and(|i| i.conn == Some(no));
        let said = (s.runner.as_ref())
            .filter(|_| serves)
            .and_then(|r| r.board.get());
        let (origin, room) = c.key();
        if let Some(code) = self.ws.locks().held(&origin, &room) {
            let last = s.finals.get(&(origin, room));
            return locked(code, last, said.as_ref());
        }
        let open = s
            .inst
            .as_ref()
            .is_some_and(|i| i.open && i.conn == Some(no));
        status_of(said.as_ref(), c, open)
    }
}

impl Shared {
    fn take_reason(&mut self) -> Reason {
        let hint = self.hint.take().filter(|(_, t)| t.elapsed() < HINT_FOR);
        hint.map_or(Reason::ModeChange, |(r, _)| r)
    }

    /// An idle instance has a browser sign-in under way.
    fn signs_in(&self) -> bool {
        match (&self.inst, &self.sign_in) {
            (Some(i), Some(q)) => i.conn.is_none() && q.inst == i.no,
            _ => false,
        }
    }

    fn serving(&self, no: u64) -> Option<(&Inst, &Conn)> {
        let inst = self.inst.as_ref().filter(|i| i.no == no)?;
        let conn = self.wanted.as_ref().filter(|c| inst.conn == Some(c.no))?;
        Some((inst, conn))
    }

    /// Instance `no` and the connection it serves.
    pub fn serving_mut(&mut self, no: u64) -> Option<(&mut Inst, &mut Conn)> {
        let inst = self.inst.as_mut().filter(|i| i.no == no)?;
        let conn = self.wanted.as_mut().filter(|c| inst.conn == Some(c.no))?;
        Some((inst, conn))
    }

    /// The sign-in instance `no` was asked for.
    pub fn sign_in_of(&mut self, no: u64) -> Option<&mut SignIn> {
        let here = self.inst.as_ref().is_some_and(|i| i.no == no);
        self.sign_in.as_mut().filter(|q| here && q.inst == no)
    }

    /// The browser sign-in `no` is over: what waited for it starts.
    pub fn sign_in_over(&mut self, link: &Link, no: u64) {
        if self.sign_in.as_ref().is_some_and(|q| q.no == no) {
            self.sign_in = None;
        }
        if std::mem::take(&mut self.waits) {
            link.restart(self, Reason::ModeChange);
        }
    }

    pub fn has_runner(&self) -> bool {
        self.runner.is_some()
    }
}

fn closed(code: Option<u16>, reason: String) -> EventKind {
    EventKind::WsClosed {
        code,
        reason: Opaque(reason),
    }
}

/// The frame (at most one a second), the signals and the session, each through the one filter
/// table, and only what changed.
fn share(inst: &mut Inst, conn: &Conn, now: Instant) {
    let due = inst
        .frame
        .1
        .is_none_or(|t| now.saturating_duration_since(t) >= FRAME_EVERY);
    if due
        && inst.frame.0 != conn.frame_no
        && let Some(frame) = &conn.frame
        && let Some(data) = frame_data(frame, &conn.selection)
        && inst.sink.push(EventKind::Frame {
            body: Opaque(data.to_string()),
        }) != Pushed::Full
    {
        inst.frame = (conn.frame_no, Some(now));
    }
    let signals = conn.signals.as_ref();
    let signals = signals.and_then(|v| signals_data(v, &conn.selection));
    if signals != inst.signals
        && inst.sink.push(EventKind::Signals {
            data: signals.clone().map(Opaque),
        }) != Pushed::Full
    {
        inst.signals = signals;
    }
    let session = conn.session.as_ref();
    let session = session.and_then(|v| session_data(v, &conn.selection));
    if session != inst.session
        && inst.sink.push(EventKind::Session {
            data: session.clone().map(Opaque),
        }) != Pushed::Full
    {
        inst.session = session;
    }
}

/// `call` for the plugin with the seconds it has left; `None`: cancelled.
fn help_event(call: Option<(&HelpCall, Duration)>) -> EventKind {
    let name = |v: Option<&str>| {
        v.filter(|v| v.chars().count() <= MAX_PLACE && !v.chars().any(char::is_control))
            .map(|v| Opaque(v.to_string()))
    };
    match call {
        Some((c, left)) => EventKind::Help {
            on: true,
            place: name(c.place()),
            system: name(c.system()),
            left_s: u32::try_from(left.as_secs())
                .unwrap_or(u32::MAX)
                .min(HELP_LEFT_MAX_S),
        },
        None => EventKind::Help {
            on: false,
            place: None,
            system: None,
            left_s: 0,
        },
    }
}

/// The status while a final close holds: the host's own, from the code and the relay's words.
fn locked(code: u16, last: Option<&(String, Instant)>, said: Option<&StatusAction>) -> Status {
    let refused = |reason: &str| Status::Refused {
        reason: reason.to_string(),
    };
    if let Some(fixed) = final_reason(code) {
        return refused(fixed);
    }
    match code {
        4403 => refused("origin not allowed"),
        starorg_plugin_net::ws::AUTH_CLOSE => {
            let renewing = last.is_some_and(|(_, t)| t.elapsed() < RENEW_WITHIN);
            let gave_up = said.is_some_and(|a| {
                a.state == StatusState::NeedsSignIn && a.reason != Some(StatusReason::TokenMissing)
            });
            if renewing && !gave_up {
                Status::Connecting
            } else {
                Status::NeedsSignIn
            }
        }
        _ => match last {
            Some((r, _)) if r.starts_with("replaced") => Status::Replaced,
            Some((r, _)) => refused(r),
            None => refused(REFUSED),
        },
    }
}

/// What the plugin says, in the host's words and held against what the host knows: it is not
/// connected without an open socket, and never off or replaced by its word alone.
fn status_of(said: Option<&StatusAction>, c: &Conn, open: bool) -> Status {
    let Some(a) = said else {
        return Status::Connecting;
    };
    let ended = |or: &str| c.ended.clone().unwrap_or_else(|| or.to_string());
    match a.state {
        StatusState::Off | StatusState::Connecting | StatusState::Replaced => Status::Connecting,
        StatusState::Waiting if open => Status::Waiting,
        StatusState::Connected if open => Status::Connected {
            room: c.room.clone(),
            member: a
                .member
                .as_ref()
                .filter(|_| c.mode.sends())
                .and_then(|m| starorg_relay::display_label(&m.0)),
            members: None,
        },
        StatusState::Waiting | StatusState::Connected => Status::Connecting,
        StatusState::NeedsSignIn => Status::NeedsSignIn,
        StatusState::Refused => Status::Refused {
            reason: match a.reason {
                Some(StatusReason::LimitsTooSmall) => {
                    "the relay's limits are too small to publish".into()
                }
                _ => ended(REFUSED),
            },
        },
        StatusState::Unreachable => Status::Unreachable {
            reason: match a.reason {
                Some(StatusReason::ConnectFailed) => ended("the connection failed"),
                Some(StatusReason::NoHelloAnswer) => "the relay did not answer the hello".into(),
                Some(StatusReason::SendTimeout) => "the relay takes no data".into(),
                Some(StatusReason::RelayBusy) => "the relay or the room is full".into(),
                Some(StatusReason::Closed) => ended("connection closed"),
                Some(StatusReason::SignInEndedAgain) => "the relay ended the sign-in again".into(),
                _ => LOST.into(),
            },
            retry_in_s: a.retry_in_s.unwrap_or(1).into(),
        },
    }
}

/// The relay host's handle on one connection.
struct SlotPort {
    link: Arc<Link>,
    no: u64,
    /// As last told; `None`: nothing yet, so the first look tells it whatever it is.
    shown: Option<Status>,
    team_no: u64,
    team_there: bool,
}

impl SlotPort {
    fn with<T>(&self, f: impl FnOnce(&Link, &mut Shared) -> T) -> Option<T> {
        let mut s = self.link.lock();
        s.wanted.as_ref().filter(|c| c.no == self.no)?;
        Some(f(&self.link, &mut s))
    }

    fn conn<T>(&self, f: impl FnOnce(&mut Conn) -> T) -> Option<T> {
        self.with(|_, s| s.wanted.as_mut().map(f)).flatten()
    }

    fn team_now(&self) -> Option<Team> {
        self.with(|_, s| {
            let open = s
                .inst
                .as_ref()
                .is_some_and(|i| i.open && i.conn == Some(self.no));
            let (team, at) = s.wanted.as_ref()?.team.as_ref()?;
            let since = u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX);
            let mut team = aged(team, 0, since)?;
            if !open && team.link == TeamLink::Live {
                team.link = TeamLink::Lost;
            }
            Some(team)
        })
        .flatten()
    }
}

impl Drop for SlotPort {
    fn drop(&mut self) {
        let link = self.link.clone();
        self.with(|_, s| {
            s.wanted = None;
            s.waits = false;
            // An idle instance serves nothing that ends here: its sign-in goes on.
            if s.inst.as_ref().is_some_and(|i| i.conn == Some(self.no)) {
                let reason = s.take_reason();
                s.pair = Some((reason, Instant::now()));
                link.restart(s, reason);
            }
        });
    }
}

impl PublisherPort for SlotPort {
    fn welcome_room(&self) -> Option<WelcomeRoom> {
        self.conn(|c| c.welcomed.clone()).flatten()
    }

    fn set_frame(&self, frame: Value) {
        self.conn(|c| {
            c.frame = Some(frame);
            c.frame_no += 1;
        });
    }

    fn set_signals(&self, signals: Value) {
        self.conn(|c| c.signals = Some(signals));
    }

    fn set_session(&self, session: Value) {
        self.conn(|c| c.session = Some(session));
    }

    fn set_selection(&self, selection: Selection) {
        self.with(|link, s| {
            let Some(c) = &mut s.wanted else {
                return;
            };
            let gone = c
                .selection
                .sending()
                .into_iter()
                .any(|g| !selection.sends(g));
            c.selection = selection;
            if gone {
                link.restart(s, Reason::GroupOff);
            }
        });
    }

    fn set_token(&self, token: ClientToken) {
        self.with(|link, s| {
            let Some(c) = &mut s.wanted else {
                return;
            };
            if c.token == token {
                return;
            }
            c.token = token;
            let (origin, room) = c.key();
            link.ws.user_action(&origin, &room);
            (s.hint, s.lift) = (None, false);
            link.restart(s, Reason::SignInChange);
        });
    }

    fn retry(&self) {
        self.with(|link, s| {
            let Some((origin, room)) = s.wanted.as_ref().map(Conn::key) else {
                return;
            };
            link.ws.user_action(&origin, &room);
            (s.hint, s.lift) = (None, false);
            link.restart(s, Reason::TryAgain);
        });
    }

    fn status(&self) -> Status {
        self.link.status_in(&self.link.lock(), self.no)
    }

    fn status_changed(&mut self) -> Option<Status> {
        let now = self.status();
        (self.shown.as_ref() != Some(&now)).then(|| {
            self.shown = Some(now.clone());
            now
        })
    }

    fn frames_sent(&self) -> u64 {
        self.conn(|c| c.sent).unwrap_or_default()
    }

    fn close_code(&self) -> Option<u16> {
        self.conn(|c| c.close_code).flatten()
    }

    fn team(&self) -> Team {
        self.team_now().unwrap_or_else(|| Team {
            link: match self.conn(|c| c.mode.receives()) {
                Some(true) => TeamLink::Connecting,
                _ => TeamLink::Off,
            },
            ..Team::default()
        })
    }

    fn team_changed(&mut self) -> bool {
        // Also when it is not refreshed and goes ([`starorg_share::team::DROP_AFTER_MS`]).
        let there = self.team_now().is_some();
        let no = self.conn(|c| c.team_no).unwrap_or_default();
        let changed = (no, there) != (self.team_no, self.team_there);
        (self.team_no, self.team_there) = (no, there);
        changed
    }

    fn team_pulses(&self) -> Pulses {
        self.conn(|c| c.pulses).unwrap_or_default()
    }

    fn set_help(&self, call: Option<HelpCall>) {
        self.with(|_, s| {
            let Some(c) = &mut s.wanted else {
                return;
            };
            let ttl = Duration::from_secs(HELP_TTL_S);
            c.help = call.map(|h| (h, Instant::now() + ttl));
            let event = help_event(c.help.as_ref().map(|(h, _)| (h, ttl)));
            if let Some(i) = s.inst.as_ref().filter(|i| i.conn == Some(self.no))
                && c.mode.sends()
            {
                i.sink.push(event);
            }
        });
    }

    fn help_ready(&self) -> bool {
        self.with(|_, s| {
            let sends = s.wanted.as_ref().is_some_and(|c| c.mode.sends());
            let ready = |i: &Inst| i.conn == Some(self.no) && i.open && i.help_ready;
            sends && s.inst.as_ref().is_some_and(ready)
        })
        .unwrap_or_default()
    }
}

impl Conn {
    /// A call for help that still runs, for an instance that just began.
    pub fn help_left(&self) -> Option<EventKind> {
        let (call, until) = self.help.as_ref().filter(|_| self.mode.sends())?;
        let left = until.saturating_duration_since(Instant::now());
        (left.as_secs() > 0).then(|| help_event(Some((call, left))))
    }

    /// The rebuilt team of the instance with `alerts`, and what its counters say happened.
    pub fn show_team(&mut self, team: Team, pulses: Pulses, alerts: &mut AlertBaseline) {
        for a in alerts.rise(pulses) {
            let n = match a {
                TeamAlert::Down => &mut self.pulses.downs,
                TeamAlert::Dead => &mut self.pulses.deads,
                TeamAlert::Help => &mut self.pulses.helps,
            };
            *n = n.wrapping_add(1);
        }
        self.team = Some((team, Instant::now()));
        self.team_no += 1;
    }

    pub fn ws_mode(&self) -> WsMode {
        match self.mode {
            Mode::Publish => WsMode::Publish,
            Mode::PublishReceive => WsMode::PublishReceive,
            Mode::View => WsMode::View,
        }
    }
}

/// The answer to a sign-in's browser half.
pub(super) fn sign_in_result(error: Option<SignInError>) -> EventKind {
    EventKind::SignInResult {
        result: match error {
            None => SignInOutcome::Done,
            Some(_) => SignInOutcome::Failed,
        },
        error,
    }
}
