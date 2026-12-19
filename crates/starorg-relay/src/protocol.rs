//! sc-tel-relay protocol version 2, publisher side (`role:"pub"`, no `recv`): the app sends
//! `hello` and `state`, and receives only `wait`, `welcome`, `error` and close frames.

use crate::secret::{ClientToken, InviteCode, Secret};
use serde::Deserialize;
use serde_json::{Value, json};

pub const PROTOCOL_VERSION: u32 = 2;

/// Close codes the relay uses (README, close code table).
pub mod close {
    /// Normal close (ours, when sharing stops).
    pub const NORMAL: u16 = 1000;
    /// Bad hello, wrong room or password, not admitted, removed, name in use, or replaced by
    /// a newer connection: stop and ask the user.
    pub const POLICY: u16 = 1008;
    /// Room or relay full: retry later.
    pub const TRY_LATER: u16 = 1013;
    /// Token missing, invalid or expired: sign in again.
    pub const AUTH: u16 = 4401;
    /// Origin not allowed: stop.
    pub const ORIGIN: u16 = 4403;
}

/// A member state kind this app publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Frame,
    Signals,
    Session,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Frame, Kind::Signals, Kind::Session];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Frame => "frame",
            Kind::Signals => "signals",
            Kind::Session => "session",
        }
    }
}

/// How the app gets into the room: the room password, or an invite code from a join link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Door {
    Password(Secret),
    Invite(InviteCode),
}

/// `welcome.limits`, with the relay's current values as defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// Bytes per message.
    pub msg: usize,
    /// Inbound messages per second (the excess is dropped silently).
    pub rate: u32,
    /// State kinds per member.
    pub kinds: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            msg: 65_536,
            rate: 60,
            kinds: 16,
        }
    }
}

/// Smallest `msg` limit worth publishing under (a filtered frame is a few hundred bytes).
pub const MIN_MSG: usize = 1024;

impl Limits {
    /// The relay's limits as the publisher uses them, or `None` when they leave no room to
    /// publish (a `msg` under [`MIN_MSG`], a `rate` of 0, fewer `kinds` than this app sends).
    /// Values above the relay's documented ones are capped to them (a relay cannot make the
    /// app send more than 64 KB a message or 60 messages a second).
    pub fn usable(self) -> Option<Limits> {
        let d = Limits::default();
        (self.msg >= MIN_MSG && self.rate >= 1 && self.kinds >= Kind::ALL.len()).then(|| Limits {
            msg: self.msg.min(d.msg),
            rate: self.rate.min(d.rate),
            kinds: self.kinds.min(d.kinds),
        })
    }

    /// Whether `msg` fits.
    pub fn fits(&self, msg: &str) -> bool {
        msg.len() <= self.msg
    }
}

/// The parts of `welcome` the app uses.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Welcome {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub room: String,
    /// The member name the relay accepted.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    /// Token expiry as the relay read it, Unix seconds.
    #[serde(default)]
    pub exp: u64,
    #[serde(default)]
    pub limits: Limits,
}

/// A message from the relay, as far as a send-only publisher cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerMsg {
    Welcome(Welcome),
    /// In an "approve" room, until someone lets us in.
    Wait,
    Error {
        code: String,
    },
    /// Anything else (ignored: unknown ops must not break the client).
    Other,
}

pub fn parse_server(text: &str) -> ServerMsg {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return ServerMsg::Other;
    };
    match v.get("op").and_then(Value::as_str) {
        Some("welcome") => serde_json::from_value(v)
            .map(ServerMsg::Welcome)
            .unwrap_or(ServerMsg::Other),
        Some("wait") => ServerMsg::Wait,
        Some("error") => ServerMsg::Error {
            code: v
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(64)
                .collect(),
        },
        _ => ServerMsg::Other,
    }
}

/// The `hello` text. It holds the token and the password or invite: send it, never log it.
/// No `recv`, so the relay sends this socket nothing but `wait`, `welcome` and errors; no
/// `create`, so the app never makes a room.
pub(crate) fn hello_json(
    token: &ClientToken,
    room: &str,
    door: &Door,
    name: Option<&str>,
) -> String {
    let mut hello = json!({
        "op": "hello",
        "v": PROTOCOL_VERSION,
        "role": "pub",
        "room": room,
        "token": token.expose_secret(),
    });
    let m = hello.as_object_mut().expect("object literal");
    match door {
        Door::Password(p) => m.insert("pass".into(), p.expose_secret().into()),
        Door::Invite(i) => m.insert("invite".into(), i.expose_secret().into()),
    };
    if let Some(n) = name {
        m.insert("name".into(), n.into());
    }
    hello.to_string()
}

/// `{"op":"state","kind":..,"data":..}`.
pub fn state_json(kind: Kind, data: &Value) -> String {
    json!({"op": "state", "kind": kind.name(), "data": data}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::tests::fake_token;

    #[test]
    fn hello_is_a_publisher_without_recv() {
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        let invite = InviteCode::parse("0123456789abcdef0123456789abcdef").unwrap();
        let h: Value = serde_json::from_str(&hello_json(
            &token,
            "alpha",
            &Door::Invite(invite),
            Some("Zed"),
        ))
        .unwrap();
        assert_eq!(
            h,
            json!({"op":"hello","v":2,"role":"pub","room":"alpha","token":token.expose_secret(),
                   "invite":"0123456789abcdef0123456789abcdef","name":"Zed"})
        );
        assert!(h.get("recv").is_none() && h.get("create").is_none());

        let h: Value = serde_json::from_str(&hello_json(
            &token,
            "alpha",
            &Door::Password(Secret::new("pw")),
            None,
        ))
        .unwrap();
        assert_eq!(h["pass"], "pw");
        assert!(h.get("invite").is_none() && h.get("name").is_none());
    }

    #[test]
    fn server_messages() {
        let w = parse_server(
            r#"{"op":"welcome","v":2,"caps":["state"],"room":"alpha","role":"pub","id":"1","name":"Zed",
                "write":true,"host":false,"rank":"member","exp":123,"limits":{"msg":1000,"rate":60,"kinds":16,"topics":8}}"#,
        );
        let ServerMsg::Welcome(w) = w else {
            panic!("{w:?}")
        };
        assert_eq!(
            (w.room.as_str(), w.name.as_str(), w.exp),
            ("alpha", "Zed", 123)
        );
        assert_eq!(w.limits.msg, 1000);
        let ServerMsg::Welcome(w) = parse_server(r#"{"op":"welcome","room":"a"}"#) else {
            panic!()
        };
        assert_eq!(w.limits, Limits::default());
        assert_eq!(parse_server(r#"{"op":"wait"}"#), ServerMsg::Wait);
        assert_eq!(
            parse_server(r#"{"op":"error","code":"bad_kind"}"#),
            ServerMsg::Error {
                code: "bad_kind".into()
            }
        );
        assert_eq!(parse_server(r#"{"op":"ping"}"#), ServerMsg::Other);
        assert_eq!(parse_server("not json"), ServerMsg::Other);
    }

    #[test]
    fn state_and_limits() {
        let s = state_json(Kind::Signals, &json!({"armistice": true}));
        assert_eq!(
            serde_json::from_str::<Value>(&s).unwrap(),
            json!({"op":"state","kind":"signals","data":{"armistice":true}})
        );
        let l = Limits {
            msg: 10,
            ..Limits::default()
        };
        assert!(l.fits("0123456789"));
        assert!(!l.fits("0123456789a"));
        assert_eq!(Kind::ALL.map(Kind::name), ["frame", "signals", "session"]);
    }

    #[test]
    fn hostile_limits_are_refused_or_capped() {
        let l = |msg, rate, kinds| Limits { msg, rate, kinds }.usable();
        assert_eq!(l(65_536, 60, 16), Some(Limits::default()));
        // Too small to publish anything.
        assert_eq!(l(0, 60, 16), None);
        assert_eq!(l(MIN_MSG - 1, 60, 16), None);
        assert_eq!(l(65_536, 0, 16), None);
        assert_eq!(l(65_536, 60, 2), None);
        assert_eq!(l(65_536, 60, 0), None);
        // Small but usable: kept.
        assert_eq!(
            l(MIN_MSG, 1, 3),
            Some(Limits {
                msg: MIN_MSG,
                rate: 1,
                kinds: 3
            })
        );
        // Huge: capped to the relay's documented values.
        assert_eq!(l(usize::MAX, u32::MAX, usize::MAX), Some(Limits::default()));
        // Parsed from a welcome, then checked.
        let ServerMsg::Welcome(w) =
            parse_server(r#"{"op":"welcome","limits":{"msg":0,"rate":0,"kinds":0}}"#)
        else {
            panic!()
        };
        assert_eq!(w.limits.usable(), None);
        let ServerMsg::Welcome(w) = parse_server(
            r#"{"op":"welcome","limits":{"msg":18446744073709551615,"rate":4294967295,"kinds":99999}}"#,
        ) else {
            panic!()
        };
        assert_eq!(w.limits.usable(), Some(Limits::default()));
    }
}
