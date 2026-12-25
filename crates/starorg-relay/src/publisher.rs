//! The publisher task: one WebSocket to the relay, send only.
//!
//! - connects only while some data group sends something, `wss://` only (plain `ws://` for
//!   loopback, already enforced by [`RelayAddress`]);
//! - `hello` with token, room, password or invite and member name; no `recv`, no `create`;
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
use crate::filter::{frame_data, session_data, signals_data};
use crate::groups::Selection;
use crate::protocol::{self, Door, Kind, Limits, ServerMsg, close};
use crate::secret::ClientToken;
use crate::{display_label, is_hidden_format};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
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
/// Largest message accepted from the relay (it sends 64 KB at most).
const MAX_INBOUND: usize = 1 << 20;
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

/// Where and how to publish. The token is passed separately and can be replaced.
#[derive(Debug, Clone)]
pub struct PublisherConfig {
    pub relay: RelayAddress,
    /// Room name (the relay's label rule; see [`crate::normalize_label`]).
    pub room: String,
    pub door: Door,
    /// Member name; `None` = the name in the token.
    pub member_name: Option<String>,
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
    code: Arc<AtomicU16>,
    task: Option<tokio::task::JoinHandle<()>>,
    gate: Arc<HelloGate>,
}

impl Drop for Publisher {
    fn drop(&mut self) {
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
        Self::spawn_with(rt, config, token, selection, |relay| async move {
            connect(&relay).await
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
        let task = rt.spawn(run(
            config,
            rx,
            (status_tx, code.clone()),
            sent.clone(),
            gate.clone(),
            open,
        ));
        Self {
            tx,
            status,
            sent,
            code,
            task: Some(task),
            gate,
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

async fn connect(addr: &RelayAddress) -> Result<WsLink, String> {
    if !addr.is_secure() && !addr.is_loopback() {
        return Err("an unencrypted relay address is only allowed for this computer".into());
    }
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_INBOUND))
        .max_frame_size(Some(MAX_INBOUND));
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
    gate: Arc<HelloGate>,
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
                    i.selection.sends_anything() && blocked.is_none(),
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
                    &gate,
                )
                .await
            }
            Some(Err(reason)) => Outcome::Lost {
                reason,
                welcomed: false,
            },
        };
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
fn interrupt(rx: &mut watch::Receiver<Inputs>, token_gen: u64) -> Option<Outcome> {
    let i = rx.borrow_and_update();
    if i.stop {
        Some(Outcome::Stopped)
    } else if i.token_gen != token_gen {
        Some(Outcome::Reconnect)
    } else if !i.selection.sends_anything() {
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
    gate: &HelloGate,
) -> Outcome {
    // Stopped, a new token or nothing to send any more while connecting: no hello (it carries
    // the token, the room and its password or invite, and the member name).
    if is_stopped(rx) {
        return Outcome::Stopped;
    }
    if let Some(o) = interrupt(rx, token_gen) {
        return o;
    }
    let hello = protocol::hello_json(token, &cfg.room, &cfg.door, cfg.member_name.as_deref());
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
                let o = if r.is_err() { Some(Outcome::Stopped) } else { interrupt(rx, token_gen) };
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
    let Some(limits) = welcome.limits.usable() else {
        say_goodbye(link).await;
        return Outcome::Unusable("the relay's limits are too small to publish".into());
    };
    // The room shown is the one the user chose, not the relay's claim; the relay's text is
    // shown only as a clean label.
    status.send_replace(Status::Connected {
        room: cfg.room.clone(),
        member: display_label(&welcome.name),
        members: None,
    });
    *held_since = Some(Instant::now());
    pump(link, rx, &limits, sent, token_gen).await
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

pub(crate) async fn pump<L: Link>(
    link: &mut L,
    rx: &mut watch::Receiver<Inputs>,
    limits: &Limits,
    sent: &AtomicU64,
    token_gen: u64,
) -> Outcome {
    // Inputs may have changed while connecting.
    if let Some(o) = interrupt(rx, token_gen) {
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
        last_tx: Instant::now(),
    };
    let mut budget = Budget::new(limits.rate);
    if let Err(o) = sync_kinds(link, rx, &mut st, limits, &mut budget).await {
        return o;
    }
    loop {
        let now = Instant::now();
        let ready = budget.ready_at(now);
        let have_frame = rx.borrow().frame.is_some();
        let frame_due = have_frame.then(|| {
            match st.frame_at {
                None => now,
                Some(t) if st.frame_dirty => t + FRAME_MIN_GAP,
                Some(t) => t + HEARTBEAT,
            }
            .max(ready)
        });
        let kinds_due = st.kinds_pending.then_some(ready);
        let keepalive_due = st.last_tx + KEEPALIVE;
        let deadline = [frame_due, kinds_due]
            .into_iter()
            .flatten()
            .fold(keepalive_due, Instant::min);

        tokio::select! {
            biased;
            r = rx.changed() => {
                let o = if r.is_err() { Some(Outcome::Stopped) } else { interrupt(rx, token_gen) };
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
                if let Err(o) = sync_kinds(link, rx, &mut st, limits, &mut budget).await {
                    return o;
                }
            }
            _ = sleep_until(deadline) => {
                let now = Instant::now();
                if kinds_due.is_some_and(|t| t <= now) {
                    if let Err(o) = sync_kinds(link, rx, &mut st, limits, &mut budget).await {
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
                // `error` ops (bad_kind, limit_kinds...) and anything else: keep going.
                Some(In::Text(_)) => {}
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
            pump(&mut link, &mut rx, &limits, &s2, 0).await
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

    fn session_rig() -> SessionRig {
        session_rig_gated(Arc::default())
    }

    /// [`session_rig`] with the hello's commit point `gate`.
    fn session_rig_gated(gate: Arc<HelloGate>) -> SessionRig {
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: Some("Zed".into()),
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
                &gate,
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
        let mut r = session_rig();
        drop(r.tx);
        assert_eq!((&mut r.task).await.unwrap(), Outcome::Stopped);
        assert!(r.out.try_recv().is_err(), "something was sent");

        let mut r = session_rig();
        r.tx.send_modify(|i| i.selection = Selection::none());
        assert_eq!((&mut r.task).await.unwrap(), Outcome::Idle);
        assert!(r.out.try_recv().is_err(), "something was sent");
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_whose_publisher_was_dropped_before_the_commit_point_sends_no_hello() {
        // The inputs still say go (the handle's drop shuts the gate before its sender goes):
        // only the gate stands between the open socket and the hello.
        for gate in [
            {
                let g = HelloGate::default();
                g.shut();
                g
            },
            {
                let g = HelloGate::default();
                g.close(Duration::ZERO);
                g
            },
        ] {
            let mut r = session_rig_gated(Arc::new(gate));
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
            Arc::default(),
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
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: None,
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_hello_stuck_past_the_drop_wait_is_cut_off_not_sent_after_the_stop() {
        let relay = RelayAddress::parse_setting("wss://relay.example.org").unwrap();
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000))
            .unwrap()
            .for_relay(&relay);
        let cfg = PublisherConfig {
            relay,
            room: "alpha".into(),
            door: Door::Password(crate::Secret::new("pw")),
            member_name: None,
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
}
