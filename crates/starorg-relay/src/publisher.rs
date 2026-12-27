//! The publisher task: one WebSocket to the relay, send only unless its [`Mode`] receives.
//!
//! - connects only while some data group sends something (a viewer: always), `wss://` only
//!   (plain `ws://` for loopback, already enforced by [`RelayAddress`]);
//! - `hello` with token, room, password or invite and member name; `recv` only in
//!   [`Mode::PublishReceive`]; never `create`;
//! - what a receiving connection gets goes into the [`Book`] by allowlist and nowhere else; a
//!   send-only one reads nothing after its `welcome`; a viewer never sends `state`. Stopping
//!   empties the book before the stop returns;
//! - `frame` at most once a second (latest wins), resent at least every 5 s while there is a
//!   frame, skipped when nothing changed in between; `signals` / `session` only on change,
//!   and cleared with `{}` when their group is switched off (or their value grew past the
//!   relay's `msg` limit);
//! - every `state` message within the relay's `rate` (sliding one-second window); limits too
//!   small to publish under end the connection with [`Status::Refused`];
//! - the token goes only to the relay it is bound to ([`ClientToken::is_for`]); any other
//!   token is never sent and the status is [`Status::NeedsSignIn`];
//! - a WebSocket ping when nothing else went out for 45 s (the relay drops a silent
//!   send-only socket at 70 s);
//! - reconnects with a 1 to 30 s backoff, but never by itself after close 1008 (replaced by
//!   a newer connection, name taken, wrong room or password...), 4401 (token expired: sign
//!   in again) or 4403; `retry()` or a new token starts it again.
//!
//! The token never leaves this module except inside `hello`; it is not logged and no status
//! or error text contains it.

use crate::addr::RelayAddress;
use crate::filter::{HELP_TTL_S, frame_data, help_data, session_data, signals_data};
use crate::groups::Selection;
use crate::protocol::{self, Door, Kind, Limits, Mode, ServerMsg, close};
use crate::rooms::{self, RoomId, WelcomeRoom};
use crate::secret::ClientToken;
use crate::team::{Book, LOOK_EVERY, Pulses, TELL_EVERY, Team, TeamLink};
use crate::{display_label, is_hidden_format};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Bytes, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

/// At most one `frame` per this gap.
pub const FRAME_MIN_GAP: Duration = Duration::from_secs(1);
/// A `frame` at least this often while there is one (the relay's cards go stale by age).
pub const HEARTBEAT: Duration = Duration::from_secs(5);
/// Something at least this often (the relay drops a silent socket after 70 s).
pub const KEEPALIVE: Duration = Duration::from_secs(45);
pub const BACKOFF_MIN: Duration = Duration::from_secs(1);
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// A connection that held this long starts the backoff over; a shorter one does not.
const STEADY: Duration = Duration::from_secs(60);
/// A send the socket does not take within this is a lost connection.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// The wait for the close frame of a connection we end.
const GOODBYE_TIMEOUT: Duration = Duration::from_secs(2);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const WELCOME_TIMEOUT: Duration = Duration::from_secs(15);
/// An "approve" room keeps a newcomer waiting up to 10 minutes.
const LOBBY_TIMEOUT: Duration = Duration::from_secs(11 * 60);
/// Largest message accepted from the relay on a send-only socket (it sends 64 KB at most).
const MAX_INBOUND: usize = 1 << 20;
/// The same on a receiving one: a `snap` holds the whole room (2 MB at most).
const MAX_INBOUND_ROOM: usize = 4 << 20;
/// The shortest time a call for help is sent with (a receiver takes no less).
const HELP_TTL_MIN_S: u64 = 30;
/// How long dropping a [`Publisher`] waits for a hello already on its way.
const HELLO_WAIT: Duration = Duration::from_secs(2);
/// How long dropping a [`Publisher`] then waits for the cancelled task to let go of the hello.
const ABORT_WAIT: Duration = Duration::from_millis(500);

/// The hello's commit point, shared by the task and its [`Publisher`]. The task sends a hello
/// only after it marked it as on its way under the lock with the publisher not closed; dropping
/// the handle closes it under the same lock, then waits for a hello on its way (at most
/// [`HELLO_WAIT`]). A hello still on its way then is cancelled: the task is aborted, so the send
/// is never polled again (bytes the socket already took aside), and the drop waits a little
/// more ([`ABORT_WAIT`]) for a poll running at that moment. So once the drop returns no hello
/// is still to go out: a stop that lands between the connect and the hello either comes first
/// (no hello), waits for the hello to be out, or cuts it off.
#[derive(Default)]
pub(crate) struct HelloGate {
    state: std::sync::Mutex<HelloState>,
    done: std::sync::Condvar,
}

#[derive(Default)]
struct HelloState {
    closed: bool,
    sending: bool,
}

/// A hello on its way ([`HelloGate::begin`]); dropping it says it is out (or failed).
pub(crate) struct Sending<'a>(&'a HelloGate);

impl Drop for Sending<'_> {
    fn drop(&mut self) {
        self.0.lock().sending = false;
        self.0.done.notify_all();
    }
}

impl HelloGate {
    fn lock(&self) -> std::sync::MutexGuard<'_, HelloState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A hello may go now; `None`: closed.
    fn begin(&self) -> Option<Sending<'_>> {
        let mut s = self.lock();
        if s.closed {
            return None;
        }
        s.sending = true;
        Some(Sending(self))
    }

    /// No hello starts from now on.
    fn shut(&self) {
        self.lock().closed = true;
    }

    /// [`Self::shut`], then wait for a hello on its way (at most `wait`). `false`: one is
    /// still on its way.
    fn close(&self, wait: Duration) -> bool {
        let deadline = std::time::Instant::now() + wait;
        let mut s = self.lock();
        s.closed = true;
        while s.sending {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return false;
            }
            s = self
                .done
                .wait_timeout(s, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        true
    }
}

/// What a receiving connection reads, shared by the task (the one writer) and its
/// [`Publisher`].
pub(crate) struct TeamFeed {
    book: std::sync::Mutex<Book>,
    /// What the last change was told for. Locked after the book, never before it.
    told: std::sync::Mutex<Team>,
    /// Counts the changes of what the team shows (ages aside).
    changes: watch::Sender<u64>,
}

impl Default for TeamFeed {
    fn default() -> Self {
        Self {
            book: std::sync::Mutex::default(),
            told: std::sync::Mutex::default(),
            changes: watch::Sender::new(0),
        }
    }
}

impl TeamFeed {
    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Change the book and tell when that changed what the team shows.
    fn update(&self, f: impl FnOnce(&mut Book)) {
        let now = Instant::now();
        let changed = {
            let mut b = self.book();
            let before = b.shape(now);
            f(&mut b);
            let shape = b.shape(now);
            let changed = shape != before;
            self.told(shape) || changed
        };
        if changed {
            self.changes.send_modify(|n| *n += 1);
        }
    }

    /// Keep `shape` as told; whether it is another one than before.
    fn told(&self, shape: Team) -> bool {
        let mut told = self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let changed = *told != shape;
        *told = shape;
        changed
    }

    /// Tell when the team shows something else than at the last notice; whether it did.
    fn look(&self, now: Instant) -> bool {
        let changed = {
            let b = self.book();
            self.told(b.shape(now))
        };
        if changed {
            self.changes.send_modify(|n| *n += 1);
        }
        changed
    }

    /// Look for what only time changes while the connection is lost (an [`Intake`] does it on
    /// an open one). Never ends.
    async fn look_while_lost(&self) {
        loop {
            sleep_until(Instant::now() + LOOK_EVERY).await;
            if self.book().link() == TeamLink::Lost {
                self.look(Instant::now());
            }
        }
    }
}

/// A receiving connection's side of the [`TeamFeed`]: notices are told at most every
/// [`TELL_EVERY`], and what only time changes (a row going stale) is looked for.
pub(crate) struct Intake<'a> {
    feed: &'a TeamFeed,
    told_at: Option<Instant>,
    dirty: bool,
    look_at: Instant,
}

impl<'a> Intake<'a> {
    fn new(feed: &'a TeamFeed) -> Self {
        let now = Instant::now();
        Self {
            feed,
            told_at: None,
            dirty: false,
            look_at: now + LOOK_EVERY,
        }
    }

    fn take(&mut self, msg: &str) {
        self.feed.book().take(msg, Instant::now());
        self.dirty = true;
    }

    fn due(&self, now: Instant) -> Instant {
        match self.told_at {
            _ if !self.dirty => self.look_at,
            Some(t) => (t + TELL_EVERY).max(now),
            None => now,
        }
    }

    fn look(&mut self, now: Instant) {
        self.dirty = false;
        self.look_at = now + LOOK_EVERY;
        if self.feed.look(now) {
            self.told_at = Some(now);
        }
    }
}

/// The names a call for help carries: the place and the system from the Game.log views, as the
/// location group would send them, and never a position.
#[derive(Clone, PartialEq)]
pub struct HelpCall {
    signals: Option<Value>,
    session: Option<Value>,
}

impl HelpCall {
    pub fn from_log(signals: Option<&Value>, session: Option<&Value>) -> Self {
        // Only what is sent is kept.
        let data = help_data(signals, session, HELP_TTL_S);
        Self {
            signals: data
                .get("place")
                .map(|p| json!({"zone": {"text": p.clone()}})),
            session: data.get("system").map(|s| json!({"system": s.clone()})),
        }
    }

    pub fn place(&self) -> Option<&str> {
        self.signals.as_ref()?["zone"]["text"].as_str()
    }

    pub fn system(&self) -> Option<&str> {
        self.session.as_ref()?["system"].as_str()
    }

    fn data(&self, left: Duration) -> Value {
        let ttl = left.as_secs().clamp(HELP_TTL_MIN_S, HELP_TTL_S);
        help_data(self.signals.as_ref(), self.session.as_ref(), ttl)
    }
}

/// Where and how to publish. The token is passed separately and can be replaced.
#[derive(Debug, Clone)]
pub struct PublisherConfig {
    pub relay: RelayAddress,
    /// Room name (the relay's label rule; see [`crate::normalize_label`]).
    pub room: String,
    pub door: Door,
    /// Member name; `None` = the name in the token.
    pub member_name: Option<String>,
    /// Send only, unless the user asked to see the team.
    pub mode: Mode,
    /// The room from last time ([`crate::rooms`]): sent in `hello` so that another room of
    /// this name is refused (close 4409) instead of joined. `None`: by name alone.
    pub room_id: Option<RoomId>,
}

/// What the publisher is doing, for the settings section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    /// Not connected: no data group sends anything, or stopped.
    Off,
    Connecting,
    /// In the room's lobby until someone lets us in.
    Waiting,
    /// `room` is the room the user configured (not the relay's claim). `member` is the name
    /// the relay accepted, `None` if it is not a clean label. `members` is `None`: a
    /// send-only socket does not receive the room.
    Connected {
        room: String,
        member: Option<String>,
        members: Option<u32>,
    },
    /// The token is missing, invalid or expired (close 4401), or it belongs to another relay
    /// (it is then never sent). Sign in to this relay, then `set_token`.
    NeedsSignIn,
    /// Another connection of this account under the same name took over (close 1008).
    Replaced,
    /// The relay refused (wrong room or password, not admitted, name in use, removed by the
    /// host, origin not allowed), or its limits leave no room to publish. `reason` is the
    /// relay's close text, cleaned, or ours.
    Refused {
        reason: String,
    },
    /// Network trouble; retrying in `retry_in_s` seconds.
    Unreachable {
        reason: String,
        retry_in_s: u64,
    },
}

impl Status {
    /// Whether the publisher waits for the user (`retry()`, a new token or new settings).
    pub fn needs_user(&self) -> bool {
        matches!(
            self,
            Status::NeedsSignIn | Status::Replaced | Status::Refused { .. }
        )
    }
}

/// Everything the app feeds in; the task reads the latest.
#[derive(Clone)]
pub(crate) struct Inputs {
    frame: Option<Arc<Value>>,
    frame_gen: u64,
    signals: Option<Arc<Value>>,
    signals_gen: u64,
    session: Option<Arc<Value>>,
    session_gen: u64,
    /// The call for help and when it ends (`None`: none, or cancelled).
    help: Option<(HelpCall, Instant)>,
    help_gen: u64,
    selection: Selection,
    token: ClientToken,
    token_gen: u64,
    retry_gen: u64,
    stop: bool,
}

impl Inputs {
    pub(crate) fn new(token: ClientToken, selection: Selection) -> Self {
        Self {
            frame: None,
            frame_gen: 0,
            signals: None,
            signals_gen: 0,
            session: None,
            session_gen: 0,
            help: None,
            help_gen: 0,
            selection,
            token,
            token_gen: 0,
            retry_gen: 0,
            stop: false,
        }
    }
}

/// Handle to the publisher task. Dropping it stops the task (the socket is closed); once the
/// drop returns no hello is still to go out ([`HelloGate`]).
pub struct Publisher {
    tx: watch::Sender<Inputs>,
    status: watch::Receiver<Status>,
    sent: Arc<AtomicU64>,
    /// The code of the relay's last close frame; 0: none ([`Publisher::close_code`]).
    /// Close 4409 ([`crate::rooms::OTHER_ROOM`]) is [`Status::Refused`] with
    /// [`crate::rooms::OTHER_ROOM_REASON`] and waits for the user.
    code: Arc<AtomicU16>,
    task: Option<tokio::task::JoinHandle<()>>,
    gate: Arc<HelloGate>,
    shared: Arc<Shared>,
}

/// What the task tells its [`Publisher`] besides the status.
#[derive(Default)]
pub(crate) struct Shared {
    team: TeamFeed,
    /// Connected as a publisher to a relay that takes the `help` kind.
    help_ready: AtomicBool,
    /// What the last `welcome` said about the room's id.
    welcomed: std::sync::Mutex<Option<WelcomeRoom>>,
}

impl Drop for Publisher {
    fn drop(&mut self) {
        // First: the picture of the team is gone whatever the wait below does.
        self.shared.team.update(Book::close);
        if self.gate.close(HELLO_WAIT) {
            return;
        }
        // The hello is stuck in its send: dropping the join handle would only detach the task
        // and let the send finish after the stop. Cancel it instead; the task is never polled
        // again, and dropping its future drops the hello's mark.
        if let Some(task) = self.task.take() {
            task.abort();
        }
        let _ = self.gate.close(ABORT_WAIT);
    }
}

impl Publisher {
    /// Start on the current Tokio runtime. Nothing is contacted while `selection` sends
    /// nothing, and nothing ever while `token` is not bound to `config.relay`
    /// ([`ClientToken::for_relay`]): the status is then [`Status::NeedsSignIn`].
    pub fn spawn(config: PublisherConfig, token: ClientToken, selection: Selection) -> Self {
        Self::spawn_on(&tokio::runtime::Handle::current(), config, token, selection)
    }

    pub fn spawn_on(
        rt: &tokio::runtime::Handle,
        config: PublisherConfig,
        token: ClientToken,
        selection: Selection,
    ) -> Self {
        let mode = config.mode;
        Self::spawn_with(rt, config, token, selection, move |relay| async move {
            connect(&relay, mode).await
        })
    }

    /// [`Self::spawn_on`] over `open` (tests: channels instead of a socket).
    pub(crate) fn spawn_with<L, F, Fut>(
        rt: &tokio::runtime::Handle,
        config: PublisherConfig,
        token: ClientToken,
        selection: Selection,
        open: F,
    ) -> Self
    where
        L: Link + Send + 'static,
        F: FnMut(RelayAddress) -> Fut + Send + 'static,
        Fut: Future<Output = Result<L, String>> + Send + 'static,
    {
        let (tx, rx) = watch::channel(Inputs::new(token, selection));
        let (status_tx, status) = watch::channel(Status::Off);
        let sent = Arc::new(AtomicU64::new(0));
        let gate = Arc::new(HelloGate::default());
        let code = Arc::new(AtomicU16::new(0));
        let shared = Arc::new(Shared::default());
        let receives = config.mode.receives();
        let publishing = run(
            config,
            rx,
            (status_tx, code.clone()),
            sent.clone(),
            (gate.clone(), shared.clone()),
            open,
        );
        let feed = shared.clone();
        let task = rt.spawn(async move {
            // Next to the run, whatever it waits for: a backoff, a connect, a lobby, the user.
            tokio::select! {
                biased;
                () = publishing => {}
                () = feed.team.look_while_lost(), if receives => {}
            }
        });
        Self {
            tx,
            status,
            sent,
            code,
            task: Some(task),
            gate,
            shared,
        }
    }

    /// The latest telemetry frame, as the telemetry stream produces it (unfiltered; the
    /// allowlist runs right before sending).
    pub fn set_frame(&self, frame: Value) {
        self.tx.send_modify(|i| {
            i.frame = Some(Arc::new(frame));
            i.frame_gen += 1;
        });
    }

    /// The Game.log signals view (unfiltered).
    pub fn set_signals(&self, signals: Value) {
        self.tx.send_modify(|i| {
            i.signals = Some(Arc::new(signals));
            i.signals_gen += 1;
        });
    }

    /// The Game.log session view (unfiltered).
    pub fn set_session(&self, session: Value) {
        self.tx.send_modify(|i| {
            i.session = Some(Arc::new(session));
            i.session_gen += 1;
        });
    }

    /// Call for help for [`HELP_TTL_S`] seconds, or (`None`) take the call back. Nothing goes
    /// out on a viewer's connection.
    pub fn set_help(&self, call: Option<HelpCall>) {
        let until = Instant::now() + Duration::from_secs(HELP_TTL_S);
        self.tx.send_modify(|i| {
            i.help = call.map(|c| (c, until));
            i.help_gen += 1;
        });
    }

    /// Whether a call for help would go out now.
    pub fn help_ready(&self) -> bool {
        self.shared.help_ready.load(Ordering::SeqCst)
    }

    /// The teammates in the room now; empty on a send-only connection.
    pub fn team(&self) -> Team {
        self.shared.team.book().team(Instant::now())
    }

    /// The changes of teammates seen live so far.
    pub fn team_pulses(&self) -> Pulses {
        self.shared.team.book().pulses()
    }

    /// A receiver told of every change of [`Self::team`], ages aside: at most four times a
    /// second. It carries a count, never the team.
    pub fn watch_team(&self) -> watch::Receiver<u64> {
        self.shared.team.changes.subscribe()
    }

    /// New group switches. All off disconnects.
    pub fn set_selection(&self, selection: Selection) {
        self.tx.send_if_modified(|i| {
            let changed = i.selection != selection;
            i.selection = selection;
            changed
        });
    }

    /// A fresh token (after `/auth/refresh` or a new sign-in): reconnects with it right away,
    /// also after `NeedsSignIn`. Like at spawn, it is sent only if bound to the configured
    /// relay.
    pub fn set_token(&self, token: ClientToken) {
        self.tx.send_modify(|i| {
            i.token = token;
            i.token_gen += 1;
        });
    }

    /// Try again now: after `Replaced` / `Refused`, or to skip a backoff wait.
    pub fn retry(&self) {
        self.tx.send_modify(|i| i.retry_gen += 1);
    }

    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    /// A receiver that sees every status change.
    pub fn watch_status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    /// `frame` messages sent since start.
    pub fn frames_sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// What the last `welcome` said about the room's id (`None` before the first welcome).
    pub fn welcome_room(&self) -> Option<WelcomeRoom> {
        self.shared
            .welcomed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The close code behind the last `Refused` or `Unreachable`, `None` when the relay sent no
    /// close frame. With a code the status' reason is the relay's own text; without one it is
    /// ours.
    pub fn close_code(&self) -> Option<u16> {
        Some(self.code.load(Ordering::Relaxed)).filter(|c| *c != 0)
    }

    /// Close the socket and wait for the task to end.
    pub async fn stop(mut self) {
        self.tx.send_modify(|i| i.stop = true);
        // No hello starts; one on its way is waited for with the task, not by blocking here.
        self.gate.shut();
        self.shared.team.update(Book::close);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

/// What ended a connection.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Stopped,
    /// No group sends anything any more.
    Idle,
    /// New token: connect again with it.
    Reconnect,
    Closed {
        code: Option<u16>,
        reason: String,
        welcomed: bool,
    },
    Lost {
        reason: String,
        welcomed: bool,
    },
    /// Welcomed, but the relay's limits leave no room to publish: wait for the user.
    Unusable(String),
}

/// Outgoing on the socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Out {
    Text(String),
    Ping,
    Close(u16),
}

/// Incoming from the socket (pings and pongs are handled below this).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum In {
    Text(String),
    Closed { code: Option<u16>, reason: String },
}

/// The socket, abstracted so the timing can be tested on channels with paused time.
pub(crate) trait Link {
    fn send(&mut self, out: Out) -> impl Future<Output = Result<(), String>> + Send;
    /// `None`: the connection is gone without a close frame. Must be cancel safe.
    fn recv(&mut self) -> impl Future<Output = Option<In>> + Send;
}

struct WsLink {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl Link for WsLink {
    async fn send(&mut self, out: Out) -> Result<(), String> {
        let msg = match out {
            Out::Text(s) => Message::text(s),
            Out::Ping => Message::Ping(Bytes::new()),
            Out::Close(code) => Message::Close(Some(CloseFrame {
                code: code.into(),
                reason: "".into(),
            })),
        };
        self.ws.send(msg).await.map_err(|e| describe(&e))
    }

    async fn recv(&mut self) -> Option<In> {
        loop {
            match self.ws.next().await? {
                Ok(Message::Text(t)) => return Some(In::Text(t.as_str().to_string())),
                Ok(Message::Close(frame)) => {
                    return Some(In::Closed {
                        code: frame.as_ref().map(|f| u16::from(f.code)),
                        reason: frame
                            .map(|f| f.reason.as_str().to_string())
                            .unwrap_or_default(),
                    });
                }
                // Pings are answered by tungstenite; binary is not part of the protocol.
                Ok(_) => continue,
                Err(_) => return None,
            }
        }
    }
}

/// A short, token-free description of a socket error.
fn describe(e: &tungstenite::Error) -> String {
    use tungstenite::Error as E;
    match e {
        E::Http(resp) if resp.status().as_u16() == 429 => {
            "the relay refuses this network for a minute (too many failed sign-ins)".into()
        }
        E::Http(resp) => format!("the relay answered HTTP {}", resp.status().as_u16()),
        E::Io(io) => format!("network error ({})", io.kind()),
        E::Tls(_) => "secure connection failed (certificate not accepted)".into(),
        E::Url(_) => "the relay address cannot be used".into(),
        E::ConnectionClosed | E::AlreadyClosed => "connection closed".into(),
        _ => "connection failed".into(),
    }
}

async fn connect(addr: &RelayAddress, mode: Mode) -> Result<WsLink, String> {
    if !addr.is_secure() && !addr.is_loopback() {
        return Err("an unencrypted relay address is only allowed for this computer".into());
    }
    let max = if mode.receives() {
        MAX_INBOUND_ROOM
    } else {
        MAX_INBOUND
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(max))
        .max_frame_size(Some(max));
    let fut = tokio_tungstenite::connect_async_with_config(addr.ws_url(), Some(config), false);
    match timeout(CONNECT_TIMEOUT, fut).await {
        Err(_) => Err("the relay did not answer in time".into()),
        Ok(Err(e)) => Err(describe(&e)),
        Ok(Ok((ws, _))) => Ok(WsLink { ws }),
    }
}

/// The relay's close text, shortened and without control or invisible format characters
/// (bidi overrides, zero-width characters...).
fn clean_reason(reason: &str, fallback: &str) -> String {
    let r: String = reason
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format(*c))
        .take(120)
        .collect();
    if r.trim().is_empty() {
        fallback.to_string()
    } else {
        r
    }
}

/// Resolves once the publisher is stopped: [`Publisher::stop`], or the handle dropped.
async fn stopped(mut rx: watch::Receiver<Inputs>) {
    loop {
        if rx.borrow_and_update().stop {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

/// Whether the publisher is stopped now (without waiting).
fn is_stopped(rx: &watch::Receiver<Inputs>) -> bool {
    rx.has_changed().is_err() || rx.borrow().stop
}

/// The publisher task. `open` connects (the WebSocket; channels in tests).
async fn run<L, F, Fut>(
    cfg: PublisherConfig,
    mut rx: watch::Receiver<Inputs>,
    (status, close_code): (watch::Sender<Status>, Arc<AtomicU16>),
    sent: Arc<AtomicU64>,
    (gate, shared): (Arc<HelloGate>, Arc<Shared>),
    mut open: F,
) where
    L: Link,
    F: FnMut(RelayAddress) -> Fut,
    Fut: Future<Output = Result<L, String>>,
{
    let mut backoff = BACKOFF_MIN;
    // Set after a close the user has to act on: (token_gen, retry_gen) at that moment.
    let mut blocked: Option<(u64, u64)> = None;
    // Sign-in refusals in a row, each answered with a new token (the app renews by itself),
    // without a connection that held. The first new token is used at once; a relay that goes on
    // like that is met with the backoff, not with a sign-in as fast as it can refuse.
    let mut auth_closes = 0u32;
    let mut pause = false;
    loop {
        if std::mem::take(&mut pause) {
            status.send_replace(Status::Unreachable {
                reason: "the relay ended the sign-in again".into(),
                retry_in_s: backoff.as_secs(),
            });
            if !wait_backoff(&mut rx, backoff).await {
                status.send_replace(Status::Off);
                return;
            }
            backoff = (backoff * 2).min(BACKOFF_MAX);
        }
        let (token, token_gen, retry_gen) = loop {
            let (go, stop, token) = {
                let i = rx.borrow_and_update();
                if blocked.is_some_and(|b| b != (i.token_gen, i.retry_gen)) {
                    let asked = blocked.is_some_and(|b| b.1 != i.retry_gen);
                    blocked = None;
                    if asked || auth_closes == 0 {
                        backoff = BACKOFF_MIN;
                        auth_closes = 0;
                    } else {
                        pause = auth_closes > 1;
                    }
                }
                (
                    (!cfg.mode.sends() || i.selection.sends_anything()) && blocked.is_none(),
                    i.stop,
                    (i.token.clone(), i.token_gen, i.retry_gen),
                )
            };
            if stop {
                status.send_replace(Status::Off);
                return;
            }
            if go {
                break token;
            }
            if pause {
                break token;
            }
            if blocked.is_none() {
                status.send_replace(Status::Off);
            }
            if rx.changed().await.is_err() {
                status.send_replace(Status::Off);
                return;
            }
        };

        if pause {
            continue;
        }

        // A token goes only to the relay it belongs to (a join link may have pointed the
        // settings at another one): no connection at all, wait for a token for this relay.
        if !token.is_for(&cfg.relay) {
            status.send_replace(Status::NeedsSignIn);
            blocked = Some((token_gen, retry_gen));
            continue;
        }

        status.send_replace(Status::Connecting);
        if cfg.mode.receives() {
            shared.team.update(Book::connecting);
        }
        // A publisher stopped or dropped while it connects never finishes the connection (the
        // socket or TLS handshake is dropped half way) and never sends the hello.
        let connected = tokio::select! {
            biased;
            () = stopped(rx.clone()) => None,
            c = open(cfg.relay.clone()) => Some(c),
        };
        let mut held_since = None;
        let outcome = match connected {
            None => Outcome::Stopped,
            Some(Ok(mut link)) => {
                session(
                    &mut link,
                    &cfg,
                    (&token, token_gen),
                    &mut rx,
                    &status,
                    (&sent, &mut held_since),
                    (&gate, &shared),
                )
                .await
            }
            Some(Err(reason)) => Outcome::Lost {
                reason,
                welcomed: false,
            },
        };
        shared.help_ready.store(false, Ordering::SeqCst);
        if cfg.mode.receives() {
            // Turned away for good (removed from the room, replaced...), or nothing to connect
            // for: the picture goes. Otherwise it is kept while the connection is tried again.
            let away = matches!(
                &outcome,
                Outcome::Idle
                    | Outcome::Unusable(_)
                    | Outcome::Closed {
                        code: Some(close::POLICY | close::ORIGIN | rooms::OTHER_ROOM),
                        ..
                    }
            );
            shared
                .team
                .update(if away { Book::turned_away } else { Book::lost });
        }
        // Only a connection that held says the relay is well: one that welcomes and closes at
        // once would otherwise get the token and the password every second, for ever.
        if held_since.is_some_and(|t: Instant| t.elapsed() >= STEADY) {
            backoff = BACKOFF_MIN;
            auth_closes = 0;
        }
        close_code.store(
            match &outcome {
                Outcome::Closed { code: Some(c), .. } => *c,
                _ => 0,
            },
            Ordering::Relaxed,
        );
        let gens = {
            let i = rx.borrow();
            (i.token_gen, i.retry_gen)
        };
        let reason = match outcome {
            Outcome::Stopped => {
                status.send_replace(Status::Off);
                return;
            }
            Outcome::Idle | Outcome::Reconnect => {
                backoff = BACKOFF_MIN;
                continue;
            }
            Outcome::Unusable(reason) => {
                status.send_replace(Status::Refused { reason });
                blocked = Some(gens);
                continue;
            }
            Outcome::Closed {
                code: Some(close::POLICY),
                reason,
                ..
            } => {
                let s = if reason.starts_with("replaced") {
                    Status::Replaced
                } else {
                    Status::Refused {
                        reason: clean_reason(&reason, "the relay refused the connection"),
                    }
                };
                status.send_replace(s);
                blocked = Some(gens);
                continue;
            }
            Outcome::Closed {
                code: Some(close::AUTH),
                ..
            } => {
                status.send_replace(Status::NeedsSignIn);
                auth_closes = auth_closes.saturating_add(1);
                blocked = Some(gens);
                continue;
            }
            Outcome::Closed {
                code: Some(close::ORIGIN),
                ..
            } => {
                status.send_replace(Status::Refused {
                    reason: "origin not allowed".into(),
                });
                blocked = Some(gens);
                continue;
            }
            // Not the room from last time: stop and tell the user, never by itself again (the
            // backoff is left as it is).
            Outcome::Closed {
                code: Some(rooms::OTHER_ROOM),
                ..
            } => {
                status.send_replace(Status::Refused {
                    reason: rooms::OTHER_ROOM_REASON.into(),
                });
                blocked = Some(gens);
                continue;
            }
            Outcome::Closed {
                code: Some(close::TRY_LATER),
                reason,
                ..
            } => clean_reason(&reason, "the relay or the room is full"),
            Outcome::Closed { code, reason, .. } => {
                let fallback = match code {
                    Some(c) => format!("connection closed ({c})"),
                    None => "connection closed".into(),
                };
                clean_reason(&reason, &fallback)
            }
            Outcome::Lost { reason, .. } => reason,
        };
        status.send_replace(Status::Unreachable {
            reason,
            retry_in_s: backoff.as_secs(),
        });
        if !wait_backoff(&mut rx, backoff).await {
            status.send_replace(Status::Off);
            return;
        }
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
}

/// Sleep `delay`, cut short by `retry()` or a new token. `false`: stop.
async fn wait_backoff(rx: &mut watch::Receiver<Inputs>, delay: Duration) -> bool {
    let start = {
        let i = rx.borrow_and_update();
        (i.token_gen, i.retry_gen)
    };
    let deadline = Instant::now() + delay;
    loop {
        tokio::select! {
            _ = sleep_until(deadline) => return true,
            r = rx.changed() => {
                if r.is_err() {
                    return false;
                }
                let i = rx.borrow_and_update();
                if i.stop {
                    return false;
                }
                if (i.token_gen, i.retry_gen) != start {
                    return true;
                }
            }
        }
    }
}

/// What a change of inputs means for an open connection.
fn interrupt(rx: &mut watch::Receiver<Inputs>, token_gen: u64, mode: Mode) -> Option<Outcome> {
    let i = rx.borrow_and_update();
    if i.stop {
        Some(Outcome::Stopped)
    } else if i.token_gen != token_gen {
        Some(Outcome::Reconnect)
    } else if mode.sends() && !i.selection.sends_anything() {
        Some(Outcome::Idle)
    } else {
        None
    }
}

async fn session<L: Link>(
    link: &mut L,
    cfg: &PublisherConfig,
    (token, token_gen): (&ClientToken, u64),
    rx: &mut watch::Receiver<Inputs>,
    status: &watch::Sender<Status>,
    (sent, held_since): (&AtomicU64, &mut Option<Instant>),
    (gate, shared): (&HelloGate, &Shared),
) -> Outcome {
    // Stopped, a new token or nothing to send any more while connecting: no hello (it carries
    // the token, the room and its password or invite, and the member name).
    if is_stopped(rx) {
        return Outcome::Stopped;
    }
    if let Some(o) = interrupt(rx, token_gen, cfg.mode) {
        return o;
    }
    let hello = protocol::hello_json(
        cfg.mode,
        token,
        &cfg.room,
        &cfg.door,
        cfg.member_name.as_deref(),
        cfg.room_id.as_ref(),
    );
    // The commit point: a drop of the handle before it sends nothing, one after waits for it.
    let Some(on_its_way) = gate.begin() else {
        return Outcome::Stopped;
    };
    let said = send_in_time(link, Out::Text(hello)).await;
    drop(on_its_way);
    if let Err(reason) = said {
        return Outcome::Lost {
            reason,
            welcomed: false,
        };
    }
    let mut deadline = Instant::now() + WELCOME_TIMEOUT;
    let welcome = loop {
        tokio::select! {
            biased;
            r = rx.changed() => {
                let o = if r.is_err() { Some(Outcome::Stopped) } else { interrupt(rx, token_gen, cfg.mode) };
                if let Some(o) = o {
                    say_goodbye(link).await;
                    return o;
                }
            }
            _ = sleep_until(deadline) => {
                say_goodbye(link).await;
                return Outcome::Lost { reason: "the relay did not answer the hello".into(), welcomed: false };
            }
            m = link.recv() => match m {
                None => return Outcome::Lost { reason: "connection lost".into(), welcomed: false },
                Some(In::Closed { code, reason }) => {
                    return Outcome::Closed { code, reason, welcomed: false };
                }
                Some(In::Text(t)) => match protocol::parse_server(&t) {
                    ServerMsg::Welcome(w) => break w,
                    ServerMsg::Wait => {
                        status.send_replace(Status::Waiting);
                        deadline = Instant::now() + LOBBY_TIMEOUT;
                    }
                    _ => {}
                },
            },
        }
    };
    // A viewer sends nothing: the limits do not matter to it.
    let limits = match welcome.limits.usable() {
        None if !cfg.mode.sends() => Some(Limits::default()),
        l => l,
    };
    let Some(limits) = limits else {
        say_goodbye(link).await;
        return Outcome::Unusable("the relay's limits are too small to publish".into());
    };
    *shared
        .welcomed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(WelcomeRoom::of(&welcome));
    // The room shown is the one the user chose, not the relay's claim; the relay's text is
    // shown only as a clean label.
    status.send_replace(Status::Connected {
        room: cfg.room.clone(),
        member: display_label(&welcome.name).filter(|_| cfg.mode.sends()),
        members: None,
    });
    *held_since = Some(Instant::now());
    shared
        .help_ready
        .store(cfg.mode.sends() && limits.has_help(), Ordering::SeqCst);
    let intake = cfg.mode.receives().then(|| {
        let me = cfg.mode.sends().then_some(welcome.name.as_str());
        let id = token.claims().map(|c| c.sub).filter(|s| !s.is_empty());
        let can = !cfg.mode.sends() || welcome.caps.iter().any(|c| c == "recv");
        shared.team.update(|b| b.welcomed(me, id, can));
        Intake::new(&shared.team)
    });
    pump(link, rx, (&limits, cfg.mode), sent, token_gen, intake).await
}

/// The relay's `rate` as a sliding one-second window over every `state` message.
struct Budget {
    rate: usize,
    recent: VecDeque<Instant>,
}

const RATE_WINDOW: Duration = Duration::from_secs(1);

impl Budget {
    fn new(rate: u32) -> Self {
        Self {
            rate: usize::try_from(rate.max(1)).unwrap_or(usize::MAX),
            recent: VecDeque::new(),
        }
    }

    /// When the next message may go: `now` or later.
    fn ready_at(&mut self, now: Instant) -> Instant {
        while self.recent.front().is_some_and(|t| *t + RATE_WINDOW <= now) {
            self.recent.pop_front();
        }
        match self.recent.front() {
            Some(t) if self.recent.len() >= self.rate => *t + RATE_WINDOW,
            _ => now,
        }
    }

    fn spend(&mut self, now: Instant) {
        self.recent.push_back(now);
    }
}

/// What has been sent on this connection.
struct Sent {
    sel: Selection,
    frame_gen: u64,
    frame_dirty: bool,
    frame: Option<Value>,
    frame_at: Option<Instant>,
    /// (gen, selection) the kinds were last computed for.
    kinds_for: Option<(u64, u64, Selection)>,
    /// A kind is still to send, waiting for the rate budget.
    kinds_pending: bool,
    /// What the relay holds (only what was actually sent).
    signals: Option<Value>,
    session: Option<Value>,
    /// The call for help the relay holds (its generation) and when it ends.
    help: Option<(u64, Instant)>,
    /// A call, or its end, waits for the rate budget.
    help_pending: bool,
    last_tx: Instant,
}

/// One send, given up after [`SEND_TIMEOUT`]: a socket that takes no data (the network is gone,
/// the relay reads nothing) is a lost connection.
async fn send_in_time<L: Link>(link: &mut L, out: Out) -> Result<(), String> {
    match timeout(SEND_TIMEOUT, link.send(out)).await {
        Ok(r) => r,
        Err(_) => Err("the relay takes no data".into()),
    }
}

/// [`send_in_time`] while connected; a stop does not wait for it. A message cut off half way is
/// never finished: the socket is dropped with it.
async fn send_or_stop<L: Link>(
    link: &mut L,
    rx: &watch::Receiver<Inputs>,
    out: Out,
) -> Result<(), Outcome> {
    tokio::select! {
        biased;
        r = send_in_time(link, out) => r.map_err(|reason| Outcome::Lost {
            reason,
            welcomed: true,
        }),
        () = stopped(rx.clone()) => Err(Outcome::Stopped),
    }
}

/// The close frame, as long as the socket takes it at once.
async fn say_goodbye<L: Link>(link: &mut L) {
    let _ = timeout(GOODBYE_TIMEOUT, link.send(Out::Close(close::NORMAL))).await;
}

/// Send one `state` message, counted against the budget. The caller checked the budget and
/// the size.
async fn send_msg<L: Link>(
    link: &mut L,
    rx: &watch::Receiver<Inputs>,
    msg: String,
    budget: &mut Budget,
    now: Instant,
) -> Result<(), Outcome> {
    send_or_stop(link, rx, Out::Text(msg)).await?;
    budget.spend(now);
    Ok(())
}

/// Send `signals` / `session` when their filtered value changed, within the rate budget
/// (what does not fit in it now stays pending).
async fn sync_kinds<L: Link>(
    link: &mut L,
    rx: &watch::Receiver<Inputs>,
    st: &mut Sent,
    limits: &Limits,
    budget: &mut Budget,
) -> Result<(), Outcome> {
    let wanted = {
        let i = rx.borrow();
        let key = (i.signals_gen, i.session_gen, st.sel);
        if st.kinds_for == Some(key) && !st.kinds_pending {
            return Ok(());
        }
        st.kinds_for = Some(key);
        st.kinds_pending = false;
        [
            (
                Kind::Signals,
                i.signals.as_deref().and_then(|v| signals_data(v, &st.sel)),
            ),
            (
                Kind::Session,
                i.session.as_deref().and_then(|v| session_data(v, &st.sel)),
            ),
        ]
    };
    for (kind, want) in wanted {
        let have = match kind {
            Kind::Signals => &st.signals,
            _ => &st.session,
        };
        if *have == want {
            continue;
        }
        let now = Instant::now();
        if budget.ready_at(now) > now {
            st.kinds_pending = true;
            return Ok(());
        }
        // Switched off or gone: overwrite what the relay holds with an empty object.
        let mut msg = protocol::state_json(kind, want.as_ref().unwrap_or(&json!({})));
        let mut holds = want;
        if !limits.fits(&msg) {
            // Too big for the relay: rather than leave an outdated value there, clear it.
            if have.is_none() {
                continue;
            }
            msg = protocol::state_json(kind, &json!({}));
            holds = None;
        }
        send_msg(link, rx, msg, budget, now).await?;
        st.last_tx = now;
        match kind {
            Kind::Signals => st.signals = holds,
            _ => st.session = holds,
        }
    }
    Ok(())
}

/// Send the call for help, or its end (cancelled, or the time is up), within the rate budget.
/// A connection made while a call runs sends it again with the time it has left.
async fn sync_help<L: Link>(
    link: &mut L,
    rx: &watch::Receiver<Inputs>,
    st: &mut Sent,
    limits: &Limits,
    budget: &mut Budget,
) -> Result<(), Outcome> {
    st.help_pending = false;
    if !limits.has_help() {
        return Ok(());
    }
    let now = Instant::now();
    let (gen_now, call) = {
        let i = rx.borrow();
        (i.help_gen, i.help.clone().filter(|(_, until)| *until > now))
    };
    let (data, holds) = match (call, &st.help) {
        (Some(_), Some((sent, _))) if *sent == gen_now => return Ok(()),
        (Some((call, until)), _) => (call.data(until - now), Some((gen_now, until))),
        (None, Some(_)) => (json!({}), None),
        (None, None) => return Ok(()),
    };
    if budget.ready_at(now) > now {
        st.help_pending = true;
        return Ok(());
    }
    let msg = protocol::state_json(Kind::Help, &data);
    send_msg(link, rx, msg, budget, now).await?;
    st.last_tx = now;
    st.help = holds;
    Ok(())
}

/// Everything but the frames.
async fn sync<L: Link>(
    link: &mut L,
    rx: &watch::Receiver<Inputs>,
    st: &mut Sent,
    (limits, mode): (&Limits, Mode),
    budget: &mut Budget,
) -> Result<(), Outcome> {
    if !mode.sends() {
        return Ok(());
    }
    // A call for help goes before anything that waits.
    sync_help(link, rx, st, limits, budget).await?;
    sync_kinds(link, rx, st, limits, budget).await
}

pub(crate) async fn pump<L: Link>(
    link: &mut L,
    rx: &mut watch::Receiver<Inputs>,
    (limits, mode): (&Limits, Mode),
    sent: &AtomicU64,
    token_gen: u64,
    mut intake: Option<Intake<'_>>,
) -> Outcome {
    // Inputs may have changed while connecting.
    if let Some(o) = interrupt(rx, token_gen, mode) {
        say_goodbye(link).await;
        return o;
    }
    let (sel, frame_gen) = {
        let i = rx.borrow();
        (i.selection, i.frame_gen)
    };
    let mut st = Sent {
        sel,
        frame_gen,
        frame_dirty: true,
        frame: None,
        frame_at: None,
        kinds_for: None,
        kinds_pending: false,
        signals: None,
        session: None,
        help: None,
        help_pending: false,
        last_tx: Instant::now(),
    };
    let mut budget = Budget::new(limits.rate);
    if let Err(o) = sync(link, rx, &mut st, (limits, mode), &mut budget).await {
        return o;
    }
    loop {
        let now = Instant::now();
        let ready = budget.ready_at(now);
        let have_frame = mode.sends() && rx.borrow().frame.is_some();
        let frame_due = have_frame.then(|| {
            match st.frame_at {
                None => now,
                Some(t) if st.frame_dirty => t + FRAME_MIN_GAP,
                Some(t) => t + HEARTBEAT,
            }
            .max(ready)
        });
        let kinds_due = (st.kinds_pending || st.help_pending)
            .then_some(ready)
            .into_iter()
            .chain(st.help.map(|(_, until)| until.max(ready)))
            .min();
        let keepalive_due = st.last_tx + KEEPALIVE;
        let team_due = intake.as_ref().map(|i| i.due(now));
        let deadline = [frame_due, kinds_due, team_due]
            .into_iter()
            .flatten()
            .fold(keepalive_due, Instant::min);

        tokio::select! {
            biased;
            r = rx.changed() => {
                let o = if r.is_err() { Some(Outcome::Stopped) } else { interrupt(rx, token_gen, mode) };
                if let Some(o) = o {
                    say_goodbye(link).await;
                    return o;
                }
                let (sel, frame_gen) = {
                    let i = rx.borrow();
                    (i.selection, i.frame_gen)
                };
                if frame_gen != st.frame_gen || sel != st.sel {
                    st.frame_dirty = true;
                    st.frame_gen = frame_gen;
                    st.sel = sel;
                }
                if let Err(o) = sync(link, rx, &mut st, (limits, mode), &mut budget).await {
                    return o;
                }
            }
            _ = sleep_until(deadline) => {
                let now = Instant::now();
                if let Some(i) = intake.as_mut()
                    && team_due.is_some_and(|t| t <= now)
                {
                    i.look(now);
                }
                if kinds_due.is_some_and(|t| t <= now) {
                    if let Err(o) = sync(link, rx, &mut st, (limits, mode), &mut budget).await {
                        return o;
                    }
                } else if frame_due.is_some_and(|t| t <= now) {
                    st.frame_dirty = false;
                    let data = {
                        let i = rx.borrow();
                        i.frame.as_deref().and_then(|f| frame_data(f, &st.sel))
                    };
                    let Some(data) = data else { continue };
                    let heartbeat = st.frame_at.is_none_or(|t| now >= t + HEARTBEAT);
                    if st.frame.as_ref() == Some(&data) && !heartbeat {
                        continue;
                    }
                    let msg = protocol::state_json(Kind::Frame, &data);
                    // Too big for the relay: not sent, and not recorded as sent; tried again
                    // at the next frame or heartbeat.
                    if limits.fits(&msg) {
                        if let Err(o) = send_msg(link, rx, msg, &mut budget, now).await {
                            return o;
                        }
                        sent.fetch_add(1, Ordering::Relaxed);
                        st.last_tx = now;
                        st.frame = Some(data);
                    }
                    st.frame_at = Some(now);
                } else if keepalive_due <= now {
                    if let Err(o) = send_or_stop(link, rx, Out::Ping).await {
                        return o;
                    }
                    st.last_tx = now;
                }
            }
            m = link.recv() => match m {
                None => return Outcome::Lost { reason: "connection lost".into(), welcomed: true },
                Some(In::Closed { code, reason }) => {
                    return Outcome::Closed { code, reason, welcomed: true };
                }
                // Only a receiving connection reads it; `error` ops (bad_kind,
                // limit_kinds...) and anything unknown change nothing.
                Some(In::Text(t)) => {
                    if let Some(i) = intake.as_mut() {
                        i.take(&t);
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::tests::stuffed_frame;
    use crate::groups::Group;
    use crate::secret::tests::fake_token;
    use tokio::sync::mpsc;

    struct ChanLink {
        out: mpsc::UnboundedSender<(Instant, Out)>,
        inp: mpsc::UnboundedReceiver<In>,
    }

    impl Link for ChanLink {
        async fn send(&mut self, out: Out) -> Result<(), String> {
            self.out
                .send((Instant::now(), out))
                .map_err(|_| "gone".to_string())
        }
        async fn recv(&mut self) -> Option<In> {
            self.inp.recv().await
        }
    }

    struct Rig {
        tx: watch::Sender<Inputs>,
        out: mpsc::UnboundedReceiver<(Instant, Out)>,
        inp: mpsc::UnboundedSender<In>,
        sent: Arc<AtomicU64>,
        task: tokio::task::JoinHandle<Outcome>,
        t0: Instant,
    }

    fn rig(sel: Selection, limits: Limits) -> Rig {
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        let (tx, mut rx) = watch::channel(Inputs::new(token, sel));
        let (out_tx, out) = mpsc::unbounded_channel();
        let (inp, inp_rx) = mpsc::unbounded_channel();
        let sent = Arc::new(AtomicU64::new(0));
        let s2 = sent.clone();
        let task = tokio::spawn(async move {
            let mut link = ChanLink {
                out: out_tx,
                inp: inp_rx,
            };
            pump(&mut link, &mut rx, (&limits, Mode::Publish), &s2, 0, None).await
        });
        Rig {
            tx,
            out,
            inp,
            sent,
            task,
            t0: Instant::now(),
        }
    }

    impl Rig {
        fn frame(&self, health: f64) {
            self.tx.send_modify(|i| {
                let mut f = stuffed_frame();
                f["actor"]["vitals"]["heart_rate"] = json!(health);
                i.frame = Some(Arc::new(f));
                i.frame_gen += 1;
            });
        }

        /// Everything sent so far: (ms since start, kind or "ping"/"close", data).
        fn drain(&mut self) -> Vec<(u128, String, Value)> {
            let mut v = Vec::new();
            while let Ok((t, o)) = self.out.try_recv() {
                let ms = (t - self.t0).as_millis();
                v.push(match o {
                    Out::Text(s) => {
                        let m: Value = serde_json::from_str(&s).unwrap();
                        assert_eq!(m["op"], "state");
                        (
                            ms,
                            m["kind"].as_str().unwrap().to_string(),
                            m["data"].clone(),
                        )
                    }
                    Out::Ping => (ms, "ping".into(), Value::Null),
                    Out::Close(c) => (ms, format!("close {c}"), Value::Null),
                });
            }
            v
        }
    }

    fn frames(v: &[(u128, String, Value)]) -> Vec<u128> {
        v.iter().filter(|x| x.1 == "frame").map(|x| x.0).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn rate_limit_latest_wins_and_heartbeat() {
        let mut r = rig(Selection::none().with(Group::Pilot), Limits::default());
        // 10 frames a second, at 0.0 to 2.9 s.
        for n in 0..30 {
            r.frame(60.0 + f64::from(n));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        let sent = r.drain();
        let times = frames(&sent);
        assert_eq!(times, vec![0, 1000, 2000, 3000], "{sent:?}");
        // Latest wins: each send carries the newest frame at that moment, not the oldest
        // waiting one (at 1.0 s and 2.0 s the frame set in the same tick may or may not be
        // seen yet).
        let rates: Vec<f64> = sent
            .iter()
            .map(|x| x.2["actor"]["vitals"]["heart_rate"].as_f64().unwrap())
            .collect();
        assert_eq!(rates[0], 60.0);
        assert!(rates[1] >= 69.0 && rates[2] >= 79.0, "{rates:?}");
        assert_eq!(rates[3], 89.0);
        // Only the allowlist went out.
        let text = serde_json::to_string(&sent).unwrap();
        assert!(!text.contains("Secret_Handle_X") && !text.contains("15001986"));

        // The telemetry stops: the same frame again every 5 s, no ping needed.
        tokio::time::sleep(Duration::from_secs(16)).await;
        let later = r.drain();
        assert_eq!(frames(&later), vec![8000, 13000, 18000], "{later:?}");
        assert!(later.iter().all(|x| x.1 == "frame"));
        assert_eq!(r.sent.load(Ordering::Relaxed), 7);

        // Frames that do not change the filtered data wait for the heartbeat.
        r.tx.send_modify(|i| i.frame_gen += 1);
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(frames(&r.drain()).is_empty());

        drop(r.tx);
        assert_eq!(r.task.await.unwrap(), Outcome::Stopped);
    }

    #[tokio::test(start_paused = true)]
    async fn keepalive_without_frames() {
        let mut r = rig(Selection::none().with(Group::Ship), Limits::default());
        tokio::time::sleep(Duration::from_secs(100)).await;
        let sent = r.drain();
        let pings: Vec<u128> = sent.iter().filter(|x| x.1 == "ping").map(|x| x.0).collect();
        assert_eq!(pings, vec![45_000, 90_000], "{sent:?}");
        assert!(frames(&sent).is_empty());
        drop(r.inp);
        assert!(matches!(
            r.task.await.unwrap(),
            Outcome::Lost { welcomed: true, .. }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn signals_on_change_and_cleared_when_switched_off() {
        let mut r = rig(Selection::none().with(Group::Location), Limits::default());
        let signals = json!({"zone": {"text": "Area18"}, "armistice": true, "nearby": [{"display": "Other_Player"}]});
        r.tx.send_modify(|i| {
            i.signals = Some(Arc::new(signals.clone()));
            i.signals_gen += 1;
            i.session = Some(Arc::new(
                json!({"system": "Stanton", "shard_short": "USE1B · 020"}),
            ));
            i.session_gen += 1;
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        let a = r.drain();
        assert_eq!(a.len(), 2, "{a:?}");
        assert_eq!(a[0].1, "signals");
        assert_eq!(
            a[0].2,
            json!({"zone": {"text": "Area18"}, "armistice": true})
        );
        assert_eq!(a[1].2, json!({"system": "Stanton"}));

        // The same signals again: nothing; a change: sent.
        r.tx.send_modify(|i| {
            i.signals = Some(Arc::new(signals.clone()));
            i.signals_gen += 1;
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(r.drain().is_empty());
        r.tx.send_modify(|i| {
            i.signals = Some(Arc::new(
                json!({"zone": {"text": "Lorville"}, "armistice": false}),
            ));
            i.signals_gen += 1;
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        let b = r.drain();
        assert_eq!(b.len(), 1);
        assert_eq!(
            b[0].2,
            json!({"zone": {"text": "Lorville"}, "armistice": false})
        );

        // Location off, pilot on: both kinds are emptied on the relay.
        r.tx.send_modify(|i| i.selection = Selection::none().with(Group::Pilot));
        tokio::time::sleep(Duration::from_millis(10)).await;
        let c = r.drain();
        assert_eq!(
            c.iter()
                .map(|x| (x.1.as_str(), x.2.clone()))
                .collect::<Vec<_>>(),
            vec![("signals", json!({})), ("session", json!({}))]
        );

        // Everything off: the connection is closed.
        r.tx.send_modify(|i| i.selection = Selection::none());
        assert_eq!((&mut r.task).await.unwrap(), Outcome::Idle);
        assert_eq!(r.drain().last().unwrap().1, "close 1000");
    }

    #[tokio::test(start_paused = true)]
    async fn oversize_frames_are_not_sent() {
        let mut r = rig(
            Selection::none().with(Group::Pilot),
            Limits {
                msg: 20,
                ..Limits::default()
            },
        );
        r.frame(70.0);
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert!(frames(&r.drain()).is_empty());
        assert_eq!(r.sent.load(Ordering::Relaxed), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn close_and_token_change_end_the_pump() {
        let r = rig(Selection::none().with(Group::Pilot), Limits::default());
        r.inp
            .send(In::Closed {
                code: Some(close::AUTH),
                reason: "token expired".into(),
            })
            .unwrap();
        assert_eq!(
            r.task.await.unwrap(),
            Outcome::Closed {
                code: Some(4401),
                reason: "token expired".into(),
                welcomed: true
            }
        );

        let r = rig(Selection::none().with(Group::Pilot), Limits::default());
        let t = ClientToken::parse(&fake_token("client", 2_100_000_000)).unwrap();
        r.tx.send_modify(|i| {
            i.token = t;
            i.token_gen += 1;
        });
        assert_eq!(r.task.await.unwrap(), Outcome::Reconnect);
    }

    #[test]
    fn statuses_carry_no_secrets() {
        let s = Status::Refused {
            reason: clean_reason("wrong room\u{7} or password", "x"),
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            json!({"state": "refused", "reason": "wrong room or password"})
        );
        assert!(Status::Replaced.needs_user() && !Status::Connecting.needs_user());
        assert_eq!(clean_reason("  ", "fallback"), "fallback");
        // Bidi overrides, isolates and zero-width characters are dropped too.
        assert_eq!(
            clean_reason(
                "wrong\u{202e} room\u{2066}\u{200b} or password\u{feff}",
                "x"
            ),
            "wrong room or password"
        );
        assert_eq!(clean_reason("\u{202e}\u{200b}", "fallback"), "fallback");
    }

    /// `session()` on a channel link: hands back the link ends, the inputs and the status.
    struct SessionRig {
        tx: watch::Sender<Inputs>,
        out: mpsc::UnboundedReceiver<(Instant, Out)>,
        inp: mpsc::UnboundedSender<In>,
        status: watch::Receiver<Status>,
        task: tokio::task::JoinHandle<Outcome>,
    }

    const MODES: [Mode; 3] = [Mode::Publish, Mode::PublishReceive, Mode::View];

    fn session_rig() -> SessionRig {
        session_rig_gated(Arc::default(), Mode::Publish)
    }

    /// [`session_rig`] with the hello's commit point `gate`, in `mode`.
    fn session_rig_gated(gate: Arc<HelloGate>, mode: Mode) -> SessionRig {
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: Some("Zed".into()),
            mode,
            room_id: None,
        };
        let (tx, mut rx) = watch::channel(Inputs::new(
            token.clone(),
            Selection::none().with(Group::Pilot),
        ));
        let (out_tx, out) = mpsc::unbounded_channel();
        let (inp, inp_rx) = mpsc::unbounded_channel();
        let (status_tx, status) = watch::channel(Status::Off);
        let task = tokio::spawn(async move {
            let mut link = ChanLink {
                out: out_tx,
                inp: inp_rx,
            };
            let sent = AtomicU64::new(0);
            session(
                &mut link,
                &cfg,
                (&token, 0),
                &mut rx,
                &status_tx,
                (&sent, &mut None),
                (&gate, &Shared::default()),
            )
            .await
        });
        SessionRig {
            tx,
            out,
            inp,
            status,
            task,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn status_shows_the_configured_room_and_a_clean_member_name() {
        for (name, member) in [
            ("Zed", Some("Zed")),
            ("Z\u{202e}de", None),
            ("Z\u{200b}ed", None),
            ("Z\u{7}ed", None),
            ("", None),
        ] {
            let r = session_rig();
            let long_room = "x".repeat(100_000);
            r.inp
                .send(In::Text(
                    json!({"op":"welcome","v":2,"room":format!("evil\u{202e}{long_room}"),
                           "name":name,"limits":{"msg":65536,"rate":60,"kinds":16}})
                    .to_string(),
                ))
                .unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
            assert_eq!(
                *r.status.borrow(),
                Status::Connected {
                    room: "alpha".into(),
                    member: member.map(str::to_string),
                    members: None
                },
                "{name:?}"
            );
            drop(r.tx);
            assert_eq!(r.task.await.unwrap(), Outcome::Stopped);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_stopped_before_its_hello_sends_nothing() {
        // The handle is dropped (or a new token or no group came in) after the socket opened,
        // before the hello: it never goes out.
        for mode in MODES {
            let mut r = session_rig_gated(Arc::default(), mode);
            drop(r.tx);
            assert_eq!((&mut r.task).await.unwrap(), Outcome::Stopped);
            assert!(r.out.try_recv().is_err(), "something was sent");
        }

        let mut r = session_rig();
        r.tx.send_modify(|i| i.selection = Selection::none());
        assert_eq!((&mut r.task).await.unwrap(), Outcome::Idle);
        assert!(r.out.try_recv().is_err(), "something was sent");
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_whose_publisher_was_dropped_before_the_commit_point_sends_no_hello() {
        // The inputs still say go (the handle's drop shuts the gate before its sender goes):
        // only the gate stands between the open socket and the hello.
        for (mode, close) in MODES.into_iter().flat_map(|m| [(m, false), (m, true)]) {
            let gate = HelloGate::default();
            if close {
                gate.close(Duration::ZERO);
            } else {
                gate.shut();
            }
            let mut r = session_rig_gated(Arc::new(gate), mode);
            assert_eq!((&mut r.task).await.unwrap(), Outcome::Stopped);
            assert!(r.out.try_recv().is_err(), "something was sent");
            drop(r.tx);
        }
    }

    #[test]
    fn a_shut_gate_lets_no_hello_begin_and_an_idle_close_returns_at_once() {
        let g = HelloGate::default();
        {
            let on_its_way = g.begin();
            assert!(on_its_way.is_some(), "an open gate refused a hello");
        }
        g.shut();
        assert!(g.begin().is_none(), "a hello began after shut()");

        let g = HelloGate::default();
        let t = std::time::Instant::now();
        // Nothing on its way: no wait at all, even with a long one allowed.
        assert!(g.close(Duration::from_secs(60)));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        assert!(g.begin().is_none(), "a hello began after close()");
    }

    #[test]
    fn close_waits_for_a_hello_on_its_way() {
        let g = Arc::new(HelloGate::default());
        let (began_tx, began) = std::sync::mpsc::channel();
        let (out_tx, out) = std::sync::mpsc::channel::<()>();
        let g2 = g.clone();
        let sender = std::thread::spawn(move || {
            let on_its_way = g2.begin().expect("open gate");
            began_tx.send(()).unwrap();
            out.recv().unwrap();
            drop(on_its_way);
        });
        began.recv().unwrap();
        // Still on its way: a short close gives up and says so.
        assert!(!g.close(Duration::from_millis(50)));
        out_tx.send(()).unwrap();
        assert!(g.close(Duration::from_secs(60)));
        sender.join().unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_publisher_dropped_while_connecting_never_says_hello() {
        for mode in MODES {
            use tokio::sync::oneshot;
            let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
            let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
                .unwrap()
                .for_relay(&relay);
            let cfg = PublisherConfig {
                relay,
                room: "alpha".into(),
                door: Door::Password(crate::Secret::new("pw")),
                member_name: Some("Zed".into()),
                mode,
                room_id: None,
            };
            let (tx, rx) = watch::channel(Inputs::new(token, Selection::none().with(Group::Pilot)));
            let (status_tx, mut status) = watch::channel(Status::Off);
            let (out_tx, mut out) = mpsc::unbounded_channel();
            let (inp, inp_rx) = mpsc::unbounded_channel();
            let (entered_tx, entered) = oneshot::channel::<()>();
            let (release, release_rx) = oneshot::channel::<()>();
            // The one connection: it reports the attempt, then completes only when released.
            let mut pending = Some((
                entered_tx,
                release_rx,
                ChanLink {
                    out: out_tx,
                    inp: inp_rx,
                },
            ));
            let task = tokio::spawn(run(
                cfg,
                rx,
                (status_tx, Arc::default()),
                Arc::default(),
                Default::default(),
                move |_| {
                    let p = pending.take();
                    async move {
                        let (entered, release, link) = p.ok_or("one connection only")?;
                        entered.send(()).map_err(|_| "test gone")?;
                        let _ = release.await;
                        Ok(link)
                    }
                },
            ));
            entered.await.unwrap();
            assert_eq!(*status.borrow_and_update(), Status::Connecting);
            // The app drops the publisher (sharing stopped): the run ends with the connection
            // still pending, abandoned half way (paused time: a run that waits for it times out at
            // once). Only then could the connection have completed.
            drop(tx);
            tokio::time::timeout(Duration::from_secs(30), task)
                .await
                .expect("the run waited for the connection after the stop")
                .unwrap();
            assert_eq!(*status.borrow(), Status::Off);
            let _ = release.send(());
            assert!(out.try_recv().is_err(), "the hello went out after the stop");
            drop(inp);
        }
    }

    /// A link whose hello reports that it is on its way, then goes out only when released;
    /// `out` is set once it went out.
    struct SlowHello {
        entered: Option<tokio::sync::oneshot::Sender<()>>,
        release: Option<tokio::sync::oneshot::Receiver<()>>,
        out: Arc<std::sync::atomic::AtomicBool>,
        inp: mpsc::UnboundedReceiver<In>,
    }

    impl Link for SlowHello {
        async fn send(&mut self, out: Out) -> Result<(), String> {
            if let Out::Text(_) = out
                && let (Some(entered), Some(release)) = (self.entered.take(), self.release.take())
            {
                let _ = entered.send(());
                let _ = release.await;
                self.out.store(true, Ordering::SeqCst);
            }
            Ok(())
        }
        async fn recv(&mut self) -> Option<In> {
            self.inp.recv().await
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn once_a_dropped_publisher_returns_no_hello_goes_out() {
        for mode in MODES {
            let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
            let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
                .unwrap()
                .for_relay(&relay);
            let cfg = PublisherConfig {
                relay,
                room: "alpha".into(),
                door: Door::Password(crate::Secret::new("pw")),
                member_name: None,
                mode,
                room_id: None,
            };
            let (entered_tx, entered) = tokio::sync::oneshot::channel();
            let (release, release_rx) = tokio::sync::oneshot::channel();
            let out = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (_inp, inp_rx) = mpsc::unbounded_channel();
            let mut link = Some(SlowHello {
                entered: Some(entered_tx),
                release: Some(release_rx),
                out: out.clone(),
                inp: inp_rx,
            });
            let p = Publisher::spawn_with(
                &tokio::runtime::Handle::current(),
                cfg,
                token,
                Selection::none().with(Group::Pilot),
                move |_| {
                    let l = link.take();
                    async move { l.ok_or_else(|| "one connection only".to_string()) }
                },
            );
            // Connected, the hello on its way: the app stops sharing now.
            entered.await.unwrap();
            let seen = out.clone();
            let dropped = std::thread::spawn(move || {
                drop(p);
                seen.load(Ordering::SeqCst)
            });
            tokio::time::sleep(Duration::from_millis(100)).await;
            let _ = release.send(());
            let out_at_return = tokio::task::spawn_blocking(move || dropped.join().unwrap())
                .await
                .unwrap();
            assert!(
                out_at_return,
                "the drop returned with the hello still to go out"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_hello_stuck_past_the_drop_wait_is_cut_off_not_sent_after_the_stop() {
        for mode in MODES {
            let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
            let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
                .unwrap()
                .for_relay(&relay);
            let cfg = PublisherConfig {
                relay,
                room: "alpha".into(),
                door: Door::Password(crate::Secret::new("pw")),
                member_name: None,
                mode,
                room_id: None,
            };
            let (entered_tx, entered) = tokio::sync::oneshot::channel();
            let (release, release_rx) = tokio::sync::oneshot::channel();
            let out = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (_inp, inp_rx) = mpsc::unbounded_channel();
            let mut link = Some(SlowHello {
                entered: Some(entered_tx),
                release: Some(release_rx),
                out: out.clone(),
                inp: inp_rx,
            });
            let p = Publisher::spawn_with(
                &tokio::runtime::Handle::current(),
                cfg,
                token,
                Selection::none().with(Group::Pilot),
                move |_| {
                    let l = link.take();
                    async move { l.ok_or_else(|| "one connection only".to_string()) }
                },
            );
            // Connected, the hello on its way and stuck there (a stalled socket): the app stops
            // sharing, and the drop gives up waiting for it.
            entered.await.unwrap();
            let t = std::time::Instant::now();
            tokio::task::spawn_blocking(move || drop(p)).await.unwrap();
            assert!(t.elapsed() >= HELLO_WAIT, "{:?}", t.elapsed());
            // The socket unblocks after the stop returned: the hello must not go out now.
            let _ = release.send(());
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(
                !out.load(Ordering::SeqCst),
                "the hello went out after the stop returned"
            );
        }
    }

    /// A relay for the run loop: every connection is welcomed, kept for `hold`, then closed with
    /// `code`. Hands back when each connection was opened.
    fn closing_relay(
        hold: Duration,
        code: u16,
    ) -> (
        Publisher,
        mpsc::UnboundedReceiver<Instant>,
        watch::Receiver<Status>,
    ) {
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: None,
            mode: Mode::Publish,
            room_id: None,
        };
        let (opened, opens) = mpsc::unbounded_channel();
        let p = Publisher::spawn_with(
            &tokio::runtime::Handle::current(),
            cfg,
            token,
            Selection::none().with(Group::Pilot),
            move |_| {
                let _ = opened.send(Instant::now());
                let (out, mut sent) = mpsc::unbounded_channel();
                let (inp_tx, inp) = mpsc::unbounded_channel();
                tokio::spawn(async move {
                    let welcome = json!({"op":"welcome","room":"alpha","name":"Zed",
                        "limits":{"msg":65536,"rate":60,"kinds":16}});
                    let _ = inp_tx.send(In::Text(welcome.to_string()));
                    tokio::time::sleep(hold).await;
                    let _ = inp_tx.send(In::Closed {
                        code: Some(code),
                        reason: "go away".into(),
                    });
                    while sent.recv().await.is_some() {}
                });
                async move { Ok(ChanLink { out, inp }) }
            },
        );
        let status = p.watch_status();
        (p, opens, status)
    }

    /// A relay with room ids: the hello names the room from last time; the room of that name is
    /// another one (4409, before any welcome), or the room is welcomed with its id.
    fn room_id_relay(
        room_id: Option<RoomId>,
        other_room: bool,
    ) -> (Publisher, mpsc::UnboundedReceiver<String>) {
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: None,
            mode: Mode::Publish,
            room_id,
        };
        let (said, hellos) = mpsc::unbounded_channel();
        let p = Publisher::spawn_with(
            &tokio::runtime::Handle::current(),
            cfg,
            token,
            Selection::none().with(Group::Pilot),
            move |_| {
                let said = said.clone();
                let (out, mut sent) = mpsc::unbounded_channel();
                let (inp_tx, inp) = mpsc::unbounded_channel();
                tokio::spawn(async move {
                    if let Some((_, Out::Text(hello))) = sent.recv().await {
                        let _ = said.send(hello);
                    }
                    if other_room {
                        let _ = inp_tx.send(In::Closed {
                            code: Some(rooms::OTHER_ROOM),
                            reason: "another room has this name now".into(),
                        });
                    } else {
                        let welcome = json!({"op":"welcome","room":"alpha","name":"Zed",
                            "caps":["state","room_id"],"room_id":"0123456789abcdef0123456789abcdef",
                            "limits":{"msg":65536,"rate":60,"kinds":16}});
                        let _ = inp_tx.send(In::Text(welcome.to_string()));
                    }
                    while sent.recv().await.is_some() {}
                });
                async move { Ok(ChanLink { out, inp }) }
            },
        );
        (p, hellos)
    }

    /// Close 4409: refused with its own text, waits for the user, never tried again by itself.
    #[tokio::test(start_paused = true)]
    async fn another_room_of_the_name_stops_for_good() {
        let id = RoomId::parse("ffffffffffffffffffffffffffffffff").unwrap();
        let (p, mut hellos) = room_id_relay(Some(id), true);
        let hello = hellos.recv().await.unwrap();
        assert!(
            hello.contains(r#""room_id":"ffffffffffffffffffffffffffffffff""#),
            "{hello}"
        );
        let mut status = p.watch_status();
        let st = status
            .wait_for(|s| matches!(s, Status::Refused { .. }))
            .await
            .unwrap()
            .clone();
        assert_eq!(
            st,
            Status::Refused {
                reason: rooms::OTHER_ROOM_REASON.into()
            }
        );
        assert!(st.needs_user());
        assert_eq!(p.close_code(), Some(rooms::OTHER_ROOM));
        tokio::time::sleep(Duration::from_secs(600)).await;
        assert!(hellos.try_recv().is_err(), "no second hello by itself");
        // Only the user's retry connects again.
        p.retry();
        assert!(hellos.recv().await.is_some());
    }

    /// The welcome's id is kept for the app; without one the hello names no room id.
    #[tokio::test(start_paused = true)]
    async fn the_welcome_room_id_is_kept() {
        let (p, mut hellos) = room_id_relay(None, false);
        let hello = hellos.recv().await.unwrap();
        assert!(!hello.contains("room_id"), "{hello}");
        let mut status = p.watch_status();
        status
            .wait_for(|s| matches!(s, Status::Connected { .. }))
            .await
            .unwrap();
        assert_eq!(
            p.welcome_room(),
            Some(WelcomeRoom {
                cap: true,
                id: RoomId::parse("0123456789abcdef0123456789abcdef"),
            })
        );
    }

    async fn gaps(opens: &mut mpsc::UnboundedReceiver<Instant>, n: usize) -> Vec<u64> {
        let mut at = Vec::new();
        for _ in 0..n {
            at.push(opens.recv().await.unwrap());
        }
        at.windows(2).map(|w| (w[1] - w[0]).as_secs()).collect()
    }

    /// Each connection carries the token and the password: a relay that welcomes and closes is
    /// not a relay that works.
    #[tokio::test(start_paused = true)]
    async fn a_relay_that_welcomes_and_closes_is_met_with_the_backoff() {
        let (p, mut opens, _) = closing_relay(Duration::from_millis(100), 1000);
        assert_eq!(gaps(&mut opens, 9).await, [1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(p.close_code(), Some(1000));
        // One that held for a minute was well: the next try is soon again.
        let (_p, mut opens, _) = closing_relay(Duration::from_secs(61), 1001);
        assert_eq!(gaps(&mut opens, 4).await, [62, 62, 62]);
        let (_p, mut opens, _) = closing_relay(Duration::from_secs(59), 1001);
        assert_eq!(gaps(&mut opens, 4).await, [60, 61, 63]);
    }

    /// The app answers a refused sign-in with a renewed token by itself: the first at once, then
    /// at the backoff. What the user asks for never waits.
    #[tokio::test(start_paused = true)]
    async fn a_relay_that_refuses_every_renewed_sign_in_is_met_with_the_backoff() {
        let (p, mut opens, mut status) = closing_relay(Duration::from_millis(100), close::AUTH);
        let p = Arc::new(p);
        let renews = p.clone();
        let renewing = tokio::spawn(async move {
            let mut n = 0;
            while status.changed().await.is_ok() {
                if *status.borrow_and_update() == Status::NeedsSignIn {
                    n += 1;
                    let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
                    let t = ClientToken::parse(&fake_token("client", 2_000_000_000 + n)).unwrap();
                    renews.set_token(t.for_relay(&relay));
                }
            }
        });
        assert_eq!(gaps(&mut opens, 8).await, [0, 1, 2, 4, 8, 16, 30]);
        // In the wait now: Try again.
        tokio::time::sleep(Duration::from_secs(5)).await;
        let asked = Instant::now();
        p.retry();
        assert_eq!(opens.recv().await.unwrap(), asked);
        renewing.abort();
    }

    /// A socket that takes the hello and then no more data; `gone` is set once it is dropped.
    struct Stalled {
        hello: bool,
        inp: mpsc::UnboundedReceiver<In>,
        stuck: mpsc::UnboundedSender<()>,
        gone: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Drop for Stalled {
        fn drop(&mut self) {
            self.gone.store(true, Ordering::SeqCst);
        }
    }

    impl Link for Stalled {
        async fn send(&mut self, _: Out) -> Result<(), String> {
            if !std::mem::replace(&mut self.hello, true) {
                return Ok(());
            }
            let _ = self.stuck.send(());
            std::future::pending().await
        }
        async fn recv(&mut self) -> Option<In> {
            self.inp.recv().await
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_send_stuck_on_a_stalled_socket_ends() {
        for stop in [false, true] {
            let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
            let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
                .unwrap()
                .for_relay(&relay);
            let cfg = PublisherConfig {
                relay,
                room: "alpha".into(),
                door: Door::Password(crate::Secret::new("pw")),
                member_name: None,
                mode: Mode::Publish,
                room_id: None,
            };
            let (stuck_tx, mut stuck) = mpsc::unbounded_channel();
            let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (inp_tx, inp) = mpsc::unbounded_channel();
            let welcome = json!({"op":"welcome","room":"alpha","name":"Zed",
                "limits":{"msg":65536,"rate":60,"kinds":16}});
            inp_tx.send(In::Text(welcome.to_string())).unwrap();
            let mut link = Some(Stalled {
                hello: false,
                inp,
                stuck: stuck_tx,
                gone: gone.clone(),
            });
            let p = Publisher::spawn_with(
                &tokio::runtime::Handle::current(),
                cfg,
                token,
                Selection::none().with(Group::Pilot),
                move |_| {
                    let l = link.take();
                    async move { l.ok_or_else(|| "one connection only".to_string()) }
                },
            );
            p.set_frame(stuffed_frame());
            stuck.recv().await.unwrap();
            assert!(!gone.load(Ordering::SeqCst));
            let mut status = p.watch_status();
            let t = Instant::now();
            if stop {
                // Stopped by the user: the message half way out goes nowhere any more.
                drop(p);
                tokio::time::sleep(Duration::from_millis(1)).await;
                assert!(gone.load(Ordering::SeqCst));
            } else {
                let lost = status.wait_for(|s| matches!(s, Status::Unreachable { .. }));
                timeout(Duration::from_secs(60), lost)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(t.elapsed(), SEND_TIMEOUT);
                assert!(gone.load(Ordering::SeqCst));
                assert_eq!(p.close_code(), None);
            }
            drop(inp_tx);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn limits_too_small_are_refused_not_shown_as_connected() {
        for limits in [
            json!({"msg":0,"rate":60,"kinds":16}),
            json!({"msg":65536,"rate":0,"kinds":16}),
            json!({"msg":65536,"rate":60,"kinds":0}),
            json!({"msg":100,"rate":1,"kinds":16}),
        ] {
            let mut r = session_rig();
            r.inp
                .send(In::Text(
                    json!({"op":"welcome","room":"alpha","name":"Zed","limits":limits}).to_string(),
                ))
                .unwrap();
            let o = (&mut r.task).await.unwrap();
            assert_eq!(
                o,
                Outcome::Unusable("the relay's limits are too small to publish".into()),
                "{limits}"
            );
            assert!(
                !matches!(*r.status.borrow(), Status::Connected { .. }),
                "{limits}"
            );
            let mut sent = Vec::new();
            while let Ok((_, o)) = r.out.try_recv() {
                sent.push(o);
            }
            // The hello, then our close; no state.
            assert_eq!(sent.len(), 2, "{sent:?}");
            assert_eq!(sent[1], Out::Close(close::NORMAL));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn huge_limits_are_capped() {
        let mut r = session_rig();
        r.inp
            .send(In::Text(
                json!({"op":"welcome","room":"alpha","name":"Zed",
                       "limits":{"msg":u64::MAX,"rate":u32::MAX,"kinds":u64::MAX}})
                .to_string(),
            ))
            .unwrap();
        // 70 signals changes at once: no more than 60 messages go out in the first second.
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(matches!(*r.status.borrow(), Status::Connected { .. }));
        r.tx.send_modify(|i| i.selection = Selection::none().with(Group::Location));
        for n in 0..70 {
            r.tx.send_modify(|i| {
                i.signals = Some(Arc::new(json!({"zone": {"text": format!("Z{n}")}})));
                i.signals_gen += 1;
            });
            tokio::task::yield_now().await;
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut texts = 0;
        while let Ok((_, o)) = r.out.try_recv() {
            texts += usize::from(matches!(o, Out::Text(_)));
        }
        // hello + at most 60 states in the first second.
        assert!(texts <= 61, "{texts}");
        drop(r.tx);
        assert_eq!(r.task.await.unwrap(), Outcome::Stopped);
    }

    #[tokio::test(start_paused = true)]
    async fn every_state_message_stays_within_the_rate() {
        let mut r = rig(
            Selection::none().with(Group::Pilot).with(Group::Location),
            Limits {
                rate: 2,
                ..Limits::default()
            },
        );
        r.frame(60.0);
        // 20 signals changes, 50 ms apart.
        for n in 0..20 {
            r.tx.send_modify(|i| {
                i.signals = Some(Arc::new(
                    json!({"zone": {"text": format!("Zone{n}")}, "armistice": true}),
                ));
                i.signals_gen += 1;
            });
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
        let sent = r.drain();
        let states: Vec<u128> = sent
            .iter()
            .filter(|x| x.1 != "ping" && !x.1.starts_with("close"))
            .map(|x| x.0)
            .collect();
        for (k, t) in states.iter().enumerate() {
            let in_window = states[k..].iter().take_while(|u| **u < t + 1000).count();
            assert!(in_window <= 2, "{in_window} at {t} ms: {sent:?}");
        }
        // Latest wins: the last change reached the relay, and frames still go out.
        let last_signals = sent.iter().rev().find(|x| x.1 == "signals").unwrap();
        assert_eq!(last_signals.2["zone"]["text"], "Zone19");
        assert!(frames(&sent).len() >= 2, "{sent:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn oversize_kinds_are_not_recorded_as_sent() {
        let small = json!({"armistice": true});
        let big = json!({"zone": {"text": "A-rather-long-zone-name-that-does-not-fit"}, "armistice": true});
        let msg = protocol::state_json(Kind::Signals, &small).len();
        let mut r = rig(
            Selection::none().with(Group::Location),
            Limits {
                msg,
                ..Limits::default()
            },
        );
        let set = |r: &Rig, v: &Value| {
            let v = v.clone();
            r.tx.send_modify(|i| {
                i.signals = Some(Arc::new(v));
                i.signals_gen += 1;
            });
        };
        // Too big from the start: nothing goes out, and switching the group off has nothing
        // to clear (the relay never got a value).
        set(&r, &big);
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(r.drain().is_empty());
        r.tx.send_modify(|i| i.selection = Selection::none().with(Group::Pilot));
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(r.drain().is_empty());

        // A value that fits goes out; when it grows past the limit the relay's copy is
        // cleared rather than left outdated.
        r.tx.send_modify(|i| i.selection = Selection::none().with(Group::Location));
        set(&r, &small);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let a = r.drain();
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!(a[0].2, small);
        set(&r, &big);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let b = r.drain();
        assert_eq!(b.len(), 1, "{b:?}");
        assert_eq!(b[0].2, json!({}));
        // Off now: the relay already holds nothing.
        r.tx.send_modify(|i| i.selection = Selection::none().with(Group::Pilot));
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(r.drain().is_empty());
    }

    /// A relay on channels: every connection is welcomed with `caps`, then the test speaks.
    struct FakeRelay {
        p: Publisher,
        conns: mpsc::UnboundedReceiver<Conn>,
        /// Off: nothing answers a new connection.
        up: Arc<AtomicBool>,
    }

    struct Conn {
        out: mpsc::UnboundedReceiver<(Instant, Out)>,
        inp: mpsc::UnboundedSender<In>,
    }

    impl Conn {
        fn say(&self, m: &Value) {
            self.inp.send(In::Text(m.to_string())).unwrap();
        }

        /// The texts sent so far.
        fn texts(&mut self) -> Vec<Value> {
            let mut v = Vec::new();
            while let Ok((_, o)) = self.out.try_recv() {
                if let Out::Text(t) = o {
                    v.push(serde_json::from_str(&t).unwrap());
                }
            }
            v
        }
    }

    fn fake_relay(mode: Mode, kinds: usize, caps: &[&str]) -> FakeRelay {
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: Some("Zed".into()),
            mode,
            room_id: None,
        };
        let welcome = json!({"op":"welcome","room":"alpha","name":"Zed","caps":caps,
            "limits":{"msg":65536,"rate":60,"kinds":kinds}});
        let (tx, conns) = mpsc::unbounded_channel();
        let up = Arc::new(AtomicBool::new(true));
        let answers = up.clone();
        let p = Publisher::spawn_with(
            &tokio::runtime::Handle::current(),
            cfg,
            token,
            if mode.sends() {
                Selection::none().with(Group::Pilot)
            } else {
                Selection::none()
            },
            move |_| {
                let (out_tx, out) = mpsc::unbounded_channel();
                let (inp_tx, inp) = mpsc::unbounded_channel();
                let answers = answers.load(Ordering::SeqCst);
                if answers {
                    inp_tx.send(In::Text(welcome.to_string())).unwrap();
                    let _ = tx.send(Conn { out, inp: inp_tx });
                }
                async move {
                    if answers {
                        Ok(ChanLink { out: out_tx, inp })
                    } else {
                        Err("no network".to_string())
                    }
                }
            },
        );
        FakeRelay { p, conns, up }
    }

    fn snap(members: Value) -> Value {
        json!({"op":"snap","now":1_000_000,"room":{"owner":"9"},"members":members})
    }

    fn down(ts: u64) -> Value {
        json!({"op":"state","member":"Mara","by":"9","kind":"frame","ts":ts,"data":
            {"shared":["pilot"],"actor":{"vitals":{"health":{"current":0,"max":100}},
                "life":{"state":"down","age_s":0}}}})
    }

    fn up() -> Value {
        json!({"Mara":{"frame":{"ts":1_000_000,"data":
            {"shared":["pilot"],"actor":{"vitals":{"health":{"current":50,"max":100}}}}}}})
    }

    async fn soon() {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    fn call() -> HelpCall {
        HelpCall::from_log(
            Some(&json!({"zone":{"text":"Area18","pos":"CANARY"},"nearby":["CANARY"]})),
            Some(&json!({"system":"Stanton","shard":"CANARY"})),
        )
    }

    #[tokio::test(start_paused = true)]
    async fn a_view_never_sends_state() {
        let mut r = fake_relay(Mode::View, 16, &["recv"]);
        let mut c = r.conns.recv().await.unwrap();
        r.p.set_frame(stuffed_frame());
        r.p.set_signals(json!({"zone":{"text":"Area18"}}));
        r.p.set_session(json!({"system":"Stanton"}));
        r.p.set_selection(Selection::none().with(Group::Pilot).with(Group::Location));
        r.p.set_help(Some(call()));
        soon().await;
        assert!(!r.p.help_ready());
        c.say(&snap(up()));
        soon().await;
        r.p.set_selection(Selection::none());
        tokio::time::sleep(Duration::from_secs(100)).await;
        assert_eq!(r.p.team().count, 1);
        assert_eq!(r.p.team().me, None);
        assert_eq!(
            r.p.status(),
            Status::Connected {
                room: "alpha".into(),
                member: None,
                members: None
            }
        );
        drop(r.p);
        soon().await;
        let mut all = Vec::new();
        while let Ok((_, o)) = c.out.try_recv() {
            all.push(match o {
                Out::Text(t) => {
                    let m: Value = serde_json::from_str(&t).unwrap();
                    format!(
                        "{} {}",
                        m["op"].as_str().unwrap(),
                        m["role"].as_str().unwrap()
                    )
                }
                Out::Ping => "ping".into(),
                Out::Close(c) => format!("close {c}"),
            });
        }
        assert_eq!(all, ["hello view", "ping", "ping", "close 1000"]);
        assert!(r.conns.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_view_needs_no_limits() {
        let mut r = fake_relay(Mode::View, 0, &[]);
        let c = r.conns.recv().await.unwrap();
        c.say(&snap(up()));
        soon().await;
        assert_eq!(r.p.team().link, crate::TeamLink::Live);
    }

    #[tokio::test(start_paused = true)]
    async fn a_publisher_without_recv_parses_nothing() {
        let mut r = fake_relay(Mode::Publish, 16, &["recv"]);
        let c = r.conns.recv().await.unwrap();
        let told = r.p.watch_team();
        c.say(&snap(up()));
        c.say(&down(1_000_100));
        soon().await;
        assert_eq!(r.p.team(), Team::default());
        assert_eq!(r.p.team_pulses(), Pulses::default());
        assert!(!told.has_changed().unwrap());
        assert!(matches!(r.p.status(), Status::Connected { .. }));
    }

    #[tokio::test(start_paused = true)]
    async fn the_team_across_a_lost_connection_and_a_stop() {
        for mode in [Mode::PublishReceive, Mode::View] {
            let mut r = fake_relay(mode, 16, &["recv"]);
            let c = r.conns.recv().await.unwrap();
            let mut told = r.p.watch_team();
            c.say(&snap(up()));
            soon().await;
            assert!(told.has_changed().unwrap());
            assert_eq!(r.p.team().members[0].health, Some(0.5));
            c.say(&down(1_000_100));
            soon().await;
            assert_eq!(r.p.team_pulses().downs, 1);
            // Lost: the picture stays; the next snap replaces it and is no pulse.
            drop(c);
            soon().await;
            assert_eq!(r.p.team().link, crate::TeamLink::Lost);
            assert_eq!(r.p.team().count, 1);
            let c = r.conns.recv().await.unwrap();
            c.say(&down(1_000_200));
            c.say(&snap(json!({"Bo":{}})));
            soon().await;
            assert_eq!(r.p.team().members[0].name, "Bo");
            assert_eq!(r.p.team_pulses().downs, 1);
            // Time alone is told too: a silent member goes stale.
            told.borrow_and_update();
            tokio::time::sleep(Duration::from_secs(17)).await;
            assert!(told.has_changed().unwrap());
            assert_eq!(r.p.team().members[0].row, crate::team::Row::Stale);
            told.borrow_and_update();
            // Stopped: empty before the drop returns, whatever the task still holds.
            let shared = r.p.shared.clone();
            drop(r.p);
            assert_eq!(shared.team.book().team(Instant::now()), Team::default());
            assert!(*told.borrow_and_update() > 0);
            let _ = c.inp.send(In::Text(snap(up()).to_string()));
            soon().await;
            assert_eq!(shared.team.book().team(Instant::now()), Team::default());
        }
    }

    /// No connection at all (the relay is away, or the sign-in ended and nothing is tried): what
    /// only time changes is still told, once each.
    #[tokio::test(start_paused = true)]
    async fn without_a_connection_rows_still_go_stale_and_are_told() {
        for mode in [Mode::PublishReceive, Mode::View] {
            for signed_out in [false, true] {
                let mut r = fake_relay(mode, 16, &["recv"]);
                let c = r.conns.recv().await.unwrap();
                let mut told = r.p.watch_team();
                c.say(&snap(json!({"Mara": up()["Mara"], "Bo": {}})));
                soon().await;
                c.say(&json!({"op":"bye","member":"Bo"}));
                soon().await;
                r.up.store(false, Ordering::SeqCst);
                if signed_out {
                    let _ = c.inp.send(In::Closed {
                        code: Some(close::AUTH),
                        reason: "expired".into(),
                    });
                }
                drop(c);
                soon().await;
                assert_eq!(r.p.status() == Status::NeedsSignIn, signed_out);
                let rows = |p: &Publisher| {
                    let t = p.team();
                    assert_eq!(t.link, crate::TeamLink::Lost);
                    t.members.iter().map(|m| m.row).collect::<Vec<_>>()
                };
                use crate::team::Row;
                assert_eq!(rows(&r.p), [Row::Foot, Row::Left]);
                let before = *told.borrow_and_update();
                tokio::time::sleep(Duration::from_secs(17)).await;
                assert_eq!(rows(&r.p), [Row::Stale, Row::Left]);
                assert_eq!(*told.borrow_and_update(), before + 1);
                // Who left is not listed for ever.
                tokio::time::sleep(Duration::from_secs(45)).await;
                assert_eq!(rows(&r.p), [Row::Stale]);
                assert_eq!(*told.borrow_and_update(), before + 2);
                // Nothing more to tell.
                tokio::time::sleep(Duration::from_secs(300)).await;
                assert_eq!(*told.borrow_and_update(), before + 2);
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn removed_from_the_room_the_team_is_gone() {
        let mut r = fake_relay(Mode::PublishReceive, 16, &["recv"]);
        let c = r.conns.recv().await.unwrap();
        c.say(&snap(up()));
        soon().await;
        assert_eq!(r.p.team().count, 1);
        c.inp
            .send(In::Closed {
                code: Some(close::POLICY),
                reason: "removed".into(),
            })
            .unwrap();
        soon().await;
        assert_eq!(r.p.team(), Team::default());
    }

    #[tokio::test(start_paused = true)]
    async fn a_relay_without_recv_still_gets_the_telemetry() {
        let mut r = fake_relay(Mode::PublishReceive, 16, &["state"]);
        let mut c = r.conns.recv().await.unwrap();
        r.p.set_frame(stuffed_frame());
        c.say(&snap(up()));
        soon().await;
        assert_eq!(r.p.team().link, crate::TeamLink::Unsupported);
        assert_eq!(r.p.team().count, 0);
        let sent = c.texts();
        assert_eq!(sent[0]["recv"], true);
        assert_eq!(sent[1]["kind"], "frame");
    }

    #[tokio::test(start_paused = true)]
    async fn team_changes_are_told_at_most_four_times_a_second() {
        let mut r = fake_relay(Mode::View, 16, &["recv"]);
        let c = r.conns.recv().await.unwrap();
        c.say(&snap(up()));
        soon().await;
        let before = *r.p.watch_team().borrow();
        for n in 0..200u64 {
            c.say(&json!({"op":"state","member":"Mara","kind":"frame","ts":1_000_300 + n * 5,"data":
                {"shared":["pilot"],"actor":{"vitals":{"health":{"current":n % 90 + 1,"max":100}}}}}));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let told = *r.p.watch_team().borrow() - before;
        assert!((3..=5).contains(&told), "{told}");
        // The same again is no change.
        soon().await;
        let before = *r.p.watch_team().borrow();
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(*r.p.watch_team().borrow(), before);
    }

    #[tokio::test(start_paused = true)]
    async fn a_call_for_help_goes_out_once_and_ends() {
        let mut r = fake_relay(Mode::Publish, 16, &[]);
        let mut c = r.conns.recv().await.unwrap();
        soon().await;
        assert!(r.p.help_ready());
        c.texts();
        r.p.set_help(Some(call()));
        soon().await;
        // Whatever groups are on (here only pilot), and nothing but these fields.
        assert_eq!(
            c.texts(),
            [json!({"op":"state","kind":"help","data":
                {"v":1,"ttl_s":120,"place":"Area18","system":"Stanton"}})]
        );
        // Lost and connected again: the same call with the time it has left.
        tokio::time::sleep(Duration::from_secs(40)).await;
        assert!(c.texts().is_empty());
        drop(c);
        let mut c = r.conns.recv().await.unwrap();
        soon().await;
        let sent = c.texts();
        assert_eq!(sent[1]["kind"], "help");
        let left = sent[1]["data"]["ttl_s"].as_u64().unwrap();
        assert!((70..=80).contains(&left), "{left}");
        // The time is up: taken back, once.
        tokio::time::sleep(Duration::from_secs(90)).await;
        assert_eq!(c.texts(), [json!({"op":"state","kind":"help","data":{}})]);
        // Cancelled by the user.
        r.p.set_help(Some(call()));
        soon().await;
        r.p.set_help(None);
        soon().await;
        let sent = c.texts();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1]["data"], json!({}));
    }

    #[tokio::test(start_paused = true)]
    async fn no_call_for_help_where_the_relay_has_no_room_for_it() {
        let mut r = fake_relay(Mode::Publish, 3, &[]);
        let mut c = r.conns.recv().await.unwrap();
        r.p.set_frame(stuffed_frame());
        r.p.set_help(Some(call()));
        soon().await;
        assert!(!r.p.help_ready());
        let sent = c.texts();
        assert!(sent.iter().any(|m| m["kind"] == "frame"));
        assert!(sent.iter().all(|m| m["kind"] != "help"));
    }
}
