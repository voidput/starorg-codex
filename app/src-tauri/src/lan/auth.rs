//! Sessions and signed requests (no cookie, no ambient credential at all).
//!
//! - `POST /api/session {device, nonce, mac}` with `mac = HMAC(K_d, "open|" + nonce)` opens a
//!   session: `{sid, server_nonce}`, and both sides work out
//!   `K_s = HMAC(K_d, "session|" + nonce + "|" + server_nonce)`. Sessions live in memory
//!   only, end after 10 idle minutes, and are gone when the server stops; two per device
//!   (a third replaces the oldest).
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
/// Sessions per device.
pub const PER_DEVICE: usize = 2;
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
    /// A new session for a device whose open MAC checked out. `Ok((sid, server_nonce))`.
    pub fn open(
        &mut self,
        now: Instant,
        device: &str,
        kd: &[u8; 32],
        nonce: &str,
    ) -> Result<(String, String), String> {
        self.expire(now);
        let mut mine: Vec<(&String, Instant)> = self
            .map
            .iter()
            .filter(|(_, s)| s.device == device)
            .map(|(k, s)| (k, s.used))
            .collect();
        if mine.len() >= PER_DEVICE {
            mine.sort_by_key(|(_, t)| *t);
            let oldest = mine[0].0.clone();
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

    pub fn len(&self) -> usize {
        self.map.len()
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

    /// Note one failure; `true` when this one starts a block.
    pub fn fail(&mut self, now: Instant, peer: IpAddr) -> bool {
        if self.by_peer.len() > 1024 {
            self.by_peer.retain(|_, (t, _, b)| {
                b.is_some() || now.saturating_duration_since(*t) < FAIL_WINDOW
            });
        }
        let e = self.by_peer.entry(peer).or_insert((now, 0, None));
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

    const KD: [u8; 32] = [9; 32];
    const NONCE: &str = "device-nonce-0123456789";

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
        let (sid, sn) = s.open(now, "dev-a", &KD, NONCE).unwrap();
        let ks = session_key(&KD, NONCE, &sn);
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
    fn idle_sessions_end_and_two_per_device() {
        let now = Instant::now();
        let mut s = Sessions::default();
        let (a, _) = s.open(now, "d", &KD, NONCE).unwrap();
        let (b, _) = s
            .open(now + Duration::from_secs(1), "d", &KD, NONCE)
            .unwrap();
        let (c, _) = s
            .open(now + Duration::from_secs(2), "d", &KD, NONCE)
            .unwrap();
        assert!(
            !s.alive(now + Duration::from_secs(2), &a),
            "the oldest went"
        );
        assert!(s.alive(now + Duration::from_secs(2), &b));
        assert!(!s.alive(now + IDLE + Duration::from_secs(3), &c));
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
        let ks = session_key(&kd, "nonce-a", "nonce-b");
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
    }
}
