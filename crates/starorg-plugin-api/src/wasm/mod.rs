//! The sandboxed plugin interface, version 1 (spec `docs/plans/specs/plugin-sandbox.md`,
//! sections 4, 7, 10 and 11).
//!
//! A sandboxed plugin calls nothing: the host hands it an [`Event`] (a small JSON head and, for
//! five events, a raw UTF-8 body) and the plugin answers with a JSON array of [`Action`]s.
//! This module holds both shapes, the caps that concern a message's shape, the grammars of
//! section 4 and the closed value lists. Parsing is strict: an unknown event or action type,
//! an unknown field, a wrong type or a value outside its grammar or cap is an error for that
//! message. Errors name a field, never a value.
//!
//! Rate limits, grants, modes and every check that needs state (the sign-in that waits, the
//! S256 of the verifier, the last answer that issued a token) are the host's, not this
//! module's. So is the rebuilding parser of the team (task S6).
//!
//! Golden fixtures of every event and action are in `fixtures/wasm-v1/`, with `SHA256SUMS`.

mod action;
mod event;
mod lists;
mod team;

use std::fmt;

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use action::{Action, SqlStatement, StatusAction, ValueEntry, parse_answer};
pub use event::{Event, EventKind, LinkValue, LogItem, Secrets, StartData, StartSettings};
pub use lists::{
    ContentType, DatabaseState, HttpFailClass, HttpMethod, HttpRoute, LogLevel, Mode, SecretName,
    SignInError, SignInOutcome, SqlFailClass, StatusReason, StatusState, StopReason,
    StoreFailClass,
};
pub use team::{
    Help, Life, Member, Pulses, Row, Shared, Squad, SquadType, Target, TargetStatus, TeamInput,
    TeamLink,
};

/// The head's `v`.
pub const WIRE_VERSION: u64 = 1;

/// Most actions in one answer.
pub const MAX_ACTIONS: usize = 32;
/// Largest answer, in bytes.
pub const MAX_ANSWER: usize = 256 * 1024;
/// Largest `ws_send` text, in bytes (today's cap).
pub const MAX_WS_SEND: usize = 64 * 1024;
/// Largest `ws_send` in mode `view` (the one hello a connection), in bytes. Checked by the
/// host, which knows the mode.
pub const MAX_VIEW_HELLO: usize = 8 * 1024;
/// Largest `team` action, in bytes of its canonical JSON. The largest team the host's rebuild
/// keeps unchanged measures 30 577 bytes (spec section 7, task S6).
pub const MAX_TEAM: usize = 32 * 1024;
/// Timer slots: `0..TIMER_SLOTS`.
pub const TIMER_SLOTS: u8 = 8;
/// Shortest timer, in milliseconds.
pub const TIMER_MIN_MS: u64 = 50;
/// Longest timer: 15 minutes.
pub const TIMER_MAX_MS: u64 = 15 * 60 * 1000;
/// A PKCE challenge: exactly this many base64url characters.
pub const CHALLENGE_LEN: usize = 43;
/// A PKCE verifier: this many characters of `A-Za-z0-9-._~` at least ...
pub const VERIFIER_MIN: usize = 43;
/// ... and at most.
pub const VERIFIER_MAX: usize = 128;
/// The callback's `code` (checked by the host, never handed to the plugin): at most this many
/// characters of `A-Za-z0-9-._~`.
pub const CODE_MAX: usize = 512;
/// A client token: at most this many bytes (`starorg-share`'s `MAX_TOKEN`).
pub const MAX_TOKEN: usize = 4096;
/// A room password handed in `start`, at most this many bytes.
pub const MAX_PASSWORD: usize = 256;
/// Random bytes in `start` and `sign_in`, sent as twice as many lowercase hex characters.
pub const RANDOM_BYTES: usize = 32;
/// A room id: exactly this many lowercase hex characters.
pub const ROOM_ID_LEN: usize = 32;
/// The relay's label rule (room and member names): 1 to this many bytes.
pub const MAX_LABEL: usize = 32;
/// A cleaned close reason in `ws_closed`, at most this many characters.
pub const MAX_CLOSE_REASON: usize = 120;
/// A place or system name in `help`, at most this many characters.
pub const MAX_PLACE: usize = 64;
/// Seconds a call for help has left at most.
pub const HELP_LEFT_MAX_S: u32 = 300;
/// An `http` event's body: the answer to a post, at most this many bytes. Held by the host.
pub const MAX_HTTP_ANSWER: usize = 64 * 1024;
/// An `http` event's body: the answer to a `net_request`, at most this many bytes. The larger
/// of the two is the shape cap here; the host applies the one of the request.
pub const MAX_NET_ANSWER: usize = 1 << 20;
/// Longest `path` of a `net_request`, in bytes.
pub const MAX_NET_PATH: usize = 2048;
/// Longest `authorization` of a `net_request`, in bytes.
pub const MAX_NET_AUTHORIZATION: usize = 4096;
/// Largest `body` of a `net_request`, in bytes.
pub const MAX_NET_BODY: usize = 64 * 1024;
/// Most switches in the `options` of `start`.
pub const MAX_OPTIONS: usize = 16;
/// Most items in a `log_events`.
pub const MAX_LOG_ITEMS: usize = 64;
/// Most lines in a `log_lines`.
pub const MAX_LOG_LINES: usize = 256;
/// Largest body of a `log_lines`, in bytes.
pub const MAX_LOG_BODY: usize = 256 * 1024;
/// Fewest and most statements of an `sql_batch`.
pub const SQL_BATCH: std::ops::RangeInclusive<usize> = 2..=16;
/// Fewest and most statements of an `sql_migrate`.
pub const SQL_MIGRATE: std::ops::RangeInclusive<usize> = 1..=24;
/// Longest statement of an SQL action, in bytes. The host answers `too_big`.
pub const MAX_SQL: usize = 8 * 1024;
/// Most parameters of one statement. The host answers `too_big`.
pub const MAX_SQL_PARAMS: usize = 64;
/// Most columns of a table or a result.
pub const MAX_SQL_COLUMNS: usize = 64;
/// Most rows in an `sql_rows`.
pub const MAX_SQL_ROWS: usize = 500;
/// Largest body of an `sql_rows`, in bytes; the column names count with it.
pub const MAX_SQL_BODY: usize = 256 * 1024;
/// A whole number in a parameter, a row or `last_id` is at most this far from zero: what every
/// JSON reader keeps exactly (2^53).
pub const MAX_SQL_INTEGER: i64 = 1 << 53;
/// Most values the host reads from one `value_set`; the rest are dropped and counted.
pub const MAX_VALUE_SET: usize = 16;
/// A `ws_text` body while sending only (`publisher.rs` `MAX_INBOUND`).
pub const MAX_INBOUND: usize = 1 << 20;
/// A `ws_text` body while receiving (`publisher.rs` `MAX_INBOUND_ROOM`); the larger of the two
/// is the shape cap here, the host applies the one of the mode.
pub const MAX_INBOUND_ROOM: usize = 4 << 20;
/// The highest retry delay a status may name, in seconds (`BACKOFF_MAX`).
pub const RETRY_MAX_S: u32 = 30;
/// Longest app version string in `start`.
pub const MAX_APP_VERSION: usize = 32;

/// Most grants of one plugin (`installed.toml`'s cap).
pub const MAX_GRANTS: usize = 64;
/// Longest grant string: `net_ws:`, a host name of 253 characters and a path prefix of 128.
pub const MAX_GRANT: usize = 400;

/// Why a message was refused. Names a field or rule, never a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WasmError {
    #[error("not JSON of the expected shape")]
    Malformed,
    #[error("unknown type")]
    UnknownType,
    #[error("unknown field")]
    UnknownField,
    #[error("missing field")]
    MissingField,
    #[error("wrong type or value")]
    WrongType,
    #[error("unknown wire version")]
    Version,
    #[error("too large: {0}")]
    TooLarge(&'static str),
    #[error("more than 32 actions")]
    TooManyActions,
    #[error("invalid value: {0}")]
    Invalid(&'static str),
    #[error("set by the host only: {0}")]
    HostOnly(&'static str),
    #[error("a body for an event that carries none")]
    UnexpectedBody,
    #[error("the body is not UTF-8")]
    BodyNotUtf8,
    #[error("a key given twice")]
    DuplicateKey,
}

impl WasmError {
    /// Sorts a serde error by its kind only; its text, which may quote the input, is dropped.
    pub(crate) fn from_serde(e: &serde_json::Error) -> WasmError {
        if !matches!(e.classify(), serde_json::error::Category::Data) {
            return WasmError::Malformed;
        }
        let text = e.to_string();
        if text.starts_with("unknown variant") {
            WasmError::UnknownType
        } else if text.starts_with("unknown field") {
            WasmError::UnknownField
        } else if text.starts_with("missing field") {
            WasmError::MissingField
        } else if text.starts_with("duplicate field") || text.starts_with(DUPLICATE_KEY) {
            WasmError::DuplicateKey
        } else {
            WasmError::WrongType
        }
    }
}

/// A value that may hold a secret or other people's data: serialized as is, never printed.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Opaque<T>(pub T);

impl<T> fmt::Debug for Opaque<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Opaque(..)")
    }
}

// ---------------------------------------------------------------------------------------
// The wire shape
// ---------------------------------------------------------------------------------------

const DUPLICATE_KEY: &str = "duplicate key";

/// A JSON value read without collapsing a key given twice: `serde_json::Value` keeps the last
/// one silently, which would let a message say two things at once.
struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(StrictValue)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::from(v))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::from(v))
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_owned()))
    }
    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut out = Vec::new();
        while let Some(StrictValue(v)) = seq.next_element()? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Map::new();
        while let Some(k) = map.next_key::<String>()? {
            let StrictValue(v) = map.next_value()?;
            if out.insert(k, v).is_some() {
                return Err(de::Error::custom(DUPLICATE_KEY));
            }
        }
        Ok(Value::Object(out))
    }
}

/// Read JSON, refusing a key given twice anywhere in it.
pub(crate) fn strict_json(bytes: &[u8]) -> Result<Value, WasmError> {
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let StrictValue(v) =
        StrictValue::deserialize(&mut de).map_err(|e| WasmError::from_serde(&e))?;
    de.end().map_err(|_| WasmError::Malformed)?;
    Ok(v)
}

/// [`strict_json`] through any deserializer: for the validating `Deserialize` impls.
pub(crate) fn strict_value<'de, D: Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
    StrictValue::deserialize(d).map(|StrictValue(v)| v)
}

/// What serde's derived types would take but the wire shape does not: `null` for a field (an
/// optional field is left out, never null), and an array where an object is expected (serde
/// takes a struct as an array of its values, which skips the field names and with them the
/// unknown-field rule). Arrays are allowed only at the keys `lists` of this object, and hold
/// no array and no null; the insides of the keys `opaque` are not looked at.
pub(crate) fn check_shape(
    obj: &Map<String, Value>,
    lists: &[&str],
    opaque: &[&str],
) -> Result<(), WasmError> {
    for (k, v) in obj {
        match v {
            Value::Null => return Err(WasmError::WrongType),
            _ if opaque.contains(&k.as_str()) => {}
            Value::Object(o) => check_shape(o, &[], &[])?,
            Value::Array(items) if lists.contains(&k.as_str()) => {
                for item in items {
                    match item {
                        Value::Null | Value::Array(_) => return Err(WasmError::WrongType),
                        Value::Object(o) => check_shape(o, &[], &[])?,
                        _ => {}
                    }
                }
            }
            Value::Array(_) => return Err(WasmError::WrongType),
            _ => {}
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Grammars
// ---------------------------------------------------------------------------------------

fn base64url(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// RFC 7636 "unreserved": `A-Za-z0-9-._~`.
fn unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~')
}

/// A PKCE challenge: exactly 43 base64url characters.
pub fn valid_challenge(s: &str) -> bool {
    s.len() == CHALLENGE_LEN && s.bytes().all(base64url)
}

/// A PKCE verifier: 43 to 128 characters of `A-Za-z0-9-._~`.
pub fn valid_verifier(s: &str) -> bool {
    (VERIFIER_MIN..=VERIFIER_MAX).contains(&s.len()) && s.bytes().all(unreserved)
}

/// The callback's `code`: 1 to 512 characters of `A-Za-z0-9-._~`.
pub fn valid_code(s: &str) -> bool {
    (1..=CODE_MAX).contains(&s.len()) && s.bytes().all(unreserved)
}

/// The shape of a client token: three non-empty base64url parts joined by dots, at most 4096
/// bytes. The claims are not read here.
pub fn valid_token_shape(s: &str) -> bool {
    s.len() <= MAX_TOKEN
        && s.split('.').count() == 3
        && s.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(base64url))
}

/// A room id: exactly 32 lowercase hex characters.
pub fn valid_room_id(s: &str) -> bool {
    s.len() == ROOM_ID_LEN && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An invite code as the host stores it: 32 lowercase hex characters.
pub fn valid_invite(s: &str) -> bool {
    valid_room_id(s)
}

/// The relay's label rule as already normalized: 1 to 32 bytes, no surrounding whitespace, no
/// control characters.
pub fn valid_label(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_LABEL && s.trim() == s && !s.chars().any(char::is_control)
}

/// Characters that are not control characters but reorder, hide or break the text around
/// them: a copy of `starorg_share::is_hidden_format` (the relay repository copies its text
/// rules the same way); the test `hidden_format_is_starorg_share_s` holds the two together.
pub(crate) fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// The host's display label rule (`starorg_share::display_label`) as already normalized: the
/// label rule, and no hidden format character. For a name shown next to something the user
/// judges: the member name the relay accepted.
pub fn valid_display_label(s: &str) -> bool {
    valid_label(s) && !s.chars().any(is_hidden_format)
}

/// The shape of `start`'s `grants`: at most 64, each 1 to 400 visible ASCII characters, none
/// twice. What a grant means is the host's.
fn valid_grant_list(grants: &[Opaque<String>]) -> bool {
    grants.len() <= MAX_GRANTS
        && grants.iter().enumerate().all(|(i, g)| {
            (1..=MAX_GRANT).contains(&g.0.len())
                && g.0.bytes().all(|b| b.is_ascii_graphic())
                && !grants[..i].contains(g)
        })
}

/// Host random bytes: 64 lowercase hex characters.
pub fn valid_random(s: &str) -> bool {
    s.len() == RANDOM_BYTES * 2 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Text of at most `max` characters with no control characters.
fn plain_text(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(char::is_control)
}

fn check(ok: bool, field: &'static str) -> Result<(), WasmError> {
    if ok {
        Ok(())
    } else {
        Err(WasmError::Invalid(field))
    }
}

#[cfg(test)]
mod tests;
