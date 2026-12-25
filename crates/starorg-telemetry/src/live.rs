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
//!   takes is used for the stream. The game refuses every passphrase for about a second after
//!   a wrong one ("Too many wrong telemetry passphrases. Retry after one second."), so after
//!   any refusal (the passphrase-less probe included) the next call waits
//!   [`LiveOptions::refusal_gap`], and a rate-limit answer is waited out and asked once more,
//!   never counted as a wrong passphrase. A refusal of all of them ends the attempt as
//!   [`LinkStatus::PassphraseRefused`] (the game answered, so it runs), unless another
//!   candidate port (the game moves up from 2942 when it is taken) takes one; the next attempt,
//!   one backoff later, reads the sources again: no tight loop.
//! - While the game refuses, the retries do not report [`LinkStatus::Connecting`] in between:
//!   the page stays on the refusal (and its passphrase field) instead of flickering.
//! - **Redial now** ([`Dialer::redial`]): the user changed where to dial (Settings port chosen
//!   over the log's, or the log's saved to Settings). A running stream ends and the next
//!   attempt starts at once (minimum backoff); a wait between attempts is cut short. One
//!   signal is one redial: it never loops.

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
/// The redial signal type ([`Dialer::redial`]), for callers without their own tokio.
pub use tokio::sync::Notify;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub const BACKOFF_MIN: Duration = Duration::from_secs(1);
pub const BACKOFF_MAX: Duration = Duration::from_secs(10);
/// Pause after a refused passphrase before the next call: the game refuses every passphrase
/// for about a second after a wrong one.
pub const REFUSAL_GAP: Duration = Duration::from_millis(1100);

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
    /// The game answered that it has not made its passphrase yet (so it is running).
    NoPassphraseYet,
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
    /// Wait after a refusal before the next passphrase call ([`REFUSAL_GAP`]).
    pub refusal_gap: Duration,
}

impl Default for LiveOptions {
    fn default() -> Self {
        Self {
            ui_interval: UI_INTERVAL,
            backoff_min: BACKOFF_MIN,
            backoff_max: BACKOFF_MAX,
            passphrase: None,
            refusal_gap: REFUSAL_GAP,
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
        guns: crate::guns::of(&raw, None),
        raw,
        qt_floor: None,
        qt_no_data: false,
    }
}

fn status_of(e: &ClientError) -> LinkStatus {
    if matches!(e, ClientError::NoPassphraseYet) {
        LinkStatus::NoPassphraseYet
    } else if e.game_gone() {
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
    /// Signalled (`notify_one`) when the user changed where to dial: the loop drops a running
    /// stream and dials again at once. `None`: never.
    fn redial(&self) -> Option<Arc<Notify>> {
        None
    }
}

/// Drop a redial signal given while an attempt was being planned: that attempt already used
/// the new choice, so it must not end the stream it finds.
async fn redial_drain(n: Option<&Notify>) {
    if let Some(n) = n {
        tokio::select! {
            biased;
            () = n.notified() => {}
            () = std::future::ready(()) => {}
        }
    }
}

/// Wait for a redial signal; forever without one.
async fn redial_wanted(n: Option<&Notify>) {
    match n {
        Some(n) => n.notified().await,
        None => std::future::pending().await,
    }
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
    /// Use this one (`None`: the game asked for none). `checked`: the game took it on a unary
    /// call (false: the schema has no such call, so the stream decides).
    Use(Option<PassTry>, bool),
    /// The game refused every one.
    Refused(Vec<PassSource>),
    /// Nothing there after all (gone between the calls).
    Gone,
    /// Not the game's service: try the next address.
    NotTheService,
    /// Any other failure at an address that is the game's.
    Failed(LinkStatus),
}

/// One unary call with `pass` (`None`: none), paced against the game's limit on wrong
/// passphrases: after a refusal in this attempt (`last`) the call waits until `gap` has passed,
/// and a rate-limit answer is waited out and asked once more.
async fn ask(
    client: &TelemetryClient,
    pass: Option<&Passphrase>,
    last: &mut Option<Instant>,
    gap: Duration,
) -> Result<(), ClientError> {
    let mut again = true;
    loop {
        if let Some(at) = *last {
            let wait = gap.saturating_sub(at.elapsed());
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
        }
        let r = client
            .clone()
            .with_passphrase(pass)
            .list_actions()
            .await
            .map(|_| ());
        match r {
            Err(ClientError::RateLimited) if again => {
                again = false;
                *last = Some(Instant::now());
            }
            Err(ClientError::Unauthenticated | ClientError::RateLimited) => {
                *last = Some(Instant::now());
                return r;
            }
            r => return r,
        }
    }
}

/// Prove the service at an address the game did not name (no passphrase sent), then find the
/// passphrase it takes, one unary call each, paced ([`ask`]).
async fn choose(
    client: &TelemetryClient,
    proven: bool,
    passes: &[PassTry],
    last: &mut Option<Instant>,
    gap: Duration,
) -> Choice {
    if !proven || passes.is_empty() {
        match ask(client, None, last, gap).await {
            Ok(()) => return Choice::Use(None, true),
            Err(ClientError::Unauthenticated) if passes.is_empty() => {
                return Choice::Refused(Vec::new());
            }
            Err(ClientError::Unauthenticated) => {}
            // The game's own messages: the service is the game's.
            Err(e @ (ClientError::NoPassphraseYet | ClientError::RateLimited)) => {
                return Choice::Failed(status_of(&e));
            }
            // A schema without the method cannot prove anything: the stream decides.
            Err(ClientError::Schema(_)) if proven => return Choice::Use(None, false),
            Err(e) if e.game_gone() => return Choice::Gone,
            Err(_) if !proven => return Choice::NotTheService,
            Err(e) => return Choice::Failed(status_of(&e)),
        }
    }
    let mut tried = Vec::new();
    for p in passes {
        match ask(client, Some(&p.pass), last, gap).await {
            Ok(()) => return Choice::Use(Some(p.clone()), true),
            Err(ClientError::Schema(_)) => return Choice::Use(Some(p.clone()), false),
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

/// Statuses, reported on change only.
struct Reporter {
    last: Option<LinkStatus>,
}

impl Reporter {
    fn send(&mut self, s: LinkStatus, sink: &mut dyn FnMut(LiveEvent) -> bool) -> bool {
        if self.last.as_ref() == Some(&s) {
            return true;
        }
        self.last = Some(s.clone());
        sink(LiveEvent::Status(s))
    }

    /// The game answered and is waiting on a passphrase: a retry is not news.
    fn holding(&self) -> bool {
        matches!(
            self.last,
            Some(LinkStatus::PassphraseRefused { .. } | LinkStatus::NoPassphraseYet)
        )
    }
}

/// [`run`] over a [`Dialer`]: the addresses and passphrases are asked for on every attempt
/// (off the async workers: reading Game.log's head and the files is blocking IO).
pub async fn run_dial(
    schema: Arc<Schema>,
    dialer: Arc<dyn Dialer>,
    opts: LiveOptions,
    mut sink: impl FnMut(LiveEvent) -> bool + Send,
) {
    let mut rep = Reporter { last: None };
    let mut backoff = opts.backoff_min;
    // Sources whose passphrase a stream refused although chosen: tried last next time, so a
    // choice the game could not check (no unary call in the schema) rotates.
    let mut demoted: Vec<PassSource> = Vec::new();
    let redial = dialer.redial();
    loop {
        if !rep.holding() && !rep.send(LinkStatus::Connecting, &mut sink) {
            return;
        }
        redial_drain(redial.as_deref()).await;
        let d = dialer.clone();
        let (targets, mut passes) =
            tokio::task::spawn_blocking(move || (d.targets(), d.passphrases()))
                .await
                .unwrap_or_default();
        if passes.iter().all(|p| demoted.contains(&p.source)) {
            demoted.clear();
        }
        passes.sort_by_key(|p| demoted.contains(&p.source));
        let mut failed: Option<LinkStatus> = None;
        let mut refused_elsewhere: Option<Vec<PassSource>> = None;
        let mut last_refusal: Option<Instant> = None;
        let mut redialled = false;
        // Connect to every candidate at once, then go through them in order: a refused
        // connection can take a second or two on Windows, so one after another would keep a
        // waiting page on "connecting" for many seconds. A plain connection sends nothing.
        let mut dials = targets
            .into_iter()
            .filter_map(|t| {
                let addr = LoopbackAddr::new(&t.host, t.port).ok()?;
                let c = tokio::spawn(TelemetryClient::connect(schema.clone(), addr));
                Some((t, addr, c))
            })
            .collect::<Vec<_>>()
            .into_iter();
        while let Some((t, addr, connecting)) = dials.next() {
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
            let pass = match choose(
                &client,
                t.proven,
                &passes,
                &mut last_refusal,
                opts.refusal_gap,
            )
            .await
            {
                Choice::Use(p, checked) => {
                    if checked {
                        demoted.clear();
                    }
                    p
                }
                Choice::Refused(tried) => {
                    dialer.refused(&t, &tried);
                    if t.proven {
                        failed = Some(refused(&tried));
                        break;
                    }
                    // Something on a port the game did not name refused: the game may sit on
                    // the next one (it moves up when 2942 is taken). Settle only at the end.
                    refused_elsewhere.get_or_insert(tried);
                    continue;
                }
                Choice::Gone | Choice::NotTheService => continue,
                Choice::Failed(s) => {
                    failed = Some(s);
                    break;
                }
            };
            // The other candidates' connections are not needed while this one streams.
            for (_, _, other) in dials.by_ref() {
                other.abort();
            }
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
            if !rep.send(LinkStatus::Connected, &mut sink) {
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
                            () = redial_wanted(redial.as_deref()) => {
                                redialled = true;
                                break LinkStatus::Connecting;
                            }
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
            if redialled {
                // The user changed where to dial: again at once, from the shortest backoff.
                break;
            }
            if let LinkStatus::PassphraseRefused { .. } = &ended {
                dialer.refused(&t, &tried);
                for s in &tried {
                    if !demoted.contains(s) {
                        demoted.push(*s);
                    }
                }
            }
            failed = Some(ended);
            break;
        }
        for (_, _, other) in dials {
            other.abort();
        }
        if redialled {
            backoff = opts.backoff_min;
            continue;
        }
        let failed = failed.or_else(|| refused_elsewhere.map(|t| refused(&t)));
        if !rep.send(failed.unwrap_or(LinkStatus::GameNotRunning), &mut sink) {
            return;
        }
        tokio::select! {
            () = tokio::time::sleep(backoff) => backoff = (backoff * 2).min(opts.backoff_max),
            () = redial_wanted(redial.as_deref()) => backoff = opts.backoff_min,
        }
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
