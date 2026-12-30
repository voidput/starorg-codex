//! The host's room check (spec section 9, "Room check"; copied from `starorg-relay`'s
//! `rooms.rs` `my_rooms()` and `signin.rs` `answers()`): `GET /rooms` with the stored token,
//! read with `starorg_share::rooms::parse_rooms`, and `GET /healthz` with nothing of the
//! player. A plugin has no part in it and never sees an answer. Both at most 6 a minute
//! together; both go through the address check; neither follows a redirect.

use crate::http::{agent_for, failure};
use crate::target::{CheckError, Policy, Resolve, check_target};
use crate::{Window, lock};
use starorg_share::rooms::{MyRooms, RETRY_AFTER_MAX, ROOMS_TIMEOUT, parse_rooms};
use starorg_share::{ClientToken, RelayAddress};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The largest `/rooms` answer read, in bytes.
pub const MAX_ROOMS_ANSWER: u64 = 256 * 1024;
/// What is read of a `/healthz` answer, in bytes.
pub const HEALTHZ_READ: u64 = 1024;
/// The two GETs together, at most this many a minute (section 7, (p)).
pub const GETS_PER_MINUTE: usize = 6;
/// `GET /healthz` gives up after this long (today's `answers()` uses the 20 s of the POSTs).
pub const HEALTHZ_TIMEOUT: Duration = Duration::from_secs(20);

/// Why `GET /healthz` says the relay does not answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HealthError {
    #[error("the relay answered HTTP {0}")]
    Http(u16),
    /// A network failure class (`network`, `timeout`, `tls`...).
    #[error("cannot reach the relay ({0})")]
    Network(&'static str),
    /// Over the 6 a minute: ask again after this long.
    #[error("asked too often")]
    Busy(Duration),
    #[error(transparent)]
    Address(CheckError),
}

/// The room check of one plugin slot: its own rate window.
pub struct RoomCheck {
    resolver: Arc<dyn Resolve>,
    rate: Mutex<Window>,
}

impl fmt::Debug for RoomCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RoomCheck { .. }")
    }
}

impl RoomCheck {
    pub fn new(resolver: Arc<dyn Resolve>) -> Self {
        Self {
            resolver,
            rate: Mutex::new(Window::new(GETS_PER_MINUTE, Duration::from_secs(60))),
        }
    }

    /// `GET <relay>/rooms` with the token. The token goes only to the relay it belongs to and
    /// that the host stored it under (`stored_under`, an origin): for another one nothing is
    /// sent and the answer is [`MyRooms::SignIn`]. A redirect is not followed
    /// ([`MyRooms::Unreachable`]); over the rate it is [`MyRooms::Busy`]. `Err`: the address
    /// check refused, nothing was sent. Blocking.
    pub fn my_rooms(
        &self,
        relay: &RelayAddress,
        token: &ClientToken,
        stored_under: &str,
        policy: &Policy,
    ) -> Result<MyRooms, CheckError> {
        if stored_under != relay.origin() || !token.is_for(relay) {
            return Ok(MyRooms::SignIn);
        }
        if let Err(wait) = lock(&self.rate).take(Instant::now()) {
            return Ok(MyRooms::Busy(Some(wait.min(RETRY_AFTER_MAX))));
        }
        let checked = check_target(&self.resolver, relay, policy, ROOMS_TIMEOUT)?;
        let res = agent_for(relay, &checked, ROOMS_TIMEOUT)
            .get(format!("{}/rooms", relay.auth_base()))
            .header("Authorization", format!("Bearer {}", token.expose_secret()))
            .call();
        let mut res = match res {
            Ok(r) => r,
            Err(e) => {
                return Ok(MyRooms::Unreachable(format!(
                    "cannot reach the relay ({})",
                    failure(&e).code()
                )));
            }
        };
        let status = res.status().as_u16();
        let retry_after = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|s| Duration::from_secs(s).min(RETRY_AFTER_MAX));
        let body = res
            .body_mut()
            .with_config()
            .limit(MAX_ROOMS_ANSWER)
            .read_to_string();
        Ok(match status {
            200 => match body.ok().as_deref().and_then(parse_rooms) {
                Some(rooms) => MyRooms::Listed(rooms),
                None => MyRooms::Unreachable("the relay's list of rooms could not be read".into()),
            },
            401 => MyRooms::SignIn,
            404 => MyRooms::NotSupported,
            429 => MyRooms::Busy(retry_after),
            s => MyRooms::Unreachable(format!("the relay answered HTTP {s}")),
        })
    }

    /// `GET /healthz`: whether the relay server answers at all. The request carries no token,
    /// no room, no name and no cookie. Any HTTP answer below 500 counts as answering (a relay
    /// behind a proxy may not route this path; a redirect is an answer, never followed); 5xx
    /// and network errors do not. At most 1 KiB of the answer is read. Blocking.
    pub fn answers(&self, relay: &RelayAddress, policy: &Policy) -> Result<(), HealthError> {
        lock(&self.rate)
            .take(Instant::now())
            .map_err(HealthError::Busy)?;
        let checked = check_target(&self.resolver, relay, policy, HEALTHZ_TIMEOUT)
            .map_err(HealthError::Address)?;
        let mut res = agent_for(relay, &checked, HEALTHZ_TIMEOUT)
            .get(format!("{}/healthz", relay.auth_base()))
            .call()
            .map_err(|e| HealthError::Network(failure(&e).code()))?;
        let status = res.status().as_u16();
        // Read (and drop) a little of the body so the connection ends cleanly.
        let _ = res
            .body_mut()
            .with_config()
            .limit(HEALTHZ_READ)
            .read_to_vec();
        if status >= 500 {
            return Err(HealthError::Http(status));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::tests::{loopback, mock_once, relay, system, tripwire, untouched};
    use starorg_share::secret::tests::fake_token;
    use std::net::TcpListener;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn token(r: &RelayAddress) -> ClientToken {
        ClientToken::parse(&fake_token("client", 4_102_444_800))
            .unwrap()
            .for_relay(r)
    }

    fn rooms(r: &RelayAddress) -> MyRooms {
        RoomCheck::new(system())
            .my_rooms(r, &token(r), r.origin(), &loopback())
            .unwrap()
    }

    #[test]
    fn answers_asks_healthz_and_sends_nothing_about_the_player() {
        let (port, req) = mock_once("200 OK", "ok");
        let check = RoomCheck::new(system());
        check.answers(&relay(port), &loopback()).unwrap();
        let req = req.recv().unwrap();
        assert!(req.starts_with("GET /healthz HTTP/1.1"), "{req}");
        let lower = req.to_ascii_lowercase();
        for never in [
            "authorization",
            "cookie",
            "room",
            "token",
            "bearer",
            "pilot",
        ] {
            assert!(!lower.contains(never), "{never} in {req}");
        }
        // Not routed (404) is still an answer; a server error is not.
        let (port, _) = mock_once("404 Not Found", "");
        assert!(check.answers(&relay(port), &loopback()).is_ok());
        let (port, _) = mock_once("503 Service Unavailable", "");
        assert_eq!(
            check.answers(&relay(port), &loopback()).unwrap_err(),
            HealthError::Http(503)
        );
        // Nothing listening.
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(matches!(
            check.answers(&relay(free), &loopback()).unwrap_err(),
            HealthError::Network(_)
        ));
    }

    #[test]
    fn my_rooms_sends_the_token_to_its_relay_only_and_reads_each_answer() {
        let body = format!(
            r#"{{"rooms":[{{"id":"{ID}","name":"test125","online":3,"rank":"member","host":false,"managed":false}}]}}"#
        );
        let (port, req) = mock_once("200 OK", &body);
        let MyRooms::Listed(list) = rooms(&relay(port)) else {
            panic!()
        };
        assert_eq!(list[0].online, 3);
        let req = req.recv().unwrap();
        assert!(req.starts_with("GET /rooms HTTP/1.1"), "{req}");
        let lower = req.to_ascii_lowercase();
        assert!(lower.contains("authorization: bearer "), "{req}");
        assert!(
            !lower.contains("cookie") && !lower.contains("test125"),
            "{req}"
        );

        for (head, want) in [
            ("401 Unauthorized", MyRooms::SignIn),
            ("404 Not Found", MyRooms::NotSupported),
            (
                "429 Too Many Requests\r\nRetry-After: 30",
                MyRooms::Busy(Some(Duration::from_secs(30))),
            ),
            (
                "429 Too Many Requests\r\nRetry-After: 99999",
                MyRooms::Busy(Some(RETRY_AFTER_MAX)),
            ),
            ("429 Too Many Requests", MyRooms::Busy(None)),
            (
                "503 Service Unavailable",
                MyRooms::Unreachable("the relay answered HTTP 503".into()),
            ),
        ] {
            let (port, _req) = mock_once(head, "{}");
            assert_eq!(rooms(&relay(port)), want, "{head}");
        }
        let (port, _req) = mock_once("200 OK", "not json");
        assert!(matches!(rooms(&relay(port)), MyRooms::Unreachable(_)));
        // Over the cap.
        let (port, _req) = mock_once(
            "200 OK",
            &format!("{{\"rooms\":[],\"x\":\"{}\"}}", "a".repeat(300 * 1024)),
        );
        assert!(matches!(rooms(&relay(port)), MyRooms::Unreachable(_)));
    }

    #[test]
    fn a_token_of_another_relay_is_never_sent() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let here = relay(l.local_addr().unwrap().port());
        let other = relay(1);
        let check = RoomCheck::new(system());
        let p = loopback();
        assert_eq!(
            check.my_rooms(&here, &token(&other), here.origin(), &p),
            Ok(MyRooms::SignIn)
        );
        // An unbound token is not sent either.
        let unbound = ClientToken::parse(&fake_token("client", 4_102_444_800)).unwrap();
        assert_eq!(
            check.my_rooms(&here, &unbound, here.origin(), &p),
            Ok(MyRooms::SignIn)
        );
        // Bound to this relay, but stored under another address.
        assert_eq!(
            check.my_rooms(&here, &token(&here), other.origin(), &p),
            Ok(MyRooms::SignIn)
        );
        l.set_nonblocking(true).unwrap();
        assert!(l.accept().is_err(), "nothing connected");
    }

    #[test]
    fn a_relay_that_cannot_be_reached_says_so() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let r = relay(l.local_addr().unwrap().port());
        drop(l);
        assert!(matches!(rooms(&r), MyRooms::Unreachable(_)));
    }

    /// Spec section 16, `room_check_is_the_hosts` (the network half): the token goes to no
    /// other address, a redirect is refused on both GETs, `/healthz` carries nothing of the
    /// player (above), both go through the address check and count against one 6 a minute.
    #[test]
    fn room_check_is_the_hosts() {
        // A redirect on /rooms: not followed, the token goes nowhere else.
        let (port_t, hit) = tripwire();
        let (port, _) = mock_once(
            &format!("302 Found\r\nLocation: http://127.0.0.1:{port_t}/rooms"),
            "",
        );
        assert_eq!(
            rooms(&relay(port)),
            MyRooms::Unreachable("the relay answered HTTP 302".into())
        );
        // On /healthz: an answer, still not followed.
        let (port, _) = mock_once(
            &format!("307 Temporary Redirect\r\nLocation: http://127.0.0.1:{port_t}/healthz"),
            "",
        );
        assert!(
            RoomCheck::new(system())
                .answers(&relay(port), &loopback())
                .is_ok()
        );
        assert!(untouched(&hit), "a redirect was followed");

        // Address check: an unconfirmed loopback and an own port send nothing.
        let (port, hit) = tripwire();
        let r = relay(port);
        let check = RoomCheck::new(system());
        assert!(matches!(
            check.my_rooms(&r, &token(&r), r.origin(), &Policy::default()),
            Err(CheckError::NotConfirmed(_))
        ));
        let own = Policy {
            own_ports: vec![port],
            ..loopback()
        };
        assert_eq!(
            check.answers(&r, &own),
            Err(HealthError::Address(CheckError::Refused(
                crate::Refusal::OwnPort
            )))
        );
        assert!(untouched(&hit));

        // Six a minute, the two together.
        let check = RoomCheck::new(system());
        let (port, hit) = tripwire();
        let r = relay(port);
        for _ in 0..GETS_PER_MINUTE {
            let _ = check.my_rooms(&r, &token(&r), r.origin(), &Policy::default());
        }
        assert!(matches!(
            check.my_rooms(&r, &token(&r), r.origin(), &loopback()),
            Ok(MyRooms::Busy(Some(_)))
        ));
        assert!(matches!(
            check.answers(&r, &loopback()),
            Err(HealthError::Busy(_))
        ));
        assert!(untouched(&hit));
    }
}
