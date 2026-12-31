//! `starorg-codex mcp`: the stdio MCP server against a fake install (no game data).
#![cfg(unix)]

mod common;

use common::Fake;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;
use std::time::{Duration, Instant};

fn session(f: &Fake, extra: &[&str], messages: &[Value]) -> Vec<Value> {
    let mut args = vec!["mcp"];
    args.extend_from_slice(extra);
    let mut child = f
        .cmd(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut answers = Vec::new();
    for m in messages {
        writeln!(stdin, "{m}").unwrap();
        stdin.flush().unwrap();
        if m.get("id").is_some() {
            let mut line = String::new();
            out.read_line(&mut line).unwrap();
            answers.push(serde_json::from_str(&line).unwrap());
        }
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
    answers
}

fn call(id: u64, name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

fn text(v: &Value) -> Value {
    serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap())
        .unwrap_or_else(|_| v["result"]["content"][0]["text"].clone())
}

#[test]
fn stdio_server_lists_tools_and_answers_from_the_cache() {
    let f = Fake::new();
    // A cached string table for LIVE's build, where the server looks for it.
    let p4k = f.lib.join("LIVE/Data.p4k");
    let dir = f
        .base
        .join("home/cache/starorg-codex/mcp/LIVE")
        .join(format!(
            "4.10.200.58746-{}",
            starorg_mcp::store::Store::fingerprint(&p4k)
        ));
    std::fs::create_dir_all(starorg_mcp::stamps::data_dir(&dir)).unwrap();
    std::fs::write(
        starorg_mcp::stamps::file(&dir, "game-strings-english"),
        json!({"language": "english", "strings": {"item_NameA": "Filler Alpha"}}).to_string(),
    )
    .unwrap();
    // Stamped by this build's code, as an extraction would (a file without one is not served).
    starorg_mcp::stamps::write(
        &dir,
        "game-strings-english",
        starorg_mcp::stamps::LOCAL,
        None,
    )
    .unwrap();

    let answers = session(
        &f,
        &[],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(3, "string", json!({"key": "item_NameA"})),
            call(4, "status", json!({})),
            // The fake archive cannot be extracted: an error for this call, not a crash.
            call(5, "search", json!({"query": "alpha"})),
            call(6, "string", json!({"key": "item_NameA", "channel": "PTU"})),
        ],
    );
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "starorg-codex");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 30);
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for t in ["builds", "datasets", "dataset_search", "dataset_read"] {
        assert!(names.contains(&t), "{t} listed");
    }
    assert_eq!(
        tools[0]["inputSchema"]["properties"]["channel"]["enum"],
        json!(["LIVE", "HOTFIX", "PTU"])
    );
    let s = text(&answers[2]);
    assert_eq!(s["channel"], "LIVE");
    assert_eq!(s["string"]["stock"], "Filler Alpha");
    let st = text(&answers[3]);
    assert_eq!(st["channels"].as_array().unwrap().len(), 3);
    assert!(st["network"].as_str().unwrap().starts_with("none"));
    assert_eq!(answers[4]["result"]["isError"], true);
    assert_eq!(answers[5]["result"]["isError"], true);
}

/// The player's switch, as the app stores it.
fn allow_design_drafts(f: &Fake) {
    let dir = f.base.join("home").join("config").join("starorg-codex");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), "[mcp]\ndesign_drafts = true\n").unwrap();
}

/// The line a person sees says what the server may do now.
#[test]
fn the_first_line_says_whether_drafts_are_allowed() {
    let f = Fake::new();
    let first = |f: &Fake| {
        let out = f.cmd(&["mcp"]).stdin(Stdio::null()).output().unwrap();
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .next()
            .unwrap_or("")
            .to_string()
    };
    let off = first(&f);
    assert!(off.contains("experimental, read-only;"), "{off}");
    allow_design_drafts(&f);
    let on = first(&f);
    assert!(on.contains("cockpit design drafts allowed"), "{on}");
}

/// A client may close the server's stderr, and send a line that is no UTF-8: the server
/// answers the next question all the same (it used to exit on either).
#[test]
fn a_closed_stderr_and_a_broken_line_do_not_end_the_server() {
    let f = Fake::new();
    let mut child = f
        .cmd(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut first = String::new();
    err.read_line(&mut first).unwrap();
    assert!(first.contains("read-only"), "{first}");
    drop(err);
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |line: &[u8]| -> Value {
        stdin.write_all(line).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut l = String::new();
        out.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap_or_else(|e| panic!("{e}: no answer to {line:?}"))
    };
    assert_eq!(ask(b"\xff\xfe{")["error"]["code"], -32700);
    // Needs an extraction, which is noted on stderr (and fails: the archive is a fake).
    let a = ask(call(1, "law", json!({})).to_string().as_bytes());
    assert_eq!(a["result"]["isError"], true, "{a}");
    // The error says what went wrong without the home folder's path.
    let home = f.base.join("home").display().to_string();
    assert!(!a.to_string().contains(&home), "{a}");
    let a = ask(call(2, "status", json!({})).to_string().as_bytes());
    assert_eq!(a["result"]["isError"], false);
    assert!(!a.to_string().contains(&home), "{a}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn default_channel_flag() {
    let f = Fake::new();
    let a = session(&f, &["--channel", "ptu"], &[call(1, "status", json!({}))]);
    let st = text(&a[0]);
    let default: Vec<&str> = st["channels"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["default"] == true)
        .map(|c| c["channel"].as_str().unwrap())
        .collect();
    assert_eq!(default, ["PTU"]);
    let o = f.run(&["mcp", "--channel", "NOPE"]);
    assert_ne!(o.status.code(), Some(0));
}

#[test]
fn worker_refuses_to_write_into_the_game() {
    let f = Fake::new();
    let live = f.lib.join("LIVE");
    let o = std::process::Command::new(common::BIN)
        .arg("mcp-extract-worker")
        .arg("--p4k")
        .arg(live.join("Data.p4k"))
        .arg("--out")
        .arg(live.join("x"))
        .arg("--dataset")
        .arg("game-item-tags")
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("refusing"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(o.status.code(), Some(2));
    assert!(!live.join("x").exists());
}

/// One HTTP/1.1 POST to the server; the status line and the body.
fn post(addr: &str, auth: Option<&str>, body: &str) -> (String, String) {
    use std::io::Read;
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    let auth = auth.map_or(String::new(), |t| format!("Authorization: Bearer {t}\r\n"));
    write!(
        s,
        "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap_or((out.as_str(), ""));
    (
        head.lines().next().unwrap_or_default().to_string(),
        body.to_string(),
    )
}

/// `mcp --http`: says how to connect on stdout, answers with the token and refuses without
/// it, on 127.0.0.1 only; `STARORG_MCP_TOKEN` gives the token, a short one is refused.
#[test]
fn http_server_from_the_command_line() {
    let f = Fake::new();
    let token = "0123456789abcdef0123456789abcdef";
    let mut child = f
        .cmd(&["--json", "mcp", "--http", "--setup-prompt"])
        .env("STARORG_MCP_TOKEN", token)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let hello: Value = serde_json::from_str(&line).unwrap();
    let url = hello["url"].as_str().unwrap();
    let addr = url
        .strip_prefix("http://")
        .and_then(|u| u.strip_suffix("/mcp"))
        .unwrap();
    let checks = || {
        assert!(addr.starts_with("127.0.0.1:"), "{url}");
        assert_eq!(hello["token"], token);
        assert_eq!(hello["fixed_token"], true);
        assert_eq!(hello["transport"], "http");
        // The token is printed on its own, never in the command or the prompt for Claude.
        let add = hello["claude_code"].as_str().unwrap();
        assert!(
            add.contains(url) && add.contains("${STARORG_MCP_CLIENT_TOKEN}"),
            "{add}"
        );
        assert!(!add.contains(token), "{add}");
        let prompt = hello["setup_prompt"].as_str().unwrap();
        assert!(prompt.contains(add) && !prompt.contains(token));
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;
        let (status, _) = post(addr, None, init);
        assert!(status.contains("401"), "{status}");
        let (status, body) = post(addr, Some(token), init);
        assert!(status.contains("200"), "{status}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], "starorg-codex");
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(checks));
    // It runs until stopped.
    assert!(child.try_wait().unwrap().is_none());
    child.kill().unwrap();
    child.wait().unwrap();
    if let Err(e) = r {
        std::panic::resume_unwind(e);
    }

    let o = f
        .cmd(&["mcp", "--http"])
        .env("STARORG_MCP_TOKEN", "short")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let o = f.run(&["mcp", "--port", "4100"]);
    assert_eq!(o.status.code(), Some(2), "--port needs --http: {o:?}");
}

/// The variable Claude Code reads the token from does not fix the server's token: with only
/// it set, `mcp --http` still makes a fresh token at every start.
#[test]
fn the_client_token_variable_does_not_fix_the_server_token() {
    let f = Fake::new();
    let client = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let hello = |text: bool| {
        let mut args = vec!["mcp", "--http"];
        if !text {
            args.insert(0, "--json");
        }
        let mut child = f
            .cmd(&args)
            .env_remove("STARORG_MCP_TOKEN")
            .env("STARORG_MCP_CLIENT_TOKEN", client)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut lines = String::new();
        for _ in 0..if text { 4 } else { 1 } {
            out.read_line(&mut lines).unwrap();
        }
        child.kill().unwrap();
        child.wait().unwrap();
        lines
    };
    let (a, b): (Value, Value) = (
        serde_json::from_str(&hello(false)).unwrap(),
        serde_json::from_str(&hello(false)).unwrap(),
    );
    assert_eq!(a["fixed_token"], false);
    assert_ne!(a["token"], client);
    assert_ne!(a["token"], b["token"]);
    let text = hello(true);
    assert!(
        !text.contains("fixed token") && !text.contains(client),
        "{text}"
    );
}

/// `mcp --setup-prompt` prints the paste-in prompt and exits; it starts no server.
#[test]
fn setup_prompt_is_printed() {
    let f = Fake::new();
    let o = f.run(&["mcp", "--setup-prompt"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(text, starorg_mcp::setup::STDIO_PROMPT);
    assert!(text.contains("claude mcp add --scope user starorg-codex -- starorg-codex mcp"));
    let (code, v) = f.json(&["mcp", "--setup-prompt"]);
    assert_eq!(code, 0);
    assert_eq!(v["transport"], "stdio");
    assert_eq!(v["setup_prompt"], starorg_mcp::setup::STDIO_PROMPT);
    // The chat app's prompt; it is for the stdio server only.
    let o = f.run(&["mcp", "--setup-prompt", "--for", "chat"]);
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        starorg_mcp::setup::CHAT_PROMPT
    );
    let o = f.run(&["mcp", "--http", "--setup-prompt", "--for", "chat"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let o = f.run(&["mcp", "--for", "chat"]);
    assert_eq!(
        o.status.code(),
        Some(2),
        "--for needs --setup-prompt: {o:?}"
    );
}

/// The cockpit design tools: only while the player's switch in `config.toml` is on; a draft goes
/// to the app's data folder and the player's designs stay as they are.
#[test]
fn design_tools_follow_the_players_switch() {
    let f = Fake::new();
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    let draft = |doc: &Value| call(2, "design_draft", json!({ "document": doc }));
    let off = session(&f, &[], &[list.clone(), draft(&json!({}))]);
    assert_eq!(off[0]["result"]["tools"].as_array().unwrap().len(), 30);
    assert_eq!(off[1]["error"]["code"], -32602);

    let dir = |k: &str| f.base.join("home").join(k).join("starorg-codex");
    allow_design_drafts(&f);
    let mine = dir("config").join(starorg_mcp::designs::layouts::FILE);
    std::fs::write(&mine, r#"{"v":1,"rev":4,"panels":{},"looks":{}}"#).unwrap();
    let ready = starorg_mcp::designs::guide::ready_made(starorg_mcp::designs::drafts::Kind::Look);
    let doc = &ready.values().next().unwrap()["document"];
    let on = session(
        &f,
        &[],
        &[list, draft(doc), call(3, "designs_list", json!({}))],
    );
    assert_eq!(on[0]["result"]["tools"].as_array().unwrap().len(), 38);
    let id = text(&on[1])["draft"].as_str().unwrap().to_string();
    assert!(
        dir("data")
            .join("design-drafts")
            .join(format!("{id}.json"))
            .is_file()
    );
    assert_eq!(text(&on[2])["rev"], 4);
    assert_eq!(
        std::fs::read_to_string(&mine).unwrap(),
        r#"{"v":1,"rev":4,"panels":{},"looks":{}}"#
    );
}

/// A server that runs while the test goes on: its answers come by id, whatever their order.
struct Live {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    lines: std::sync::mpsc::Receiver<Value>,
}

impl Live {
    fn start(f: &Fake) -> Self {
        let mut child = f
            .cmd(&["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for l in out.lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str(&l).unwrap());
            }
        });
        let stdin = child.stdin.take().unwrap();
        Self {
            child,
            stdin,
            lines,
        }
    }

    fn send(&mut self, m: &Value) {
        writeln!(self.stdin, "{m}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn next(&self, id: u64) -> Value {
        let a = self
            .lines
            .recv_timeout(Duration::from_secs(30))
            .expect("an answer");
        assert_eq!(a["id"], id, "{a}");
        a
    }
}

/// Steering from end to end, with the real server and no app: a draft, a comment written as the app
/// writes it, the wait that returns it, a new round, the answer, the save. The player's designs are
/// the app's to change: the server leaves them as they are.
#[test]
fn the_player_steers_a_draft_over_stdio() {
    use starorg_mcp::designs::comments::{CommentState, NewComment, On};
    use starorg_mcp::designs::drafts::{Drafts, Finished, Kind};
    use starorg_mcp::store::ToolError;
    let f = Fake::new();
    allow_design_drafts(&f);
    let home = f.base.join("home");
    let mine = home
        .join("config/starorg-codex")
        .join(starorg_mcp::designs::layouts::FILE);
    let before = r#"{"v":1,"rev":4,"panels":{},"looks":{}}"#;
    std::fs::write(&mine, before).unwrap();
    let dirs = starorg_core::appdirs::AppDirs {
        config: home.join("config/starorg-codex"),
        data: home.join("data/starorg-codex"),
        cache: home.join("cache/starorg-codex"),
    };
    let store = Drafts::new(&dirs);
    let ready = starorg_mcp::designs::guide::ready_made(Kind::Look);
    let doc = &ready.values().next().unwrap()["document"];

    let mut s = Live::start(&f);
    s.send(&call(1, "design_draft", json!({ "document": doc })));
    let id = text(&s.next(1))["draft"].as_str().unwrap().to_string();
    let wait =
        |n: u64, round: u32| call(n, "design_draft_wait", json!({"draft": id, "round": round}));
    s.send(&wait(2, 1));
    s.send(&json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}));
    s.next(3);
    let until = Instant::now() + Duration::from_secs(10);
    while !store.waited_for(&id) {
        assert!(Instant::now() < until, "the app sees that it waits");
        std::thread::sleep(Duration::from_millis(20));
    }
    let say = |round: u32, words: &str| {
        let n = NewComment {
            comment: None,
            round,
            on: On::all(),
            text: words.into(),
        };
        store.put_comment(&id, n).unwrap().unwrap()
    };
    let c = say(1, "Warmer colours");
    let got = text(&s.next(2));
    assert_eq!(got["happened"], "comments");
    assert_eq!(got["comments"][0]["comment"], c.id.as_str());
    assert_eq!(got["comments"][0]["text"], "Warmer colours");

    s.send(&call(
        4,
        "design_draft",
        json!({"document": doc, "draft": id, "round": 1}),
    ));
    assert_eq!(text(&s.next(4))["round"], 2);
    let answers = json!([{"comment": c.id, "text": "Amber now", "round": 2}]);
    s.send(&call(
        5,
        "design_comment_answer",
        json!({"draft": id, "answers": answers}),
    ));
    assert_eq!(text(&s.next(5))["answers"][0]["result"], "answered");
    let now = store.comments(&id).unwrap().list.remove(0);
    assert_eq!(now.state, CommentState::Answered);
    assert_eq!(now.answer.unwrap().round, Some(2));
    let d = store.read(&id).unwrap().unwrap();
    assert_eq!(store.rounds(&d)[0].round, 1);

    s.send(&wait(6, 2));
    std::thread::sleep(Duration::from_millis(400));
    let save = |round| {
        store
            .finish(&id, round, |_| Ok::<_, ToolError>(((), "look-1".into())))
            .unwrap()
    };
    assert_eq!(save(1), Finished::Moved, "only what the player saw");
    assert_eq!(save(2), Finished::Saved(()));
    let got = text(&s.next(6));
    assert_eq!(
        (&got["happened"], &got["saved_as"]),
        (&json!("saved"), &json!("look-1"))
    );

    // The end of the input ends a wait too.
    s.send(&call(7, "design_draft", json!({ "document": doc })));
    let other = text(&s.next(7))["draft"].clone();
    s.send(&call(8, "design_draft_wait", json!({ "draft": other })));
    std::thread::sleep(Duration::from_millis(300));
    let Live {
        mut child, stdin, ..
    } = s;
    let t = Instant::now();
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), before);
}
