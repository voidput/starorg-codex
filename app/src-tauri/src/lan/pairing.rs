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
//!    `{device, wrap, tag}` once, with `wrap = K_d XOR HMAC(P, "wrap|" + nonce + "|" +
//!    server_nonce + "|" + device)` and `tag = HMAC(K_d, "tag|" + device)`; the window closes.
//!
//! While no window is open, a wrong proof, an unknown request: one constant `403`. Five bad
//! proofs, or three from one address, close the window; while a device waits for the PC, bad
//! proofs get the `403` without closing it. Only a valid proof learns that another device is
//! waiting (`Busy`).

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

/// A refused pairing step. Every variant but `Busy` is answered with the same constant 403.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No window open (or expired, or closed after bad proofs).
    Closed,
    /// A wrong proof or a malformed body.
    Bad,
    /// A device is already waiting in this window.
    Busy,
}

/// What `/api/pair/wait` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    Waiting,
    Declined,
    /// Served once; the window is closed after this.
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
    pub decided: bool,
}

/// At most one window.
#[derive(Default)]
pub struct Pairing {
    window: Option<Window>,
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

impl Pairing {
    fn live(&mut self, now: Instant) -> Option<&mut Window> {
        if self.window.as_ref().is_some_and(|w| now >= w.expires) {
            self.window = None;
        }
        self.window.as_mut()
    }

    /// Open a window (a window already open is replaced).
    pub fn open(&mut self, now: Instant) -> Result<Opened, String> {
        let secret = random_bytes::<16>()?;
        let code = new_code()?;
        let code_key = stretch_code(&code);
        let expires = now + WINDOW;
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

    pub fn cancel(&mut self) {
        self.window = None;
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
            decided: r.decision.is_some(),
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
        let Some(w) = self.live(now) else {
            return Err(Refusal::Closed);
        };
        // A device is waiting: a bad proof is refused like any other but does not close the
        // window on it; only a valid proof hears that the window is taken.
        let waiting = w.request.is_some();
        let name_ok = clean_name(name).filter(|n| n == name);
        let via = Via::parse(via);
        let given = unhex(proof_hex).filter(|p| p.len() == 32);
        let (Some(name), Some(via), Some(given), true) = (name_ok, via, given, valid_nonce(nonce))
        else {
            return Err(if waiting {
                Refusal::Bad
            } else {
                self.bad(peer)
            });
        };
        let key: Vec<u8> = match via {
            Via::Qr => w.secret.to_vec(),
            Via::Code => w.code_key.to_vec(),
        };
        if !ct_eq(&proof(&key, nonce, &name), &given) {
            return Err(if waiting {
                Refusal::Bad
            } else {
                self.bad(peer)
            });
        }
        if waiting {
            return Err(Refusal::Busy);
        }
        let server_nonce = random_bytes::<16>()
            .map(|b| b64url(&b))
            .map_err(|_| Refusal::Closed)?;
        let id = random_bytes::<12>()
            .map(|b| hex(&b))
            .map_err(|_| Refusal::Closed)?;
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
    /// one address.
    fn bad(&mut self, peer: IpAddr) -> Refusal {
        if let Some(w) = self.window.as_mut() {
            w.bad += 1;
            let n = w.bad_per_peer.entry(peer).or_insert(0);
            *n += 1;
            if w.bad >= MAX_BAD || *n >= MAX_BAD_PER_PEER {
                self.window = None;
            }
        }
        Refusal::Bad
    }

    /// The PC decides. `make(name, via)` adds the device and returns its id and key (only on
    /// accept). Returns the device name on accept.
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
        if !accept {
            r.decision = Some(Decision::Declined);
            return Ok(None);
        }
        let (device, kd) = make(&r.name, r.via)?;
        let wrapped = wrap(&r.key, &r.nonce, &r.server_nonce, &device, &kd);
        let tag = hmac_sha256(&kd, format!("tag|{device}").as_bytes());
        r.decision = Some(Decision::Accepted {
            device,
            wrap: hex(&wrapped),
            tag: hex(&tag),
        });
        Ok(Some(r.name.clone()))
    }

    /// Step 3. `Err` (constant 403) for an unknown request, a wrong proof or a closed window.
    /// An accepted answer is served once and closes the window; a declined one closes it too.
    pub fn wait(&mut self, now: Instant, request: &str, proof_hex: &str) -> Result<Wait, Refusal> {
        let Some(w) = self.live(now) else {
            return Err(Refusal::Closed);
        };
        let Some(r) = w.request.as_ref() else {
            return Err(Refusal::Closed);
        };
        if !ct_eq(r.id.as_bytes(), request.as_bytes()) {
            return Err(Refusal::Closed);
        }
        let given = unhex(proof_hex).unwrap_or_default();
        if !ct_eq(&wait_proof(&r.key, &r.id), &given) {
            return Err(Refusal::Bad);
        }
        let out = match &r.decision {
            None => return Ok(Wait::Waiting),
            Some(Decision::Declined) => Wait::Declined,
            Some(Decision::Accepted { device, wrap, tag }) => Wait::Accepted {
                device: device.clone(),
                wrap: wrap.clone(),
                tag: tag.clone(),
            },
        };
        self.window = None;
        Ok(out)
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
            Err(Refusal::Closed)
        );
        assert_eq!(p.wait(now, "abc", ""), Err(Refusal::Closed));
    }

    #[test]
    fn qr_and_code_pair_with_matching_check_numbers_and_a_wrap_served_once() {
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
            assert_eq!(p.wait(now, &req, &wp), Err(Refusal::Closed), "served once");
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
                Err(Refusal::Bad)
            );
        }
        assert!(p.is_open(now));
        assert_eq!(
            p.submit(now, PEER, nonce(), "Phone", "qr", &bad),
            Err(Refusal::Bad)
        );
        assert!(!p.is_open(now), "three from one address close it");
        let good = sign(&o, Via::Qr, "Phone");
        assert_eq!(
            p.submit(now, OTHER, nonce(), "Phone", "qr", &good),
            Err(Refusal::Closed)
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
            Err(Refusal::Bad)
        );
        assert_eq!(
            p.submit(now, PEER, nonce(), "Phone", "sms", &good),
            Err(Refusal::Bad)
        );
        // The proof binds the name.
        assert_eq!(
            p.submit(now, OTHER, nonce(), "Tablet", "qr", &good),
            Err(Refusal::Bad)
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
            Err(Refusal::Closed)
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
                Err(Refusal::Bad)
            );
            assert_eq!(
                p.submit(now, OTHER, nonce(), "Phone", "qr", &"11".repeat(32)),
                Err(Refusal::Bad)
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
        // The request id alone (seen on the wire) does not get the answer, and the device
        // still does afterwards.
        assert_eq!(p.wait(now, &req, ""), Err(Refusal::Bad));
        assert_eq!(p.wait(now, &req, &"00".repeat(32)), Err(Refusal::Bad));
        let other_key = device::key(Via::Code, &o.code);
        assert_eq!(
            p.wait(now, &req, &hex(&wait_proof(&other_key, &req))),
            Err(Refusal::Bad)
        );
        assert!(matches!(
            p.wait(now, &req, &hex(&wait_proof(&k, &req))),
            Ok(Wait::Accepted { .. })
        ));
    }
}
