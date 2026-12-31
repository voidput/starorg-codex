//! MCP over JSON-RPC 2.0: lifecycle, `tools/list`, `tools/call`, `ping`.
//!
//! A minimal implementation of the protocol's server side (revisions 2025-06-18,
//! 2025-03-26 and 2024-11-05), no SDK: the official Rust SDK needs an async runtime and,
//! for HTTP, a web framework; this server only ever answers one local client's requests in
//! order. Transports ([`crate::stdio`], `http`) hand each message to [`Server::handle`].
//!
//! One tool takes its time: `design_draft_wait` (up to 45 seconds). A transport asks
//! [`Server::start_wait`] about each message first and runs such a call beside the others with
//! [`Server::handle_wait`]; `notifications/cancelled` from the same session ends it.

use crate::designs::wait::{self, Patience, Waiting};
use crate::store::{ToolError, ToolResult};
use crate::tools::Tools;
use serde_json::{Map, Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// Waits for the player that run at once, whatever the transport.
pub const MAX_WAITS: usize = 2;

pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
pub const SERVER_NAME: &str = "starorg-codex";

/// JSON-RPC error codes.
pub mod code {
    pub const PARSE: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
}

/// One handled request, for the app's request log.
#[derive(Debug, Clone, PartialEq)]
pub struct Handled {
    pub method: String,
    /// `tools/call`: the tool's name.
    pub tool: Option<String>,
    pub ok: bool,
    pub millis: u64,
}

pub struct Server {
    pub tools: Tools,
    instructions: String,
    waits: Mutex<Vec<RunningWait>>,
}

/// A wait for the player that runs now.
struct RunningWait {
    /// The client that asked; none: it cannot be told from others, so it cannot cancel by id.
    session: Option<String>,
    request: Value,
    cancelled: Arc<AtomicBool>,
}

/// One call of `design_draft_wait` with its place among the running ones, until it is dropped.
pub struct WaitTicket<'a> {
    server: &'a Server,
    patience: Patience,
    cancelled: Arc<AtomicBool>,
}

impl Drop for WaitTicket<'_> {
    fn drop(&mut self) {
        self.server
            .waits()
            .retain(|w| !Arc::ptr_eq(&w.cancelled, &self.cancelled));
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

impl Server {
    pub fn new(tools: Tools) -> Self {
        let channels = match tools.store.default_channel() {
            Some(c) => format!(
                "channels: {}; default {}",
                tools.store.channel_names().join(", "),
                c.name
            ),
            None => "no game install found: the game data tools have nothing to read".into(),
        };
        Self {
            instructions: format!(
                "Read-only Star Citizen game data from this computer's install ({channels}). \
                 Tools take plain names: call the answering tool directly and use `search` only when a name misses. Tools: `item`, `how_to_obtain`, `where_found`, `where_mined`, `where_to_buy`, \
                 `mission`, `compare`, `string` or `diff`. `scan_signature` names the rocks behind a mining scanner number. `contract`, `reputation` and `reward_pools` answer what contracts need and give; \
                 `blueprint` gives a crafting recipe (materials, craft time, quality effects, sources) and `wikelo` Wikelo's trades; \
                 `law`, `refine`, `travel`, `cargo` and `rules` cover crimes, refining, quantum travel time, cargo capacity and global settings; `planet` what spawns on a body's grounds; `site` a surface site of the Lab map (where it is, who holds it, its plan, and on Nyx I its loot and missions). `where_found` also covers harvestables (plants: where they grow) \
                 and `item` gives a craftable item's stat range by material quality (`crafted`). The first question about a build extracts the datasets \
                 it needs from Data.p4k (seconds to a minute, once per build). Shop prices are UEX data (player-reported) \
                 and only present when the UEX files are in the app cache."
            ),
            tools,
            waits: Mutex::default(),
        }
    }

    fn waits(&self) -> MutexGuard<'_, Vec<RunningWait>> {
        self.waits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `msg` is a call that may take its time; if so its place among the running ones (at
    /// most `max` of them, else it answers at once that the server is busy). Taken on the thread
    /// that reads the messages, so a cancel right behind the call finds it.
    pub fn start_wait(
        &self,
        session: Option<&str>,
        msg: &Value,
        max: usize,
    ) -> Option<WaitTicket<'_>> {
        let request = msg.get("id")?;
        if msg.get("method")? != "tools/call" || msg.pointer("/params/name")? != wait::TOOL {
            return None;
        }
        // Switched off: an unknown tool like any other, answered in its turn.
        self.tools.designs()?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut waits = self.waits();
        let free = waits.len() < max.min(MAX_WAITS);
        if free {
            waits.push(RunningWait {
                session: session.map(Into::into),
                request: request.clone(),
                cancelled: cancelled.clone(),
            });
        }
        Some(WaitTicket {
            server: self,
            patience: if free { Patience::Wait } else { Patience::Busy },
            cancelled,
        })
    }

    /// Answers a call [`Self::start_wait`] gave a ticket for, taking its time. `gone`: nobody hears
    /// the answer any more. `None` when the wait was cancelled: then there is no answer to send.
    pub fn handle_wait(
        &self,
        msg: &Value,
        ticket: WaitTicket<'_>,
        gone: &(dyn Fn() -> bool + Sync),
        log: &mut Vec<Handled>,
    ) -> Option<Value> {
        let cancelled = || ticket.cancelled.load(Ordering::SeqCst) || gone();
        let waiting = Waiting {
            patience: ticket.patience,
            cancelled: &cancelled,
        };
        self.one(msg, None, &waiting, log).filter(|_| !cancelled())
    }

    /// Ends every wait of a client that is gone.
    pub fn end_waits(&self, session: &str) {
        self.cancel(session, None);
    }

    fn cancel(&self, session: &str, request: Option<&Value>) {
        for w in self.waits().iter() {
            if w.session.as_deref() == Some(session) && request.is_none_or(|r| *r == w.request) {
                w.cancelled.store(true, Ordering::SeqCst);
            }
        }
    }

    /// What the client's model reads first; more while the design tools are there.
    fn instructions(&self) -> String {
        let mut s = self.instructions.clone();
        if self.tools.designs().is_some() {
            s.push_str(crate::designs::INSTRUCTIONS);
        }
        s
    }

    /// Answer one JSON-RPC message (or batch). `None` for notifications and responses.
    pub fn handle(&self, msg: &Value, log: &mut Vec<Handled>) -> Option<Value> {
        self.handle_from(None, msg, log)
    }

    /// [`Self::handle`] for a message of the client `session`, which may cancel its own waits. No
    /// call takes its time here: that is [`Self::handle_wait`]'s.
    pub fn handle_from(
        &self,
        session: Option<&str>,
        msg: &Value,
        log: &mut Vec<Handled>,
    ) -> Option<Value> {
        let look = Waiting::look();
        if let Value::Array(batch) = msg {
            if batch.is_empty() {
                return Some(error(Value::Null, code::INVALID_REQUEST, "empty batch"));
            }
            let out: Vec<Value> = batch
                .iter()
                .filter_map(|m| self.one(m, session, &look, log))
                .collect();
            return (!out.is_empty()).then_some(Value::Array(out));
        }
        self.one(msg, session, &look, log)
    }

    /// Parse and answer one line of text (stdio framing).
    pub fn handle_text(&self, text: &str, log: &mut Vec<Handled>) -> Option<Value> {
        match serde_json::from_str::<Value>(text) {
            Ok(v) => self.handle(&v, log),
            Err(e) => Some(error(
                Value::Null,
                code::PARSE,
                &format!("parse error: {e}"),
            )),
        }
    }

    /// The tool's answer. A panic in a tool is that call's error, not the end of a server
    /// that other questions still go to (over stdio it would take the process down).
    fn call(
        &self,
        name: &str,
        args: &Map<String, Value>,
        waiting: &Waiting<'_>,
    ) -> ToolResult<Value> {
        // Unwind safe: every lock of the store and the tools is taken poison or not, and
        // holds values that are replaced whole.
        catch_unwind(AssertUnwindSafe(|| {
            self.tools.call_with(name, args, waiting)
        }))
        .unwrap_or_else(|_| {
            Err(ToolError(format!(
                "{name} failed with an internal error; other questions still work. Please report it with the question that caused it"
            )))
        })
    }

    /// The answer to a message that cannot be read at all.
    pub fn unreadable(&self, why: &str) -> Value {
        error(Value::Null, code::PARSE, &format!("parse error: {why}"))
    }

    fn one(
        &self,
        msg: &Value,
        session: Option<&str>,
        waiting: &Waiting<'_>,
        log: &mut Vec<Handled>,
    ) -> Option<Value> {
        let Some(obj) = msg.as_object() else {
            return Some(error(Value::Null, code::INVALID_REQUEST, "not an object"));
        };
        let method = obj.get("method").and_then(Value::as_str);
        let id = obj.get("id").cloned();
        let (Some(method), Some(id)) = (method, id.clone()) else {
            // A notification (no id) or a response to us (a result or an error): nothing to
            // answer. Anything else without a method is a broken request, and its sender
            // would wait for ever without an answer.
            if method.is_none() && !obj.contains_key("result") && !obj.contains_key("error") {
                return Some(error(
                    id.unwrap_or(Value::Null),
                    code::INVALID_REQUEST,
                    "no method",
                ));
            }
            if method == Some("notifications/cancelled")
                && let (Some(s), Some(r)) = (session, msg.pointer("/params/requestId"))
            {
                self.cancel(s, Some(r));
            }
            return None;
        };
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(error(id, code::INVALID_REQUEST, "jsonrpc must be \"2.0\""));
        }
        let empty = Map::new();
        let params = obj
            .get("params")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let started = Instant::now();
        let mut entry = Handled {
            method: method.to_string(),
            tool: None,
            ok: true,
            millis: 0,
        };
        let answer = match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                let version = asked
                    .filter(|v| PROTOCOL_VERSIONS.contains(v))
                    .unwrap_or(PROTOCOL_VERSIONS[0]);
                result(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": {"tools": {"listChanged": false}},
                        "serverInfo": {"name": SERVER_NAME, "title": "StarOrg Codex (experimental)", "version": env!("CARGO_PKG_VERSION")},
                        "instructions": self.instructions(),
                    }),
                )
            }
            "ping" => result(id, json!({})),
            "tools/list" => result(id, json!({"tools": self.tools.definitions()})),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                entry.tool = Some(name.to_string());
                let given = params.get("arguments").filter(|a| !a.is_null());
                let args = given.and_then(Value::as_object).unwrap_or(&empty);
                if given.is_some_and(|a| !a.is_object()) {
                    entry.ok = false;
                    error(id, code::INVALID_PARAMS, "arguments must be an object")
                } else if !self.tools.definitions().iter().any(|d| d.name == name) {
                    entry.ok = false;
                    error(id, code::INVALID_PARAMS, &format!("unknown tool {name:?}"))
                } else {
                    match self.call(name, args, waiting) {
                        Ok(v) => result(
                            id,
                            json!({"content": crate::designs::content(name, v), "isError": false}),
                        ),
                        Err(e) => {
                            entry.ok = false;
                            result(
                                id,
                                json!({"content": [{"type": "text", "text": e.0}], "isError": true}),
                            )
                        }
                    }
                }
            }
            "resources/list" => result(id, json!({"resources": []})),
            "prompts/list" => result(id, json!({"prompts": []})),
            other => {
                entry.ok = false;
                error(
                    id,
                    code::METHOD_NOT_FOUND,
                    &format!("method {other} not supported"),
                )
            }
        };
        entry.millis = started.elapsed().as_millis() as u64;
        log.push(entry);
        Some(answer)
    }
}
