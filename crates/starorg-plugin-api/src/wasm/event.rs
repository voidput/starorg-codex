//! Events, host to plugin: `{"v":1,"t":"<type>","now_ms":..,"mono_ms":.., ...}` and, for
//! `ws_text`, `http` and `frame`, a raw UTF-8 body beside the head.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::lists::{HttpFailClass, Mode, SignInError, SignInOutcome, StopReason};
use super::{
    HELP_LEFT_MAX_S, MAX_CLOSE_REASON, MAX_HTTP_ANSWER, MAX_INBOUND_ROOM, MAX_PASSWORD, MAX_PLACE,
    Opaque, WIRE_VERSION, WasmError, check, plain_text, valid_invite, valid_label, valid_random,
    valid_room_id, valid_token_shape,
};
use crate::API_MAJOR;

/// One event: the head's clocks and what it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Wall clock, Unix milliseconds.
    pub now_ms: u64,
    /// A rising clock, milliseconds.
    pub mono_ms: u64,
    pub kind: EventKind,
}

/// The settings a plugin gets in `start`, all host-owned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartSettings {
    /// The room name (the relay's label rule).
    pub room: String,
    /// The name in the room; absent: the name in the token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The id the host last read off a `welcome` for this address and room: exactly 32
    /// lowercase hex characters, or absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
}

/// The plugin's secrets for the current address (and, for the door, the room). The plugin may
/// write only the token; the door (a password or an invite, never both) is the host's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<Opaque<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<Opaque<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<Opaque<String>>,
}

/// What an event carries. A plugin receives only the events of the capabilities it holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventKind {
    /// Always first. A fresh instance for every start.
    Start {
        mode: Mode,
        settings: StartSettings,
        secrets: Secrets,
        /// 32 random bytes, 64 lowercase hex characters.
        random: Opaque<String>,
        app_version: String,
        /// The plugin API major, `"1"`.
        api: String,
    },
    /// The instance is dropped after its answer.
    Stop { reason: StopReason },
    /// A timer of this slot ran out.
    Timer { slot: u8 },
    /// The filtered frame in the body; an empty body: the group is off. Capability `shared`.
    Frame {
        #[serde(skip)]
        body: Opaque<String>,
    },
    /// The filtered signals; absent: the group is off. Capability `shared`.
    Signals {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<Opaque<Value>>,
    },
    /// The filtered session; absent: the group is off. Capability `shared`.
    Session {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<Opaque<Value>>,
    },
    /// Need help, on or off. Capability `shared` with `help`.
    Help {
        on: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        system: Option<String>,
        left_s: u32,
    },
    /// The socket asked for is open. Capability `user_origin` with `ws`.
    WsOpen {},
    /// One text message from the relay, in the body.
    WsText {
        #[serde(skip)]
        body: Opaque<String>,
    },
    /// The socket is gone. `code` absent: no close frame (or it was never open); `reason` is the
    /// host's cleaned close reason.
    WsClosed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<u16>,
        reason: String,
    },
    /// The answer to the plugin's `http_post` with this `id`; the body beside the head.
    /// Capability `user_origin` with `auth`.
    Http {
        id: u32,
        status: u16,
        #[serde(skip)]
        body: Opaque<String>,
    },
    /// The post with this `id` brought no answer.
    HttpFailed { id: u32, class: HttpFailClass },
    /// The user clicked Sign in: 32 random bytes for the PKCE verifier. Capability `sign_in`.
    SignIn { random: Opaque<String> },
    /// The browser half ended: `done` (the host holds the code) or `failed` with a host-only
    /// error.
    SignInResult {
        result: SignInOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<SignInError>,
    },
}

#[derive(Serialize)]
struct HeadOut<'a> {
    v: u64,
    #[serde(flatten)]
    kind: &'a EventKind,
    now_ms: u64,
    mono_ms: u64,
}

fn take_u64(map: &mut Map<String, Value>, key: &str) -> Result<u64, WasmError> {
    match map.remove(key) {
        None => Err(WasmError::MissingField),
        Some(v) => v.as_u64().ok_or(WasmError::WrongType),
    }
}

impl Event {
    /// Parse a head and its body. Strict: see the module documentation.
    pub fn parse(head: &[u8], body: &[u8]) -> Result<Event, WasmError> {
        let mut map: Map<String, Value> =
            serde_json::from_slice(head).map_err(|_| WasmError::Malformed)?;
        match map.remove("v") {
            None => return Err(WasmError::MissingField),
            Some(v) if v.as_u64() == Some(WIRE_VERSION) => {}
            Some(_) => return Err(WasmError::Version),
        }
        let now_ms = take_u64(&mut map, "now_ms")?;
        let mono_ms = take_u64(&mut map, "mono_ms")?;
        let mut kind: EventKind =
            serde_json::from_value(Value::Object(map)).map_err(|e| WasmError::from_serde(&e))?;
        kind.take_body(body)?;
        kind.validate()?;
        Ok(Event {
            now_ms,
            mono_ms,
            kind,
        })
    }

    /// The head as JSON.
    pub fn head_json(&self) -> String {
        serde_json::to_string(&HeadOut {
            v: WIRE_VERSION,
            kind: &self.kind,
            now_ms: self.now_ms,
            mono_ms: self.mono_ms,
        })
        .expect("an event serializes")
    }

    /// The body: the text of `ws_text`, `http` and `frame`, empty for every other event.
    pub fn body(&self) -> &[u8] {
        match &self.kind {
            EventKind::Frame { body }
            | EventKind::WsText { body }
            | EventKind::Http { body, .. } => body.0.as_bytes(),
            _ => &[],
        }
    }

    /// The `t` of this event.
    pub fn type_name(&self) -> &'static str {
        self.kind.type_name()
    }
}

impl EventKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            EventKind::Start { .. } => "start",
            EventKind::Stop { .. } => "stop",
            EventKind::Timer { .. } => "timer",
            EventKind::Frame { .. } => "frame",
            EventKind::Signals { .. } => "signals",
            EventKind::Session { .. } => "session",
            EventKind::Help { .. } => "help",
            EventKind::WsOpen {} => "ws_open",
            EventKind::WsText { .. } => "ws_text",
            EventKind::WsClosed { .. } => "ws_closed",
            EventKind::Http { .. } => "http",
            EventKind::HttpFailed { .. } => "http_failed",
            EventKind::SignIn { .. } => "sign_in",
            EventKind::SignInResult { .. } => "sign_in_result",
        }
    }

    fn take_body(&mut self, body: &[u8]) -> Result<(), WasmError> {
        let (slot, cap) = match self {
            EventKind::Frame { body } => (body, None),
            EventKind::WsText { body } => (body, Some(MAX_INBOUND_ROOM)),
            EventKind::Http { body, .. } => (body, Some(MAX_HTTP_ANSWER)),
            _ if body.is_empty() => return Ok(()),
            _ => return Err(WasmError::UnexpectedBody),
        };
        if cap.is_some_and(|c| body.len() > c) {
            return Err(WasmError::TooLarge("body"));
        }
        slot.0 = std::str::from_utf8(body)
            .map_err(|_| WasmError::BodyNotUtf8)?
            .to_string();
        Ok(())
    }

    fn validate(&self) -> Result<(), WasmError> {
        match self {
            EventKind::Start {
                settings,
                secrets,
                random,
                app_version,
                api,
                ..
            } => {
                check(valid_label(&settings.room), "settings.room")?;
                if let Some(n) = &settings.name {
                    check(valid_label(n), "settings.name")?;
                }
                if let Some(id) = &settings.room_id {
                    check(valid_room_id(id), "settings.room_id")?;
                }
                if let Some(t) = &secrets.token {
                    check(valid_token_shape(&t.0), "secrets.token")?;
                }
                if let Some(p) = &secrets.pass {
                    check(!p.0.is_empty() && p.0.len() <= MAX_PASSWORD, "secrets.pass")?;
                }
                if let Some(i) = &secrets.invite {
                    check(valid_invite(&i.0), "secrets.invite")?;
                }
                check(
                    secrets.pass.is_none() || secrets.invite.is_none(),
                    "secrets.door",
                )?;
                check(valid_random(&random.0), "random")?;
                check(
                    !app_version.is_empty()
                        && app_version.len() <= super::MAX_APP_VERSION
                        && app_version
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+')),
                    "app_version",
                )?;
                check(api == API_MAJOR, "api")
            }
            EventKind::Timer { slot } => check(*slot < super::TIMER_SLOTS, "slot"),
            EventKind::Help {
                place,
                system,
                left_s,
                ..
            } => {
                for (v, f) in [(place, "place"), (system, "system")] {
                    if let Some(v) = v {
                        check(plain_text(v, MAX_PLACE), f)?;
                    }
                }
                check(*left_s <= HELP_LEFT_MAX_S, "left_s")
            }
            EventKind::WsClosed { code, reason } => {
                if let Some(c) = code {
                    check((1000..=4999).contains(c), "code")?;
                }
                check(plain_text(reason, MAX_CLOSE_REASON), "reason")
            }
            EventKind::Http { status, .. } => check((100..=599).contains(status), "status"),
            EventKind::SignIn { random } => check(valid_random(&random.0), "random"),
            EventKind::SignInResult { result, error } => match (result, error) {
                (SignInOutcome::Done, None) => Ok(()),
                (SignInOutcome::Done, Some(_)) => Err(WasmError::Invalid("error")),
                (SignInOutcome::Failed, None) => Err(WasmError::MissingField),
                (SignInOutcome::Failed, Some(e)) => check(e.is_host_only(), "error"),
            },
            EventKind::Stop { .. }
            | EventKind::Frame { .. }
            | EventKind::Signals { .. }
            | EventKind::Session { .. }
            | EventKind::WsOpen {}
            | EventKind::WsText { .. }
            | EventKind::HttpFailed { .. } => Ok(()),
        }
    }
}
