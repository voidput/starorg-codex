//! The sandboxed plugin interface, version 1 (spec `docs/plans/specs/plugin-sandbox.md`,
//! sections 4, 7, 10 and 11).
//!
//! A sandboxed plugin calls nothing: the host hands it an [`Event`] (a small JSON head and, for
//! three events, a raw UTF-8 body) and the plugin answers with a JSON array of [`Action`]s.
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

use serde::{Deserialize, Serialize};

pub use action::{Action, StatusAction, parse_answer};
pub use event::{Event, EventKind, Secrets, StartSettings};
pub use lists::{
    HttpFailClass, HttpRoute, Mode, SecretName, SignInError, SignInOutcome, StatusReason,
    StatusState, StopReason,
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
/// Largest `team` action, in bytes of its canonical JSON.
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
/// An `http` event's body: the answer to a post, at most this many bytes.
pub const MAX_HTTP_ANSWER: usize = 64 * 1024;
/// A `ws_text` body while sending only (`publisher.rs` `MAX_INBOUND`).
pub const MAX_INBOUND: usize = 1 << 20;
/// A `ws_text` body while receiving (`publisher.rs` `MAX_INBOUND_ROOM`); the larger of the two
/// is the shape cap here, the host applies the one of the mode.
pub const MAX_INBOUND_ROOM: usize = 4 << 20;
/// The highest retry delay a status may name, in seconds (`BACKOFF_MAX`).
pub const RETRY_MAX_S: u32 = 30;
/// Longest app version string in `start`.
pub const MAX_APP_VERSION: usize = 32;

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
        } else {
            WasmError::WrongType
        }
    }
}

/// A value that may hold a secret or other people's data: serialized as is, never printed.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Opaque<T>(pub T);

impl<T> fmt::Debug for Opaque<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Opaque(..)")
    }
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
