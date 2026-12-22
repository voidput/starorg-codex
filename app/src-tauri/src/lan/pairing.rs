//! The pairing window (docs/plans/specs/telemetry-lan-view.md, "Pairing protocol").
//!
//! Opened only from the PC: 120 s, one device. The PC shows a URL whose fragment carries a
//! 16-byte secret `S` (for a QR code; a fragment is never sent by a browser) and an 8-symbol
//! code `C` to type. The pairing key `P` is `S`, or `C` stretched ([`stretch_code`]).
//!
//! 1. Device -> `POST /api/pair {nonce, name, via, proof}` with
//!    `proof = HMAC(P, "pair|" + nonce + "|" + name)`.
//! 2. The PC answers `{request, server_nonce}`; both sides show the check number
//!    `HMAC(P, "check|" + nonce + "|" + server_nonce)` as 4 digits. The PC asks the player:
//!    Accept or Decline. Confirmation is always needed.
//! 3. Device -> `POST /api/pair/wait {request, proof}` with `proof = HMAC(P, "wait|" +
//!    request)` until decided (the request id travels in plain HTTP; only a holder of `P`
//!    can poll with it). On Accept it gets
//!    `{device, wrap, tag}`, with `wrap = K_d XOR HMAC(P, "wrap|" + nonce + "|" +
//!    server_nonce + "|" + device)` and `tag = HMAC(K_d, "tag|" + device)`; the window closes.
//!
//! A refusal carries a reason ([`Refusal`]): no window open, a wrong code (or malformed body),
//! and, only for a proof made with the code of a window that ended lately, how that window
//! ended (expired or replaced, cancelled, closed after wrong codes). A poll of an ended
//! window's request hears how it ended only with its wait proof. A guesser hears "wrong code"
//! or "no window", and `locked` only from the one wrong try that closed the window. Five bad
//! proofs, or three from one address, close the window. Every refusal but `Busy` counts
//! toward the per-address request limit (a replay of a captured body after its window ended
//! too: its first tries still hear how the window ended). While a device waits for the PC,
//! bad proofs are refused without closing it. Only a valid proof learns that another device
//! is waiting (`Busy`).
//!
//! The PC's Accept or Decline ends the window at once (no live QR after it); the answer is
//! kept with the ended window and served to every poll with the wait proof for
//! [`DECISION_KEPT`] (even when a new code or a Cancel came in between), until the accepted
//! device opens its first session ([`Pairing::device_connected`]). Not served just once: the
//! request id and its wait proof travel in plain HTTP, so a replayed poll must not take the
//! answer away from the device. A replay learns nothing from it: `wrap` is `K_d` masked with
//! a pad only a holder of `P` can make, and `tag` is keyed with `K_d`. Only the first serve
//! tells the PC's panel; the answer served again to an address that already had it counts
//! toward that address's request limit ([`Served`]: the device stops polling once answered).

use super::devices::clean_name;
use starorg_lan::crypto::{
    b64url, ct_eq, hex, hmac_sha256, new_code, random_bytes, stretch_code, unhex,
};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// How long a pairing window stays open.
pub const WINDOW: Duration = Duration::from_secs(120);
/// Bad proofs that close the window.
pub const MAX_BAD: u32 = 5;
/// Bad proofs from one address that close the window.
pub const MAX_BAD_PER_PEER: u32 = 3;

/// How the device proved it saw the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// The secret in the QR code's URL fragment.
    Qr,
    /// The typed code, stretched.
    Code,
}

impl Via {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "qr" => Some(Self::Qr),
            "code" => Some(Self::Code),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Qr => "qr",
            Self::Code => "code",
        }
    }
}

/// A refused pairing step, as a reason the device may be told
/// (docs/plans/specs/telemetry-lan-view.md, "Pairing refusals"). None says more than "wrong
/// code" to a peer that does not hold a code this PC showed: only a proof made with a real
/// (older) code learns how that code's window ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No window is open, and the proof fits none this PC showed lately (never opened,
    /// cancelled, or the app was restarted since).
    NoWindow,
    /// The proof fits a window that ran out of time, was replaced by a new code, or was used.
    Expired,
    /// The proof fits a window that closed after too many wrong codes.
    Locked,
    /// A wrong proof while a window is open (a wrong code, or a link of another window).
    BadCode,
    /// A malformed body (counted like a wrong proof).
    BadRequest,
    /// A device is already waiting in this window (only a valid proof hears it).
    Busy,
    /// The wrong proof that closed the window (too many wrong codes): told as `locked`, since
    /// its sender saw the window close anyway. Only that one try: later wrong proofs hear
    /// [`Refusal::NoWindow`] (true, and it says nothing about the code).
    LockedNow,
}

impl Refusal {
    /// The reason code the device is sent.
    pub fn code(self) -> &'static str {
        match self {
            Self::NoWindow => "no_window",
            Self::Expired => "expired",
            Self::Locked => "locked",
            Self::BadCode => "bad_code",
            Self::BadRequest => "bad_request",
            Self::Busy => "busy",
            Self::LockedNow => "locked",
        }
    }

    /// For Activity: what happened, in words (never the code).
    pub fn words(self) -> &'static str {
        match self {
            Self::NoWindow => "no pairing window was open",
            Self::Expired => "its code had run out or was replaced",
            Self::Locked => "its window had closed after too many wrong codes",
            Self::BadCode => "wrong code",
            Self::BadRequest => "malformed request",
            Self::Busy => "another device was pairing",
            Self::LockedNow => {
                "wrong code; the pairing window is closed after too many wrong codes"
            }
        }
    }

    /// A failure for the per-address request limit (`auth::FailLimit`, 10 a minute): every
    /// refusal but [`Refusal::Busy`]. A proof made with a real older code (`Expired`, `Locked`)
    /// is no guess and never closes a window, but it counts here: it is what a replay of a
    /// captured body hears, and a stale phone stops after its first answer anyway. Only a
    /// wrong proof in an open window counts toward closing it ([`MAX_BAD`]).
    pub fn counts(self) -> bool {
        !matches!(self, Self::Busy)
    }
}

/// What `/api/pair/wait` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    Waiting,
    Declined,
    /// The window is closed; served to every poll with the wait proof for [`DECISION_KEPT`].
    Accepted {
        device: String,
        wrap: String,
        tag: String,
    },
}

/// The PC's decision on a request.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Decision {
    Declined,
    Accepted {
        device: String,
        wrap: String,
        tag: String,
    },
}

struct Request {
    id: String,
    name: String,
    peer: IpAddr,
    via: Via,
    check: String,
    decision: Option<Decision>,
    /// `P` and the two nonces, for the wrap.
    key: Vec<u8>,
    nonce: String,
    server_nonce: String,
}

struct Window {
    secret: [u8; 16],
    code: String,
    code_key: [u8; 32],
    expires: Instant,
    bad: u32,
    bad_per_peer: HashMap<IpAddr, u32>,
    request: Option<Request>,
}

/// How a window ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Its 120 s ran out.
    TimedOut,
    /// A new code replaced it ("New code", or a new window opened over it).
    Replaced,
    /// Cancelled on the PC (Cancel, the drawer closed, LAN view stopped).
    Cancelled,
    /// Closed after too many wrong codes.
    TooManyBad,
    /// A device paired with it, or was declined.
    Used,
}

/// A window that ended lately: only its keys and how it ended, so a device still holding its
/// code hears why instead of "wrong code".
struct Retired {
    secret: [u8; 16],
    code_key: [u8; 32],
    request: Option<RetiredRequest>,
    ended: Ended,
    at: Instant,
    /// The PC no longer shows how it ended (Cancel or the drawer closed after it).
    dismissed: bool,
}

/// The request of an ended window: what its poll must prove, and the PC's answer while it is
/// kept ([`DECISION_KEPT`]).
struct RetiredRequest {
    id: String,
    key: Vec<u8>,
    decision: Option<Decision>,
    /// The addresses the answer was served to (at most [`SERVED_MAX`]): the first serve tells
    /// the PC's panel, an address's later ones count toward its request limit ([`Served`]).
    served_to: Vec<IpAddr>,
}

/// Addresses remembered per kept answer; one more is served as a repeat.
const SERVED_MAX: usize = 8;

/// Who a poll's answer went to before ([`Pairing::wait_from`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Served {
    /// The PC's answer, served for the first time: the PC's panel is told.
    First,
    /// Nothing to tell or count: `waiting`, or the answer's first serve to this address (the
    /// device, when another address replayed its poll first).
    Quiet,
    /// The answer again to an address that already had it: the real device stops polling
    /// once it has it, so this is a replay (or a lost reply); it counts toward the address's
    /// request limit (`auth::FailLimit`) like a refusal, without being refused.
    Repeat,
}

/// Windows remembered after they end.
const RETIRED_MAX: usize = 4;
/// For this long.
pub const RETIRED_FOR: Duration = Duration::from_secs(15 * 60);
/// How long the PC's Accept or Decline stays readable by a poll with the request's wait proof
/// (the device polls every second; a replayed poll must not take it away). An accepted device's
/// first session ends it sooner ([`Pairing::device_connected`]).
pub const DECISION_KEPT: Duration = Duration::from_secs(120);

/// An open window as the PC shows it (the secrets: for the PC's own window only).
#[derive(Clone, PartialEq, Eq)]
pub struct Opened {
    /// `S`, base64url.
    pub secret: String,
    /// `XXXXXXXX` (shown with a dash in the middle).
    pub code: String,
    pub expires: Instant,
}

/// A request as the PC's dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub request: String,
    pub name: String,
    pub check: String,
    pub from: IpAddr,
    pub via: Via,
}

/// Why a new window was not opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenRefused {
    /// A device waits for Accept or Decline in the open window.
    Waiting,
    /// No random bytes.
    Failed(String),
}

/// At most one window, and the few that ended lately.
#[derive(Default)]
pub struct Pairing {
    window: Option<Window>,
    retired: Vec<Retired>,
}

/// A nonce as the device sends it: 16 to 64 base64url characters.
pub fn valid_nonce(n: &str) -> bool {
    (16..=64).contains(&n.len())
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The 4-digit check number both sides show.
pub fn check_number(key: &[u8], nonce: &str, server_nonce: &str) -> String {
    let m = hmac_sha256(key, format!("check|{nonce}|{server_nonce}").as_bytes());
    let n = u32::from_be_bytes([m[0], m[1], m[2], m[3]]) % 10_000;
    format!("{n:04}")
}

/// `HMAC(P, "pair|" + nonce + "|" + name)`.
pub fn proof(key: &[u8], nonce: &str, name: &str) -> [u8; 32] {
    hmac_sha256(key, format!("pair|{nonce}|{name}").as_bytes())
}

/// `HMAC(P, "wait|" + request)`: what a device polls `/api/pair/wait` with.
pub fn wait_proof(key: &[u8], request: &str) -> [u8; 32] {
    hmac_sha256(key, format!("wait|{request}").as_bytes())
}

/// `K_d XOR HMAC(P, "wrap|" + nonce + "|" + server_nonce + "|" + device)`.
pub fn wrap(key: &[u8], nonce: &str, server_nonce: &str, device: &str, kd: &[u8; 32]) -> [u8; 32] {
    let pad = hmac_sha256(
        key,
        format!("wrap|{nonce}|{server_nonce}|{device}").as_bytes(),
    );
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = kd[i] ^ pad[i];
    }
    out
}

/// The refusal a proof made with an ended window's code gets.
fn ended_refusal(e: Ended) -> Refusal {
    match e {
        Ended::TimedOut | Ended::Replaced | Ended::Used => Refusal::Expired,
        Ended::Cancelled => Refusal::NoWindow,
        Ended::TooManyBad => Refusal::Locked,
    }
}

impl Pairing {
    /// Close the open window (if any), remembering how it ended.
    fn end(&mut self, now: Instant, ended: Ended) {
        let Some(w) = self.window.take() else {
            return;
        };
        self.retired
            .retain(|r| now.saturating_duration_since(r.at) < RETIRED_FOR);
        if self.retired.len() >= RETIRED_MAX {
            self.retired.remove(0);
        }
        self.retired.push(Retired {
            secret: w.secret,
            code_key: w.code_key,
            request: w.request.map(|r| RetiredRequest {
                id: r.id,
                key: r.key,
                decision: r.decision,
                served_to: Vec::new(),
            }),
            ended,
            at: now,
            dismissed: false,
        });
    }

    /// The newest window that ended lately, if no window is open and it is remembered still.
    fn newest_retired(&mut self, now: Instant) -> Option<&mut Retired> {
        if self.live(now).is_some() {
            return None;
        }
        self.retired
            .last_mut()
            .filter(|r| now.saturating_duration_since(r.at) < RETIRED_FOR)
    }

    /// How the last window ended, for the PC's panel ("Code expired", "Closed after wrong
    /// codes"): only when no window is open, it ran out or was closed by wrong codes, and the
    /// PC has not dismissed it (Cancel, the drawer closed). A used, replaced or cancelled
    /// window says nothing.
    pub fn ended_shown(&mut self, now: Instant) -> Option<Ended> {
        self.newest_retired(now)
            .filter(|r| !r.dismissed && matches!(r.ended, Ended::TimedOut | Ended::TooManyBad))
            .map(|r| r.ended)
    }

    fn live(&mut self, now: Instant) -> Option<&mut Window> {
        if self.window.as_ref().is_some_and(|w| now >= w.expires) {
            self.end(now, Ended::TimedOut);
        }
        self.window.as_mut()
    }

    /// How the ended window whose key made `given` ended (newest first), if one did.
    fn retired_for_proof(
        &self,
        now: Instant,
        via: Via,
        nonce: &str,
        name: &str,
        given: &[u8],
    ) -> Option<Ended> {
        self.retired
            .iter()
            .rev()
            .filter(|r| now.saturating_duration_since(r.at) < RETIRED_FOR)
            .find(|r| {
                let key: &[u8] = match via {
                    Via::Qr => &r.secret,
                    Via::Code => &r.code_key,
                };
                ct_eq(&proof(key, nonce, name), given)
            })
            .map(|r| r.ended)
    }

    /// Open a window. A window already open is replaced: its code stops working at once (a
    /// device still holding it hears [`Refusal::Expired`]).
    pub fn open(&mut self, now: Instant) -> Result<Opened, String> {
        let secret = random_bytes::<16>()?;
        let code = new_code()?;
        let code_key = stretch_code(&code);
        let expires = now + WINDOW;
        self.end(now, Ended::Replaced);
        self.window = Some(Window {
            secret,
            code: code.clone(),
            code_key,
            expires,
            bad: 0,
            bad_per_peer: HashMap::new(),
            request: None,
        });
        Ok(Opened {
            secret: b64url(&secret),
            code,
            expires,
        })
    }

    /// Open a window unless a device waits for Accept or Decline in the open one (checked and
    /// replaced under one lock: "New code" never drops a device that just asked).
    pub fn open_unless_waiting(&mut self, now: Instant) -> Result<Opened, OpenRefused> {
        if self.live(now).is_some_and(|w| w.request.is_some()) {
            return Err(OpenRefused::Waiting);
        }
        self.open(now).map_err(OpenRefused::Failed)
    }

    /// Cancelled on the PC: the open window ends; with none open, how the last one ended is no
    /// longer shown.
    pub fn cancel(&mut self, now: Instant) {
        if self.live(now).is_some() {
            self.end(now, Ended::Cancelled);
        } else if let Some(r) = self.newest_retired(now) {
            r.dismissed = true;
        }
    }

    pub fn is_open(&mut self, now: Instant) -> bool {
        self.live(now).is_some()
    }

    /// The open window, for the PC.
    pub fn opened(&mut self, now: Instant) -> Option<Opened> {
        let w = self.live(now)?;
        Some(Opened {
            secret: b64url(&w.secret),
            code: w.code.clone(),
            expires: w.expires,
        })
    }

    /// The request waiting for the PC's decision, if any.
    pub fn pending(&mut self, now: Instant) -> Option<Pending> {
        let r = self.live(now)?.request.as_ref()?;
        Some(Pending {
            request: r.id.clone(),
            name: r.name.clone(),
            check: r.check.clone(),
            from: r.peer,
            via: r.via,
        })
    }

    /// Step 1. `Ok((request, server_nonce))`.
    pub fn submit(
        &mut self,
        now: Instant,
        peer: IpAddr,
        nonce: &str,
        name: &str,
        via: &str,
        proof_hex: &str,
    ) -> Result<(String, String), Refusal> {
        let name_ok = clean_name(name).filter(|n| n == name);
        let via = Via::parse(via);
        let given = unhex(proof_hex).filter(|p| p.len() == 32);
        let well_formed = match (name_ok, via, given, valid_nonce(nonce)) {
            (Some(name), Some(via), Some(given), true) => Some((name, via, given)),
            _ => None,
        };
        let open = self.live(now).is_some();
        if !open {
            // No window: a code of one that ended lately hears how it ended; anything else
            // hears that none is open.
            return Err(well_formed
                .and_then(|(n, v, g)| self.retired_for_proof(now, v, nonce, &n, &g))
                .map_or(Refusal::NoWindow, ended_refusal));
        }
        let w = self.window.as_mut().expect("open");
        // A device is waiting: a bad proof is refused like any other but does not close the
        // window on it; only a valid proof hears that the window is taken.
        let waiting = w.request.is_some();
        let Some((name, via, given)) = well_formed else {
            return Err(if waiting {
                Refusal::BadRequest
            } else {
                self.bad(now, peer, Refusal::BadRequest)
            });
        };
        let key: Vec<u8> = match via {
            Via::Qr => w.secret.to_vec(),
            Via::Code => w.code_key.to_vec(),
        };
        if !ct_eq(&proof(&key, nonce, &name), &given) {
            // The code of a window replaced by this one: not a guess.
            if let Some(e) = self.retired_for_proof(now, via, nonce, &name, &given) {
                return Err(ended_refusal(e));
            }
            return Err(if waiting {
                Refusal::BadCode
            } else {
                self.bad(now, peer, Refusal::BadCode)
            });
        }
        if waiting {
            return Err(Refusal::Busy);
        }
        let server_nonce = random_bytes::<16>()
            .map(|b| b64url(&b))
            .map_err(|_| Refusal::NoWindow)?;
        let id = random_bytes::<12>()
            .map(|b| hex(&b))
            .map_err(|_| Refusal::NoWindow)?;
        w.request = Some(Request {
            id: id.clone(),
            check: check_number(&key, nonce, &server_nonce),
            name,
            peer,
            via,
            decision: None,
            key,
            nonce: nonce.to_owned(),
            server_nonce: server_nonce.clone(),
        });
        Ok((id, server_nonce))
    }

    /// A bad proof: counted; the window closes at [`MAX_BAD`], or [`MAX_BAD_PER_PEER`] from
    /// one address. Returns `why`, or [`Refusal::LockedNow`] when this one closed it.
    fn bad(&mut self, now: Instant, peer: IpAddr, why: Refusal) -> Refusal {
        if let Some(w) = self.window.as_mut() {
            w.bad += 1;
            let n = w.bad_per_peer.entry(peer).or_insert(0);
            *n += 1;
            if w.bad >= MAX_BAD || *n >= MAX_BAD_PER_PEER {
                self.end(now, Ended::TooManyBad);
                return Refusal::LockedNow;
            }
        }
        why
    }

    /// The PC decides. `make(name, via)` adds the device and returns its id and key (only on
    /// accept). Returns the device name on accept. Either answer ends the window (no live QR
    /// after it); the answer waits with the ended window for the device's next poll.
    pub fn decide(
        &mut self,
        now: Instant,
        request: &str,
        accept: bool,
        make: impl FnOnce(&str, Via) -> Result<(String, [u8; 32]), String>,
    ) -> Result<Option<String>, String> {
        let Some(w) = self.live(now) else {
            return Err("The pairing window has closed.".into());
        };
        let Some(r) = w.request.as_mut().filter(|r| r.id == request) else {
            return Err("That pairing request is gone.".into());
        };
        if r.decision.is_some() {
            return Err("That pairing request was decided already.".into());
        }
        let out = if accept {
            let (device, kd) = make(&r.name, r.via)?;
            let wrapped = wrap(&r.key, &r.nonce, &r.server_nonce, &device, &kd);
            let tag = hmac_sha256(&kd, format!("tag|{device}").as_bytes());
            r.decision = Some(Decision::Accepted {
                device,
                wrap: hex(&wrapped),
                tag: hex(&tag),
            });
            Some(r.name.clone())
        } else {
            r.decision = Some(Decision::Declined);
            None
        };
        self.end(now, Ended::Used);
        Ok(out)
    }

    /// Step 3. `Err` for an unknown request, a wrong proof or a window that ended. The PC's
    /// answer (kept with the ended window) is served to every poll with the wait proof for
    /// [`DECISION_KEPT`], or until the accepted device opened a session; after it, or when the
    /// window ended otherwise, the device hears how it ended. An ended window's request needs
    /// its wait proof like an open one's: the request id alone (it travels in plain HTTP) gets
    /// `NoWindow`, counted.
    #[cfg(test)]
    pub fn wait(&mut self, now: Instant, request: &str, proof_hex: &str) -> Result<Wait, Refusal> {
        let peer = IpAddr::from([192, 168, 1, 20]);
        self.wait_from(now, peer, request, proof_hex)
            .map(|(w, _)| w)
    }

    /// [`Self::wait`] from `peer`, with whom the answer went to before ([`Served`]).
    pub fn wait_from(
        &mut self,
        now: Instant,
        peer: IpAddr,
        request: &str,
        proof_hex: &str,
    ) -> Result<(Wait, Served), Refusal> {
        let given = unhex(proof_hex).unwrap_or_default();
        if let Some(w) = self.live(now)
            && let Some(r) = w
                .request
                .as_ref()
                .filter(|r| ct_eq(r.id.as_bytes(), request.as_bytes()))
        {
            return if ct_eq(&wait_proof(&r.key, &r.id), &given) {
                Ok((Wait::Waiting, Served::Quiet))
            } else {
                Err(Refusal::BadCode)
            };
        }
        let Some(r) = self
            .retired
            .iter_mut()
            .rev()
            .filter(|r| now.saturating_duration_since(r.at) < RETIRED_FOR)
            .find(|r| {
                r.request
                    .as_ref()
                    .is_some_and(|q| ct_eq(q.id.as_bytes(), request.as_bytes()))
            })
        else {
            return Err(Refusal::NoWindow);
        };
        let (ended, at) = (r.ended, r.at);
        let q = r.request.as_mut().expect("found by its request");
        if !ct_eq(&wait_proof(&q.key, &q.id), &given) {
            return Err(Refusal::NoWindow);
        }
        // Read, not taken: a replay of the device's own poll must not take it away.
        if now.saturating_duration_since(at) >= DECISION_KEPT {
            q.decision = None;
        }
        let answer = match q.decision.clone() {
            Some(Decision::Declined) => Wait::Declined,
            Some(Decision::Accepted { device, wrap, tag }) => Wait::Accepted { device, wrap, tag },
            None => return Err(ended_refusal(ended)),
        };
        let served = if q.served_to.is_empty() {
            Served::First
        } else if q.served_to.contains(&peer) || q.served_to.len() >= SERVED_MAX {
            Served::Repeat
        } else {
            Served::Quiet
        };
        if served != Served::Repeat {
            q.served_to.push(peer);
        }
        Ok((answer, served))
    }

    /// The accepted device `device` opened a session (it holds `K_d`): its answer is no longer
    /// served (its polls hear `expired`).
    pub fn device_connected(&mut self, device: &str) {
        for q in self.retired.iter_mut().filter_map(|r| r.request.as_mut()) {
            if matches!(&q.decision, Some(Decision::Accepted { device: d, .. }) if d == device) {
                q.decision = None;
            }
        }
    }
}

/// The device's side of the steps (tests, and the reference for `app/src/lib/remote/pair.ts`).
#[cfg(test)]
pub mod device {
    use super::*;
    use starorg_lan::crypto::{normalize_code, unb64url};

    /// `P` from what the device has: the URL secret, or the typed code.
    pub fn key(via: Via, secret_or_code: &str) -> Vec<u8> {
        match via {
            Via::Qr => unb64url(secret_or_code).unwrap(),
            Via::Code => stretch_code(&normalize_code(secret_or_code).unwrap()).to_vec(),
        }
    }

    /// `K_d` from the wrap, checked against the tag.
    pub fn unwrap(
        key: &[u8],
        nonce: &str,
        server_nonce: &str,
        device: &str,
        wrap_hex: &str,
        tag_hex: &str,
    ) -> Option<[u8; 32]> {
        let w: [u8; 32] = unhex(wrap_hex)?.try_into().ok()?;
        let kd = wrap(key, nonce, server_nonce, device, &w);
        let tag = hmac_sha256(&kd, format!("tag|{device}").as_bytes());
        ct_eq(&tag, &unhex(tag_hex)?).then_some(kd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const PEER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30));
    const OTHER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 31));
    use crate::lan::tests::{key, nonce};

    fn sign(o: &Opened, via: Via, name: &str) -> String {
        let k = match via {
            Via::Qr => device::key(via, &o.secret),
            Via::Code => device::key(via, &o.code),
        };
        hex(&proof(&k, nonce(), name))
    }

    #[test]
    fn closed_is_a_constant_refusal() {
        let mut p = Pairing::default();
        let now = Instant::now();
        assert_eq!(
            p.submit(now, PEER, nonce(), "Phone", "qr", &"00".repeat(32)),
            Err(Refusal::NoWindow)
        );
        assert_eq!(p.wait(now, "abc", ""), Err(Refusal::NoWindow));
    }

    #[test]
    fn a_kept_answer_is_first_served_once_and_repeats_per_address() {
        for accept in [true, false] {
            let mut p = Pairing::default();
            let now = Instant::now();
            let o = p.open(now).unwrap();
            let (req, _) = p
                .submit(
                    now,
                    PEER,
                    nonce(),
                    "Phone",
                    "qr",
                    &sign(&o, Via::Qr, "Phone"),
                )
                .unwrap();
            let wp = hex(&wait_proof(&device::key(Via::Qr, &o.secret), &req));
            let served = |p: &mut Pairing, peer| p.wait_from(now, peer, &req, &wp).map(|(_, s)| s);
            assert_eq!(served(&mut p, PEER), Ok(Served::Quiet), "waiting");
            assert_eq!(served(&mut p, PEER), Ok(Served::Quiet), "waiting");
            p.decide(now, &req, accept, |_, _| {
                Ok(("0011223344556677".into(), *key()))
            })
            .unwrap();
            // A replay from another address got there first: the device's own first poll is
            // still not counted.
            assert_eq!(served(&mut p, OTHER), Ok(Served::First));
            assert_eq!(served(&mut p, PEER), Ok(Served::Quiet));
            assert_eq!(served(&mut p, PEER), Ok(Served::Repeat));
            assert_eq!(served(&mut p, OTHER), Ok(Served::Repeat));
            // Past the addresses remembered, every new one is a repeat.
            for i in 0..SERVED_MAX as u8 {
                let peer = IpAddr::V4(Ipv4Addr::new(10, 0, 0, i));
                let want = if i < SERVED_MAX as u8 - 2 {
                    Served::Quiet
                } else {
                    Served::Repeat
                };
                assert_eq!(served(&mut p, peer), Ok(want), "{i}");
            }
        }
    }

    #[test]
    fn qr_and_code_pair_with_matching_check_numbers_and_a_wrap_kept_until_the_device_connects() {
        for via in [Via::Qr, Via::Code] {
            let mut p = Pairing::default();
            let now = Instant::now();
            let o = p.open(now).unwrap();
            let (req, sn) = p
                .submit(
                    now,
                    PEER,
                    nonce(),
                    "Phone",
                    via.as_str(),
                    &sign(&o, via, "Phone"),
                )
                .unwrap();
            let k = match via {
                Via::Qr => device::key(via, &o.secret),
                Via::Code => device::key(via, &format!("{}-{}", &o.code[..4], &o.code[4..])),
            };
            let pend = p.pending(now).unwrap();
            assert_eq!(
                pend.check,
                check_number(&k, nonce(), &sn),
                "both sides agree"
            );
            assert_eq!(pend.name, "Phone");
            let wp = hex(&wait_proof(&k, &req));
            assert_eq!(p.wait(now, &req, &wp), Ok(Wait::Waiting));
            let name = p
                .decide(now, &req, true, |_, v| {
                    assert_eq!(v, via);
                    Ok(("0011223344556677".into(), *key()))
                })
                .unwrap();
            assert_eq!(name.as_deref(), Some("Phone"));
            let Ok(Wait::Accepted { device, wrap, tag }) = p.wait(now, &req, &wp) else {
                panic!("accepted")
            };
            assert_eq!(
                device::unwrap(&k, nonce(), &sn, &device, &wrap, &tag),
                Some(*key())
            );
            // A replayed poll (the same body) gets the same answer and leaves it for the
            // device; once the device opened a session, polls hear "expired".
            assert_eq!(
                p.wait(now, &req, &wp),
                Ok(Wait::Accepted {
                    device: device.clone(),
                    wrap,
                    tag
                }),
                "not taken by the first poll"
            );
            p.device_connected(&device);
            assert_eq!(p.wait(now, &req, &wp), Err(Refusal::Expired));
            assert!(!p.is_open(now));
        }
    }

    #[test]
    fn wrong_proofs_are_counted_and_close_the_window() {
        let mut p = Pairing::default();
        let now = Instant::now();
        let o = p.open(now).unwrap();
        let bad = "11".repeat(32);
        for _ in 0..2 {
            assert_eq!(
                p.submit(now, PEER, nonce(), "Phone", "qr", &bad),
                Err(Refusal::BadCode)
            );
        }
        assert!(p.is_open(now));
        let closing = p.submit(now, PEER, nonce(), "Phone", "qr", &bad);
        assert_eq!(
            closing,
            Err(Refusal::LockedNow),
            "the one that closes it hears so"
        );
        assert!(closing.unwrap_err().counts());
        assert!(!p.is_open(now), "three from one address close it");
        assert_eq!(p.ended_shown(now), Some(Ended::TooManyBad));
        // The device that holds the real code hears why (counted toward the request limit
        // like any refusal); a later wrong proof, even from the address that closed it, only
        // that none is open.
        let good = sign(&o, Via::Qr, "Phone");
        let r = p.submit(now, OTHER, nonce(), "Phone", "qr", &good);
        assert_eq!(r, Err(Refusal::Locked));
        assert!(r.unwrap_err().counts());
        assert_eq!(
            p.submit(now, PEER, nonce(), "Phone", "qr", &bad),
            Err(Refusal::NoWindow)
        );
        assert_eq!(
            p.submit(now, OTHER, nonce(), "Phone", "qr", &bad),
            Err(Refusal::NoWindow)
        );

        let mut p = Pairing::default();
        p.open(now).unwrap();
        for i in 0..MAX_BAD {
            let peer = IpAddr::V4(Ipv4Addr::new(192, 168, 2, i as u8 + 1));
            let _ = p.submit(now, peer, nonce(), "Phone", "code", &bad);
        }
        assert!(!p.is_open(now), "five in all close it");
    }

    #[test]
    fn malformed_bodies_are_bad_proofs() {
        let mut p = Pairing::default();
        let now = Instant::now();
        let o = p.open(now).unwrap();
        let good = sign(&o, Via::Qr, "Phone");
        assert_eq!(
            p.submit(now, PEER, &nonce()[..5], "Phone", "qr", &good),
            Err(Refusal::BadRequest)
        );
        assert_eq!(
            p.submit(now, PEER, nonce(), "Phone", "sms", &good),
            Err(Refusal::BadRequest)
        );
        // The proof binds the name.
        assert_eq!(
            p.submit(now, OTHER, nonce(), "Tablet", "qr", &good),
            Err(Refusal::BadCode)
        );
    }

    #[test]
    fn one_device_per_window_expiry_and_decline() {
        let mut p = Pairing::default();
        let now = Instant::now();
        let o = p.open(now).unwrap();
        let good = sign(&o, Via::Qr, "Phone");
        let (req, _) = p.submit(now, PEER, nonce(), "Phone", "qr", &good).unwrap();
        assert_eq!(
            p.submit(now, OTHER, nonce(), "Phone", "qr", &good),
            Err(Refusal::Busy)
        );
        p.decide(now, &req, false, |_, _| unreachable!()).unwrap();
        let wp = hex(&wait_proof(&device::key(Via::Qr, &o.secret), &req));
        assert_eq!(p.wait(now, &req, &wp), Ok(Wait::Declined));
        assert!(!p.is_open(now));

        let o = p.open(now).unwrap();
        let later = now + WINDOW + Duration::from_millis(1);
        assert_eq!(
            p.submit(
                later,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::Expired),
            "the code of a window that ran out"
        );
        assert!(p.opened(later).is_none());
    }

    #[test]
    fn while_a_device_waits_only_a_valid_proof_hears_busy_and_bad_ones_keep_the_window() {
        let mut p = Pairing::default();
        let now = Instant::now();
        let o = p.open(now).unwrap();
        let k = device::key(Via::Qr, &o.secret);
        let (req, _) = p
            .submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone"),
            )
            .unwrap();
        // An empty body or a wrong proof: the constant refusal, not Busy; the window stays.
        for _ in 0..MAX_BAD + 1 {
            // An empty nonce and an empty proof (an empty slice of the random test nonce).
            let empty = &nonce()[..0];
            assert_eq!(
                p.submit(now, OTHER, empty, "", "", empty),
                Err(Refusal::BadRequest)
            );
            assert_eq!(
                p.submit(now, OTHER, nonce(), "Phone", "qr", &"11".repeat(32)),
                Err(Refusal::BadCode)
            );
        }
        assert!(
            p.pending(now).is_some(),
            "the waiting device keeps its window"
        );
        assert_eq!(
            p.submit(
                now,
                OTHER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::Busy)
        );
        p.decide(now, &req, true, |_, _| {
            Ok(("0011223344556677".into(), *key()))
        })
        .unwrap();
        // The decision ended the window. The request id alone (seen on the wire) does not get
        // the answer, nor how the window ended, and the device still gets it afterwards.
        assert!(!p.is_open(now));
        assert_eq!(p.wait(now, &req, ""), Err(Refusal::NoWindow));
        assert_eq!(p.wait(now, &req, &"00".repeat(32)), Err(Refusal::NoWindow));
        let other_key = device::key(Via::Code, &o.code);
        assert_eq!(
            p.wait(now, &req, &hex(&wait_proof(&other_key, &req))),
            Err(Refusal::NoWindow)
        );
        assert!(matches!(
            p.wait(now, &req, &hex(&wait_proof(&k, &req))),
            Ok(Wait::Accepted { .. })
        ));
    }

    #[test]
    fn a_new_code_retires_the_old_one_which_hears_expired_and_never_closes_the_new_window() {
        let mut p = Pairing::default();
        let now = Instant::now();
        let old = p.open(now).unwrap();
        let new = p.open(now).unwrap();
        assert_ne!(old.secret, new.secret);
        assert_ne!(old.code, new.code);
        for via in [Via::Qr, Via::Code] {
            for _ in 0..MAX_BAD_PER_PEER + 1 {
                assert_eq!(
                    p.submit(
                        now,
                        PEER,
                        nonce(),
                        "Phone",
                        via.as_str(),
                        &sign(&old, via, "Phone")
                    ),
                    Err(Refusal::Expired)
                );
            }
        }
        assert!(
            p.is_open(now),
            "the old code is no guess: the new window stays"
        );
        assert!(
            p.submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&new, Via::Qr, "Phone")
            )
            .is_ok()
        );
    }

    #[test]
    fn a_cancelled_window_and_a_waiting_device_hear_why() {
        let mut p = Pairing::default();
        let now = Instant::now();
        let o = p.open(now).unwrap();
        let (req, _) = p
            .submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone"),
            )
            .unwrap();
        p.cancel(now);
        let wp = hex(&wait_proof(&device::key(Via::Qr, &o.secret), &req));
        assert_eq!(p.wait(now, &req, &wp), Err(Refusal::NoWindow));
        assert_eq!(
            p.submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::NoWindow)
        );
        // Ran out while the device waited.
        let o = p.open(now).unwrap();
        let (req, _) = p
            .submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone"),
            )
            .unwrap();
        let wp = hex(&wait_proof(&device::key(Via::Qr, &o.secret), &req));
        let later = now + WINDOW;
        assert_eq!(p.wait(later, &req, &wp), Err(Refusal::Expired));
        // Forgotten after a while: then simply no window.
        let much_later = later + RETIRED_FOR;
        assert_eq!(
            p.submit(
                much_later,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::NoWindow)
        );
    }

    /// Open a window and have a device ask in it; `(window, request, wait proof)`.
    fn asked(p: &mut Pairing, now: Instant) -> (Opened, String, String) {
        let o = p.open(now).unwrap();
        let (req, _) = p
            .submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone"),
            )
            .unwrap();
        let wp = hex(&wait_proof(&device::key(Via::Qr, &o.secret), &req));
        (o, req, wp)
    }

    #[test]
    fn an_ended_window_s_request_needs_its_wait_proof_to_hear_how_it_ended() {
        let now = Instant::now();
        // Replaced by a new code, ran out, closed by wrong codes: the request id alone (it
        // travels in plain HTTP) hears "no window", counted; the wait proof hears why.
        for how in ["replaced", "ran out", "locked"] {
            let mut p = Pairing::default();
            let (o, req, wp) = asked(&mut p, now);
            let (at, want) = match how {
                "replaced" => {
                    // A device waits: "New code" is refused; a plain open replaces it.
                    assert_eq!(p.open_unless_waiting(now).err(), Some(OpenRefused::Waiting));
                    p.open(now).unwrap();
                    (now, Refusal::Expired)
                }
                "ran out" => (now + WINDOW, Refusal::Expired),
                _ => {
                    // Wrong codes do not close a window a device waits in: end it by hand.
                    p.end(now, Ended::TooManyBad);
                    (now, Refusal::Locked)
                }
            };
            for bad in [
                String::new(),
                "00".repeat(32),
                hex(&wait_proof(&device::key(Via::Code, &o.code), &req)),
            ] {
                let r = p.wait(at, &req, &bad);
                assert_eq!(r, Err(Refusal::NoWindow), "{how}");
                assert!(r.unwrap_err().counts(), "{how}");
            }
            // Counted toward the request limit too: a replayed poll after the window ended.
            let r = p.wait(at, &req, &wp);
            assert_eq!(r, Err(want), "{how}");
            assert!(r.unwrap_err().counts(), "{how}");
        }
    }

    #[test]
    fn a_decision_ends_the_window_and_reaches_the_device_after_a_new_code_or_cancel() {
        let now = Instant::now();
        // Decline: the window ends at once (no live QR); the code hears "expired".
        let mut p = Pairing::default();
        let (o, req, wp) = asked(&mut p, now);
        p.decide(now, &req, false, |_, _| unreachable!()).unwrap();
        assert!(!p.is_open(now), "Decline ends the window");
        assert_eq!(
            p.ended_shown(now),
            None,
            "nothing to show for a used window"
        );
        assert_eq!(
            p.submit(
                now,
                OTHER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::Expired)
        );
        // "New code" before the device's next poll: it still hears "declined", for as long as
        // the answer is kept (a replayed poll does not take it away).
        p.open_unless_waiting(now).unwrap();
        assert_eq!(p.wait(now, &req, &wp), Ok(Wait::Declined));
        assert_eq!(p.wait(now, &req, &wp), Ok(Wait::Declined));
        let kept = now + DECISION_KEPT;
        assert_eq!(
            p.wait(kept - Duration::from_millis(1), &req, &wp),
            Ok(Wait::Declined)
        );
        assert_eq!(p.wait(kept, &req, &wp), Err(Refusal::Expired));

        // Accept, then Cancel (the drawer closed) before the poll: the key is still served.
        let mut p = Pairing::default();
        let (_, req, wp) = asked(&mut p, now);
        p.decide(now, &req, true, |_, _| {
            Ok(("0011223344556677".into(), *key()))
        })
        .unwrap();
        assert!(!p.is_open(now), "Accept ends the window");
        p.cancel(now);
        assert!(matches!(p.wait(now, &req, &wp), Ok(Wait::Accepted { .. })));
        assert!(
            matches!(p.wait(now, &req, &wp), Ok(Wait::Accepted { .. })),
            "a replayed poll does not take it away"
        );
        assert_eq!(
            p.wait(now + DECISION_KEPT, &req, &wp),
            Err(Refusal::Expired),
            "kept for a bounded time"
        );
    }

    #[test]
    fn a_guesser_hears_wrong_code_or_no_window_and_locked_only_on_the_closing_try_and_is_counted() {
        let now = Instant::now();
        let mut p = Pairing::default();
        let old = p.open(now).unwrap();
        p.open(now).unwrap();
        // Random proofs while a window is open (after "New code"), then after it closed.
        let mut seen = Vec::new();
        for i in 0..8u8 {
            let peer = IpAddr::V4(Ipv4Addr::new(10, 0, 0, i + 1));
            let proof = hex(&[i; 32]);
            for via in ["qr", "code"] {
                seen.push(
                    p.submit(now, peer, nonce(), "Phone", via, &proof)
                        .unwrap_err(),
                );
            }
        }
        assert!(!p.is_open(now), "the wrong codes closed it");
        for r in &seen {
            assert!(
                matches!(r, Refusal::BadCode | Refusal::NoWindow | Refusal::LockedNow),
                "{r:?}"
            );
            assert!(r.counts(), "{r:?}");
        }
        assert_eq!(
            seen.iter().filter(|r| **r == Refusal::LockedNow).count(),
            1,
            "only the try that closed it hears locked: {seen:?}"
        );
        // The old window's request ids are unknown to the guesser: polls hear "no window".
        assert_eq!(p.wait(now, "0011", "00"), Err(Refusal::NoWindow));
        // Only the holder of an old code hears how its window ended.
        assert_eq!(
            p.submit(
                now,
                OTHER,
                nonce(),
                "Phone",
                "qr",
                &sign(&old, Via::Qr, "Phone")
            ),
            Err(Refusal::Expired)
        );
    }

    #[test]
    fn ended_windows_are_kept_four_at_most_for_fifteen_minutes() {
        let now = Instant::now();
        let mut p = Pairing::default();
        let first = p.open(now).unwrap();
        for _ in 0..=RETIRED_MAX {
            p.open(now).unwrap();
        }
        // Five ended since it did, four are kept: the first one is forgotten.
        assert_eq!(
            p.submit(
                now,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&first, Via::Qr, "Phone")
            ),
            Err(Refusal::BadCode)
        );
        // The window that ran out is shown as such until 15 minutes after it ended.
        let mut p = Pairing::default();
        let o = p.open(now).unwrap();
        let ended = now + WINDOW;
        assert_eq!(p.ended_shown(ended), Some(Ended::TimedOut));
        let almost = ended + RETIRED_FOR - Duration::from_millis(1);
        assert_eq!(p.ended_shown(almost), Some(Ended::TimedOut));
        assert_eq!(
            p.submit(
                almost,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::Expired)
        );
        assert_eq!(p.ended_shown(ended + RETIRED_FOR), None);
        assert_eq!(
            p.submit(
                ended + RETIRED_FOR,
                PEER,
                nonce(),
                "Phone",
                "qr",
                &sign(&o, Via::Qr, "Phone")
            ),
            Err(Refusal::NoWindow)
        );
        // Cancel with no window open stops showing it; a new window replaces it.
        let mut p = Pairing::default();
        p.open(now).unwrap();
        assert!(p.ended_shown(ended).is_some());
        p.cancel(now);
        assert_eq!(p.ended_shown(Instant::now().max(ended)), None);
    }
}
