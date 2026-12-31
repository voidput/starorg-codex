//! Room ids and "my rooms" (sc-tel-relay `docs/protocol.md`, Rooms: "Room id", "My rooms", and
//! close code 4409). **The relay side is not released yet: these shapes may still change.**
//! Every shape lives here, so a change is one edit.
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
//! The pure half: the shapes and limits. The `GET /rooms` itself (`my_rooms()`) and the read of
//! a `welcome` message live in starorg-relay.

use serde::Deserialize;
use std::time::Duration;

/// The capability in `welcome.caps`.
pub const CAP: &str = "room_id";
/// The `hello` field that names the room from last time.
pub const HELLO_FIELD: &str = "room_id";
/// Close code: the room is not the one named by `room_id` in `hello`.
pub const OTHER_ROOM: u16 = 4409;
/// The status text for [`OTHER_ROOM`] (the relay's own close text is not shown for it).
pub const OTHER_ROOM_REASON: &str = "another room has this name now";
/// Close code: the managed room has ended.
pub const ROOM_ENDED: u16 = 4410;
/// The status text for [`ROOM_ENDED`].
pub const ROOM_ENDED_REASON: &str = "The room has ended.";
/// Close code: the relay wants a new grant for this managed room, which the app cannot ask for.
pub const NEW_GRANT: u16 = 4402;
/// The status text for [`NEW_GRANT`].
pub const NEW_GRANT_REASON: &str =
    "The relay needs a new permission for this room. Ask who runs it.";

/// The app's own words for a close that is about the room: a final stop, never tried again by
/// itself, and the relay's own close text is not shown. `None`: any other code.
pub fn final_reason(code: u16) -> Option<&'static str> {
    match code {
        OTHER_ROOM => Some(OTHER_ROOM_REASON),
        ROOM_ENDED => Some(ROOM_ENDED_REASON),
        NEW_GRANT => Some(NEW_GRANT_REASON),
        _ => None,
    }
}
/// `GET /rooms` gives up after this long.
pub const ROOMS_TIMEOUT: Duration = Duration::from_secs(8);
/// A `Retry-After` is followed up to this long.
pub const RETRY_AFTER_MAX: Duration = Duration::from_secs(600);
/// At most this many rooms are read from one answer.
const MAX_ROOMS: usize = 256;

/// A room id: exactly 32 lowercase hex characters. Not a secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoomId(String);

impl RoomId {
    pub fn parse(s: &str) -> Option<Self> {
        (s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
            .then(|| Self(s.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a `welcome` says about the room's id.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WelcomeRoom {
    /// The relay has room ids (`welcome.caps`).
    pub cap: bool,
    /// The id it gave; `None` without the cap or when it is not a well-formed id.
    pub id: Option<RoomId>,
}

impl WelcomeRoom {
    /// From a `welcome`'s `caps` and `room_id` (starorg-relay reads its `Welcome` with this).
    pub fn new(caps: &[String], room_id: &str) -> Self {
        let cap = caps.iter().any(|c| c == CAP);
        Self {
            cap,
            id: cap.then(|| RoomId::parse(room_id)).flatten(),
        }
    }
}

/// One of the account's open rooms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyRoom {
    pub id: RoomId,
    pub name: String,
    /// Accounts connected.
    pub online: u32,
    /// `guest`, `member`, `officer` or `host` (anything else is kept as it came, cut short).
    pub rank: String,
    pub host: bool,
    pub managed: bool,
}

#[derive(Deserialize)]
struct RawRoom {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    online: u64,
    #[serde(default)]
    rank: String,
    #[serde(default)]
    host: bool,
    #[serde(default)]
    managed: bool,
}

#[derive(Deserialize)]
struct RawRooms {
    rooms: Vec<serde_json::Value>,
}

/// The body of a 200: the rooms with a well-formed id and name; others are skipped. `None`:
/// not that shape at all.
pub fn parse_rooms(body: &str) -> Option<Vec<MyRoom>> {
    let raw: RawRooms = serde_json::from_str(body).ok()?;
    Some(
        raw.rooms
            .into_iter()
            .take(MAX_ROOMS)
            .filter_map(|v| serde_json::from_value::<RawRoom>(v).ok())
            .filter_map(|r| {
                Some(MyRoom {
                    id: RoomId::parse(&r.id)?,
                    name: crate::normalize_label(&r.name)?,
                    online: u32::try_from(r.online).unwrap_or(u32::MAX),
                    rank: r.rank.chars().take(16).collect(),
                    host: r.host,
                    managed: r.managed,
                })
            })
            .collect(),
    )
}

/// The answer to `GET /rooms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MyRooms {
    /// 200: the account's open rooms (a room not in it is closed, or put the account out).
    Listed(Vec<MyRoom>),
    /// 404: an older relay without it.
    NotSupported,
    /// 401, or no token for this relay (then nothing was sent).
    SignIn,
    /// 429: wait this long (`Retry-After`, capped; `None` when it gave none).
    Busy(Option<Duration>),
    /// A network error, 5xx or an answer of another shape.
    Unreachable(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn room_ids_are_32_lowercase_hex() {
        assert!(RoomId::parse(ID).is_some());
        for bad in [
            "",
            "0123",
            &ID.to_uppercase(),
            &format!("{ID}0"),
            &ID.replace('a', "g"),
        ] {
            assert!(RoomId::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_welcome_says_the_cap_and_the_id() {
        let caps = |list: &[&str]| -> Vec<String> { list.iter().map(|c| c.to_string()).collect() };
        // The cap with a good id.
        assert_eq!(
            WelcomeRoom::new(&caps(&["other", CAP]), ID),
            WelcomeRoom {
                cap: true,
                id: RoomId::parse(ID),
            }
        );
        // The cap with a bad id.
        for bad in ["", "bad", &ID.to_uppercase()] {
            assert_eq!(
                WelcomeRoom::new(&caps(&[CAP]), bad),
                WelcomeRoom {
                    cap: true,
                    id: None,
                },
                "{bad}"
            );
        }
        // An id without the cap.
        assert_eq!(
            WelcomeRoom::new(&caps(&["other"]), ID),
            WelcomeRoom::default()
        );
        assert_eq!(WelcomeRoom::new(&[], ID), WelcomeRoom::default());
    }

    #[test]
    fn the_list_reads_its_shape_and_skips_bad_rows() {
        let body = format!(
            r#"{{"rooms":[{{"id":"{ID}","name":"test125","online":2,"rank":"host","host":true,"managed":false}},
               {{"id":"bad","name":"x","online":1,"rank":"member","host":false,"managed":false}},
               {{"id":"{ID}","name":"","online":1}}, 7]}}"#
        );
        let rooms = parse_rooms(&body).unwrap();
        assert_eq!(
            rooms,
            vec![MyRoom {
                id: RoomId::parse(ID).unwrap(),
                name: "test125".into(),
                online: 2,
                rank: "host".into(),
                host: true,
                managed: false,
            }]
        );
        assert_eq!(parse_rooms(r#"{"rooms":[]}"#), Some(vec![]));
        assert_eq!(parse_rooms("[]"), None);
    }
}
