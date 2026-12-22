//! Sessions and signed requests (no cookie, no ambient credential at all).
//!
//! - `POST /api/session/challenge {}` gives `{challenge}`: random, for this address only, used
//!   once, 30 s ([`Challenges`]).
//! - `POST /api/session {device, nonce, challenge, mac}` with
//!   `mac = HMAC(K_d, "open|" + nonce + "|" + challenge)` opens a session: `{sid,
//!   server_nonce}`, and both sides work out
//!   `K_s = HMAC(K_d, "session|" + nonce + "|" + server_nonce)`. The challenge is taken on the
//!   first try, so a captured open cannot be sent again. Sessions live in memory only, end
//!   after 10 idle minutes, and are gone when the server stops; [`PER_DEVICE`] per device (one
//!   more than the streams a device may hold, so a new one only ever replaces the oldest
//!   session without an event stream).
//! - Every other request carries `Authorization: CodexLan sid=<sid>,n=<n>,mac=<hex>` with
//!   `mac = HMAC(K_s, "v1\n" + METHOD + "\n" + path + "\n" + sid + "\n" + n + "\n" +
//!   hex(sha256(body)))` and `n` strictly increasing per session (the page sends one request
//!   at a time). The compare is constant-time; a counter seen before is refused, so a
//!   captured request cannot be sent again.
//! - Failures (any of the above, from one address): 10 a minute, then `429` for 60 s.

use starorg_lan::crypto::{b64url, ct_eq, hex, hmac_sha256, random_bytes, sha256, unhex};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// A session ends after this long without a signed request.
pub const IDLE: Duration = Duration::from_secs(600);
/// Sessions per device: one more than the event streams a device may hold, so opening one
/// never has to end a session whose stream is open.
pub const PER_DEVICE: usize = super::STREAMS_PER_DEVICE + 1;
/// How long a session challenge can be used.
pub const CHALLENGE_TTL: Duration = Duration::from_secs(30);
/// Unused challenges kept per address (a new one replaces the oldest).
pub const CHALLENGES_PER_PEER: usize = 4;
/// Unused challenges kept in all.
pub const CHALLENGES_MAX: usize = 256;
/// Failures from one address within [`FAIL_WINDOW`] before it is refused for [`FAIL_BLOCK`].
pub const FAIL_MAX: u32 = 10;
pub const FAIL_WINDOW: Duration = Duration::from_secs(60);
pub const FAIL_BLOCK: Duration = Duration::from_secs(60);
/// The longest `Authorization` value read.
pub const HEADER_MAX: usize = 256;

/// `Authorization: CodexLan sid=..,n=..,mac=..`, parsed. Any other form is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub sid: String,
    pub n: u64,
    pub mac: [u8; 32],
}

pub fn parse_authorization(v: &str) -> Option<Signed> {
    if v.len() > HEADER_MAX {
        return None;
    }
    let rest = v.strip_prefix("CodexLan ")?;
    let (mut sid, mut n, mut mac) = (None, None, None);
    for part in rest.split(',') {
        let (k, val) = part.trim().split_once('=')?;
        let slot = match k {
            "sid" => &mut sid,
            "n" => &mut n,
            "mac" => &mut mac,
            _ => return None,
        };
        if slot.replace(val).is_some() {
            return None;
        }
    }
    let sid = sid.filter(|s| valid_sid(s))?.to_owned();
    let n =
        n.filter(|s| !s.is_empty() && s.len() <= 16 && s.bytes().all(|b| b.is_ascii_digit()))?;
    let n: u64 = n.parse().ok()?;
    let mac: [u8; 32] = unhex(mac?)?.try_into().ok()?;
    Some(Signed { sid, n, mac })
}

fn valid_sid(s: &str) -> bool {
    s.len() == 22
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The text a request's MAC covers.
pub fn canonical(method: &str, path: &str, sid: &str, n: u64, body: &[u8]) -> String {
    format!("v1\n{method}\n{path}\n{sid}\n{n}\n{}", hex(&sha256(body)))
}

/// The open MAC: `HMAC(K_d, "open|" + nonce + "|" + challenge)`.
pub fn open_mac(kd: &[u8; 32], nonce: &str, challenge: &str) -> [u8; 32] {
    hmac_sha256(kd, format!("open|{nonce}|{challenge}").as_bytes())
}

/// The session challenges handed out, each for one address, used once.
#[derive(Default)]
pub struct Challenges {
    map: HashMap<String, (IpAddr, Instant)>,
}

impl Challenges {
    fn expire(&mut self, now: Instant) {
        self.map
            .retain(|_, (_, t)| now.saturating_duration_since(*t) < CHALLENGE_TTL);
    }

    /// A new challenge for `peer`. `Err` when the OS gives no random bytes, or too many are
    /// out.
    pub fn issue(&mut self, now: Instant, peer: IpAddr) -> Result<String, String> {
        self.expire(now);
        let mut mine: Vec<(String, Instant)> = self
            .map
            .iter()
            .filter(|(_, (p, _))| *p == peer)
            .map(|(k, (_, t))| (k.clone(), *t))
            .collect();
        if mine.len() >= CHALLENGES_PER_PEER {
            mine.sort_by_key(|(_, t)| *t);
            self.map.remove(&mine[0].0);
        }
        if self.map.len() >= CHALLENGES_MAX {
            return Err("too many challenges".into());
        }
        let c = b64url(&random_bytes::<16>()?);
        self.map.insert(c.clone(), (peer, now));
        Ok(c)
    }

    /// Takes a challenge: `true` when it was handed to `peer` and is not used or expired. It is
    /// gone either way.
    pub fn take(&mut self, now: Instant, peer: IpAddr, challenge: &str) -> bool {
        self.expire(now);
        match self.map.remove(challenge) {
            Some((p, _)) if p == peer => true,
            Some(other) => {
                // Not this address's: left for the one it was handed to.
                self.map.insert(challenge.to_owned(), other);
                false
            }
            None => false,
        }
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

/// `K_s` of a session.
pub fn session_key(kd: &[u8; 32], nonce: &str, server_nonce: &str) -> [u8; 32] {
    hmac_sha256(kd, format!("session|{nonce}|{server_nonce}").as_bytes())
}

struct Session {
    device: String,
    key: [u8; 32],
    last_n: u64,
    used: Instant,
}

/// Why a signed request was refused (all answered as one constant `401`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied {
    Malformed,
    UnknownSession,
    BadMac,
    Replayed,
}

/// Open sessions, in memory only.
#[derive(Default)]
pub struct Sessions {
    map: HashMap<String, Session>,
}

impl Sessions {
    /// A new session for a device whose open MAC checked out. `streaming`: the sessions with
    /// an open event stream, never replaced. `Ok((sid, server_nonce))`.
    pub fn open(
        &mut self,
        now: Instant,
        device: &str,
        kd: &[u8; 32],
        nonce: &str,
        streaming: &[String],
    ) -> Result<(String, String), String> {
        self.expire(now);
        let mine = self.map.values().filter(|s| s.device == device).count();
        if mine >= PER_DEVICE {
            let oldest = self
                .map
                .iter()
                .filter(|(k, s)| s.device == device && !streaming.contains(k))
                .min_by_key(|(_, s)| s.used)
                .map(|(k, _)| k.clone())
                .ok_or_else(|| "every session of this device has a stream".to_owned())?;
            self.map.remove(&oldest);
        }
        let sid = b64url(&random_bytes::<16>()?);
        let server_nonce = b64url(&random_bytes::<16>()?);
        self.map.insert(
            sid.clone(),
            Session {
                device: device.to_owned(),
                key: session_key(kd, nonce, &server_nonce),
                last_n: 0,
                used: now,
            },
        );
        Ok((sid, server_nonce))
    }

    fn expire(&mut self, now: Instant) {
        self.map
            .retain(|_, s| now.saturating_duration_since(s.used) < IDLE);
    }

    /// Check a signed request. `Ok((device, sid))`; the counter moves on only when the MAC
    /// is right.
    pub fn verify(
        &mut self,
        now: Instant,
        auth: Option<&str>,
        method: &str,
        path: &str,
        body: &[u8],
    ) -> Result<(String, String), Denied> {
        self.expire(now);
        let s = auth
            .and_then(parse_authorization)
            .ok_or(Denied::Malformed)?;
        let sess = self.map.get_mut(&s.sid).ok_or(Denied::UnknownSession)?;
        let want = hmac_sha256(
            &sess.key,
            canonical(method, path, &s.sid, s.n, body).as_bytes(),
        );
        if !ct_eq(&want, &s.mac) {
            return Err(Denied::BadMac);
        }
        if s.n <= sess.last_n {
            return Err(Denied::Replayed);
        }
        sess.last_n = s.n;
        sess.used = now;
        Ok((sess.device.clone(), s.sid))
    }

    /// Whether a session is still open (an event stream checks this as it runs).
    pub fn alive(&mut self, now: Instant, sid: &str) -> bool {
        self.expire(now);
        self.map.contains_key(sid)
    }

    /// Keep a session with an open event stream from going idle.
    pub fn touch(&mut self, now: Instant, sid: &str) {
        if let Some(s) = self.map.get_mut(sid) {
            s.used = now;
        }
    }

    /// End every session of a device (removed on the PC).
    pub fn end_device(&mut self, device: &str) {
        self.map.retain(|_, s| s.device != device);
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

/// Failures per address.
#[derive(Default)]
pub struct FailLimit {
    by_peer: HashMap<IpAddr, (Instant, u32, Option<Instant>)>,
}

impl FailLimit {
    /// The address is refused now (`429`).
    pub fn blocked(&mut self, now: Instant, peer: IpAddr) -> bool {
        match self.by_peer.get(&peer) {
            Some((_, _, Some(until))) if now < *until => true,
            Some((_, _, Some(_))) => {
                self.by_peer.remove(&peer);
                false
            }
            _ => false,
        }
    }

    /// How long the address is still refused (`None`: not refused).
    pub fn wait_left(&mut self, now: Instant, peer: IpAddr) -> Option<Duration> {
        if !self.blocked(now, peer) {
            return None;
        }
        let until = self.by_peer.get(&peer)?.2?;
        Some(until.saturating_duration_since(now))
    }

    /// Note one failure; `true` when this one starts a block. A failure while blocked changes
    /// nothing (it never ends the block early).
    pub fn fail(&mut self, now: Instant, peer: IpAddr) -> bool {
        if self.by_peer.len() > 1024 {
            self.by_peer.retain(|_, (t, _, b)| {
                b.is_some_and(|u| now < u) || now.saturating_duration_since(*t) < FAIL_WINDOW
            });
        }
        let e = self.by_peer.entry(peer).or_insert((now, 0, None));
        if e.2.is_some_and(|until| now < until) {
            return false;
        }
        if now.saturating_duration_since(e.0) >= FAIL_WINDOW {
            *e = (now, 0, None);
        }
        e.1 += 1;
        if e.1 >= FAIL_MAX && e.2.is_none() {
            e.2 = Some(now + FAIL_BLOCK);
            return true;
        }
        false
    }

    pub fn clear(&mut self) {
        self.by_peer.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    use crate::lan::tests::{key, nonce};

    fn header(key: &[u8; 32], sid: &str, n: u64, method: &str, path: &str, body: &[u8]) -> String {
        let mac = hmac_sha256(key, canonical(method, path, sid, n, body).as_bytes());
        format!("CodexLan sid={sid},n={n},mac={}", hex(&mac))
    }

    #[test]
    fn authorization_parser_limits() {
        let sid = "A".repeat(22);
        let mac = "ab".repeat(32);
        assert!(parse_authorization(&format!("CodexLan sid={sid},n=1,mac={mac}")).is_some());
        for bad in [
            String::new(),
            format!("Bearer {sid}"),
            format!("CodexLan sid={sid},n=1"),
            format!("CodexLan sid={sid},n=1,mac={mac},x=1"),
            format!("CodexLan sid={sid},sid={sid},n=1,mac={mac}"),
            format!("CodexLan sid={sid},n=-1,mac={mac}"),
            format!("CodexLan sid={sid},n=99999999999999999,mac={mac}"),
            format!("CodexLan sid=short,n=1,mac={mac}"),
            format!("CodexLan sid={sid},n=1,mac=zz"),
            format!("CodexLan sid={sid},n=1,mac={}", "ab".repeat(200)),
            format!("CodexLan sid={sid} n=1 mac={mac}"),
        ] {
            assert!(parse_authorization(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn counter_replay_wrong_session_and_revoked_device() {
        let now = Instant::now();
        let mut s = Sessions::default();
        let (sid, sn) = s.open(now, "dev-a", key(), nonce(), &[]).unwrap();
        let ks = session_key(key(), nonce(), &sn);
        let h1 = header(&ks, &sid, 1, "POST", "/api/c/telemetry_status", b"{}");
        assert_eq!(
            s.verify(now, Some(&h1), "POST", "/api/c/telemetry_status", b"{}"),
            Ok(("dev-a".into(), sid.clone()))
        );
        assert_eq!(
            s.verify(now, Some(&h1), "POST", "/api/c/telemetry_status", b"{}"),
            Err(Denied::Replayed),
            "the same counter again"
        );
        let h2 = header(&ks, &sid, 2, "POST", "/api/c/telemetry_status", b"{}");
        assert_eq!(
            s.verify(now, Some(&h2), "POST", "/api/c/telemetry_usage", b"{}"),
            Err(Denied::BadMac),
            "another path"
        );
        assert_eq!(
            s.verify(
                now,
                Some(&h2),
                "POST",
                "/api/c/telemetry_status",
                b"{\"x\":1}"
            ),
            Err(Denied::BadMac),
            "another body"
        );
        let other = header(&ks, &"B".repeat(22), 3, "GET", "/api/events", b"");
        assert_eq!(
            s.verify(now, Some(&other), "GET", "/api/events", b""),
            Err(Denied::UnknownSession)
        );
        s.end_device("dev-a");
        assert_eq!(
            s.verify(now, Some(&h2), "POST", "/api/c/telemetry_status", b"{}"),
            Err(Denied::UnknownSession)
        );
        assert_eq!(s.verify(now, None, "GET", "/", b""), Err(Denied::Malformed));
    }

    #[test]
    fn idle_sessions_end_and_an_open_never_ends_a_streaming_session() {
        let now = Instant::now();
        let at = |s: u64| now + Duration::from_secs(s);
        let mut s = Sessions::default();
        let mut sids = Vec::new();
        for i in 0..PER_DEVICE as u64 {
            sids.push(s.open(at(i), "d", key(), nonce(), &[]).unwrap().0);
        }
        // Every session but the newest has a stream: the newest goes, not the oldest.
        let streaming: Vec<String> = sids[..PER_DEVICE - 1].to_vec();
        let k = PER_DEVICE as u64;
        let (next, _) = s.open(at(k), "d", key(), nonce(), &streaming).unwrap();
        for sid in &streaming {
            assert!(s.alive(at(k), sid), "a streaming session stays");
        }
        assert!(!s.alive(at(k), &sids[PER_DEVICE - 1]));
        // No stream anywhere: the oldest goes.
        let (_, _) = s.open(at(k + 1), "d", key(), nonce(), &[]).unwrap();
        assert!(!s.alive(at(k + 1), &sids[0]), "the oldest went");
        assert!(s.alive(at(k + 1), &next));
        // Every session streaming (not reachable with the stream cap): refused, nothing ends.
        let all: Vec<String> = s.map.keys().cloned().collect();
        assert!(s.open(at(k + 2), "d", key(), nonce(), &all).is_err());
        assert_eq!(s.map.len(), PER_DEVICE);
        assert!(!s.alive(at(k + 1) + IDLE, &next));
        const { assert!(PER_DEVICE > super::super::STREAMS_PER_DEVICE) };
    }

    #[test]
    fn challenges_are_used_once_by_their_own_address_and_expire() {
        let now = Instant::now();
        let a = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 40));
        let b = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 41));
        let mut c = Challenges::default();
        let x = c.issue(now, a).unwrap();
        assert!(!c.take(now, b, &x), "another address");
        assert!(c.take(now, a, &x));
        assert!(!c.take(now, a, &x), "used once");
        let y = c.issue(now, a).unwrap();
        assert!(!c.take(now + CHALLENGE_TTL, a, &y), "expired");
        // Per address: a new one replaces the oldest, another address keeps its own.
        let theirs = c.issue(now, b).unwrap();
        let first = c.issue(now, a).unwrap();
        for i in 1..=CHALLENGES_PER_PEER as u64 {
            c.issue(now + Duration::from_millis(i), a).unwrap();
        }
        assert!(!c.take(now, a, &first));
        assert!(c.take(now, b, &theirs));
        assert!(!c.take(now, a, "not-a-challenge"));
    }

    #[test]
    fn the_open_mac_binds_the_challenge() {
        assert_ne!(
            open_mac(key(), nonce(), "c1"),
            open_mac(key(), nonce(), "c2")
        );
        assert_eq!(
            open_mac(key(), nonce(), "c1"),
            hmac_sha256(key(), format!("open|{}|c1", nonce()).as_bytes())
        );
    }

    #[test]
    fn failures_block_an_address_for_a_minute() {
        let now = Instant::now();
        let peer = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 40));
        let mut f = FailLimit::default();
        for i in 0..FAIL_MAX {
            assert!(!f.blocked(now, peer));
            let started = f.fail(now, peer);
            assert_eq!(started, i + 1 == FAIL_MAX);
        }
        assert!(f.blocked(now + Duration::from_secs(59), peer));
        assert!(!f.blocked(now + FAIL_BLOCK, peer));
    }

    #[test]
    fn a_failure_while_blocked_never_ends_the_block_early() {
        let t0 = Instant::now();
        let s = |x: u64| t0 + Duration::from_secs(x);
        let peer = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 40));
        let mut f = FailLimit::default();
        for _ in 0..FAIL_MAX - 1 {
            f.fail(t0, peer);
        }
        assert!(f.fail(s(59), peer), "the tenth starts the block");
        assert!(!f.fail(s(61), peer), "past the window, still blocked");
        assert!(f.blocked(s(62), peer));
        assert!(f.blocked(s(118), peer));
        assert!(!f.blocked(s(119), peer));
    }

    #[test]
    fn protocol_fixture_request_mac() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/lan-crypto-vectors.json"
        );
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let p = &v["protocol"];
        let kd: [u8; 32] = unhex(p["device_key_hex"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let sn = &p["session"];
        let ks = session_key(
            &kd,
            sn["nonce"].as_str().unwrap(),
            sn["server_nonce"].as_str().unwrap(),
        );
        assert_eq!(hex(&ks), p["session_key_hex"].as_str().unwrap());
        let r = &p["request"];
        let c = canonical(
            r["method"].as_str().unwrap(),
            r["path"].as_str().unwrap(),
            r["sid"].as_str().unwrap(),
            r["n"].as_u64().unwrap(),
            r["body"].as_str().unwrap().as_bytes(),
        );
        assert_eq!(c, r["canonical"].as_str().unwrap());
        assert_eq!(
            hex(&hmac_sha256(&ks, c.as_bytes())),
            r["mac_hex"].as_str().unwrap()
        );
        let o = &p["open"];
        assert_eq!(
            hex(&open_mac(
                &kd,
                o["nonce"].as_str().unwrap(),
                o["challenge"].as_str().unwrap()
            )),
            o["mac_hex"].as_str().unwrap()
        );
        let w = &p["wait"];
        let pk = unhex(w["key_hex"].as_str().unwrap()).unwrap();
        assert_eq!(
            hex(&super::super::pairing::wait_proof(
                &pk,
                w["request"].as_str().unwrap()
            )),
            w["proof_hex"].as_str().unwrap()
        );
    }
}
