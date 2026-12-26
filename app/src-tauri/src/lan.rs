//! LAN view (docs/plans/specs/telemetry-lan-view.md): the Live telemetry display pages on the
//! player's own phone or tablet, served by `starorg-lan` on a private address of this PC.
//!
//! In every shipped build ([`LAN_AVAILABLE`], the `lan` cargo feature, in the app crate's
//! `default`), off until the user turns it on. In a build without the feature
//! (`--no-default-features`) the host never opens a socket, `lan_status` says
//! `available: false`, the window shows no LAN control. The code and its tests build and run
//! either way (tests open a loopback server with the `test-loopback` feature of `starorg-lan`,
//! which no shipped build has).
//!
//! When available, the server listens only while the `[lan]` switch and Live telemetry are on,
//! it has a private address of this PC, and the port is one Settings accepts. The address is
//! automatic ([`automatic_address`]: the one on the default route, looked up again at every
//! start and after a bind fails because it is gone) unless one is typed. It stops when any of
//! those goes, and when the app quits.
//!
//! What a device gets, and only after it was paired ([`pairing`]) and opened a session with a
//! signed request ([`auth`]):
//! - `GET /` and the files of the paired page ([`assets`]: exact routes only);
//! - `GET /api/events`: the window's telemetry events through [`project::remote_event`], at
//!   most 5 frames a second, a comment line every second;
//! - `POST /api/c/<name>` for the read-only views in [`project::REMOTE_SERVED`];
//! - `POST /api/me`: the device's name, whether its actions can press now, and with its screens
//!   on the cockpit screen the PC set for it;
//! - screen designs ([`screens`]): `POST /api/c/cockpit_screens` and
//!   `/api/c/cockpit_signals`, answered only while the PC's switch for that device is on;
//! - `POST /api/c/alert_sound` ([`sounds`]): one of the user's own alert sound files by its
//!   opaque id, only one that a sound choice on the PC names now;
//! - game actions ([`actions`], stage 5): `POST /api/c/telemetry_actions` and
//!   `/api/c/telemetry_trigger`, answered only while the device's own "Allow actions" (off
//!   when paired, turned on only on the PC), the app's "Allow game actions" and a running game
//!   all hold; one tap is one press, 4 a second and one at a time per device, never a
//!   dangerous action (`403 pc_only`), each in Activity (refusals: the first of a window, then
//!   a count). Every other command has no route (`404`), the PC's own `lan_*` ones included.
//!
//! Pairing and sessions: `POST /api/pair`, `/api/pair/wait`, `/api/session/challenge`,
//! `/api/session` (`401` on any refused session; a refused pairing step is `403` with a reason
//! a device may be told, see [`pairing::Refusal`], and writes one Activity line with the reason
//! and the device's address class; 10 failed proofs or MACs a minute from one address give
//! `429` for 60 s, with the seconds left). Requests the guard or the body rules refuse (a
//! cross-site request, a wrong content type, no or too long a body) are not failures: any web
//! page open on a paired phone can send those, and they must not lock the phone out.
//! Removing a device on the PC ends its sessions and streams at once.
//!
//! The event pump has no way to press anything: it holds no backend, only the encoded events.
//! Only [`actions`] presses.

pub mod actions;
pub mod assets;
pub mod auth;
pub mod devices;
pub mod pairing;
pub mod project;
pub mod qr;
pub mod screens;
pub mod sounds;

#[cfg(test)]
mod harness;
#[cfg(test)]
mod tests;

use crate::contract::lan::{
    LanAddressSource, LanDevice, LanEvent, LanPairQr, LanPairRequest, LanPairing, LanSettings,
    LanState, LanStatus,
};
use crate::contract::telemetry::{TelemetryBackend, TelemetryEvent, TelemetryHistoryRequest};
use crate::contract::types::{AppError, ErrorCode};
use crate::tokens::TokenStore;
use assets::RemoteAssets;
use auth::{Challenges, FailLimit, Sessions};
use devices::Devices;
use pairing::{Ended, OpenRefused, Pairing, Refusal, Served, Wait};
use serde_json::{Value, json};
use starorg_lan::crypto::{ct_eq, unhex};
use starorg_lan::{Config, LanError, LanServer, Reply, Request, Router, SseEvent, SseSender};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// LAN view is part of this build: the `lan` feature, in this crate's `default`, so true in
/// every shipped build. The server still listens only while the user's `[lan]` switch is on.
pub const LAN_AVAILABLE: bool = cfg!(feature = "lan");

/// What a LAN command answers in a build without LAN view.
pub const NOT_AVAILABLE: &str = "LAN view is not part of this build.";

pub fn not_available() -> AppError {
    AppError::new(ErrorCode::NotImplemented, NOT_AVAILABLE)
}

/// The backend the served views read through. Weak: the server never keeps it alive.
pub type BackendRef = crate::bridge::BackendRef;
/// Where [`LanEvent`]s go (the app emits them to the window).
pub type LanEmit = Arc<dyn Fn(LanEvent) + Send + Sync>;
/// Run when LAN view starts or stops wanting the live stream (the app: the backend's
/// `telemetry_bridge_sync`; [`crate::stream_hold`]).
pub type LanHold = crate::stream_hold::Hold;
/// Where the host writes an Activity line of its own (a refused pairing attempt): the line and
/// whether it is a warning.
pub type LanActivity = Arc<dyn Fn(&str, bool) + Send + Sync>;
/// Where the telemetry host hands every event it gives a window ([`LanHost::tap`]). Holds the
/// host weakly: it never keeps a stopped host alive.
#[derive(Clone)]
pub struct LanTap(std::sync::Weak<Core>);

impl LanTap {
    /// Whether an event would go anywhere: a device has a stream open. The telemetry host
    /// builds no event for LAN view without one.
    pub fn wants(&self) -> bool {
        self.0.upgrade().is_some_and(|c| c.hold.count() > 0)
    }

    /// Project and queue an event for the open streams (nothing while none is open).
    pub fn offer(&self, e: &TelemetryEvent) {
        if let Some(c) = self.0.upgrade() {
            c.offer(e);
        }
    }
}

/// How long the live stream LAN view started is kept after the last device's stream closed.
pub use crate::stream_hold::RELEASE_GRACE;
/// A device's event stream with no signed request from its page for this long is dropped: a
/// phone that left without closing the connection (Wi-Fi gone, asleep) no longer holds the
/// live stream until the OS gives up on the socket. The page reads the status every few
/// seconds while its stream is up (lib/remote/transport.ts `STATUS_POLL_MS`); a hidden tab's
/// timers may run only once a minute.
pub const STREAM_IDLE: Duration = Duration::from_secs(90);
/// At most one Activity line a minute per address class and reason for refused pairing steps
/// and blocks; the next one says how many were left out.
pub const REFUSAL_LINE_EVERY: Duration = Duration::from_secs(60);
/// And at most [`REFUSAL_CLASS_LINES`] such lines per address class in this long; past them,
/// one summary line per address class for each such stretch (written with its next refusal), so
/// a peer that keeps trying cannot push the owner's history out of Activity (500 lines) in
/// hours.
pub const REFUSAL_CLASS_EVERY: Duration = Duration::from_secs(10 * 60);
/// See [`REFUSAL_CLASS_EVERY`].
pub const REFUSAL_CLASS_LINES: u32 = 3;
/// And at most this many such lines in all (every address class, class summaries included)
/// per [`REFUSAL_CLASS_EVERY`]; past them, one summary line for each such stretch (written with
/// its next refusal). A peer rotating through the address classes so gets at most 5 lines in
/// 10 minutes, 30 an hour: 500 lines take more than 16 hours. The warning that a window closed
/// after wrong codes is not counted (once per window; windows open only from the PC).
pub const REFUSAL_TOTAL_LINES: u32 = 4;

/// At most this often a frame goes to each stream (the windows get 10 a second).
pub const FRAME_INTERVAL: Duration = Duration::from_millis(200);
/// A comment line goes to each stream at least this often.
pub const HEARTBEAT: Duration = Duration::from_secs(1);
/// Event streams per device.
pub const STREAMS_PER_DEVICE: usize = 2;
/// Largest command body.
pub const BODY_MAX: usize = 16 << 10;
/// Largest pairing or session body.
pub const PAIR_BODY_MAX: usize = 1 << 10;
/// Non-frame events queued for the pump before the oldest is dropped.
const OUTBOX_MAX: usize = 64;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// A typed or saved address, checked: a private IPv4 address only.
pub fn parse_bind(s: &str) -> Result<IpAddr, String> {
    let ip: Ipv4Addr = s
        .trim()
        .parse()
        .map_err(|_| format!("{} is not an IPv4 address", s.trim()))?;
    let ip = IpAddr::V4(ip);
    starorg_lan::bind_allowed(ip)?;
    Ok(ip)
}

/// What the server should do for these settings: `Ok(None)` stop, `Ok(Some(addr))` listen,
/// `Err(reason)` it should listen but cannot. With no typed address (automatic) `found` is
/// asked for this PC's address on its default route ([`default_route_ipv4`] in the app),
/// only when the server should listen. `ports`: the game's telemetry port, the bridge's and
/// the stream overlay's, none of which LAN view may take.
pub fn want(
    prefs: &starorg_core::config::LanPrefs,
    telemetry_on: bool,
    ports: (u16, u16, u16),
    found: impl FnOnce() -> Option<IpAddr>,
) -> Result<Option<(IpAddr, u16)>, String> {
    if !prefs.enabled || !telemetry_on {
        return Ok(None);
    }
    let (live_port, bridge_port, overlay_port) = ports;
    if let Some(p) =
        crate::contract::lan::lan_port_problem(prefs.port, live_port, bridge_port, overlay_port)
    {
        return Err(p);
    }
    let ip = match prefs.bind.as_deref() {
        Some(bind) => parse_bind(bind)?,
        None => automatic_address(found())?,
    };
    Ok(Some((ip, prefs.port)))
}

/// The automatic address: the one this PC uses on its default route, accepted only when it is
/// a private IPv4 address ([`starorg_lan::bind_allowed`]). A public, CGNAT or link-local address
/// (some VPNs) is never listened on. A VPN that gives this PC a private address (often 10.x)
/// and holds the default route is not told apart: that address is used, and the user types
/// the home network's address instead.
pub fn automatic_address(found: Option<IpAddr>) -> Result<IpAddr, String> {
    match found {
        None => Err(NO_NETWORK.into()),
        Some(ip) if ip.is_unspecified() || ip.is_loopback() => Err(NO_NETWORK.into()),
        Some(ip) => match starorg_lan::bind_allowed(ip) {
            Ok(()) => Ok(ip),
            Err(_) => Err(NOT_PRIVATE.into()),
        },
    }
}

/// This PC's IPv4 address on its default route, or `None` (no network). A UDP socket
/// "connected" to a documentation address (RFC 5737) sends nothing: the OS only picks the
/// route and the local address it would use.
pub fn default_route_ipv4() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(s.local_addr().ok()?.ip())
}

/// Automatic, and this PC has no network now.
pub const NO_NETWORK: &str =
    "This PC has no network connection now, so LAN view has no address to listen on.";
/// Automatic, and the default route's address is not a home network one.
pub const NOT_PRIVATE: &str =
    "This PC's network address is not a private one (VPN?): type the address of your home network.";

/// Finds this PC's address for an automatic pick ([`default_route_ipv4`]; tests swap it).
pub type AddressFinder = Arc<dyn Fn() -> Option<IpAddr> + Send + Sync>;

/// A connected event stream.
struct Client {
    device: String,
    sid: String,
    tx: SseSender,
    /// The last signed request of its session from the page (or the stream's open).
    seen: Instant,
}

/// Activity lines for refusals, at most one per key every [`REFUSAL_LINE_EVERY`] (keys: an
/// address class and a reason, so a few dozen at most), at most [`REFUSAL_CLASS_LINES`] per
/// address class and [`REFUSAL_TOTAL_LINES`] in all every [`REFUSAL_CLASS_EVERY`].
#[derive(Default)]
struct LineLimit {
    seen: HashMap<(&'static str, &'static str), (Instant, u32)>,
    /// Per address class: when its stretch began, the lines written in it, the ones held back
    /// past the cap.
    classes: HashMap<&'static str, (Instant, u32, u32)>,
    /// The same across every class (`None`: no stretch yet).
    total: Option<(Instant, u32, u32)>,
}

/// What [`LineLimit::take`] allows.
#[derive(Debug, Default, PartialEq, Eq)]
struct LineTake {
    /// Write the summary of the last stretch across every class first: this many lines were
    /// held back by [`REFUSAL_TOTAL_LINES`].
    total_summary: Option<u32>,
    /// Write the summary of the class's last stretch first: this many lines were held back.
    summary: Option<u32>,
    /// Write the line now; this many like it were left out since the last one.
    line: Option<u32>,
}

impl LineLimit {
    fn take(&mut self, now: Instant, key: (&'static str, &'static str)) -> LineTake {
        let mut out = LineTake::default();
        let t = self.total.get_or_insert((now, 0, 0));
        if now.saturating_duration_since(t.0) >= REFUSAL_CLASS_EVERY {
            out.total_summary = (t.2 > 0).then_some(t.2);
            *t = (now, 0, 0);
        }
        let c = self.classes.entry(key.0).or_insert((now, 0, 0));
        let seen = &mut self.seen;
        if now.saturating_duration_since(c.0) >= REFUSAL_CLASS_EVERY {
            // The class's summary is a line too: past the total cap, its count goes into the
            // total's summary.
            if c.2 > 0 {
                if t.1 < REFUSAL_TOTAL_LINES {
                    out.summary = Some(c.2);
                    t.1 += 1;
                } else {
                    t.2 += c.2;
                }
            }
            *c = (now, 0, 0);
        }
        if c.1 >= REFUSAL_CLASS_LINES {
            c.2 += 1;
            return out;
        }
        if t.1 >= REFUSAL_TOTAL_LINES {
            t.2 += 1;
            return out;
        }
        out.line = Self::line(seen, now, key);
        if out.line.is_some() {
            c.1 += 1;
            t.1 += 1;
        }
        out
    }

    /// The per-key minute: `Some(n)` write it, `n` left out since the last one.
    fn line(
        seen: &mut HashMap<(&'static str, &'static str), (Instant, u32)>,
        now: Instant,
        key: (&'static str, &'static str),
    ) -> Option<u32> {
        match seen.get_mut(&key) {
            Some((at, skipped)) if now.saturating_duration_since(*at) < REFUSAL_LINE_EVERY => {
                *skipped += 1;
                None
            }
            Some((at, skipped)) => {
                let n = *skipped;
                *at = now;
                *skipped = 0;
                Some(n)
            }
            None => {
                seen.insert(key, (now, 0));
                Some(0)
            }
        }
    }
}

/// Encoded events waiting for the pump: frames latest-wins, the rest in order.
#[derive(Default)]
struct Outbox {
    frame: Option<SseEvent>,
    other: VecDeque<SseEvent>,
}

/// What the routes, the pump and the PC's commands share.
struct Core {
    available: bool,
    #[cfg(test)]
    loopback: bool,
    /// Tests: every address a start asked for, in order.
    #[cfg(test)]
    tried: Mutex<Vec<IpAddr>>,
    /// Tests: addresses whose bind fails as gone (not on this PC any more).
    #[cfg(test)]
    gone: Mutex<Vec<IpAddr>>,
    /// Tests: how far [`Core::now`] is ahead of the real clock.
    #[cfg(test)]
    skew: Mutex<Duration>,
    backend: Mutex<Option<BackendRef>>,
    emit: Mutex<Option<LanEmit>>,
    activity: Mutex<Option<LanActivity>>,
    /// Bounds the Activity lines of refused pairing steps and blocks.
    refusal_lines: Mutex<LineLimit>,
    assets: Mutex<Option<Arc<dyn RemoteAssets>>>,
    devices: Mutex<Devices>,
    pairing: Mutex<Pairing>,
    sessions: Mutex<Sessions>,
    challenges: Mutex<Challenges>,
    fails: Mutex<FailLimit>,
    clients: Mutex<Vec<Client>>,
    /// Each device's press rate and the press in flight ([`actions`]).
    limits: Mutex<actions::Limiter>,
    /// Each device's rate on the two screens routes.
    reads: Mutex<screens::Rate>,
    /// The action list a device last got, with when and for how long it is kept.
    actions: Mutex<Option<(Instant, Duration, Value)>>,
    /// Open streams, read without a lock by [`LanHost::tap`], and what runs when LAN view
    /// starts or stops wanting the live stream. Set through [`Core::streams_now`] only: the
    /// first stream and the last one leaving tell the backend, the release after
    /// [`RELEASE_GRACE`] (a phone that reconnects does not restart it).
    hold: crate::stream_hold::StreamHold,
    /// [`STREAM_IDLE`] (tests shorten it).
    stream_idle: Mutex<Duration>,
    /// Why the stream LAN view wants does not run ([`LanHost::stream_note`]).
    stream_note: Mutex<Option<&'static str>>,
    /// Appearance > Ship maker is Auto on this PC: events name the ship's maker
    /// ([`project::remote_event`]). Set by the backend at start and on every settings save.
    maker_auto: AtomicBool,
    outbox: Mutex<Outbox>,
    wake: Condvar,
    /// The bound address while listening.
    addr: Mutex<Option<SocketAddr>>,
}

impl Core {
    fn backend(&self) -> Option<Arc<dyn TelemetryBackend + Send + Sync>> {
        lock(&self.backend).as_ref().and_then(|w| w.upgrade())
    }

    fn emit(&self) {
        let e = lock(&self.emit).clone();
        if let Some(e) = e {
            let request = self.pending();
            e(LanEvent { request });
        }
    }

    fn pending(&self) -> Option<LanPairRequest> {
        lock(&self.pairing)
            .pending(self.now())
            .map(|p| LanPairRequest {
                request: p.request,
                name: p.name,
                check: p.check,
                from: p.from.to_string(),
            })
    }

    /// Drop every stream of a device (its connections close) and its sessions.
    fn end_device(&self, id: &str) {
        lock(&self.sessions).end_device(id);
        lock(&self.reads).forget(id);
        let held = lock(&self.limits).forget(id);
        actions::write_summaries(self, held.into_iter().collect());
        let mut c = lock(&self.clients);
        c.retain(|x| x.device != id);
        self.streams_now(c.len());
    }

    /// Tell a device's open pages, and no other device's, to ask `/api/me` now instead of at
    /// their next turn. The event says nothing itself: the answer is behind the signature.
    fn ask_again(&self, id: &str) {
        let e = SseEvent::named("me", "{}");
        for c in lock(&self.clients).iter().filter(|c| c.device == id) {
            // A stream that is gone: the pump drops it, the page asks when it is back.
            let _ = c.tx.send(&e);
        }
    }

    /// The number of open device streams is now `n`. The first one, and the last one going,
    /// ask the backend to start or let go of the live stream LAN view holds
    /// ([`LanHost::set_on_hold`]: the app runs `TelemetryBackend::telemetry_bridge_sync`, the
    /// telemetry bridge's rule), on a thread of its own: a caller may hold LAN view's locks.
    /// The release waits [`RELEASE_GRACE`] and is dropped when another change came meanwhile
    /// (a phone that came back, and maybe left again: its own release waits a full grace).
    fn streams_now(&self, n: usize) {
        self.hold.set(n);
    }

    fn end_all(&self) {
        lock(&self.sessions).clear();
        lock(&self.challenges).clear();
        lock(&self.clients).clear();
        self.streams_now(0);
        lock(&self.pairing).cancel(self.now());
        lock(&self.fails).clear();
        lock(&self.reads).clear();
        let held = lock(&self.limits).clear();
        actions::write_summaries(self, held);
        *lock(&self.actions) = None;
        *lock(&self.outbox) = Outbox::default();
    }

    fn blocked(&self, peer: IpAddr) -> Option<Reply> {
        let left = lock(&self.fails).wait_left(Instant::now(), peer)?;
        // Whole seconds, rounded up (never 0 while blocked).
        let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        Some(
            Reply::json(
                429,
                &json!({"error": "too_many_failures", "reason": "rate_limited", "retry_after": secs}),
            )
            .header("Retry-After", &secs.to_string()),
        )
    }

    /// One failure from `peer`; the Activity line when it starts a block (bounded like the
    /// refusal lines).
    fn fail(&self, peer: IpAddr) {
        if lock(&self.fails).fail(Instant::now(), peer) {
            self.refusal_line(
                peer,
                "blocked",
                &format!(
                    "LAN view: too many failed tries from a device at a {} address; it is refused for {} s",
                    address_class(peer),
                    auth::FAIL_BLOCK.as_secs()
                ),
                true,
            );
        }
    }

    /// An Activity line about a refusal from `peer`: at most one a minute per address class
    /// and `reason`, a few per address class and a few in all every 10 minutes
    /// ([`LineLimit`]), so nobody on the LAN can push the owner's history out of Activity.
    fn refusal_line(&self, peer: IpAddr, reason: &'static str, line: &str, warn: bool) {
        let class = address_class(peer);
        let take = lock(&self.refusal_lines).take(self.now(), (class, reason));
        if let Some(n) = take.total_summary {
            self.activity(
                &format!(
                    "LAN view: {n} more refused tries from devices on the network were not listed (at most {REFUSAL_TOTAL_LINES} lines in all every {} minutes)",
                    REFUSAL_CLASS_EVERY.as_secs() / 60
                ),
                true,
            );
        }
        if let Some(n) = take.summary {
            self.activity(
                &format!(
                    "LAN view: {n} more refused tries from devices at a {class} address were not listed (at most {REFUSAL_CLASS_LINES} lines every {} minutes)",
                    REFUSAL_CLASS_EVERY.as_secs() / 60
                ),
                true,
            );
        }
        let Some(skipped) = take.line else {
            return;
        };
        if skipped == 0 {
            self.activity(line, warn);
        } else {
            self.activity(
                &format!("{line} (and {skipped} more like it in the last minute)"),
                warn,
            );
        }
    }

    /// Now, for pairing and the Activity limits (tests move it ahead: [`LanHost::advance_clock`]).
    fn now(&self) -> Instant {
        Instant::now() + self.skew()
    }

    #[cfg(test)]
    fn skew(&self) -> Duration {
        *lock(&self.skew)
    }

    #[cfg(not(test))]
    fn skew(&self) -> Duration {
        Duration::ZERO
    }

    fn activity(&self, line: &str, warn: bool) {
        let a = lock(&self.activity).clone();
        if let Some(a) = a {
            a(line, warn);
        }
    }

    /// A refused pairing step: counted toward the address's request limit (every refusal but
    /// `busy`), an Activity line (the reason and the device's address class, never a code;
    /// bounded by [`LineLimit`]), and the reason for the device. The step that closed the
    /// window tells the PC's panel at once, and its warning is always written: it happens once
    /// per window, and windows open only from the PC.
    fn pairing_refused(&self, peer: IpAddr, step: &str, r: Refusal) -> Reply {
        if r.counts() {
            self.fail(peer);
        }
        let line = format!(
            "LAN view: a pairing {step} from a device at a {} address was refused: {}",
            address_class(peer),
            r.words()
        );
        if r == Refusal::LockedNow {
            self.activity(&line, true);
            self.emit();
        } else {
            self.refusal_line(
                peer,
                r.code(),
                &line,
                matches!(r, Refusal::BadCode | Refusal::BadRequest | Refusal::Locked),
            );
        }
        pairing_refused(r)
    }

    /// A signed request from a stream's page: that stream is alive ([`STREAM_IDLE`]).
    fn page_seen(&self, sid: &str) {
        let now = Instant::now();
        for c in lock(&self.clients).iter_mut().filter(|c| c.sid == sid) {
            c.seen = now;
        }
    }

    /// A signed request's device and session, or the constant refusal.
    fn authed(&self, req: &Request) -> Result<(String, String), Reply> {
        if let Some(r) = self.blocked(req.peer()) {
            return Err(r);
        }
        let now = Instant::now();
        let v = lock(&self.sessions).verify(
            now,
            req.header("authorization"),
            req.method(),
            req.path(),
            req.body(),
        );
        let ok = v.ok().filter(|(d, _)| lock(&self.devices).get(d).is_some());
        match ok {
            Some((device, sid)) => {
                lock(&self.devices).seen(&device, now_ms());
                Ok((device, sid))
            }
            None => {
                self.fail(req.peer());
                Err(unauthorized())
            }
        }
    }

    /// Hand an event to the pump (only while a stream is open: nothing is encoded for no
    /// one).
    fn offer(&self, e: &TelemetryEvent) {
        if self.hold.count() == 0 {
            return;
        }
        let auto = self.maker_auto.load(Ordering::SeqCst);
        let mut v = project::remote_event(e, auto);
        // When it was sent (this PC's clock, as `/api/me` gives it): a page that gets it late
        // (asleep, a dropped Wi-Fi) or twice plays no old alert (lib/remote/sound.ts).
        if !e.alerts.is_empty() {
            v["sent_ms"] = now_ms().into();
        }
        let (frame, other) = split_frame(v);
        let named = |v: Value| SseEvent::named("telemetry", &v.to_string());
        let mut o = lock(&self.outbox);
        if let Some(v) = other {
            if o.other.len() >= OUTBOX_MAX {
                o.other.pop_front();
            }
            o.other.push_back(named(v));
        }
        if let Some(v) = frame {
            o.frame = Some(named(v));
        }
        drop(o);
        self.wake.notify_one();
    }
}

/// A projected event in two parts: its frame (with the replay position and the context: the
/// latest wins, at most every [`FRAME_INTERVAL`]) and the rest that must all arrive in order
/// (link, Game.log view, alerts). A live frame that fired alerts and every replay frame go
/// through the frame cap too; an event without a frame is all "rest".
fn split_frame(mut v: Value) -> (Option<Value>, Option<Value>) {
    if v["frame"].is_null() {
        return (None, Some(v));
    }
    let alerts = v["alerts"].as_array().is_some_and(|a| !a.is_empty());
    if v["status"].is_null() && v["gamelog"].is_null() && !alerts {
        return (Some(v), None);
    }
    let rest = json!({
        "session": v["session"].clone(),
        "status": v["status"].take(),
        "frame": null,
        "replay": null,
        "alerts": std::mem::replace(&mut v["alerts"], json!([])),
        "gamelog": v["gamelog"].take(),
        "context": v["context"].clone(),
        "maker": v["maker"].clone(),
        "sent_ms": v["sent_ms"].take(),
    });
    (Some(v), Some(rest))
}

fn unauthorized() -> Reply {
    Reply::error(401, "unauthorized")
}

/// The answer to a refused pairing step: `403` with the reason ([`Refusal::code`]); `409` for
/// a window another device is pairing in.
fn pairing_refused(r: Refusal) -> Reply {
    match r {
        Refusal::Busy => Reply::json(409, &json!({"error": "pairing_busy", "reason": "busy"})),
        r => Reply::json(
            403,
            &json!({"error": "pairing_refused", "reason": r.code()}),
        ),
    }
}

/// An address as Activity names it: its private range only, never the address.
pub fn address_class(ip: IpAddr) -> &'static str {
    match ip {
        IpAddr::V4(v4) if v4.is_loopback() => "loopback",
        IpAddr::V4(v4) => match v4.octets() {
            [10, ..] => "10.x",
            [172, b, ..] if (16..=31).contains(&b) => "172.16-31.x",
            [192, 168, ..] => "192.168.x",
            _ => "non-private",
        },
        IpAddr::V6(_) => "IPv6",
    }
}

fn body_json(req: &Request) -> Option<Value> {
    if req.body().is_empty() {
        return Some(json!({}));
    }
    serde_json::from_slice::<Value>(req.body())
        .ok()
        .filter(Value::is_object)
}

fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// `POST /api/pair`.
fn pair(core: &Core, req: &Request) -> Reply {
    if let Some(r) = core.blocked(req.peer()) {
        return r;
    }
    let b = body_json(req).unwrap_or_default();
    let r = lock(&core.pairing).submit(
        core.now(),
        req.peer(),
        field(&b, "nonce"),
        field(&b, "name"),
        field(&b, "via"),
        field(&b, "proof"),
    );
    match r {
        Ok((request, server_nonce)) => {
            core.emit();
            Reply::json(
                200,
                &json!({"request": request, "server_nonce": server_nonce}),
            )
        }
        Err(r) => core.pairing_refused(req.peer(), "request", r),
    }
}

/// `POST /api/pair/wait`.
fn pair_wait(core: &Core, req: &Request) -> Reply {
    if let Some(r) = core.blocked(req.peer()) {
        return r;
    }
    let b = body_json(req).unwrap_or_default();
    let r = lock(&core.pairing).wait_from(
        core.now(),
        req.peer(),
        field(&b, "request"),
        field(&b, "proof"),
    );
    let (answer, served) = match r {
        Ok(a) => a,
        Err(r) => return core.pairing_refused(req.peer(), "poll", r),
    };
    // The first serve tells the PC's panel; the answer again to an address that already had
    // it (a replay: the device stops polling once answered) counts toward its limit, served.
    match served {
        Served::First => core.emit(),
        Served::Repeat => core.fail(req.peer()),
        Served::Quiet => {}
    }
    match answer {
        Wait::Waiting => Reply::json(200, &json!({"state": "waiting"})),
        Wait::Declined => Reply::json(200, &json!({"state": "declined"})),
        Wait::Accepted { device, wrap, tag } => Reply::json(
            200,
            &json!({"state": "accepted", "device": device, "wrap": wrap, "tag": tag}),
        ),
    }
}

/// `POST /api/session/challenge`: a fresh challenge for this address.
fn session_challenge(core: &Core, req: &Request) -> Reply {
    if let Some(r) = core.blocked(req.peer()) {
        return r;
    }
    match lock(&core.challenges).issue(Instant::now(), req.peer()) {
        Ok(c) => Reply::json(200, &json!({"challenge": c})),
        Err(_) => Reply::error(503, "unavailable").header("Retry-After", "1"),
    }
}

/// What a stale or unknown challenge gets: not a `401`, which tells the page its key is no
/// longer good.
fn stale_challenge() -> Reply {
    Reply::error(409, "challenge_stale")
}

/// `POST /api/session`. The challenge is taken before the MAC is checked: a captured body is
/// refused when sent again, with or without the right key.
fn session(core: &Core, req: &Request) -> Reply {
    if let Some(r) = core.blocked(req.peer()) {
        return r;
    }
    let b = body_json(req).unwrap_or_default();
    let (device, nonce, challenge, mac) = (
        field(&b, "device"),
        field(&b, "nonce"),
        field(&b, "challenge"),
        field(&b, "mac"),
    );
    let now = Instant::now();
    // Not counted as a failure: a challenge cannot be guessed, and a page whose challenge ran
    // out must not lock its own address out.
    if !lock(&core.challenges).take(now, req.peer(), challenge) {
        return stale_challenge();
    }
    let kd = if devices::valid_id(device) && pairing::valid_nonce(nonce) {
        match lock(&core.devices).key_of(device) {
            Ok(k) => k,
            // The keyring could not be read now: never a 401, on which the page forgets its key.
            Err(_) => return Reply::error(503, "unavailable"),
        }
    } else {
        None
    };
    let ok = kd.filter(|kd| {
        let want = auth::open_mac(kd, nonce, challenge);
        unhex(mac).is_some_and(|m| ct_eq(&want, &m))
    });
    let Some(kd) = ok else {
        core.fail(req.peer());
        return unauthorized();
    };
    let streaming: Vec<String> = lock(&core.clients)
        .iter()
        .filter(|c| c.device == device)
        .map(|c| c.sid.clone())
        .collect();
    match lock(&core.sessions).open(now, device, &kd, nonce, &streaming) {
        Ok((sid, server_nonce)) => {
            // It holds its key: the PC's answer to its pairing is no longer served.
            lock(&core.pairing).device_connected(device);
            Reply::json(200, &json!({"sid": sid, "server_nonce": server_nonce}))
        }
        Err(_) => Reply::error(503, "unavailable"),
    }
}

/// `GET /api/events`: the window's events as a device gets them.
fn events(core: &Core, req: &Request, tx: SseSender) -> Result<(), Reply> {
    let (device, sid) = core.authed(req)?;
    let mut clients = lock(&core.clients);
    if clients.iter().filter(|c| c.device == device).count() >= STREAMS_PER_DEVICE {
        return Err(Reply::error(429, "too_many_streams"));
    }
    // What a window gets when it joins: the link, the context and the Game.log view now.
    if let Some(e) = core
        .backend()
        .and_then(|b| b.telemetry_host().current_event())
    {
        let _ = tx.send(&SseEvent::named(
            "telemetry",
            &project::remote_event(&e, core.maker_auto.load(Ordering::SeqCst)).to_string(),
        ));
    }
    clients.push(Client {
        device,
        sid,
        tx,
        seen: Instant::now(),
    });
    core.streams_now(clients.len());
    Ok(())
}

/// `POST /api/c/<name>`: a served read-only view.
fn command(core: &Core, name: &str, req: &Request) -> Reply {
    match core.authed(req) {
        Ok((_, sid)) => core.page_seen(&sid),
        Err(r) => return r,
    }
    let Some(args) = body_json(req) else {
        return Reply::error(400, "bad_body");
    };
    let Some(b) = core.backend() else {
        return Reply::error(503, "unavailable");
    };
    match serve(b.as_ref(), name, &args) {
        Ok(v) => Reply::json(200, &v),
        Err(code) => Reply::error(409, code),
    }
}

/// One served command through its projection. Errors become a fixed code (a message can
/// name a file on the PC).
pub fn serve(
    b: &(dyn TelemetryBackend + Send + Sync),
    name: &str,
    args: &Value,
) -> Result<Value, &'static str> {
    let fail = |_| "failed";
    let to = |v: Result<Value, serde_json::Error>| v.map_err(|_| "failed");
    Ok(match name {
        "telemetry_status" => {
            let mut v = project::remote_status(&b.telemetry_status().map_err(fail)?);
            // Why the PC does not stream for the device, when it cannot start by itself.
            v["lan_note"] = b.telemetry_host().lan().stream_note().into();
            v
        }
        "telemetry_missions" => project::missions(to(serde_json::to_value(
            b.telemetry_missions().map_err(fail)?,
        ))?),
        "telemetry_mission_cooldowns" => project::scrub(to(serde_json::to_value(
            b.telemetry_mission_cooldowns().map_err(fail)?,
        ))?),
        "telemetry_sessions" => project::scrub(to(serde_json::to_value(
            b.telemetry_sessions().map_err(fail)?,
        ))?),
        "telemetry_usage" => project::scrub(to(serde_json::to_value(
            b.telemetry_usage().map_err(fail)?,
        ))?),
        "telemetry_history" => {
            let req: TelemetryHistoryRequest = args
                .get("req")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value(v.clone()))
                .transpose()
                .map_err(|_| "bad_body")?
                .unwrap_or_default();
            project::scrub(to(serde_json::to_value(
                b.telemetry_history(req).map_err(fail)?,
            ))?)
        }
        "telemetry_control_states" => project::scrub(to(serde_json::to_value(
            b.telemetry_control_states().map_err(fail)?,
        ))?),
        _ => return Err("not_served"),
    })
}

fn routes(core: &Arc<Core>) -> Router {
    let mut r = Router::new();
    let files = lock(&core.assets)
        .clone()
        .map(|a| assets::routes(a.as_ref()))
        .unwrap_or_default();
    for f in files {
        let cache = if f.immutable {
            "public, max-age=31536000, immutable"
        } else {
            "no-store"
        };
        let (bytes, ct) = (f.bytes.clone(), f.content_type.clone());
        r = r.get(&f.route, move |_| {
            Reply::bytes(200, &ct, bytes.as_ref().clone()).header("Cache-Control", cache)
        });
    }
    let c = core.clone();
    r = r.post_json("/api/pair", PAIR_BODY_MAX, move |req| pair(&c, req));
    let c = core.clone();
    r = r.post_json("/api/pair/wait", PAIR_BODY_MAX, move |req| {
        pair_wait(&c, req)
    });
    let c = core.clone();
    r = r.post_json("/api/session/challenge", PAIR_BODY_MAX, move |req| {
        session_challenge(&c, req)
    });
    let c = core.clone();
    r = r.post_json("/api/session", PAIR_BODY_MAX, move |req| session(&c, req));
    let c = core.clone();
    r = r.sse("/api/events", move |req, tx| events(&c, req, tx));
    let c = core.clone();
    r = r.post_json("/api/me", PAIR_BODY_MAX, move |req| actions::me(&c, req));
    let c = core.clone();
    r = r.post_json("/api/c/telemetry_actions", PAIR_BODY_MAX, move |req| {
        actions::list(&c, req)
    });
    let c = core.clone();
    r = r.post_json("/api/c/telemetry_trigger", PAIR_BODY_MAX, move |req| {
        actions::press(&c, req)
    });
    let c = core.clone();
    r = r.post_json(screens::SCREENS_ROUTE, PAIR_BODY_MAX, move |req| {
        screens::screens(&c, req)
    });
    let c = core.clone();
    r = r.post_json(screens::SIGNALS_ROUTE, BODY_MAX, move |req| {
        screens::values(&c, req)
    });
    let c = core.clone();
    r = r.post_json(sounds::SOUND_ROUTE, PAIR_BODY_MAX, move |req| {
        sounds::sound(&c, req)
    });
    for name in project::REMOTE_SERVED {
        let c = core.clone();
        r = r.post_json(&format!("/api/c/{name}"), BODY_MAX, move |req| {
            command(&c, name, req)
        });
    }
    // No `on_refused` hook: what the guard and the body rules refuse is not a failed proof.
    r
}

/// The event pump: sends what [`Core::offer`] queued, frames at most every
/// [`FRAME_INTERVAL`], a comment line every [`HEARTBEAT`]; drops streams whose client went
/// away, whose session ended or whose page sent nothing for [`STREAM_IDLE`]. It holds no
/// backend: it can only send encoded events.
fn pump(core: Arc<Core>, stop: Arc<AtomicBool>) {
    let mut last_frame = Instant::now() - FRAME_INTERVAL;
    let mut last_beat = Instant::now();
    let beat = SseEvent::comment("keep-alive");
    while !stop.load(Ordering::SeqCst) {
        let (other, frame) = {
            let g = lock(&core.outbox);
            let (mut g, _) = core
                .wake
                .wait_timeout(g, FRAME_INTERVAL)
                .unwrap_or_else(PoisonError::into_inner);
            let other: Vec<SseEvent> = g.other.drain(..).collect();
            let frame = (last_frame.elapsed() >= FRAME_INTERVAL)
                .then(|| g.frame.take())
                .flatten();
            (other, frame)
        };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let mut out = other;
        if let Some(f) = frame {
            out.push(f);
            last_frame = Instant::now();
        }
        if last_beat.elapsed() >= HEARTBEAT {
            out.push(beat.clone());
            last_beat = Instant::now();
        }
        let now = Instant::now();
        let idle = *lock(&core.stream_idle);
        // Refused presses counted, not listed: their summary once a window is over.
        let held = lock(&core.limits).due(now, false);
        actions::write_summaries(&core, held);
        let mut sessions = lock(&core.sessions);
        let mut clients = lock(&core.clients);
        clients.retain(|c| {
            if !sessions.alive(now, &c.sid)
                || c.tx.is_closed()
                || now.saturating_duration_since(c.seen) > idle
            {
                return false;
            }
            sessions.touch(now, &c.sid);
            out.iter().all(|e| c.tx.send(e).is_ok())
        });
        core.streams_now(clients.len());
    }
}

/// A running server and its pump. Dropping it stops both, frees the port and ends every
/// session, stream and pairing window.
struct Live {
    requested: (IpAddr, u16),
    server: LanServer,
    stop: Arc<AtomicBool>,
    pump: Option<JoinHandle<()>>,
    core: Arc<Core>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.core.wake.notify_all();
        self.core.end_all();
        self.server.stop();
        if let Some(p) = self.pump.take() {
            let _ = p.join();
        }
        *lock(&self.core.addr) = None;
    }
}

fn start(core: &Arc<Core>, ip: IpAddr, port: u16) -> Result<Live, LanError> {
    #[cfg(test)]
    {
        lock(&core.tried).push(ip);
        if lock(&core.gone).contains(&ip) {
            return Err(LanError::AddressGone);
        }
    }
    let config = Config::new(ip, port);
    let router = routes(core);
    #[cfg(test)]
    let server = if core.loopback {
        LanServer::start_loopback(config, router)
    } else {
        LanServer::start(config, router)
    };
    #[cfg(not(test))]
    let server = LanServer::start(config, router);
    let mut server = server?;
    let stop = Arc::new(AtomicBool::new(false));
    let (c, s) = (core.clone(), stop.clone());
    match std::thread::Builder::new()
        .name("lan-pump".into())
        .spawn(move || pump(c, s))
    {
        Ok(h) => {
            *lock(&core.addr) = Some(server.addr());
            Ok(Live {
                requested: (ip, port),
                server,
                stop,
                pump: Some(h),
                core: core.clone(),
            })
        }
        Err(source) => {
            server.stop();
            Err(LanError::Listen { port, source })
        }
    }
}

/// What a [`LanHost::sync`] changed, for Activity (never a request).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanChange {
    Started { port: u16 },
    Stopped { port: u16 },
    Failed { error: String },
}

impl LanChange {
    /// The Activity line: the port only, never an address.
    pub fn activity_line(&self) -> String {
        match self {
            Self::Started { port } => format!("LAN view: listening (port {port})"),
            Self::Stopped { port } => format!("LAN view: stopped (port {port})"),
            Self::Failed { error } => format!("LAN view: not started: {error}"),
        }
    }

    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrKind {
    PortInUse,
    AddressGone,
    NoAddress,
    Other,
}

struct StartError {
    text: String,
    kind: ErrKind,
}

#[derive(Default)]
struct Inner {
    live: Option<Live>,
    error: Option<StartError>,
    closed: bool,
    /// The address last asked for (listening on it, or it failed there).
    picked: Option<IpAddr>,
}

impl Inner {
    #[must_use]
    fn stop(&mut self, out: &mut Vec<LanChange>) -> Option<Live> {
        let l = self.live.take()?;
        out.push(LanChange::Stopped {
            port: l.server.port(),
        });
        Some(l)
    }
}

/// Starts and stops the LAN server and owns pairing, devices and sessions. Cheap to clone
/// (shared state).
#[derive(Clone)]
pub struct LanHost {
    core: Arc<Core>,
    inner: Arc<Mutex<Inner>>,
    ops: Arc<Mutex<()>>,
    finder: Arc<Mutex<AddressFinder>>,
}

impl Default for LanHost {
    fn default() -> Self {
        Self::with_availability(LAN_AVAILABLE)
    }
}

impl LanHost {
    /// Available or not whatever the build (tests); the app uses [`LanHost::default`].
    pub fn with_availability(available: bool) -> Self {
        let tokens: Arc<dyn TokenStore> = Arc::new(crate::tokens::MemoryStore::default());
        Self {
            core: Arc::new(Core {
                available,
                #[cfg(test)]
                loopback: false,
                #[cfg(test)]
                tried: Mutex::default(),
                #[cfg(test)]
                gone: Mutex::default(),
                #[cfg(test)]
                skew: Mutex::default(),
                backend: Mutex::default(),
                emit: Mutex::default(),
                activity: Mutex::default(),
                refusal_lines: Mutex::default(),
                assets: Mutex::default(),
                devices: Mutex::new(Devices::new(None, tokens)),
                pairing: Mutex::default(),
                sessions: Mutex::default(),
                challenges: Mutex::default(),
                fails: Mutex::default(),
                clients: Mutex::default(),
                limits: Mutex::default(),
                reads: Mutex::default(),
                actions: Mutex::default(),
                hold: crate::stream_hold::StreamHold::new("lan-stream-hold"),
                stream_note: Mutex::default(),
                stream_idle: Mutex::new(STREAM_IDLE),
                maker_auto: AtomicBool::new(false),
                outbox: Mutex::default(),
                wake: Condvar::new(),
                addr: Mutex::default(),
            }),
            inner: Arc::default(),
            ops: Arc::default(),
            finder: Arc::new(Mutex::new(Arc::new(default_route_ipv4))),
        }
    }

    /// Tests: where an automatic pick finds this PC's address.
    #[cfg(test)]
    pub fn set_finder(&self, f: AddressFinder) {
        *lock(&self.finder) = f;
    }

    /// This PC's address on its default route, now (asked again at every start).
    pub fn find_address(&self) -> Option<IpAddr> {
        let f = lock(&self.finder).clone();
        f()
    }

    /// The last start failed because the address is not on this PC (any more).
    pub fn address_gone(&self) -> bool {
        lock(&self.inner)
            .error
            .as_ref()
            .is_some_and(|e| e.kind == ErrKind::AddressGone)
    }

    /// Tests: an available host whose server binds 127.0.0.1 (feature `test-loopback`).
    #[cfg(test)]
    pub fn loopback_for_tests() -> Self {
        let mut h = Self::with_availability(true);
        Arc::get_mut(&mut h.core).expect("new").loopback = true;
        h
    }

    /// Tests: a bind on `ip` fails as if the address had left this PC.
    #[cfg(test)]
    pub fn gone_for_tests(&self, ip: IpAddr) {
        lock(&self.core.gone).push(ip);
    }

    /// Tests: pairing and the Activity limits see the clock `d` later from now on.
    #[cfg(test)]
    pub fn advance_clock(&self, d: Duration) {
        *lock(&self.core.skew) += d;
    }

    /// Tests: every address a start asked for, in order.
    #[cfg(test)]
    pub fn tried_for_tests(&self) -> Vec<IpAddr> {
        lock(&self.core.tried).clone()
    }

    pub fn available(&self) -> bool {
        self.core.available
    }

    /// Where the device list and the master secret live (the real backend: `lan-devices.json`
    /// in the config folder and the OS keyring). Default: memory.
    pub fn set_store(&self, file: Option<PathBuf>, tokens: Arc<dyn TokenStore>) {
        *lock(&self.core.devices) = Devices::new(file, tokens);
    }

    pub fn set_assets(&self, a: Arc<dyn RemoteAssets>) {
        *lock(&self.core.assets) = Some(a);
    }

    pub fn set_emitter(&self, e: LanEmit) {
        *lock(&self.core.emit) = Some(e);
    }

    /// What runs when LAN view starts or stops wanting the live stream (a device's event
    /// stream opened first, or the last one closed).
    pub fn set_on_hold(&self, f: LanHold) {
        self.core.hold.set_hook(f);
    }

    /// Where the host's own Activity lines go (the app: the backend's Activity).
    pub fn set_activity(&self, a: LanActivity) {
        *lock(&self.core.activity) = Some(a);
    }

    /// Appearance > Ship maker is Auto (or not): from the next event on, devices get the ship's
    /// maker in each event, or `null` (docs/plans/specs/maker-theme.md).
    pub fn set_maker_auto(&self, on: bool) {
        self.core.maker_auto.store(on, Ordering::SeqCst);
    }

    /// Whether events name the ship's maker ([`Self::set_maker_auto`]).
    pub fn maker_auto(&self) -> bool {
        self.core.maker_auto.load(Ordering::SeqCst)
    }

    pub fn attach_backend(&self, b: BackendRef) {
        *lock(&self.core.backend) = Some(b);
    }

    /// The telemetry host's tap: every event a window gets, projected for the devices.
    pub fn tap(&self) -> LanTap {
        LanTap(Arc::downgrade(&self.core))
    }

    /// `Some(addr)`: listen there (kept when already listening on it). `None`: stop. Never
    /// listens in a build without LAN view.
    pub fn sync(&self, want: Option<(IpAddr, u16)>) -> Vec<LanChange> {
        let _ops = lock(&self.ops);
        let mut out = Vec::new();
        let mut g = lock(&self.inner);
        let want = want.filter(|_| !g.closed && self.core.available);
        let Some((ip, port)) = want else {
            let old = g.stop(&mut out);
            g.error = None;
            g.picked = None;
            drop(g);
            drop(old);
            return out;
        };
        g.picked = Some(ip);
        if g.live.as_ref().is_some_and(|l| l.requested == (ip, port)) {
            return out;
        }
        let old = g.stop(&mut out);
        // The old server goes first: the same port may be asked for on another address.
        drop(old);
        match start(&self.core, ip, port) {
            Ok(l) => {
                out.push(LanChange::Started {
                    port: l.server.port(),
                });
                g.live = Some(l);
                g.error = None;
            }
            Err(e) => {
                let kind = match e {
                    LanError::PortInUse { .. } => ErrKind::PortInUse,
                    LanError::AddressGone => ErrKind::AddressGone,
                    _ => ErrKind::Other,
                };
                // Never an address in a line that reaches Activity.
                let text = match e {
                    LanError::BindNotAllowed { .. } => {
                        "The picked address is not a private address of this PC.".to_owned()
                    }
                    e => e.to_string(),
                };
                if g.error.as_ref().is_none_or(|old| old.text != text) {
                    out.push(LanChange::Failed {
                        error: text.clone(),
                    });
                }
                g.error = Some(StartError { text, kind });
            }
        }
        drop(g);
        self.core.emit();
        out
    }

    /// It should listen but cannot (no usable automatic address, a refused port or address):
    /// stopped, shown with `reason`, noted once.
    pub fn refuse(&self, reason: &str) -> Vec<LanChange> {
        let _ops = lock(&self.ops);
        let mut out = Vec::new();
        let mut g = lock(&self.inner);
        let old = g.stop(&mut out);
        g.picked = None;
        if !g.closed {
            if g.error.as_ref().is_none_or(|e| e.text != reason) {
                out.push(LanChange::Failed {
                    error: reason.to_owned(),
                });
            }
            g.error = Some(StartError {
                text: reason.to_owned(),
                kind: if reason == NO_NETWORK || reason == NOT_PRIVATE {
                    ErrKind::NoAddress
                } else {
                    ErrKind::Other
                },
            });
        }
        drop(g);
        drop(old);
        out
    }

    /// The app quits: the server stops and never starts again.
    pub fn shutdown(&self) {
        let mut g = lock(&self.inner);
        g.closed = true;
        let old = g.live.take();
        drop(g);
        drop(old);
    }

    /// The bound address while listening.
    pub fn addr(&self) -> Option<SocketAddr> {
        *lock(&self.core.addr)
    }

    pub fn open_streams(&self) -> usize {
        self.core.hold.count()
    }

    /// LAN view wants the live stream: it listens and a paired device has its event stream
    /// open, or the last one closed less than the grace ago ([`crate::stream_hold`]). The
    /// backend then streams with the Live telemetry page closed, as for the telemetry bridge
    /// (`TelemetryBackend::telemetry_bridge_sync`).
    pub fn wants_stream(&self) -> bool {
        self.addr().is_some() && self.core.hold.held()
    }

    /// Why the live stream LAN view wants does not run, for the paired page (`None`: it runs,
    /// or nothing wants it). Set by the backend's sync.
    pub fn stream_note(&self) -> Option<&'static str> {
        *lock(&self.core.stream_note)
    }

    pub fn set_stream_note(&self, note: Option<&'static str>) {
        *lock(&self.core.stream_note) = note;
    }

    /// Tests: how long the stream is kept after the last device's stream closed.
    #[cfg(test)]
    pub fn set_release_grace(&self, d: Duration) {
        self.core.hold.set_grace(d);
    }

    /// Tests: how long a stream may go without a request from its page.
    #[cfg(test)]
    pub fn set_stream_idle(&self, d: Duration) {
        *lock(&self.core.stream_idle) = d;
    }

    pub fn status(&self, settings: LanSettings, telemetry_on: bool) -> LanStatus {
        let (addr, err, picked) = {
            let g = lock(&self.inner);
            (
                g.live.as_ref().map(|l| l.server.addr()),
                g.error.as_ref().map(|e| (e.text.clone(), e.kind)),
                g.picked,
            )
        };
        let address_source = if settings.bind.is_some() {
            LanAddressSource::Manual
        } else {
            LanAddressSource::Automatic
        };
        // The bound address, else the one last asked for (nothing listens: the card says
        // "Address", not "in use"), else a typed one (even one `want` refused).
        let address = addr
            .map(|a| a.ip())
            .or(picked)
            .map(|ip| ip.to_string())
            .or_else(|| settings.bind.clone());
        let state = match (&addr, &err) {
            _ if !settings.enabled => LanState::Off,
            (Some(_), _) => LanState::Listening,
            (None, Some((_, ErrKind::PortInUse))) => LanState::PortInUse,
            (None, Some((_, ErrKind::AddressGone))) => LanState::AddressGone,
            _ if !telemetry_on => LanState::WaitingForTelemetry,
            (None, Some((_, ErrKind::NoAddress))) => LanState::NoAddress,
            (None, Some((_, ErrKind::Other))) => LanState::Failed,
            (None, None) => LanState::Off,
        };
        let connected: Vec<String> = lock(&self.core.clients)
            .iter()
            .map(|c| c.device.clone())
            .collect();
        let devices = lock(&self.core.devices)
            .list()
            .into_iter()
            .map(|d| LanDevice {
                connected: connected.contains(&d.id),
                id: d.id,
                name: d.name,
                added_ms: d.added_ms,
                last_seen_ms: d.last_seen_ms,
                allow_actions: d.allow_actions,
                screens: d.screens,
                screen: d.screen,
                paired_by: d.paired_by,
            })
            .collect();
        let pairing = addr.and_then(|a| self.pairing_at(a));
        // How the last window ended, while no window is open (the panel's "Code expired").
        let pair_ended = addr
            .and_then(|_| lock(&self.core.pairing).ended_shown(self.core.now()))
            .and_then(|e| match e {
                Ended::TimedOut => Some("expired".to_owned()),
                Ended::TooManyBad => Some("locked".to_owned()),
                _ => None,
            });
        LanStatus {
            available: true,
            settings,
            state,
            address,
            address_source,
            url: addr.map(|a| format!("http://{a}/")),
            error: err.map(|(t, _)| t),
            telemetry_on,
            devices,
            max_devices: devices::MAX_DEVICES as u32,
            pairing,
            pair_ended,
            request: self.core.pending(),
            streams: self.open_streams() as u32,
            never_served: NEVER_SERVED.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// The open pairing window as the PC's card shows it, served at `a`.
    fn pairing_at(&self, a: SocketAddr) -> Option<LanPairing> {
        let now = self.core.now();
        let o = lock(&self.core.pairing).opened(now)?;
        let left = o.expires.saturating_duration_since(now).as_millis() as u64;
        Some(LanPairing {
            url: format!("http://{a}/#q={}", o.secret),
            plain_url: format!("http://{a}/"),
            code: format!("{}-{}", &o.code[..4], &o.code[4..]),
            expires_ms: now_ms() + left,
        })
    }

    /// The QR code of the open pairing window's URL (`LanPairing::url`), drawn for the window
    /// open now; `None` while not listening or no window is open (closed, expired, cancelled,
    /// used). A new window gets a new secret and so a new code.
    pub fn pair_qr(&self) -> Option<LanPairQr> {
        let p = self.pairing_at(self.addr()?)?;
        Some(LanPairQr {
            svg: qr::svg(&p.url)?,
            expires_ms: p.expires_ms,
        })
    }

    /// Open a pairing window (only while listening, with room for a device).
    pub fn pair_begin(&self) -> Result<(), AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        if self.addr().is_none() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "LAN view is not listening, so no device can pair now.",
            ));
        }
        if lock(&self.core.devices).is_full() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                format!(
                    "{} devices are paired already; remove one first.",
                    devices::MAX_DEVICES
                ),
            ));
        }
        // Checked and opened under one lock: a device that asked a moment ago is not dropped.
        let opened = lock(&self.core.pairing).open_unless_waiting(self.core.now());
        match opened {
            Ok(_) => {}
            Err(OpenRefused::Waiting) => {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "A device is waiting to pair: accept or decline it first.",
                ));
            }
            Err(OpenRefused::Failed(e)) => return Err(AppError::new(ErrorCode::Internal, e)),
        }
        self.core.emit();
        Ok(())
    }

    /// "New code": replace the open window (or open one after it ran out) with a fresh one.
    /// Refused while a device waits for the PC's answer: Accept or Decline it first (the
    /// check and the replacement are one step, [`Pairing::open_unless_waiting`]).
    pub fn pair_renew(&self) -> Result<(), AppError> {
        self.pair_begin()
    }

    pub fn pair_cancel(&self) {
        lock(&self.core.pairing).cancel(self.core.now());
        self.core.emit();
    }

    /// The PC's Accept or Decline. `Ok(Some(name))`: paired, with screens off.
    pub fn pair_decide(&self, request: &str, accept: bool) -> Result<Option<String>, AppError> {
        self.pair_decide_with(request, accept, false)
            .map(|p| p.map(|(name, _)| name))
    }

    /// [`Self::pair_decide`], with the pairing question's "Show screens on this device"; the
    /// device's name and whether its screens are on now.
    pub fn pair_decide_with(
        &self,
        request: &str,
        accept: bool,
        screens: bool,
    ) -> Result<Option<(String, bool)>, AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        let devices = &self.core.devices;
        let mut shown = false;
        let r = lock(&self.core.pairing).decide(self.core.now(), request, accept, |name, via| {
            let mut d = lock(devices);
            let dev = d.add(name, via.as_str(), now_ms())?;
            match d.key_for_new(&dev.id) {
                Ok(k) => {
                    // Not saved: it stays off, and the device list shows that.
                    shown = screens && d.set_screens(&dev.id, true).is_ok();
                    Ok((dev.id, k))
                }
                Err(e) => {
                    let _ = d.remove(&dev.id);
                    Err(e)
                }
            }
        });
        self.core.emit();
        r.map(|name| name.map(|n| (n, shown)))
            .map_err(|e| AppError::new(ErrorCode::Invalid, e))
    }

    /// Flip a device's "Screens on this device" switch (only from the PC). It is read again at
    /// every request, so turning it off counts at once. The Activity line, when it changed.
    pub fn device_screens(&self, id: &str, on: bool) -> Result<Option<String>, AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        let r = {
            let mut d = lock(&self.core.devices);
            let before = d.get(id);
            d.set_screens(id, on).map(|found| (found, before))
        };
        self.core.emit();
        match r {
            Err(e) => Err(AppError::new(ErrorCode::Internal, e)),
            Ok((true, Some(b))) => Ok((b.screens != on).then(|| {
                let word = if on { "on" } else { "off" };
                format!("LAN view: screens turned {word} for {}", b.name)
            })),
            Ok(_) => Err(AppError::new(ErrorCode::NotFound, "No such device.")),
        }
    }

    /// Set a device's cockpit screen (only from the PC); `None`: the device chooses. The device
    /// opens it at once when its page is connected ([`Core::ask_again`]), else when it comes back
    /// (`/api/me`); the same screen again is a new "open it now". Refused for a screen a device
    /// cannot open and while the device's screens are off. The Activity line.
    pub fn device_screen(&self, id: &str, screen: Option<String>) -> Result<String, AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        let missing = || AppError::new(ErrorCode::NotFound, "No such device.");
        if let Some(s) = &screen {
            let doc = self.core.backend().and_then(|b| b.telemetry_cockpit_doc());
            if !screens::offered(doc.as_ref(), s) {
                return Err(AppError::new(ErrorCode::Invalid, SCREEN_NOT_OFFERED));
            }
        }
        let r = {
            let mut d = lock(&self.core.devices);
            if screen.is_some() && !d.get(id).ok_or_else(missing)?.screens {
                return Err(AppError::new(ErrorCode::Invalid, SCREENS_ARE_OFF));
            }
            d.set_screen(id, screen)
        };
        let d = r
            .map_err(|e| AppError::new(ErrorCode::Internal, e))?
            .ok_or_else(missing)?;
        self.core.ask_again(id);
        self.core.emit();
        Ok(if d.screen.is_some() {
            format!("LAN view: cockpit screen set for {}", d.name)
        } else {
            format!("LAN view: {} chooses its cockpit screen", d.name)
        })
    }

    /// Rename a device or flip its "Allow actions" switch (only from the PC: no route on the
    /// LAN changes it). Turning actions off ends the device's sessions and streams at once, so
    /// its next press is refused and the page opens a fresh session. The Activity lines of what
    /// changed (names only), for the caller to write.
    pub fn device_update(
        &self,
        id: &str,
        name: Option<&str>,
        allow_actions: Option<bool>,
    ) -> Result<Vec<String>, AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        let (before, after) = {
            let mut d = lock(&self.core.devices);
            let before = d.get(id);
            let found = match d.update(id, name, allow_actions) {
                Ok(f) => f,
                Err(e) => {
                    // A revoke stays in effect in memory (Devices::update fails closed), so its
                    // sessions end now too, the same as device_remove, before the error.
                    let revoked = allow_actions == Some(false)
                        && before.as_ref().is_some_and(|b| b.allow_actions);
                    drop(d);
                    if revoked {
                        self.core.end_device(id);
                        self.core.emit();
                    }
                    return Err(AppError::new(ErrorCode::Internal, e));
                }
            };
            if !found {
                return Err(AppError::new(ErrorCode::NotFound, "No such device."));
            }
            (before, d.get(id))
        };
        let mut lines = Vec::new();
        if let (Some(b), Some(a)) = (before, after) {
            if b.name != a.name {
                lines.push(format!("LAN view: renamed {} to {}", b.name, a.name));
            }
            if b.allow_actions != a.allow_actions {
                lines.push(if a.allow_actions {
                    format!("LAN view: actions allowed from {}", a.name)
                } else {
                    format!("LAN view: actions turned off for {}", a.name)
                });
                if !a.allow_actions {
                    self.core.end_device(id);
                }
            }
        }
        self.core.emit();
        Ok(lines)
    }

    /// Remove a device: its sessions and streams end now. `Ok(Some(name))` when it was there.
    /// A failed save still ends them: the device is already gone from memory
    /// ([`devices::Devices::remove`] fails closed), so its open streams must not keep running.
    /// The error then says so ([`REMOVE_UNSAVED`]) and Activity gets the line; the next write
    /// of the device list saves the removal.
    pub fn device_remove(&self, id: &str) -> Result<Option<String>, AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        let removed = lock(&self.core.devices).remove(id);
        self.core.end_device(id);
        self.core.emit();
        removed.map_err(|e| {
            self.core.activity(
                &format!(
                    "LAN view: removed {} for now; {}, so it comes back after a restart",
                    e.name, e.error
                ),
                true,
            );
            AppError::new(ErrorCode::Internal, REMOVE_UNSAVED)
        })
    }

    /// Remove every device and replace the master secret. Returns how many there were.
    pub fn devices_clear(&self) -> Result<usize, AppError> {
        if !self.core.available {
            return Err(not_available());
        }
        let n = lock(&self.core.devices)
            .clear()
            .map_err(|e| AppError::new(ErrorCode::Internal, e))?;
        lock(&self.core.sessions).clear();
        lock(&self.core.challenges).clear();
        lock(&self.core.clients).clear();
        lock(&self.core.reads).clear();
        let held = lock(&self.core.limits).clear();
        actions::write_summaries(&self.core, held);
        self.core.streams_now(0);
        lock(&self.core.pairing).cancel(self.core.now());
        self.core.emit();
        Ok(n)
    }
}

/// A device removed in memory whose removal could not be written (the card shows it beside the
/// device list).
pub const REMOVE_UNSAVED: &str =
    "Removed for now; the list could not be saved, so it returns after a restart.";

/// `lan_device_screen` with a screen a device cannot open.
pub const SCREEN_NOT_OFFERED: &str = "A device cannot open this screen: it is not there any more, or it is from a pack (duplicate it in the Designer first).";
/// `lan_device_screen` for a device that shows no screens.
pub const SCREENS_ARE_OFF: &str = "Turn on Screens on this device first.";

/// What a paired device never gets, for the PC's card.
pub const NEVER_SERVED: &[&str] = &[
    "the game telemetry passphrase",
    "file paths on this PC",
    "your wallet balance and your player name",
    "People and other players' handles",
    "recordings, settings, Activity and USER.cfg",
    "Start, Stop or Record (the PC reads the game by itself only while Live telemetry is on and a paired device has its page open)",
    "game actions, unless you allow them for one device",
    "dangerous game actions (self destruct, eject...)",
];
