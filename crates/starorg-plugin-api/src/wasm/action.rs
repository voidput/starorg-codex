//! Actions, plugin to host: the answer to one event is a JSON array of at most 32 of them, at
//! most 256 KiB. There is no `room` action and no log action.

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::lists::{
    ContentType, HttpMethod, HttpRoute, SecretName, SignInError, StatusReason, StatusState,
};
use super::team::TeamInput;
use super::{
    MAX_ACTIONS, MAX_ANSWER, MAX_NET_AUTHORIZATION, MAX_NET_BODY, MAX_NET_PATH, MAX_TEAM,
    MAX_WS_SEND, Opaque, RETRY_MAX_S, SQL_BATCH, SQL_MIGRATE, TIMER_MAX_MS, TIMER_MIN_MS,
    TIMER_SLOTS, WasmError, check, check_shape, strict_json, strict_value, valid_challenge,
    valid_display_label, valid_token_shape, valid_verifier,
};

/// A `status` action: closed codes, the accepted member name and retry seconds. No free text.
///
/// Its `Deserialize` checks the wire shape and every rule of [`StatusAction::validate`], so a
/// host-only value cannot come in by any path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StatusAction {
    pub state: StatusState,
    /// Required with `needs_sign_in`, `refused` and `unreachable`, of that state, never a
    /// host-only one; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<StatusReason>,
    /// Required with the reason `sign_in_failed`, a code the plugin may report; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in_error: Option<SignInError>,
    /// The name the relay accepted, only with `connected`, by the host's display label rule
    /// (no control or hidden format characters). Never printed by `Debug`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<Opaque<String>>,
    /// Seconds to the next try, 1 to 30, required with `unreachable`; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_in_s: Option<u32>,
}

/// One statement of an `sql_batch` or `sql_migrate`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqlStatement {
    pub sql: Opaque<String>,
    #[serde(default, skip_serializing_if = "no_params")]
    pub params: Opaque<Vec<Value>>,
}

fn no_params(p: &Opaque<Vec<Value>>) -> bool {
    p.0.is_empty()
}

/// One entry of a `value_set`. A name that is not declared, or a value that does not fit its
/// declaration, is the host's to drop or to show as N/A: neither refuses the answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueEntry {
    pub name: Opaque<String>,
    pub v: Opaque<Value>,
}

/// One action. An action without its capability is dropped by the host and counted.
///
/// Its `Deserialize` checks the wire shape and every rule of [`Action::validate`]: there is no
/// way in that skips them. [`Action::parse`] and [`parse_answer`] give the exact error.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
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
    /// A request to a host the manifest names, always `https` on port 443. The host checks the
    /// name and the path against the grants; no other header can be said.
    NetRequest {
        id: u32,
        host: Opaque<String>,
        method: HttpMethod,
        path: Opaque<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_type: Option<ContentType>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        authorization: Option<Opaque<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<Opaque<String>>,
    },
    /// Keep `value` under `key` in the plugin's own storage. Answered only when it fails.
    StoreSet {
        key: Opaque<String>,
        value: Opaque<String>,
    },
    /// Answered only when it fails.
    StoreDelete {
        key: Opaque<String>,
    },
    /// Answered with `store_value` or `store_failed`.
    StoreGet {
        id: u32,
        key: Opaque<String>,
    },
    /// Answered with `store_keys` or `store_failed`.
    StoreList {
        id: u32,
    },
    /// One SQL statement on the plugin's own database. Answered with `sql_rows` when it gives
    /// rows, else with `sql_done`, or with `sql_failed`.
    Sql {
        id: u32,
        sql: Opaque<String>,
        /// Null, whole numbers, reals, text, and bytes as `{"b64": ".."}`.
        #[serde(default, skip_serializing_if = "no_params")]
        params: Opaque<Vec<Value>>,
    },
    /// 2 to 16 writing statements, all or none. Answered with `sql_done` or `sql_failed`.
    SqlBatch {
        id: u32,
        statements: Vec<SqlStatement>,
    },
    /// 1 to 24 writing statements that bring the database from one schema number to the next,
    /// all or none; before any other SQL of the instance. Answered as `sql_batch`.
    SqlMigrate {
        id: u32,
        from: u32,
        to: u32,
        statements: Vec<SqlStatement>,
    },
    /// The latest of the plugin's own live values. The host reads the first 16 and counts the
    /// rest. Never answered.
    ValueSet {
        values: Vec<ValueEntry>,
    },
}

// The derived deserializers, without the rules, are private mirrors (`remote`): the public
// `Deserialize` impls below always run the rules after them. A field added to `Action` or
// `StatusAction` and not here does not compile; the fixture round trip holds the names.

#[derive(Deserialize)]
#[serde(remote = "StatusAction", deny_unknown_fields)]
struct RawStatusAction {
    state: StatusState,
    #[serde(default)]
    reason: Option<StatusReason>,
    #[serde(default)]
    sign_in_error: Option<SignInError>,
    #[serde(default)]
    member: Option<Opaque<String>>,
    #[serde(default)]
    retry_in_s: Option<u32>,
}

#[derive(Deserialize)]
#[serde(
    remote = "Action",
    tag = "t",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum RawAction {
    WsOpen {},
    WsSend {
        text: Opaque<String>,
    },
    WsClose {},
    HttpPost {
        id: u32,
        route: HttpRoute,
        #[serde(default)]
        verifier: Option<Opaque<String>>,
    },
    SignInOpen {
        challenge: String,
    },
    SecretSet {
        name: SecretName,
        value: Opaque<String>,
    },
    SecretDelete {
        name: SecretName,
    },
    TimerSet {
        slot: u8,
        after_ms: u64,
    },
    TimerClear {
        slot: u8,
    },
    Status(#[serde(with = "RawStatusAction")] StatusAction),
    Team(TeamInput),
    HelpReady {
        ready: bool,
    },
    NetRequest {
        id: u32,
        host: Opaque<String>,
        method: HttpMethod,
        path: Opaque<String>,
        #[serde(default)]
        content_type: Option<ContentType>,
        #[serde(default)]
        authorization: Option<Opaque<String>>,
        #[serde(default)]
        body: Option<Opaque<String>>,
    },
    StoreSet {
        key: Opaque<String>,
        value: Opaque<String>,
    },
    StoreDelete {
        key: Opaque<String>,
    },
    StoreGet {
        id: u32,
        key: Opaque<String>,
    },
    StoreList {
        id: u32,
    },
    Sql {
        id: u32,
        sql: Opaque<String>,
        #[serde(default)]
        params: Opaque<Vec<Value>>,
    },
    SqlBatch {
        id: u32,
        statements: Vec<SqlStatement>,
    },
    SqlMigrate {
        id: u32,
        from: u32,
        to: u32,
        statements: Vec<SqlStatement>,
    },
    ValueSet {
        values: Vec<ValueEntry>,
    },
}

impl Action {
    /// One action from JSON: an object, `{"t":..}` and its fields.
    pub fn parse(json: &[u8]) -> Result<Action, WasmError> {
        Action::from_value(strict_json(json)?)
    }

    fn from_value(v: Value) -> Result<Action, WasmError> {
        let Value::Object(obj) = &v else {
            return Err(WasmError::WrongType);
        };
        let (lists, opaque): (&[&str], &[&str]) = match obj.get("t").and_then(Value::as_str) {
            Some("team") => (&["members", "fleet", "squads"], &[]),
            // Parameters may be null; a wrong one is answered with `sql_failed`.
            Some("sql") => (&[], &["params"]),
            Some("sql_batch" | "sql_migrate") => {
                let statements = obj.get("statements").and_then(Value::as_array);
                for s in statements.into_iter().flatten() {
                    let Value::Object(s) = s else {
                        return Err(WasmError::WrongType);
                    };
                    check_shape(s, &[], &["params"])?;
                }
                (&[], &["statements"])
            }
            Some("value_set") => {
                let values = obj.get("values").and_then(Value::as_array);
                for v in values.into_iter().flatten() {
                    // Any `v`, null too: one of the wrong kind reads N/A.
                    if !v.is_object() {
                        return Err(WasmError::WrongType);
                    }
                }
                (&[], &["values"])
            }
            _ => (&[], &[]),
        };
        check_shape(obj, lists, opaque)?;
        // The derived deserializer, then the rules.
        let a = RawAction::deserialize(v).map_err(|e| WasmError::from_serde(&e))?;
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
            Action::NetRequest { .. } => "net_request",
            Action::StoreSet { .. } => "store_set",
            Action::StoreDelete { .. } => "store_delete",
            Action::StoreGet { .. } => "store_get",
            Action::StoreList { .. } => "store_list",
            Action::Sql { .. } => "sql",
            Action::SqlBatch { .. } => "sql_batch",
            Action::SqlMigrate { .. } => "sql_migrate",
            Action::ValueSet { .. } => "value_set",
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
            Action::NetRequest {
                method,
                path,
                content_type,
                authorization,
                body,
                ..
            } => {
                // Where it may go is the host's; here only what cannot be a request at all.
                check(
                    path.0.len() <= MAX_NET_PATH
                        && path.0.starts_with('/')
                        && path.0.bytes().all(|b| b.is_ascii_graphic()),
                    "path",
                )?;
                if let Some(a) = authorization {
                    check(
                        (1..=MAX_NET_AUTHORIZATION).contains(&a.0.len())
                            && a.0.bytes().all(|b| b.is_ascii_graphic() || b == b' '),
                        "authorization",
                    )?;
                }
                if body.as_ref().is_some_and(|b| b.0.len() > MAX_NET_BODY) {
                    return Err(WasmError::TooLarge("body"));
                }
                check(body.is_none() || *method == HttpMethod::Post, "body")?;
                check(content_type.is_none() || body.is_some(), "content_type")
            }
            Action::SqlBatch { statements, .. } => {
                check(SQL_BATCH.contains(&statements.len()), "statements")
            }
            Action::SqlMigrate { statements, .. } => {
                check(SQL_MIGRATE.contains(&statements.len()), "statements")
            }
            Action::WsOpen {}
            | Action::WsClose {}
            | Action::SecretDelete { .. }
            | Action::HelpReady { .. }
            // The key, the value and the size are the host's: a wrong one is answered with
            // `store_failed`.
            | Action::StoreSet { .. }
            | Action::StoreDelete { .. }
            | Action::StoreGet { .. }
            | Action::StoreList { .. }
            // The same: `sql_failed`.
            | Action::Sql { .. }
            // Too many, an unknown name and a wrong value are counted by the host.
            | Action::ValueSet { .. } => Ok(()),
        }
    }
}

impl<'de> Deserialize<'de> for Action {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Action, D::Error> {
        Action::from_value(strict_value(d)?).map_err(de::Error::custom)
    }
}

impl<'de> Deserialize<'de> for StatusAction {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<StatusAction, D::Error> {
        let v = strict_value(d)?;
        let Value::Object(obj) = &v else {
            return Err(de::Error::custom(WasmError::WrongType));
        };
        check_shape(obj, &[], &[]).map_err(de::Error::custom)?;
        let s = RawStatusAction::deserialize(v)
            .map_err(|e| de::Error::custom(WasmError::from_serde(&e)))?;
        s.validate().map_err(de::Error::custom)?;
        Ok(s)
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
            check(valid_display_label(&m.0), "member")?;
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
    let Value::Array(items) = strict_json(json).map_err(|e| match e {
        WasmError::DuplicateKey => e,
        _ => WasmError::Malformed,
    })?
    else {
        return Err(WasmError::Malformed);
    };
    if items.len() > MAX_ACTIONS {
        return Err(WasmError::TooManyActions);
    }
    items.into_iter().map(Action::from_value).collect()
}
