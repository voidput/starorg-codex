//! Actions, plugin to host: the answer to one event is a JSON array of at most 32 of them, at
//! most 256 KiB. There is no `room` action and no log action.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::lists::{HttpRoute, SecretName, SignInError, StatusReason, StatusState};
use super::team::TeamInput;
use super::{
    MAX_ACTIONS, MAX_ANSWER, MAX_TEAM, MAX_WS_SEND, Opaque, RETRY_MAX_S, TIMER_MAX_MS,
    TIMER_MIN_MS, TIMER_SLOTS, WasmError, check, valid_challenge, valid_label, valid_token_shape,
    valid_verifier,
};

/// A `status` action: closed codes, the accepted member name and retry seconds. No free text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusAction {
    pub state: StatusState,
    /// Required with `needs_sign_in`, `refused` and `unreachable`, of that state, never a
    /// host-only one; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<StatusReason>,
    /// Required with the reason `sign_in_failed`, a code the plugin may report; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in_error: Option<SignInError>,
    /// The name the relay accepted, only with `connected`. The host applies its label rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    /// Seconds to the next try, 1 to 30, required with `unreachable`; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_in_s: Option<u32>,
}

/// One action. An action without its capability is dropped by the host and counted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Open the socket: the host uses the saved address and `/ws`.
    WsOpen {},
    /// Text only, at most 64 KiB.
    WsSend {
        text: Opaque<String>,
    },
    WsClose {},
    /// `exchange` with a verifier, `refresh` without one. The host adds code, token and path.
    HttpPost {
        id: u32,
        route: HttpRoute,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verifier: Option<Opaque<String>>,
    },
    /// Exactly 43 base64url characters; the host adds port and state and opens the browser.
    SignInOpen {
        challenge: String,
    },
    /// Only `token`, in the shape of a client token.
    SecretSet {
        name: SecretName,
        value: Opaque<String>,
    },
    SecretDelete {
        name: SecretName,
    },
    /// Slot 0 to 7, 50 ms to 15 min.
    TimerSet {
        slot: u8,
        after_ms: u64,
    },
    TimerClear {
        slot: u8,
    },
    Status(StatusAction),
    /// At most 32 KiB; rebuilt by the host (task S6).
    Team(TeamInput),
    HelpReady {
        ready: bool,
    },
}

impl Action {
    /// One action from JSON.
    pub fn parse(json: &[u8]) -> Result<Action, WasmError> {
        let a: Action = serde_json::from_slice(json).map_err(|e| WasmError::from_serde(&e))?;
        a.validate()?;
        Ok(a)
    }

    fn from_value(v: Value) -> Result<Action, WasmError> {
        let a: Action = serde_json::from_value(v).map_err(|e| WasmError::from_serde(&e))?;
        a.validate()?;
        Ok(a)
    }

    /// The `t` of this action.
    pub fn type_name(&self) -> &'static str {
        match self {
            Action::WsOpen {} => "ws_open",
            Action::WsSend { .. } => "ws_send",
            Action::WsClose {} => "ws_close",
            Action::HttpPost { .. } => "http_post",
            Action::SignInOpen { .. } => "sign_in_open",
            Action::SecretSet { .. } => "secret_set",
            Action::SecretDelete { .. } => "secret_delete",
            Action::TimerSet { .. } => "timer_set",
            Action::TimerClear { .. } => "timer_clear",
            Action::Status(_) => "status",
            Action::Team(_) => "team",
            Action::HelpReady { .. } => "help_ready",
        }
    }

    /// The checks of shape and grammar. What needs state (a waiting sign-in, the S256 of the
    /// verifier, the answer that issued a token, the mode) is the host's.
    pub fn validate(&self) -> Result<(), WasmError> {
        match self {
            Action::WsSend { text } => {
                if text.0.len() > MAX_WS_SEND {
                    return Err(WasmError::TooLarge("text"));
                }
                Ok(())
            }
            Action::HttpPost {
                route, verifier, ..
            } => match (route, verifier) {
                (HttpRoute::Exchange, Some(v)) => check(valid_verifier(&v.0), "verifier"),
                (HttpRoute::Exchange, None) => Err(WasmError::MissingField),
                (HttpRoute::Refresh, Some(_)) => Err(WasmError::Invalid("verifier")),
                (HttpRoute::Refresh, None) => Ok(()),
            },
            Action::SignInOpen { challenge } => check(valid_challenge(challenge), "challenge"),
            Action::SecretSet { value, .. } => check(valid_token_shape(&value.0), "value"),
            Action::TimerSet { slot, after_ms } => {
                check(*slot < TIMER_SLOTS, "slot")?;
                check((TIMER_MIN_MS..=TIMER_MAX_MS).contains(after_ms), "after_ms")
            }
            Action::TimerClear { slot } => check(*slot < TIMER_SLOTS, "slot"),
            Action::Status(s) => s.validate(),
            Action::Team(t) => {
                let size = serde_json::to_vec(t).map_or(usize::MAX, |v| v.len());
                if size > MAX_TEAM {
                    return Err(WasmError::TooLarge("team"));
                }
                Ok(())
            }
            Action::WsOpen {}
            | Action::WsClose {}
            | Action::SecretDelete { .. }
            | Action::HelpReady { .. } => Ok(()),
        }
    }
}

impl StatusAction {
    pub fn validate(&self) -> Result<(), WasmError> {
        match (self.state.takes_reason(), self.reason) {
            (false, None) => {}
            (false, Some(_)) => return Err(WasmError::Invalid("reason")),
            (true, None) => return Err(WasmError::MissingField),
            (true, Some(r)) if r.is_host_only() => return Err(WasmError::HostOnly("reason")),
            (true, Some(r)) => check(r.state() == self.state, "reason")?,
        }
        match (
            self.reason == Some(StatusReason::SignInFailed),
            self.sign_in_error,
        ) {
            (false, None) => {}
            (false, Some(_)) => return Err(WasmError::Invalid("sign_in_error")),
            (true, None) => return Err(WasmError::MissingField),
            (true, Some(e)) if e.is_host_only() => {
                return Err(WasmError::HostOnly("sign_in_error"));
            }
            (true, Some(_)) => {}
        }
        if let Some(m) = &self.member {
            check(self.state == StatusState::Connected, "member")?;
            check(valid_label(m), "member")?;
        }
        match (self.state == StatusState::Unreachable, self.retry_in_s) {
            (false, None) => Ok(()),
            (false, Some(_)) => Err(WasmError::Invalid("retry_in_s")),
            (true, None) => Err(WasmError::MissingField),
            (true, Some(s)) => check((1..=RETRY_MAX_S).contains(&s), "retry_in_s"),
        }
    }
}

/// Parse one answer: a JSON array of at most 32 actions, at most 256 KiB. Any bad action
/// refuses the whole answer.
pub fn parse_answer(json: &[u8]) -> Result<Vec<Action>, WasmError> {
    if json.len() > MAX_ANSWER {
        return Err(WasmError::TooLarge("answer"));
    }
    let items: Vec<Value> = serde_json::from_slice(json).map_err(|_| WasmError::Malformed)?;
    if items.len() > MAX_ACTIONS {
        return Err(WasmError::TooManyActions);
    }
    items.into_iter().map(Action::from_value).collect()
}
