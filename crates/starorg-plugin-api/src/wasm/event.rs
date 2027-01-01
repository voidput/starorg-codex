//! Events, host to plugin: `{"v":1,"t":"<type>","now_ms":..,"mono_ms":.., ...}` and, for
//! `http`, `log_lines` and `sql_rows`, a raw UTF-8 body beside the head.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::lists::{
    DatabaseState, HttpFailClass, LogLevel, SignInError, SignInOutcome, SqlFailClass, StopReason,
    StoreFailClass,
};
use super::{
    MAX_LOG_BODY, MAX_LOG_ITEMS, MAX_LOG_LINES, MAX_NET_ANSWER, MAX_OPTIONS, MAX_SQL_BODY,
    MAX_SQL_COLUMNS, MAX_SQL_INTEGER, MAX_SQL_ROWS, Opaque, WIRE_VERSION, WasmError, check,
    check_shape, is_hidden_format, plain_text, strict_json, valid_grant_list, valid_random,
    valid_token_shape,
};
use crate::API_MAJOR;
use crate::manifest::{MAX_LINK_NUMBER, MAX_LINK_PARAMS, MAX_LINK_TEXT, valid_link_name};

/// One event: the head's clocks and what it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Wall clock, Unix milliseconds.
    pub now_ms: u64,
    /// A rising clock, milliseconds.
    pub mono_ms: u64,
    pub kind: EventKind,
}

/// What the host keeps for the plugin: the token of its sign-in, if there is one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<Opaque<String>>,
}

/// A plugin's database as it is at the start (spec 22.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartData {
    pub state: DatabaseState,
    /// The number of the last `sql_migrate`; 0 for one that never had any.
    pub schema: u32,
    /// Bytes of the file.
    pub used: u64,
    /// Bytes it may grow to: the user's choice.
    pub limit: u64,
}

/// One thing the host's `Game.log` reader made of a line: its kind and typed fields, never the
/// line, a detail text, a handle, an id, an address or a shard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogItem {
    /// `qt_arrived`, `zone`, ... : lower case letters, digits and `_`. A plugin skips one it
    /// does not know.
    pub kind: String,
    /// The log's own time, Unix milliseconds; absent for a line without a time stamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Opaque<Value>>,
}

/// One checked value of a link: a text or one of the choices, a finite number, or a switch.
/// `Debug` prints none, being inside an [`Opaque`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LinkValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl LinkValue {
    fn is_plain(&self) -> bool {
        match self {
            LinkValue::Bool(_) => true,
            LinkValue::Number(n) => n.is_finite() && n.abs() <= MAX_LINK_NUMBER,
            LinkValue::Text(t) => {
                plain_text(t, MAX_LINK_TEXT.into()) && !t.chars().any(is_hidden_format)
            }
        }
    }
}

/// What an event carries. A plugin receives only the events of the capabilities it holds.
/// `Debug` prints no player data, secret or server text: those fields are [`Opaque`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventKind {
    /// Always first. A fresh instance for every start. `secrets` is absent without a kept
    /// sign-in.
    Start {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secrets: Option<Secrets>,
        /// The grants that are given and on, as `installed.toml` writes them (`log:events`).
        /// Fixed for the life of the instance; absent: none. Not printed: the path prefix of a
        /// `net` grant can work like a password.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        grants: Vec<Opaque<String>>,
        /// Only with the grant `data`; absent with it: the file cannot be opened now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<StartData>,
        /// Does the game run? Only with the grant `log`; absent with it: the host does not know
        /// yet, and a `game` follows when it does.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        game_running: Option<bool>,
        /// The plugin's own switches: every one the host has for it, with the value the user
        /// chose or the default. Fixed for the life of the instance; a change is a `stop` with
        /// `settings_change` and a fresh start.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        options: BTreeMap<String, bool>,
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
    /// The answer to the plugin's `http_post` or `net_request` with this `id`; the body beside
    /// the head. Capability `net`.
    Http {
        id: u32,
        status: u16,
        #[serde(skip)]
        body: Opaque<String>,
    },
    /// The post or request with this `id` brought no answer.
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
    /// What happened in the game since the last one, oldest first. Capability `log`, any level.
    LogEvents {
        /// Rises by one with each `log_events` of an instance.
        seq: u64,
        /// Items that were not sent since the last one, for lack of room.
        dropped: u64,
        items: Vec<LogItem>,
    },
    /// New lines of `Game.log`, joined by a line feed, in the body. Capability `log` with the
    /// level named, or for `redacted` a higher one.
    LogLines {
        level: LogLevel,
        /// Rises by one with each `log_lines` of an instance.
        seq: u64,
        /// Lines in the body.
        lines: u32,
        /// Lines that were not sent since the last one, for lack of room.
        dropped: u64,
        /// Lines in this body that were longer than 4096 bytes and end there.
        cut: u32,
        /// Lines the host did not send since the last one because it could not clean them.
        held_back: u64,
        #[serde(skip)]
        body: Opaque<String>,
    },
    /// The game started or stopped since the start or the last one. Capability `log`, any level.
    Game { running: bool },
    /// The answer to `store_get`; `value` absent: nothing is kept under the key.
    StoreValue {
        id: u32,
        key: Opaque<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Opaque<String>>,
    },
    /// The answer to `store_list`, sorted.
    StoreKeys { id: u32, keys: Vec<Opaque<String>> },
    /// A storage action failed; `id` absent: a `store_set` or `store_delete`.
    StoreFailed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u32>,
        class: StoreFailClass,
    },
    /// The rows an `sql` gave, in the body: a JSON array of arrays, values as in `params`.
    SqlRows {
        id: u32,
        columns: Vec<Opaque<String>>,
        /// Rows in the body.
        count: u32,
        /// There were more. Nothing is kept open: ask again from the last key.
        truncated: bool,
        #[serde(skip)]
        body: Opaque<String>,
    },
    /// An SQL action without rows is done.
    SqlDone {
        id: u32,
        /// Rows inserted, updated or deleted.
        changes: u64,
        /// The row id of the last row inserted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_id: Option<i64>,
    },
    /// An SQL action was not done; nothing of it stays.
    SqlFailed {
        id: u32,
        class: SqlFailClass,
        /// Which statement of a batch or migration it was, from 0; absent: none in particular.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<u32>,
    },
    /// The user said yes to a link of the plugin's `[links.<name>]` tables: its name and the
    /// checked values, never its text. A parameter the link left out is absent. Capability
    /// `links`.
    Link {
        name: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        values: BTreeMap<String, Opaque<LinkValue>>,
    },
}

/// `qt_arrived`: 1 to 40 characters of `a-z`, `0-9` and `_`.
fn valid_log_kind(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The key of a switch, as a manifest's `[settings]` takes it.
fn valid_option(s: &str) -> bool {
    s.len() <= crate::manifest::MAX_SETTING_KEY_CHARS
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && valid_log_kind(s)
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
        let Value::Object(mut map) = strict_json(head).map_err(|e| match e {
            WasmError::DuplicateKey => e,
            _ => WasmError::Malformed,
        })?
        else {
            return Err(WasmError::Malformed);
        };
        let (lists, opaque): (&[&str], &[&str]) = match map.get("t").and_then(Value::as_str) {
            Some("start") => (&["grants"], &[]),
            Some("sql_rows") => (&["columns"], &[]),
            Some("store_keys") => (&["keys"], &[]),
            Some("log_events") => {
                // `data` of an item is the typed fields, a list among them.
                for item in map
                    .get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Value::Object(item) = item else {
                        return Err(WasmError::WrongType);
                    };
                    check_shape(item, &[], &["data"])?;
                }
                (&[], &["items"])
            }
            _ => (&[], &[]),
        };
        check_shape(&map, lists, opaque)?;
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

    /// The rules [`Event::parse`] holds a message to, for the side that makes one: the caps of
    /// the body and every value rule of the event.
    pub fn validate(&self) -> Result<(), WasmError> {
        if self
            .kind
            .body_cap()
            .is_some_and(|cap| self.body().len() > cap)
        {
            return Err(WasmError::TooLarge("body"));
        }
        self.kind.validate()
    }

    /// The head as JSON, after [`Event::validate`]: an event the other side would refuse is
    /// never written.
    pub fn head_json(&self) -> Result<String, WasmError> {
        self.validate()?;
        serde_json::to_string(&HeadOut {
            v: WIRE_VERSION,
            kind: &self.kind,
            now_ms: self.now_ms,
            mono_ms: self.mono_ms,
        })
        .map_err(|_| WasmError::Malformed)
    }

    /// The body: the text of `http`, `log_lines` and `sql_rows`, empty for every other event.
    pub fn body(&self) -> &[u8] {
        match &self.kind {
            EventKind::LogLines { body, .. }
            | EventKind::SqlRows { body, .. }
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
            EventKind::Http { .. } => "http",
            EventKind::HttpFailed { .. } => "http_failed",
            EventKind::SignIn { .. } => "sign_in",
            EventKind::SignInResult { .. } => "sign_in_result",
            EventKind::LogEvents { .. } => "log_events",
            EventKind::LogLines { .. } => "log_lines",
            EventKind::Game { .. } => "game",
            EventKind::StoreValue { .. } => "store_value",
            EventKind::StoreKeys { .. } => "store_keys",
            EventKind::StoreFailed { .. } => "store_failed",
            EventKind::SqlRows { .. } => "sql_rows",
            EventKind::SqlDone { .. } => "sql_done",
            EventKind::SqlFailed { .. } => "sql_failed",
            EventKind::Link { .. } => "link",
        }
    }

    /// The largest body of this event; `None` for the events that carry none.
    fn body_cap(&self) -> Option<usize> {
        match self {
            EventKind::Http { .. } => Some(MAX_NET_ANSWER),
            EventKind::LogLines { .. } => Some(MAX_LOG_BODY),
            EventKind::SqlRows { .. } => Some(MAX_SQL_BODY),
            _ => None,
        }
    }

    fn take_body(&mut self, body: &[u8]) -> Result<(), WasmError> {
        let cap = self.body_cap();
        let slot = match self {
            EventKind::LogLines { body, .. }
            | EventKind::SqlRows { body, .. }
            | EventKind::Http { body, .. } => body,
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
                secrets,
                grants,
                options,
                random,
                app_version,
                api,
                ..
            } => {
                if let Some(t) = secrets.as_ref().and_then(|s| s.token.as_ref()) {
                    check(valid_token_shape(&t.0), "secrets.token")?;
                }
                check(valid_grant_list(grants), "grants")?;
                check(
                    options.len() <= MAX_OPTIONS && options.keys().all(|k| valid_option(k)),
                    "options",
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
            EventKind::Http { status, .. } => check((100..=599).contains(status), "status"),
            EventKind::SignIn { random } => check(valid_random(&random.0), "random"),
            EventKind::SignInResult { result, error } => match (result, error) {
                (SignInOutcome::Done, None) => Ok(()),
                (SignInOutcome::Done, Some(_)) => Err(WasmError::Invalid("error")),
                (SignInOutcome::Failed, None) => Err(WasmError::MissingField),
                (SignInOutcome::Failed, Some(e)) => check(e.is_host_only(), "error"),
            },
            EventKind::LogEvents { items, .. } => check(
                (1..=MAX_LOG_ITEMS).contains(&items.len())
                    && items.iter().all(|i| valid_log_kind(&i.kind)),
                "items",
            ),
            EventKind::LogLines { lines, cut, .. } => {
                check((1..=MAX_LOG_LINES).contains(&(*lines as usize)), "lines")?;
                check(cut <= lines, "cut")
            }
            EventKind::SqlRows { columns, count, .. } => {
                check((1..=MAX_SQL_COLUMNS).contains(&columns.len()), "columns")?;
                check(*count as usize <= MAX_SQL_ROWS, "count")
            }
            EventKind::SqlDone { last_id, .. } => check(
                last_id.is_none_or(|n| n.unsigned_abs() <= MAX_SQL_INTEGER.unsigned_abs()),
                "last_id",
            ),
            EventKind::Link { name, values } => {
                check(valid_link_name(name), "name")?;
                check(
                    values.len() <= MAX_LINK_PARAMS
                        && values
                            .iter()
                            .all(|(k, v)| valid_link_name(k) && v.0.is_plain()),
                    "values",
                )
            }
            EventKind::Game { .. }
            | EventKind::StoreValue { .. }
            | EventKind::SqlFailed { .. }
            | EventKind::StoreKeys { .. }
            | EventKind::StoreFailed { .. }
            | EventKind::Stop { .. }
            | EventKind::HttpFailed { .. } => Ok(()),
        }
    }
}
