//! Room ids and "my rooms" (sc-tel-relay `docs/protocol.md`, Rooms: "Room id", "My rooms", and
//! close code 4409). **The relay side is not released yet: these shapes may still change.**
//! Every shape lives in starorg-share's `rooms`, so a change is one edit.
//!
//! - A relay that has them says `"room_id"` in `welcome.caps` and gives `welcome.room_id`
//!   (32 lowercase hex, made by the relay; a room made again under the same name gets another).
//! - `hello` may carry `"room_id"`: a room of that name with another id is refused with close
//!   4409 ("this is not the room from last time"), never retried by itself. Relays without the
//!   cap ignore the field.
//! - `GET /rooms` with `Authorization: Bearer <client token>`: the rooms open now that the
//!   account made or was let into, `{"rooms":[{"id","name","online","rank","host","managed"}]}`.
//!   It joins nothing and shows the caller to nobody. 401 without a valid token, 404 on a relay
//!   without it, 429 with `Retry-After` over the rate limit.
//!
//! The shapes and limits are starorg-share's ([`starorg_share::rooms`], re-exported here); the
//! `GET` itself and the read of a `welcome` are this crate's.

use crate::RelayAddress;
use crate::protocol::Welcome;
use crate::secret::ClientToken;
use crate::signin::{agent_with, net_error};
use std::time::Duration;

pub use starorg_share::rooms::*;

impl From<&Welcome> for WelcomeRoom {
    /// What a `welcome` says about the room's id.
    fn from(w: &Welcome) -> Self {
        Self::new(&w.caps, &w.room_id)
    }
}

/// `GET <relay>/rooms` with the token. The token goes only to the relay it belongs to: for
/// another one nothing is sent and the answer is [`MyRooms::SignIn`]. No redirect is followed.
/// Blocking.
pub fn my_rooms(relay: &RelayAddress, token: &ClientToken) -> MyRooms {
    if !token.is_for(relay) {
        return MyRooms::SignIn;
    }
    let res = agent_with(relay, ROOMS_TIMEOUT)
        .get(format!("{}/rooms", relay.auth_base()))
        .header("Authorization", format!("Bearer {}", token.expose_secret()))
        .call();
    let mut res = match res {
        Ok(r) => r,
        Err(e) => return MyRooms::Unreachable(net_error(&e).to_string()),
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
        .limit(256 * 1024)
        .read_to_string();
    match status {
        200 => match body.ok().as_deref().and_then(parse_rooms) {
            Some(rooms) => MyRooms::Listed(rooms),
            None => MyRooms::Unreachable("the relay's list of rooms could not be read".into()),
        },
        401 => MyRooms::SignIn,
        404 => MyRooms::NotSupported,
        429 => MyRooms::Busy(retry_after),
        s => MyRooms::Unreachable(format!("the relay answered HTTP {s}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::tests::fake_token;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn relay(port: u16) -> RelayAddress {
        RelayAddress::parse_setting(&format!("http://127.0.0.1:{port}")).unwrap()
    }

    fn token(r: &RelayAddress) -> ClientToken {
        ClientToken::parse(&fake_token("client", 4_102_444_800))
            .unwrap()
            .for_relay(r)
    }

    /// One HTTP answer (`head` is the status line plus any headers), and the request it got.
    fn serve(head: &str, body: &str) -> (u16, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        let answer = format!(
            "HTTP/1.1 {head}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !String::from_utf8_lossy(&buf).contains("\r\n\r\n") {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            let _ = s.write_all(answer.as_bytes());
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
        });
        (port, rx)
    }

    #[test]
    fn the_welcome_says_the_cap_and_the_id() {
        let w = |s: &str| match crate::protocol::parse_server(s) {
            crate::protocol::ServerMsg::Welcome(w) => WelcomeRoom::from(&w),
            m => panic!("{m:?}"),
        };
        let new = w(&format!(
            r#"{{"op":"welcome","caps":["state","room_id"],"room_id":"{ID}"}}"#
        ));
        assert_eq!(
            new,
            WelcomeRoom {
                cap: true,
                id: RoomId::parse(ID)
            }
        );
        // An old relay: no cap, and an id without it is not believed.
        assert_eq!(
            w(r#"{"op":"welcome","caps":["state"]}"#),
            WelcomeRoom::default()
        );
        assert_eq!(
            w(&format!(
                r#"{{"op":"welcome","caps":["state"],"room_id":"{ID}"}}"#
            )),
            WelcomeRoom::default()
        );
        assert_eq!(
            w(r#"{"op":"welcome","caps":["room_id"],"room_id":"nope"}"#),
            WelcomeRoom {
                cap: true,
                id: None
            }
        );
    }

    #[test]
    fn my_rooms_sends_the_token_to_its_relay_only_and_reads_each_answer() {
        let body = format!(
            r#"{{"rooms":[{{"id":"{ID}","name":"test125","online":3,"rank":"member","host":false,"managed":false}}]}}"#
        );
        let (port, req) = serve("200 OK", &body);
        let r = relay(port);
        let MyRooms::Listed(rooms) = my_rooms(&r, &token(&r)) else {
            panic!()
        };
        assert_eq!(rooms[0].online, 3);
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
            (
                "302 Found\r\nLocation: http://127.0.0.1:1/rooms",
                MyRooms::Unreachable("the relay answered HTTP 302".into()),
            ),
        ] {
            let (port, _req) = serve(head, "{}");
            let r = relay(port);
            assert_eq!(my_rooms(&r, &token(&r)), want, "{head}");
        }
        let (port, _req) = serve("200 OK", "not json");
        let r = relay(port);
        assert!(matches!(my_rooms(&r, &token(&r)), MyRooms::Unreachable(_)));
    }

    #[test]
    fn a_token_of_another_relay_is_never_sent() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let here = relay(l.local_addr().unwrap().port());
        let other = relay(1);
        assert_eq!(my_rooms(&here, &token(&other)), MyRooms::SignIn);
        // An unbound token is not sent either.
        let unbound = ClientToken::parse(&fake_token("client", 4_102_444_800)).unwrap();
        assert_eq!(my_rooms(&here, &unbound), MyRooms::SignIn);
        l.set_nonblocking(true).unwrap();
        assert!(l.accept().is_err(), "nothing connected");
    }

    #[test]
    fn a_relay_that_cannot_be_reached_says_so() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let r = relay(l.local_addr().unwrap().port());
        drop(l);
        assert!(matches!(my_rooms(&r, &token(&r)), MyRooms::Unreachable(_)));
    }
}
