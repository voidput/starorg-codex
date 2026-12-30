//! sc-tel-relay protocol version 2, the app's side ([`Mode`]). By default a publisher
//! (`role:"pub"`, no `recv`): it sends `hello` and `state`, and receives only `wait`,
//! `welcome`, `error` and close frames. What a receiving socket gets is read in
//! [`crate::team`].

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

/// What a connection is for, fixed while it lasts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Send only.
    #[default]
    Publish,
    /// Send, and receive the room (`recv`).
    PublishReceive,
    /// Receive only: no member card, no `state` ever.
    View,
}

impl Mode {
    pub fn sends(self) -> bool {
        self != Mode::View
    }

    pub fn receives(self) -> bool {
        self != Mode::Publish
    }
}

/// A member state kind this app publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Frame,
    Signals,
    Session,
    /// A call for help, by a press only.
    Help,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Frame, Kind::Signals, Kind::Session, Kind::Help];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Frame => "frame",
            Kind::Signals => "signals",
            Kind::Session => "session",
            Kind::Help => "help",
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

/// Fewest state kinds to publish with: `frame`, `signals`, `session`. A call for help needs
/// one more ([`Limits::has_help`]).
const MIN_KINDS: usize = 3;

impl Limits {
    /// The relay's limits as the publisher uses them, or `None` when they leave no room to
    /// publish (a `msg` under [`MIN_MSG`], a `rate` of 0, fewer `kinds` than telemetry needs).
    /// Values above the relay's documented ones are capped to them (a relay cannot make the
    /// app send more than 64 KB a message or 60 messages a second).
    pub fn usable(self) -> Option<Limits> {
        let d = Limits::default();
        (self.msg >= MIN_MSG && self.rate >= 1 && self.kinds >= MIN_KINDS).then(|| Limits {
            msg: self.msg.min(d.msg),
            rate: self.rate.min(d.rate),
            kinds: self.kinds.min(d.kinds),
        })
    }

    /// Whether there is room for the `help` kind.
    pub fn has_help(&self) -> bool {
        self.kinds >= Kind::ALL.len()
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
    /// What the relay can do; anything but a list of names reads as nothing.
    #[serde(default, deserialize_with = "names")]
    pub caps: Vec<String>,
    /// The room's id, as the relay sent it (read with `WelcomeRoom::from`, [`crate::rooms`]).
    #[serde(default, deserialize_with = "text")]
    pub room_id: String,
}

/// A string, or nothing for anything else (an odd field never costs the welcome).
fn text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => s.chars().take(64).collect(),
        _ => String::new(),
    })
}

/// A malformed `caps` never costs the welcome.
fn names<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(a) => a
            .into_iter()
            .take(64)
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    })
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
/// Without `recv` ([`Mode::Publish`]) the relay sends the socket nothing but `wait`, `welcome`
/// and errors; a viewer has no member name. Never `create`: the app never makes a room.
pub(crate) fn hello_json(
    mode: Mode,
    token: &ClientToken,
    room: &str,
    door: &Door,
    name: Option<&str>,
    room_id: Option<&crate::rooms::RoomId>,
) -> String {
    let mut hello = json!({
        "op": "hello",
        "v": PROTOCOL_VERSION,
        "role": if mode.sends() { "pub" } else { "view" },
        "room": room,
        "token": token.expose_secret(),
    });
    let m = hello.as_object_mut().expect("object literal");
    match door {
        Door::Password(p) => m.insert("pass".into(), p.expose_secret().into()),
        Door::Invite(i) => m.insert("invite".into(), i.expose_secret().into()),
    };
    if let Some(n) = name.filter(|_| mode.sends()) {
        m.insert("name".into(), n.into());
    }
    if mode == Mode::PublishReceive {
        m.insert("recv".into(), true.into());
    }
    // The room from last time: a relay with room ids refuses another room of this name (4409).
    if let Some(id) = room_id {
        m.insert(crate::rooms::HELLO_FIELD.into(), id.as_str().into());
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
            Mode::Publish,
            &token,
            "alpha",
            &Door::Invite(invite),
            Some("Zed"),
            None,
        ))
        .unwrap();
        assert_eq!(
            h,
            json!({"op":"hello","v":2,"role":"pub","room":"alpha","token":token.expose_secret(),
                   "invite":"0123456789abcdef0123456789abcdef","name":"Zed"})
        );
        assert!(h.get("recv").is_none() && h.get("create").is_none());

        let h: Value = serde_json::from_str(&hello_json(
            Mode::Publish,
            &token,
            "alpha",
            &Door::Password(Secret::new("pw")),
            None,
            None,
        ))
        .unwrap();
        assert_eq!(h["pass"], "pw");
        assert!(h.get("invite").is_none() && h.get("name").is_none());
    }

    #[test]
    fn hello_by_mode() {
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        let hello = |mode| {
            hello_json(
                mode,
                &token,
                "alpha",
                &Door::Password(Secret::new("pw")),
                Some("Zed"),
                None,
            )
        };
        // Byte for byte what a send-only publisher always sent.
        let mut before = json!({"op": "hello", "v": 2, "role": "pub", "room": "alpha",
            "token": token.expose_secret()});
        before["pass"] = "pw".into();
        before["name"] = "Zed".into();
        assert_eq!(hello(Mode::Publish), before.to_string());
        let mut both = before.clone();
        both["recv"] = true.into();
        assert_eq!(hello(Mode::PublishReceive), both.to_string());
        let view: Value = serde_json::from_str(&hello(Mode::View)).unwrap();
        assert_eq!(
            view,
            json!({"op": "hello", "v": 2, "role": "view", "room": "alpha",
                   "token": token.expose_secret(), "pass": "pw"})
        );
        for m in [Mode::Publish, Mode::PublishReceive, Mode::View] {
            assert!(!hello(m).contains("create"), "{m:?}");
        }
        assert_eq!(Mode::default(), Mode::Publish);
    }

    #[test]
    fn hello_names_the_room_from_last_time_only_when_known() {
        let token = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        let id = crate::rooms::RoomId::parse("0123456789abcdef0123456789abcdef").unwrap();
        for mode in [Mode::Publish, Mode::PublishReceive, Mode::View] {
            let pw = Door::Password(Secret::new("pw"));
            let h: Value =
                serde_json::from_str(&hello_json(mode, &token, "alpha", &pw, None, Some(&id)))
                    .unwrap();
            assert_eq!(h["room_id"], "0123456789abcdef0123456789abcdef");
            assert!(h.get("create").is_none());
            let h = hello_json(mode, &token, "alpha", &pw, None, None);
            assert!(!h.contains("room_id"), "{h}");
        }
    }

    #[test]
    fn a_malformed_caps_list_never_costs_the_welcome() {
        for (caps, want) in [
            (r#"["state","recv",5]"#, vec!["state", "recv"]),
            (r#""recv""#, vec![]),
            ("7", vec![]),
        ] {
            let ServerMsg::Welcome(w) =
                parse_server(&format!(r#"{{"op":"welcome","name":"Zed","caps":{caps}}}"#))
            else {
                panic!("{caps}")
            };
            assert_eq!(w.caps, want);
        }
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
        assert_eq!(
            Kind::ALL.map(Kind::name),
            ["frame", "signals", "session", "help"]
        );
        // Telemetry goes on where only the call for help has no room.
        let three = Limits {
            kinds: 3,
            ..Limits::default()
        };
        assert!(three.usable().is_some_and(|l| !l.has_help()));
        assert!(Limits::default().has_help());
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
