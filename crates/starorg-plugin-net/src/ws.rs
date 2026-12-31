//! The plugin's one WebSocket, owned by the host (spec section 9, "WebSocket", "Final closes
//! and their lock", "The room id"; section 7's caps; socket code copied from
//! `starorg-relay/src/publisher.rs` and reshaped).
//!
//! - [`WsService::open`] connects to `<address>/ws` (the fixed path) after the address check
//!   ([`crate::check_target`]) on a TCP stream this crate opened to a checked address, with the
//!   typed host name for TLS; refused in mode [`WsMode::Idle`], while a connection is open, and
//!   while the final-close lock holds; held back by the reconnect floor (1 s after the last
//!   connection ended, doubling to 30 s; back to 1 s after a connection that lasted 60 s or a
//!   user's action). The floor is the service's, not the caller's.
//! - [`WsService::send`]: text only, at most 64 KiB and 60 a second; in [`WsMode::View`] one
//!   message of at most 8 KiB a connection. A ping goes out after 45 s with nothing sent; a
//!   send the socket does not take in 10 s is a lost connection; the connect (lookup, TCP, TLS
//!   and upgrade) has 15 s.
//! - [`WsService::stop`] drops the socket at once; nothing queued or sent afterwards goes out.
//! - Inbound: text only (binary is dropped), 1 MiB a message while sending only, 4 MiB while
//!   receiving. From the **first** text message of a connection the host reads the one field
//!   `room_id` of a `welcome` ([`WsEvent::RoomId`]); nothing else of any message is parsed here.
//! - Close codes 1008, 4401, 4402, 4403, 4409 and 4410 set the lock in [`FinalCloseLocks`]: host state keyed
//!   by address and room, shared by every connection and instance. Lifted only by
//!   [`WsService::user_action`] and, for 4401 alone, by [`WsService::token_accepted`]; neither a
//!   new instance, a mode change nor a renewal lifts it, and a renewal never resets the floor.

use crate::target::{CheckError, Policy, Resolve, check_target};
use crate::{Window, lock};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use starorg_share::rooms::{NEW_GRANT, OTHER_ROOM, ROOM_ENDED, RoomId, WelcomeRoom, final_reason};
use starorg_share::{RelayAddress, clean_reason};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Bytes, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

/// The largest outgoing message, in bytes.
pub const MAX_WS_SEND: usize = 64 * 1024;
/// Outgoing messages a second at most.
pub const SENDS_PER_SECOND: usize = 60;
/// The one message a [`WsMode::View`] connection may send (the hello), at most this many bytes.
pub const MAX_VIEW_HELLO: usize = 8 * 1024;
/// The largest incoming message while sending only.
pub const MAX_INBOUND: usize = 1 << 20;
/// The largest incoming message while receiving.
pub const MAX_INBOUND_ROOM: usize = 4 << 20;
/// Lookup, TCP, TLS and the upgrade together.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// A send the socket does not take within this is a lost connection.
pub const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// A ping when nothing else went out for this long.
pub const KEEPALIVE: Duration = Duration::from_secs(45);
/// The reconnect floor: the first wait ...
pub const BACKOFF_MIN: Duration = Duration::from_secs(1);
/// ... doubling up to this.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// A connection that held this long starts the floor over.
pub const STEADY: Duration = Duration::from_secs(60);
/// The close codes that set the lock: 1008 (policy), 4401 (sign-in), 4403 (not allowed), 4409
/// (another room has this name), 4410 (the managed room ended), 4402 (needs a new grant).
pub const FINAL_CLOSES: [u16; 6] = [1008, 4401, 4403, OTHER_ROOM, ROOM_ENDED, NEW_GRANT];
/// Sign-in expired: the one final close a newly issued token lifts.
pub const AUTH_CLOSE: u16 = 4401;
/// Queued outgoing messages at most (one second's worth).
const OUT_QUEUE: usize = SENDS_PER_SECOND;
/// Events waiting for the host at most; the socket is not read while they wait.
const EVENT_QUEUE: usize = 64;

/// The mode of the instance (section 4), which the host gives and never changes for a running
/// instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsMode {
    Publish,
    PublishReceive,
    View,
    /// No socket at all.
    Idle,
}

impl WsMode {
    fn max_inbound(self) -> usize {
        match self {
            Self::Publish | Self::Idle => MAX_INBOUND,
            Self::PublishReceive | Self::View => MAX_INBOUND_ROOM,
        }
    }
}

/// What the host saved and knows at the moment of `ws_open`.
#[derive(Clone)]
pub struct WsOpen {
    /// The saved address; the URL is always `<address>/ws`.
    pub relay: RelayAddress,
    /// The saved room: with the address, the key of the final-close lock.
    pub room: String,
    pub mode: WsMode,
    pub policy: Policy,
}

impl fmt::Debug for WsOpen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WsOpen {{ mode: {:?}, .. }}", self.mode)
    }
}

/// From the connection to the host, in order.
#[derive(Clone, PartialEq, Eq)]
pub enum WsEvent {
    /// The upgrade is done: `ws_open`.
    Open,
    /// A text message: `ws_text`.
    Text(String),
    /// The id a `welcome` gave, read by the host from the first text message. Comes before
    /// that message's [`WsEvent::Text`]. Never sent for a welcome without a well-formed id.
    RoomId(RoomId),
    /// The connection ended: `ws_closed`. `reason` is the host's cleaned text (the fixed text
    /// for 4409); `locked`: the code set the final-close lock.
    Closed {
        code: Option<u16>,
        reason: String,
        locked: bool,
    },
    /// No connection was made.
    Failed(WsFailure),
}

impl fmt::Debug for WsEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open => f.write_str("Open"),
            Self::Text(t) => write!(f, "Text({} bytes)", t.len()),
            Self::RoomId(_) => f.write_str("RoomId(..)"),
            Self::Closed { code, locked, .. } => {
                write!(f, "Closed {{ code: {code:?}, locked: {locked} }}")
            }
            Self::Failed(e) => write!(f, "Failed({e:?})"),
        }
    }
}

/// Why no connection was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WsFailure {
    /// The lock was set while the open waited for the floor.
    #[error("refused after a final close ({0})")]
    Locked(u16),
    #[error(transparent)]
    Address(CheckError),
    #[error("the relay did not answer in time")]
    Timeout,
    #[error("the secure connection failed")]
    Tls,
    /// The upgrade was answered with this status (429: refused for a while).
    #[error("the relay answered HTTP {0}")]
    Http(u16),
    #[error("the connection failed")]
    Network,
}

/// Why `ws_open` was refused at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OpenRefused {
    #[error("no socket in mode idle")]
    Idle,
    #[error("a connection is already open")]
    AlreadyOpen,
    #[error("refused after a final close ({0})")]
    Locked(u16),
    #[error("no async runtime")]
    NoRuntime,
}

/// Why `ws_send` was dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SendRefused {
    /// No connection, not upgraded yet, or stopped.
    #[error("no open connection")]
    NotOpen,
    #[error("the message is too big")]
    TooBig,
    #[error("more than 60 messages a second")]
    RateLimited,
    /// A view connection sent its one message already.
    #[error("a view connection carries one message")]
    ViewSpent,
}

/// The final-close lock: host state keyed by (address, room), outside any connection and any
/// instance. `Debug` shows only how many locks hold.
#[derive(Default)]
pub struct FinalCloseLocks {
    held: Mutex<HashMap<(String, String), u16>>,
}

impl fmt::Debug for FinalCloseLocks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FinalCloseLocks {{ held: {} }}", lock(&self.held).len())
    }
}

impl FinalCloseLocks {
    pub fn new() -> Self {
        Self::default()
    }

    /// The code of the lock on (`origin`, `room`), if one holds.
    pub fn held(&self, origin: &str, room: &str) -> Option<u16> {
        lock(&self.held)
            .get(&(origin.to_string(), room.to_string()))
            .copied()
    }

    /// Only a close the host read sets it.
    pub(crate) fn set(&self, origin: &str, room: &str, code: u16) -> bool {
        if !FINAL_CLOSES.contains(&code) {
            return false;
        }
        lock(&self.held).insert((origin.to_string(), room.to_string()), code);
        true
    }

    /// A user's own action lifts the lock whatever its code: Try again, a save that changes
    /// address, room, name or room password, a new browser sign-in or a pasted token, Start
    /// sharing or See my team switched on by a click, the answer to the reconnect question,
    /// "Join the new room". Nothing else may call this.
    pub fn lift_by_user(&self, origin: &str, room: &str) -> bool {
        lock(&self.held)
            .remove(&(origin.to_string(), room.to_string()))
            .is_some()
    }

    /// An accepted `secret_set` of a newly issued token lifts a 4401 lock and nothing else.
    pub fn lift_by_new_token(&self, origin: &str, room: &str) -> bool {
        let mut g = lock(&self.held);
        let key = (origin.to_string(), room.to_string());
        if g.get(&key) == Some(&AUTH_CLOSE) {
            g.remove(&key);
            return true;
        }
        false
    }
}

/// The reconnect floor.
#[derive(Debug, Default)]
pub(crate) struct Floor {
    /// Short connections in a row since the last reset.
    streak: u32,
    last_end: Option<Instant>,
    ready_at: Option<Instant>,
}

impl Floor {
    fn wait(streak: u32) -> Duration {
        BACKOFF_MIN
            .saturating_mul(1u32 << streak.min(5))
            .min(BACKOFF_MAX)
    }

    /// A connection attempt ended at `now` after holding `lasted` (zero when it never opened).
    pub(crate) fn ended(&mut self, now: Instant, lasted: Duration) {
        if lasted >= STEADY {
            self.streak = 0;
        }
        self.ready_at = Some(now + Self::wait(self.streak));
        self.last_end = Some(now);
        self.streak = self.streak.saturating_add(1).min(5);
    }

    /// A user's own action: back to 1 s after the last end.
    pub(crate) fn user_action(&mut self) {
        self.streak = 0;
        if let Some(end) = self.last_end {
            self.ready_at = Some(end + BACKOFF_MIN);
        }
    }

    pub(crate) fn ready_at(&self) -> Option<Instant> {
        self.ready_at
    }
}

struct Conn {
    conn_id: u64,
    mode: WsMode,
    /// Upgraded, and when.
    opened_at: Option<Instant>,
    /// The connect began (the floor counts only attempts).
    attempted: bool,
    view_sent: bool,
    rate: Window,
    out: mpsc::Sender<String>,
    task: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Inner {
    floor: Floor,
    conn: Option<Conn>,
    conn_id: u64,
}

/// The WebSocket of one plugin slot. Lives across instances: the floor stays with it, and the
/// lock lives in the shared [`FinalCloseLocks`].
pub struct WsService {
    resolver: Arc<dyn Resolve>,
    locks: Arc<FinalCloseLocks>,
    inner: Arc<Mutex<Inner>>,
}

impl fmt::Debug for WsService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WsService { .. }")
    }
}

impl Drop for WsService {
    fn drop(&mut self) {
        self.stop();
    }
}

impl WsService {
    pub fn new(resolver: Arc<dyn Resolve>, locks: Arc<FinalCloseLocks>) -> Self {
        Self {
            resolver,
            locks,
            inner: Arc::new(Mutex::new(Inner::default())),
        }
    }

    /// `ws_open`. Must be called on a Tokio runtime. The connection's events come on the
    /// receiver; it ends after [`WsEvent::Closed`] or [`WsEvent::Failed`], or at a stop.
    pub fn open(&self, req: WsOpen) -> Result<mpsc::Receiver<WsEvent>, OpenRefused> {
        if req.mode == WsMode::Idle {
            return Err(OpenRefused::Idle);
        }
        if let Some(code) = self.locks.held(req.relay.origin(), &req.room) {
            return Err(OpenRefused::Locked(code));
        }
        let rt = tokio::runtime::Handle::try_current().map_err(|_| OpenRefused::NoRuntime)?;
        let mut g = lock(&self.inner);
        if g.conn.is_some() {
            return Err(OpenRefused::AlreadyOpen);
        }
        g.conn_id += 1;
        let conn_id = g.conn_id;
        let (out_tx, out_rx) = mpsc::channel(OUT_QUEUE);
        let (ev_tx, ev_rx) = mpsc::channel(EVENT_QUEUE);
        g.conn = Some(Conn {
            conn_id,
            mode: req.mode,
            opened_at: None,
            attempted: false,
            view_sent: false,
            rate: Window::new(SENDS_PER_SECOND, Duration::from_secs(1)),
            out: out_tx,
            task: None,
        });
        let task = rt.spawn(run(
            conn_id,
            req,
            Arc::clone(&self.resolver),
            Arc::clone(&self.locks),
            Arc::clone(&self.inner),
            out_rx,
            ev_tx,
        ));
        if let Some(c) = g.conn.as_mut() {
            c.task = Some(task);
        }
        Ok(ev_rx)
    }

    /// `ws_send`: queued for the open connection, or refused.
    pub fn send(&self, text: String) -> Result<(), SendRefused> {
        let mut g = lock(&self.inner);
        let Some(c) = g.conn.as_mut().filter(|c| c.opened_at.is_some()) else {
            return Err(SendRefused::NotOpen);
        };
        if text.len() > MAX_WS_SEND {
            return Err(SendRefused::TooBig);
        }
        if c.mode == WsMode::View {
            if c.view_sent {
                return Err(SendRefused::ViewSpent);
            }
            if text.len() > MAX_VIEW_HELLO {
                return Err(SendRefused::TooBig);
            }
        }
        c.rate
            .take(Instant::now().into_std())
            .map_err(|_| SendRefused::RateLimited)?;
        c.out.try_send(text).map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => SendRefused::RateLimited,
            mpsc::error::TrySendError::Closed(_) => SendRefused::NotOpen,
        })?;
        if c.mode == WsMode::View {
            c.view_sent = true;
        }
        Ok(())
    }

    /// `stop` or `ws_close`: the socket is dropped at once (a connect under way is abandoned
    /// half way), queued messages are dropped, and every send afterwards is refused until the
    /// next `open`.
    pub fn stop(&self) {
        let mut g = lock(&self.inner);
        if let Some(mut c) = g.conn.take() {
            if let Some(t) = c.task.take() {
                t.abort();
            }
            if c.attempted {
                let now = Instant::now();
                let lasted = c.opened_at.map_or(Duration::ZERO, |t| now - t);
                g.floor.ended(now, lasted);
            }
        }
    }

    /// Whether a connection is open or being made.
    pub fn is_open(&self) -> bool {
        lock(&self.inner).conn.is_some()
    }

    /// When the next connect may start (`None`: at once).
    pub fn held_until(&self) -> Option<Instant> {
        lock(&self.inner)
            .floor
            .ready_at()
            .filter(|t| *t > Instant::now())
    }

    /// A user's own action for (`origin`, `room`) (see [`FinalCloseLocks::lift_by_user`]):
    /// lifts the lock and puts the floor back to 1 s.
    pub fn user_action(&self, origin: &str, room: &str) {
        self.locks.lift_by_user(origin, room);
        lock(&self.inner).floor.user_action();
    }

    /// A newly issued token was accepted (the renewal): lifts a 4401 lock only. The floor is
    /// left as it is.
    pub fn token_accepted(&self, origin: &str, room: &str) -> bool {
        self.locks.lift_by_new_token(origin, room)
    }

    pub fn locks(&self) -> &Arc<FinalCloseLocks> {
        &self.locks
    }
}

/// The only part of a message the host reads: the first text message's `op`, `caps` and
/// `room_id` (a `welcome` says it has room ids in `caps`, as [`WelcomeRoom`] reads it).
#[derive(Deserialize)]
struct WelcomeHead {
    op: String,
    #[serde(default)]
    caps: Vec<String>,
    #[serde(default)]
    room_id: String,
}

/// The room id of a `welcome`, typed: exactly 32 lowercase hex characters, and only from a
/// relay that names the cap.
pub fn welcome_room_id(text: &str) -> Option<RoomId> {
    let w: WelcomeHead = serde_json::from_str(text).ok()?;
    if w.op != "welcome" {
        return None;
    }
    WelcomeRoom::new(&w.caps, &w.room_id).id
}

/// The text the host shows for a close: the fixed text for 4402, 4409 and 4410, otherwise the relay's own,
/// cleaned and cut to 120 characters.
pub fn close_text(code: Option<u16>, reason: &str) -> String {
    if let Some(fixed) = code.and_then(final_reason) {
        return fixed.to_string();
    }
    let fallback = match code {
        Some(c) => format!("connection closed ({c})"),
        None => "connection closed".into(),
    };
    clean_reason(reason, &fallback)
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn failure(e: &tungstenite::Error) -> WsFailure {
    use tungstenite::Error as E;
    match e {
        E::Http(resp) => WsFailure::Http(resp.status().as_u16()),
        E::Tls(_) => WsFailure::Tls,
        _ => WsFailure::Network,
    }
}

async fn connect(req: &WsOpen, resolver: Arc<dyn Resolve>) -> Result<Ws, WsFailure> {
    let relay = req.relay.clone();
    let policy = req.policy.clone();
    let checked = tokio::task::spawn_blocking(move || {
        check_target(&resolver, &relay, &policy, CONNECT_TIMEOUT)
    })
    .await
    .map_err(|_| WsFailure::Network)?
    .map_err(WsFailure::Address)?;
    let tcp = TcpStream::connect(checked.addrs())
        .await
        .map_err(|_| WsFailure::Network)?;
    let _ = tcp.set_nodelay(true);
    let max = req.mode.max_inbound();
    let config = WebSocketConfig::default()
        .max_message_size(Some(max))
        .max_frame_size(Some(max));
    // The request is the typed URL: its host is the TLS name (SNI and certificate) and the
    // `Host` header; the stream is already connected to the checked address.
    let (ws, _) = tokio_tungstenite::client_async_tls_with_config(
        req.relay.ws_url(),
        tcp,
        Some(config),
        None,
    )
    .await
    .map_err(|e| failure(&e))?;
    Ok(ws)
}

/// The end of a connection: the floor, the slot, then the event.
fn finish(inner: &Mutex<Inner>, conn_id: u64, attempted: bool) {
    let mut g = lock(inner);
    if g.conn.as_ref().is_some_and(|c| c.conn_id == conn_id) {
        let c = g.conn.take();
        if attempted {
            let now = Instant::now();
            let lasted = c
                .and_then(|c| c.opened_at)
                .map_or(Duration::ZERO, |t| now - t);
            g.floor.ended(now, lasted);
        }
    }
}

async fn run(
    conn_id: u64,
    req: WsOpen,
    resolver: Arc<dyn Resolve>,
    locks: Arc<FinalCloseLocks>,
    inner: Arc<Mutex<Inner>>,
    mut out: mpsc::Receiver<String>,
    events: mpsc::Sender<WsEvent>,
) {
    let ready = lock(&inner).floor.ready_at();
    if let Some(t) = ready {
        sleep_until(t).await;
    }
    if let Some(code) = locks.held(req.relay.origin(), &req.room) {
        finish(&inner, conn_id, false);
        let _ = events.send(WsEvent::Failed(WsFailure::Locked(code))).await;
        return;
    }
    {
        let mut g = lock(&inner);
        match g.conn.as_mut() {
            Some(c) if c.conn_id == conn_id => c.attempted = true,
            _ => return,
        }
    }
    let mut ws = match timeout(CONNECT_TIMEOUT, connect(&req, resolver)).await {
        Ok(Ok(ws)) => ws,
        Ok(Err(e)) => {
            finish(&inner, conn_id, true);
            let _ = events.send(WsEvent::Failed(e)).await;
            return;
        }
        Err(_) => {
            finish(&inner, conn_id, true);
            let _ = events.send(WsEvent::Failed(WsFailure::Timeout)).await;
            return;
        }
    };
    {
        let mut g = lock(&inner);
        match g.conn.as_mut() {
            Some(c) if c.conn_id == conn_id => c.opened_at = Some(Instant::now()),
            _ => return,
        }
    }
    if events.send(WsEvent::Open).await.is_err() {
        finish(&inner, conn_id, true);
        return;
    }
    let (code, reason) = session(&mut ws, &mut out, &events).await;
    let locked = code.is_some_and(|c| locks.set(req.relay.origin(), &req.room, c));
    finish(&inner, conn_id, true);
    let _ = events
        .send(WsEvent::Closed {
            code,
            reason: close_text(code, &reason),
            locked,
        })
        .await;
}

/// The open connection until it ends: the close code and the relay's reason (empty when it
/// was lost without a close frame).
async fn session(
    ws: &mut Ws,
    out: &mut mpsc::Receiver<String>,
    events: &mpsc::Sender<WsEvent>,
) -> (Option<u16>, String) {
    let mut last_out = Instant::now();
    let mut first = true;
    loop {
        tokio::select! {
            biased;
            msg = out.recv() => {
                let Some(text) = msg else {
                    return (None, "connection closed".into());
                };
                match timeout(SEND_TIMEOUT, ws.send(Message::text(text))).await {
                    Ok(Ok(())) => last_out = Instant::now(),
                    _ => return (None, "connection lost".into()),
                }
            }
            msg = ws.next() => match msg {
                Some(Ok(Message::Text(t))) => {
                    let text = t.as_str().to_string();
                    if std::mem::take(&mut first)
                        && let Some(id) = welcome_room_id(&text)
                        && events.send(WsEvent::RoomId(id)).await.is_err()
                    {
                        return (None, "connection closed".into());
                    }
                    if events.send(WsEvent::Text(text)).await.is_err() {
                        return (None, "connection closed".into());
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    return (
                        frame.as_ref().map(|f| u16::from(f.code)),
                        frame.map(|f| f.reason.as_str().to_string()).unwrap_or_default(),
                    );
                }
                // Pings are answered by tungstenite; binary is not part of the protocol.
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return (None, "connection lost".into()),
            },
            () = sleep_until(last_out + KEEPALIVE) => {
                match timeout(SEND_TIMEOUT, ws.send(Message::Ping(Bytes::new()))).await {
                    Ok(Ok(())) => last_out = Instant::now(),
                    _ => return (None, "connection lost".into()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_floor_doubles_and_starts_over() {
        let t0 = Instant::now();
        let mut f = Floor::default();
        assert_eq!(f.ready_at(), None);
        let s = Duration::from_secs;
        let mut now = t0;
        let mut waits = Vec::new();
        for _ in 0..7 {
            f.ended(now, Duration::ZERO);
            waits.push(f.ready_at().unwrap() - now);
            now += s(100);
        }
        assert_eq!(waits, [s(1), s(2), s(4), s(8), s(16), s(30), s(30)]);
        // A connection that held 60 s: 1 s again.
        f.ended(now, STEADY);
        assert_eq!(f.ready_at().unwrap() - now, s(1));
        f.ended(now, s(59));
        assert_eq!(f.ready_at().unwrap() - now, s(2));
        // A user's action: 1 s after the last end, and the next end waits 1 s.
        f.ended(now, Duration::ZERO);
        assert_eq!(f.ready_at().unwrap() - now, s(4));
        f.user_action();
        assert_eq!(f.ready_at().unwrap() - now, s(1));
        f.ended(now, Duration::ZERO);
        assert_eq!(f.ready_at().unwrap() - now, s(1));
    }

    #[test]
    fn the_lock_takes_final_codes_only_and_lifts_as_said() {
        let l = FinalCloseLocks::new();
        let (a, r) = ("https://relay.test", "room");
        for code in [1000, 1001, 1011, 4000, 4400, 4408, 4411] {
            assert!(!l.set(a, r, code), "{code}");
            assert_eq!(l.held(a, r), None);
        }
        for code in FINAL_CLOSES {
            assert!(l.set(a, r, code));
            assert_eq!(l.held(a, r), Some(code));
            // Another room or address is not locked.
            assert_eq!(l.held(a, "other"), None);
            assert_eq!(l.held("https://other.test", r), None);
            // A new token lifts 4401 only.
            assert_eq!(l.lift_by_new_token(a, r), code == AUTH_CLOSE);
            if code != AUTH_CLOSE {
                assert_eq!(l.held(a, r), Some(code));
                assert!(l.lift_by_user(a, r));
            }
            assert_eq!(l.held(a, r), None);
        }
        assert_eq!(format!("{l:?}"), "FinalCloseLocks { held: 0 }");
    }

    #[test]
    fn the_welcome_read_is_typed() {
        let w = |caps: &str, id: &str| {
            welcome_room_id(&format!(
                r#"{{"op":"welcome","caps":{caps},"room_id":{id}}}"#
            ))
        };
        assert_eq!(
            w(r#"["state","room_id"]"#, &format!("\"{ID}\"")),
            RoomId::parse(ID)
        );
        for bad in [
            format!("\"{}\"", &ID[..31]),
            format!("\"{ID}0\""),
            format!("\"{}\"", ID.to_uppercase()),
            format!("\"{}\\n\"", &ID[..31]),
            format!("\"{}\\n{}\"", &ID[..16], &ID[16..]),
            "42".into(),
            "null".into(),
            "\"\"".into(),
        ] {
            assert_eq!(w(r#"["room_id"]"#, &bad), None, "{bad}");
        }
        // Without the cap the id is not believed.
        assert_eq!(w(r#"["state"]"#, &format!("\"{ID}\"")), None);
        // Not a welcome, or not JSON.
        assert_eq!(
            welcome_room_id(&format!(
                r#"{{"op":"snap","caps":["room_id"],"room_id":"{ID}"}}"#
            )),
            None
        );
        assert_eq!(welcome_room_id("not json"), None);
        assert_eq!(welcome_room_id(&format!("[\"{ID}\"]")), None);
        // A welcome without an id.
        assert_eq!(
            welcome_room_id(r#"{"op":"welcome","caps":["room_id"]}"#),
            None
        );
    }

    #[test]
    fn close_texts() {
        assert_eq!(
            close_text(Some(OTHER_ROOM), "planted \u{202e} text from the relay"),
            "another room has this name now"
        );
        assert_eq!(close_text(Some(4410), "planted"), "The room has ended.");
        assert_eq!(
            close_text(Some(4402), "planted"),
            "The relay needs a new permission for this room. Ask who runs it."
        );
        assert_eq!(close_text(Some(4403), "not allowed"), "not allowed");
        assert_eq!(close_text(Some(4403), ""), "connection closed (4403)");
        assert_eq!(close_text(None, ""), "connection closed");
        assert_eq!(
            close_text(Some(1008), &"x".repeat(500)).chars().count(),
            120
        );
        assert_eq!(close_text(Some(1008), "a\u{202e}b\u{7}"), "ab");
    }

    #[test]
    fn events_never_print_text() {
        let e = WsEvent::Text("Test Pilot at Planted Place".into());
        assert_eq!(format!("{e:?}"), "Text(27 bytes)");
        let e = WsEvent::RoomId(RoomId::parse(ID).unwrap());
        assert!(!format!("{e:?}").contains(ID));
    }
}
