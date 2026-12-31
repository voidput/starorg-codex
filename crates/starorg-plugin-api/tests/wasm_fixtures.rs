//! Golden fixtures of the sandboxed plugin interface (spec `plugin-sandbox.md` section 4, task
//! S3), in `fixtures/wasm-v1/`:
//!
//! - `events/<t>[.<case>].json`: an event head; `events/<t>.body` the body of `ws_text`,
//!   `http`, `frame`, `log_lines` and `sql_rows`;
//! - `actions/<t>[.<case>].json`: one action; `answer.json`: one answer;
//! - `bad/<rule>.json`: `{"expect": <error text>, "head": .., "body": ..}` or
//!   `{"expect": .., "answer": ..}`, one per rule; `head_raw` or `answer_raw` instead holds the
//!   message as a JSON string, for what a JSON value cannot hold (a key given twice);
//! - `SHA256SUMS` over every other file, in `sha256sum` format, sorted by path.
//!
//! Each good fixture must parse and serialize back to the same JSON; each bad one must be
//! refused with its error; the sums must match. The relay repository keeps a copy with the same
//! test. After a deliberate change, `STARORG_BLESS_WASM_SUMS=1` rewrites `SHA256SUMS`. Every
//! value in the fixtures is made up.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};
use starorg_plugin_api::wasm::{Action, Event, StatusAction, parse_answer};

const EVENTS: [&str; 24] = [
    "start",
    "stop",
    "timer",
    "frame",
    "signals",
    "session",
    "help",
    "ws_open",
    "ws_text",
    "ws_closed",
    "http",
    "http_failed",
    "sign_in",
    "sign_in_result",
    "log_events",
    "log_lines",
    "game",
    "store_value",
    "store_keys",
    "store_failed",
    "sql_rows",
    "sql_done",
    "sql_failed",
    "link",
];
const ACTIONS: [&str; 21] = [
    "ws_open",
    "ws_send",
    "ws_close",
    "http_post",
    "sign_in_open",
    "secret_set",
    "secret_delete",
    "timer_set",
    "timer_clear",
    "status",
    "team",
    "help_ready",
    "net_request",
    "store_set",
    "store_delete",
    "store_get",
    "store_list",
    "sql",
    "sql_batch",
    "sql_migrate",
    "value_set",
];
const BULK: [&str; 5] = ["ws_text", "http", "frame", "log_lines", "sql_rows"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/wasm-v1")
}

/// `(stem, text)` of the `.json` files of one folder, sorted.
fn jsons(dir: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(root().join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            (
                p.file_stem().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

fn type_of(stem: &str) -> &str {
    stem.split('.').next().unwrap()
}

fn value(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn every_event_round_trips() {
    let mut seen = BTreeSet::new();
    for (stem, text) in jsons("events") {
        let t = type_of(&stem);
        let body_path = root().join(format!("events/{t}.body"));
        let body = if BULK.contains(&t) && !stem.contains('.') {
            std::fs::read(&body_path).unwrap()
        } else {
            Vec::new()
        };
        let ev = Event::parse(text.as_bytes(), &body)
            .unwrap_or_else(|e| panic!("events/{stem}.json: {e}"));
        assert_eq!(ev.type_name(), t, "events/{stem}.json");
        assert_eq!(
            value(&ev.head_json().unwrap()),
            value(&text),
            "events/{stem}.json"
        );
        assert_eq!(ev.body(), body.as_slice(), "events/{stem}.body");
        seen.insert(t.to_string());
    }
    let all: BTreeSet<String> = EVENTS.iter().map(|s| s.to_string()).collect();
    assert_eq!(seen, all, "one fixture per event");
    for t in BULK {
        assert!(
            root().join(format!("events/{t}.body")).is_file(),
            "{t}.body"
        );
    }
}

#[test]
fn every_action_round_trips() {
    let mut seen = BTreeSet::new();
    for (stem, text) in jsons("actions") {
        let a = Action::parse(text.as_bytes()).unwrap_or_else(|e| panic!("actions/{stem}: {e}"));
        assert_eq!(a.type_name(), type_of(&stem), "actions/{stem}.json");
        assert_eq!(
            serde_json::to_value(&a).unwrap(),
            value(&text),
            "actions/{stem}.json"
        );
        seen.insert(type_of(&stem).to_string());
    }
    let all: BTreeSet<String> = ACTIONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(seen, all, "one fixture per action");

    let text = std::fs::read_to_string(root().join("answer.json")).unwrap();
    let answer = parse_answer(text.as_bytes()).unwrap();
    assert_eq!(serde_json::to_value(&answer).unwrap(), value(&text));
}

#[test]
fn every_bad_fixture_is_refused_with_its_error() {
    let bad = jsons("bad");
    assert!(bad.len() >= 40, "{} bad fixtures", bad.len());
    for (stem, text) in bad {
        let v = value(&text);
        let expect = v["expect"].as_str().unwrap();
        let raw = |key: &str| {
            v.get(key)
                .and_then(Value::as_str)
                .map(|s| s.as_bytes().to_vec())
        };
        let got = if let Some(head) =
            raw("head_raw").or_else(|| v.get("head").map(|h| serde_json::to_vec(h).unwrap()))
        {
            let body = v.get("body").and_then(Value::as_str).unwrap_or_default();
            Event::parse(&head, body.as_bytes()).map(|_| ())
        } else {
            let answer =
                raw("answer_raw").unwrap_or_else(|| serde_json::to_vec(&v["answer"]).unwrap());
            parse_answer(&answer).map(|_| ())
        };
        match got {
            Ok(()) => panic!("bad/{stem}.json was accepted"),
            Err(e) => assert_eq!(e.to_string(), expect, "bad/{stem}.json"),
        }
    }
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            all_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn the_sums_match() {
    let root = root();
    let mut files = Vec::new();
    all_files(&root, &mut files);
    let mut lines: Vec<String> = files
        .iter()
        .map(|p| {
            p.strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .filter(|rel| rel != "SHA256SUMS")
        .map(|rel| {
            let bytes = std::fs::read(root.join(&rel)).unwrap();
            format!("{}  {rel}\n", hex(&Sha256::digest(&bytes)))
        })
        .collect();
    lines.sort_by(|a, b| a[66..].cmp(&b[66..]));
    let want: String = lines.concat();
    let sums = root.join("SHA256SUMS");
    if std::env::var_os("STARORG_BLESS_WASM_SUMS").is_some() {
        std::fs::write(&sums, &want).unwrap();
    }
    let have = std::fs::read_to_string(&sums).unwrap_or_default();
    assert!(
        have == want,
        "fixtures/wasm-v1/SHA256SUMS does not match the fixtures (STARORG_BLESS_WASM_SUMS=1 \
         rewrites it after a deliberate change)"
    );
}
#[test]
fn deserialize_from_outside_runs_the_rules() {
    use serde::Deserialize;
    // A host-only reason, by the trait and by serde_json: no way in skips the rules.
    let v = serde_json::json!({"t": "status", "state": "refused", "reason": "other_room"});
    assert!(Action::deserialize(v.clone()).is_err());
    assert!(serde_json::from_value::<Action>(v).is_err());
    let v = serde_json::json!({"state": "refused", "reason": "other_room"});
    assert!(StatusAction::deserialize(v).is_err());
    let ok = serde_json::json!({"t": "status", "state": "waiting"});
    assert!(Action::deserialize(ok).is_ok());
}
