//! The read loop: connect, stream, reconnect with backoff (sc-telemetry `server.py`
//! `run_grpc`), with a [`LinkStatus`] for the UI and frames throttled to
//! [`crate::frames::UI_HZ`].
//!
//! The game accepts the stream before login but sends no frames until the player has
//! spawned, and ends it with `UNAVAILABLE` when it exits (api-spec §3.1). So a connected
//! stream without frames is normal, and an ended one is retried: after [`BACKOFF_MIN`],
//! doubling to [`BACKOFF_MAX`], back to the minimum once a frame arrives.
//!
//! Each attempt asks a [`Dialer`] where to dial and which passphrases to try ([`run_dial`]):
//!
//! - **Addresses** come best first (`starorg_core::telemetry::discover::dial_order`). A port
//!   the game did not name itself must first answer as the game's service *without* a
//!   passphrase (`ListTriggerableActions`: answered, or refused as `UNAUTHENTICATED`) before
//!   any passphrase goes there. Loopback only, always.
//! - **Passphrases** are tried in order with one cheap unary call each; the first the game
//!   takes is used for the stream. A refusal of all of them ends the attempt as
//!   [`LinkStatus::PassphraseRefused`] (the game answered, so it runs), and the next attempt,
//!   one backoff later, reads the sources again: no tight loop.

use crate::client::{ClientError, LoopbackAddr, Passphrase, TelemetryClient};
use crate::frames::{Frame, Snapshot, Throttle, UI_INTERVAL};
use crate::json;
use crate::schema::Schema;
use prost_reflect::DynamicMessage;
use serde::Serialize;
use starorg_core::telemetry::PassSource;
use starorg_core::telemetry::discover::{AddrOrigin, DialTarget};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub const BACKOFF_MIN: Duration = Duration::from_secs(1);
pub const BACKOFF_MAX: Duration = Duration::from_secs(10);

/// The state of live telemetry, for the UI. Serialized as `{"state": "...", ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkStatus {
    /// Off (the default), or not offered for this build.
    Disabled,
    /// No schema: the exe could not be read, or holds no telemetry service.
    NoSchema {
        reason: String,
    },
    Connecting,
    /// The stream is open; frames arrive once the player has spawned.
    Connected,
    /// Nothing listens on the port, or the game closed the stream (it exited).
    GameNotRunning,
    /// The game answered and refused every passphrase tried (so it is running). `tried`
    /// names the sources only ("USER.cfg", "game profile", "typed"), never a value.
    PassphraseRefused {
        tried: Vec<String>,
    },
    /// Any other failure; retried.
    Unreachable {
        reason: String,
    },
}

/// What [`run`] reports.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum LiveEvent {
    Status(LinkStatus),
    Frame(Box<Frame>),
}

#[derive(Debug, Clone)]
pub struct LiveOptions {
    /// Least time between two frames to the UI.
    pub ui_interval: Duration,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// The game's passphrase, for builds that ask for one.
    pub passphrase: Option<Passphrase>,
}

impl Default for LiveOptions {
    fn default() -> Self {
        Self {
            ui_interval: UI_INTERVAL,
            backoff_min: BACKOFF_MIN,
            backoff_max: BACKOFF_MAX,
            passphrase: None,
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn to_frame(seq: u64, msg: &DynamicMessage) -> Frame {
    let raw = json::to_json(msg);
    Frame {
        seq,
        received_ms: now_ms(),
        snapshot: Snapshot::from_json(&raw),
        raw,
    }
}

fn status_of(e: &ClientError) -> LinkStatus {
    if e.game_gone() {
        LinkStatus::GameNotRunning
    } else {
        LinkStatus::Unreachable {
            reason: e.to_string(),
        }
    }
}

/// A passphrase to try, with where it came from.
#[derive(Debug, Clone)]
pub struct PassTry {
    pub source: PassSource,
    pub pass: Passphrase,
}

/// Where to dial and with what, asked again on every attempt.
pub trait Dialer: Send + Sync {
    /// The addresses to try this attempt, best first.
    fn targets(&self) -> Vec<DialTarget>;
    /// The passphrases to try, best first (the sources are read again each time).
    fn passphrases(&self) -> Vec<PassTry>;
    /// The attempt dials `t` now.
    fn dialling(&self, _t: &DialTarget) {}
    /// `t` answered as the game's service and took `pass` (`None`: it asked for none).
    fn worked(&self, t: &DialTarget, addr: LoopbackAddr, pass: Option<&PassTry>);
    /// The game at `t` refused every passphrase in `tried`.
    fn refused(&self, _t: &DialTarget, _tried: &[PassSource]) {}
}

/// One address with one optional passphrase: what [`run`] dials.
struct Fixed {
    addr: LoopbackAddr,
    pass: Option<Passphrase>,
}

impl Dialer for Fixed {
    fn targets(&self) -> Vec<DialTarget> {
        vec![DialTarget {
            host: self.addr.addr().ip().to_string(),
            port: self.addr.port(),
            origin: AddrOrigin::Settings,
            proven: true,
        }]
    }

    fn passphrases(&self) -> Vec<PassTry> {
        self.pass
            .iter()
            .map(|p| PassTry {
                source: PassSource::UserCfg,
                pass: p.clone(),
            })
            .collect()
    }

    fn worked(&self, _: &DialTarget, _: LoopbackAddr, _: Option<&PassTry>) {}
}

/// What choosing a passphrase at one address came to.
enum Choice {
    /// Use this one (`None`: the game asked for none).
    Use(Option<PassTry>),
    /// The game refused every one.
    Refused(Vec<PassSource>),
    /// Nothing there after all (gone between the calls).
    Gone,
    /// Not the game's service: try the next address.
    NotTheService,
    /// Any other failure at an address that is the game's.
    Failed(LinkStatus),
}

/// Prove the service at an address the game did not name (no passphrase sent), then find the
/// passphrase it takes, one unary call each.
async fn choose(client: &TelemetryClient, proven: bool, passes: &[PassTry]) -> Choice {
    if !proven || passes.is_empty() {
        match client.clone().list_actions().await {
            Ok(_) => return Choice::Use(None),
            Err(ClientError::Unauthenticated) if passes.is_empty() => {
                return Choice::Refused(Vec::new());
            }
            Err(ClientError::Unauthenticated) => {}
            // A schema without the method cannot prove anything: the stream decides.
            Err(ClientError::Schema(_)) if proven => return Choice::Use(None),
            Err(e) if e.game_gone() => return Choice::Gone,
            Err(_) if !proven => return Choice::NotTheService,
            Err(e) => return Choice::Failed(status_of(&e)),
        }
    }
    let mut tried = Vec::new();
    for p in passes {
        let mut c = client.clone().with_passphrase(Some(&p.pass));
        match c.list_actions().await {
            Ok(_) | Err(ClientError::Schema(_)) => return Choice::Use(Some(p.clone())),
            Err(ClientError::Unauthenticated) => tried.push(p.source),
            Err(e) if e.game_gone() => return Choice::Gone,
            Err(e) => return Choice::Failed(status_of(&e)),
        }
    }
    Choice::Refused(tried)
}

fn refused(tried: &[PassSource]) -> LinkStatus {
    LinkStatus::PassphraseRefused {
        tried: tried.iter().map(|s| s.label().to_owned()).collect(),
    }
}

/// Stream from `addr` until `sink` returns `false` (or the future is dropped). Statuses are
/// reported on change only; frames at most once per `opts.ui_interval`, the latest one
/// winning, so the last state before a pause still arrives.
pub async fn run(
    schema: Arc<Schema>,
    addr: LoopbackAddr,
    opts: LiveOptions,
    sink: impl FnMut(LiveEvent) -> bool + Send,
) {
    let fixed = Arc::new(Fixed {
        addr,
        pass: opts.passphrase.clone(),
    });
    run_dial(schema, fixed, opts, sink).await;
}

/// [`run`] over a [`Dialer`]: the addresses and passphrases are asked for on every attempt.
pub async fn run_dial(
    schema: Arc<Schema>,
    dialer: Arc<dyn Dialer>,
    opts: LiveOptions,
    mut sink: impl FnMut(LiveEvent) -> bool + Send,
) {
    let mut last_status: Option<LinkStatus> = None;
    let mut status = |s: LinkStatus, sink: &mut dyn FnMut(LiveEvent) -> bool| -> bool {
        if last_status.as_ref() == Some(&s) {
            return true;
        }
        last_status = Some(s.clone());
        sink(LiveEvent::Status(s))
    };
    let mut backoff = opts.backoff_min;
    loop {
        if !status(LinkStatus::Connecting, &mut sink) {
            return;
        }
        let passes = dialer.passphrases();
        let mut failed: Option<LinkStatus> = None;
        // Connect to every candidate at once, then go through them in order: a refused
        // connection can take a second or two on Windows, so one after another would keep a
        // waiting page on "connecting" for many seconds. A plain connection sends nothing.
        let dials: Vec<_> = dialer
            .targets()
            .into_iter()
            .filter_map(|t| {
                let addr = LoopbackAddr::new(&t.host, t.port).ok()?;
                let c = tokio::spawn(TelemetryClient::connect(schema.clone(), addr));
                Some((t, addr, c))
            })
            .collect();
        for (t, addr, connecting) in dials {
            dialer.dialling(&t);
            let connected = match connecting.await {
                Ok(r) => r,
                Err(_) => continue,
            };
            let client = match connected {
                Ok(c) => c,
                Err(e) => {
                    if t.proven && !e.game_gone() {
                        failed.get_or_insert(status_of(&e));
                    }
                    continue;
                }
            };
            let pass = match choose(&client, t.proven, &passes).await {
                Choice::Use(p) => p,
                Choice::Refused(tried) => {
                    dialer.refused(&t, &tried);
                    failed = Some(refused(&tried));
                    break;
                }
                Choice::Gone | Choice::NotTheService => continue,
                Choice::Failed(s) => {
                    failed = Some(s);
                    break;
                }
            };
            dialer.worked(&t, addr, pass.as_ref());
            let mut client = client.with_passphrase(pass.as_ref().map(|p| &p.pass));
            let tried: Vec<PassSource> = pass.iter().map(|p| p.source).collect();
            let end = |e: &ClientError| match e {
                ClientError::Unauthenticated => refused(&tried),
                e => status_of(e),
            };
            // Connected once the HTTP/2 handshake is done and the passphrase is taken, as
            // sc-telemetry reports it at `channel_ready()`: the stream call itself resolves on
            // the response headers, which a game may hold back until the first frame (after
            // spawning).
            if !status(LinkStatus::Connected, &mut sink) {
                return;
            }
            let ended = match client.stream().await {
                Err(e) => end(&e),
                Ok(mut stream) => {
                    let mut throttle = Throttle::new(opts.ui_interval);
                    let mut seq = 0u64;
                    let mut pending: Option<(u64, DynamicMessage)> = None;
                    loop {
                        let wake = tokio::time::Instant::from_std(throttle.next_at(Instant::now()));
                        tokio::select! {
                            msg = stream.message() => match msg {
                                Ok(Some(m)) => {
                                    seq += 1;
                                    backoff = opts.backoff_min;
                                    if throttle.admit(Instant::now()) {
                                        pending = None;
                                        if !sink(LiveEvent::Frame(Box::new(to_frame(seq, &m)))) {
                                            return;
                                        }
                                    } else {
                                        pending = Some((seq, m));
                                    }
                                }
                                Ok(None) => break LinkStatus::GameNotRunning,
                                Err(s) => break end(&ClientError::from(s)),
                            },
                            () = tokio::time::sleep_until(wake), if pending.is_some() => {
                                if let Some((n, m)) = pending.take() {
                                    throttle.admit(Instant::now());
                                    if !sink(LiveEvent::Frame(Box::new(to_frame(n, &m)))) {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            };
            if let LinkStatus::PassphraseRefused { .. } = &ended {
                dialer.refused(&t, &tried);
            }
            failed = Some(ended);
            break;
        }
        if !status(failed.unwrap_or(LinkStatus::GameNotRunning), &mut sink) {
            return;
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(opts.backoff_max);
    }
}

/// A [`run`] on the current Tokio runtime, sending into a channel. Stops when the receiver
/// is dropped, on [`LiveHandle::stop`], or when the handle is dropped.
pub fn spawn(
    schema: Arc<Schema>,
    addr: LoopbackAddr,
    opts: LiveOptions,
    capacity: usize,
) -> (LiveHandle, mpsc::Receiver<LiveEvent>) {
    let (tx, rx) = mpsc::channel(capacity.max(1));
    let task = tokio::spawn(run(schema, addr, opts, move |ev| match tx.try_send(ev) {
        Ok(()) => true,
        // A slow UI loses frames, never the loop; a closed receiver ends it.
        Err(mpsc::error::TrySendError::Full(_)) => true,
        Err(mpsc::error::TrySendError::Closed(_)) => false,
    }));
    (LiveHandle { task }, rx)
}

/// Stops the loop when dropped.
#[derive(Debug)]
pub struct LiveHandle {
    task: JoinHandle<()>,
}

impl LiveHandle {
    pub fn stop(self) {
        self.task.abort();
    }

    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
}

impl Drop for LiveHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_json_shape() {
        assert_eq!(
            serde_json::to_value(LinkStatus::Unreachable { reason: "x".into() }).unwrap(),
            serde_json::json!({"state": "unreachable", "reason": "x"})
        );
        assert_eq!(
            serde_json::to_value(LinkStatus::GameNotRunning).unwrap(),
            serde_json::json!({"state": "game_not_running"})
        );
    }

    #[tokio::test]
    async fn retries_with_backoff_while_nothing_listens() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let addr = LoopbackAddr::localhost(port).unwrap();
        let mut seen = Vec::new();
        let mut connecting = 0;
        run(
            Arc::new(crate::mock::schema()),
            addr,
            LiveOptions {
                backoff_min: Duration::from_millis(10),
                backoff_max: Duration::from_millis(20),
                ..Default::default()
            },
            |ev| {
                if ev == LiveEvent::Status(LinkStatus::Connecting) {
                    connecting += 1;
                }
                seen.push(ev);
                seen.len() < 4
            },
        )
        .await;
        assert_eq!(
            seen,
            [
                LiveEvent::Status(LinkStatus::Connecting),
                LiveEvent::Status(LinkStatus::GameNotRunning),
                LiveEvent::Status(LinkStatus::Connecting),
                LiveEvent::Status(LinkStatus::GameNotRunning),
            ]
        );
        assert_eq!(connecting, 2);
    }
}
