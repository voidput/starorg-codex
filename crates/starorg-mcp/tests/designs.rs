//! The cockpit design tools (docs/plans/specs/mcp-cockpit-designs.md) on both transports: behind
//! the player's switch, reading the player's designs without touching them, and taking drafts as
//! hostile input.

use serde_json::{Map, Value, json};
use starorg_core::appdirs::AppDirs;
use starorg_core::config::update_mcp_design_drafts;
use starorg_mcp::designs::drafts::{
    self, DraftResult, DraftState, Drafts, FOLDER, Kind, MAX_AGE, MAX_WAITING,
};
use starorg_mcp::designs::pictures::{self, PictureAnswer};
use starorg_mcp::designs::{check::Finding, guide, layouts};
use starorg_mcp::http::{HttpServer, new_token};
use starorg_mcp::store::StoreConfig;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

const TOOLS: [&str; 6] = [
    "design_guide",
    "designs_list",
    "design_read",
    "design_draft",
    "design_picture",
    "design_draft_status",
];

struct NoExtract;
impl starorg_mcp::worker::Extractor for NoExtract {
    fn extract(
        &self,
        _: &std::path::Path,
        d: &str,
        _: &std::path::Path,
    ) -> Result<starorg_mcp::worker::Measurement, String> {
        Err(format!("{d}: no game in this test"))
    }
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/design-export.gen.json")).unwrap()
}

/// A player with a design, two panels and a look, and an app folder whose name must never show.
struct Player {
    _t: tempfile::TempDir,
    dirs: AppDirs,
}

impl Player {
    fn new(on: bool) -> Self {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(&t.path().join("home-of-somebody"));
        if on {
            update_mcp_design_drafts(&dirs, true).unwrap();
        }
        let p = Self { _t: t, dirs };
        p.save(&fixture()["layouts"]);
        p
    }

    fn layouts(&self) -> PathBuf {
        self.dirs.config.join(layouts::FILE)
    }

    fn save(&self, v: &Value) {
        std::fs::create_dir_all(&self.dirs.config).unwrap();
        std::fs::write(self.layouts(), serde_json::to_vec_pretty(v).unwrap()).unwrap();
    }

    fn server(&self) -> starorg_mcp::protocol::Server {
        let cfg = StoreConfig {
            channels: vec![],
            default_channel: None,
            cache_dir: self.dirs.cache.join("mcp"),
            uex_dir: None,
            our_outputs: vec![],
            extractor: Arc::new(NoExtract),
            cache_cap: None,
            prebuilt: None,
            serve_dumps: true,
            published: None,
            uex_api: None,
            wiki_api: None,
            designs: Some(self.dirs.clone()),
        };
        starorg_mcp::server(cfg, None)
    }

    fn drafts(&self) -> Drafts {
        Drafts::new(&self.dirs)
    }
}

fn request(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params})
}

/// Asks over a transport and hands back the whole answer.
type Ask = Box<dyn Fn(&Value) -> Value>;

fn stdio(p: &Player) -> Ask {
    let s = p.server();
    Box::new(move |m| {
        let mut out = Vec::new();
        starorg_mcp::stdio::serve(&s, format!("{m}\n").as_bytes(), &mut out, |_| {}).unwrap();
        serde_json::from_slice(&out).unwrap()
    })
}

fn http(p: &Player) -> Ask {
    let token = new_token().unwrap();
    let srv = HttpServer::start(p.server(), 0, token.clone(), None).unwrap();
    Box::new(move |m| {
        let body = m.to_string();
        let mut c = TcpStream::connect(srv.addr()).unwrap();
        write!(c, "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        serde_json::from_str(out.split_once("\r\n\r\n").unwrap().1).unwrap()
    })
}

fn both(p: &Player) -> [(&'static str, Ask); 2] {
    [("stdio", stdio(p)), ("http", http(p))]
}

fn call(ask: &Ask, name: &str, args: Value) -> Result<Value, String> {
    let a = ask(&request(
        "tools/call",
        json!({"name": name, "arguments": args}),
    ));
    let text = a["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{a}"));
    if a["result"]["isError"] == true {
        Err(text.into())
    } else {
        Ok(serde_json::from_str(text).unwrap())
    }
}

fn without_app(mut v: Value) -> Value {
    v.as_object_mut().unwrap().shift_remove("app");
    v
}

fn example(ask: &Ask) -> Value {
    call(ask, "design_guide", json!({"topic": "example"})).unwrap()["document"].clone()
}

#[test]
fn off_the_tools_are_neither_listed_nor_callable_and_the_switch_is_read_each_time() {
    let p = Player::new(false);
    for (what, ask) in both(&p) {
        let names = || -> Vec<String> {
            let a = ask(&request("tools/list", json!({})));
            let t = a["result"]["tools"].as_array().unwrap();
            t.iter()
                .map(|t| t["name"].as_str().unwrap().into())
                .collect()
        };
        let off = |names: Vec<String>| {
            assert_eq!(names.len(), 27, "{what}");
            assert!(!names.iter().any(|n| n.starts_with("design")), "{what}");
            for t in TOOLS {
                let a = ask(&request("tools/call", json!({"name": t, "arguments": {}})));
                assert_eq!(a["error"]["code"], -32602, "{what} {t}: {a}");
                assert!(
                    a["error"]["message"]
                        .as_str()
                        .unwrap()
                        .contains("unknown tool")
                );
            }
            let hello = ask(&request("initialize", json!({})));
            assert!(!hello.to_string().contains("ockpit"), "{what}: {hello}");
        };
        off(names());
        assert!(!p.dirs.data.join(FOLDER).exists());

        // On, for a server that is already running.
        update_mcp_design_drafts(&p.dirs, true).unwrap();
        assert_eq!(names()[27..], TOOLS, "{what}");
        assert!(call(&ask, "design_guide", json!({})).is_ok());
        let hello = ask(&request("initialize", json!({})));
        assert!(
            hello["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("design_draft")
        );

        // And off again. A config that cannot be read is off too.
        update_mcp_design_drafts(&p.dirs, false).unwrap();
        off(names());
        std::fs::write(p.dirs.config_toml(), "[mcp]\ndesign_drafts = true\n[broken").unwrap();
        off(names());
        std::fs::remove_file(p.dirs.config_toml()).unwrap();
    }
}

#[test]
fn only_design_draft_writes_and_it_says_so() {
    let p = Player::new(true);
    let a = stdio(&p)(&request("tools/list", json!({})));
    for t in &a["result"]["tools"].as_array().unwrap()[27..] {
        let an = &t["annotations"];
        assert_eq!(an["readOnlyHint"], t["name"] != "design_draft", "{t}");
        assert_eq!(an["destructiveHint"], false);
        assert_eq!(an["openWorldHint"], false);
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
    }
}

#[test]
fn the_guide_is_complete_and_each_answer_small() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let topic = |t: &str| call(&ask, "design_guide", json!({"topic": t})).unwrap();
    for t in guide::TOPICS {
        let v = topic(t);
        assert!(
            v.to_string().len() < 8 * 1024,
            "{t}: {}",
            v.to_string().len()
        );
    }
    assert_eq!(
        call(&ask, "design_guide", json!({})).unwrap(),
        topic("overview")
    );
    let kinds = topic("elements")["kinds"].as_object().unwrap().clone();
    assert_eq!(kinds.len(), 28);
    for k in kinds.keys() {
        let v = call(
            &ask,
            "design_guide",
            json!({"topic": "elements", "name": k}),
        )
        .unwrap();
        assert!(
            v["fields"].is_object() && v.to_string().len() < 8 * 1024,
            "{k}"
        );
    }
    for f in topic("signals")["families"].as_object().unwrap().keys() {
        let v = call(&ask, "design_guide", json!({"topic": "signals", "name": f})).unwrap();
        assert!(!v["signals"].as_object().unwrap().is_empty());
        assert!(v.to_string().len() < 8 * 1024, "{f}");
        assert!(!v.to_string().contains("identity."), "{f}");
    }
    for bad in [
        json!({"topic": "nope"}),
        json!({"topic": "elements", "name": "nope"}),
        json!({"topic": "signals", "name": "identity"}),
        json!({"topic": "looks", "name": "hud"}),
    ] {
        assert!(call(&ask, "design_guide", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn lists_and_reads_the_players_items_as_the_app_shares_them() {
    let p = Player::new(true);
    // Fields no version of the app writes into a shared file, at every level.
    let mut doc = fixture()["layouts"].clone();
    doc["device"] = "CANARY".into();
    doc["layouts"][0]["pack_items"] = json!({"CANARY": "CANARY"});
    doc["layouts"][0]["monitor"] = "CANARY".into();
    doc["layouts"][0]["pages"][0]["panels"][0]["note"] = "CANARY".into();
    doc["panels"]["panel-7f3a"]["note"] = json!({"x": "CANARY"});
    doc["panels"]["panel-7f3a"]["elements"][0]["note"] = "CANARY".into();
    doc["panels"]["panel-7f3a"]["elements"][0]["tones"][0]["note"] = "CANARY".into();
    doc["looks"]["look-9c"]["colour"]["note"] = "CANARY".into();
    p.save(&doc);
    for (what, ask) in both(&p) {
        let l = call(&ask, "designs_list", json!({})).unwrap();
        assert_eq!(l["rev"], 12, "{what}");
        assert_eq!(l["yours"]["designs"][0]["id"], "design-1a2b");
        assert_eq!(l["yours"]["designs"][0]["name"], "Night desk");
        assert!(l["yours"]["designs"][0]["shape"].is_string());
        assert_eq!(l["yours"]["panels"].as_array().unwrap().len(), 2);
        assert_eq!(l["yours"]["looks"][0]["name"], "My orange");
        assert_eq!(l["ready_made"]["designs"].as_array().unwrap().len(), 14);
        assert!(
            l["ready_made"]["panels"]
                .as_str()
                .unwrap()
                .contains("kind panel")
        );
        let l = call(&ask, "designs_list", json!({"kind": "panel"})).unwrap();
        assert!(l["ready_made"]["panels"].as_array().unwrap().len() > 80);
        assert!(l["yours"].get("designs").is_none());

        for kind in Kind::NAMES {
            let want = &fixture()["exports"][kind];
            let got = call(&ask, "design_read", json!({"kind": kind, "id": want["id"]})).unwrap();
            assert_eq!(got["rev"], 12);
            assert_eq!(
                without_app(got["document"].clone()),
                want["document"],
                "{what} {kind}"
            );
            assert!(!got.to_string().contains("CANARY"), "{kind}");
        }
        let d = call(
            &ask,
            "design_read",
            json!({"kind": "design", "id": "design-1a2b"}),
        )
        .unwrap();
        assert_eq!(
            d["own"],
            json!({"l0": "look-9c", "u0": "panel-b2", "u1": "panel-7f3a"})
        );
        assert_eq!(d["not_included"], json!(["panel-gone"]));

        for (kind, id) in [
            ("panel", "design-1a2b"),
            ("design", "nope"),
            ("overlay", "design-1a2b"),
            ("panel", "../../config"),
            ("panel", "__proto__"),
        ] {
            let e = call(&ask, "design_read", json!({"kind": kind, "id": id})).unwrap_err();
            assert!(!e.contains("home-of-somebody"), "{e}");
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_is_said_without_its_path() {
    let p = Player::new(true);
    let ask = stdio(&p);
    for (bytes, note) in [
        ("{ nope", Some("cannot be read")),
        ("{\"v\": 2, \"rev\": 1}", Some("newer version")),
        ("{\"v\": 1}", Some("cannot be read")),
        (
            "{\"v\": 1, \"rev\": 1, \"panels\": {\"../x\": {}}}",
            Some("cannot be read"),
        ),
        ("{\"v\": 1, \"rev\": 3}", None),
    ] {
        std::fs::write(p.layouts(), bytes).unwrap();
        let l = call(&ask, "designs_list", json!({})).unwrap();
        assert_eq!(l["yours"]["designs"], json!([]), "{bytes}");
        assert_eq!(l["note"].as_str().is_some(), note.is_some(), "{bytes}");
        assert!(
            l["note"]
                .as_str()
                .unwrap_or("")
                .contains(note.unwrap_or(""))
        );
        assert!(
            call(
                &ask,
                "design_read",
                json!({"kind": "design", "id": "design-1a2b"})
            )
            .is_err()
        );
    }
    std::fs::write(p.layouts(), vec![b' '; layouts::MAX_BYTES + 1]).unwrap();
    let l = call(&ask, "designs_list", json!({})).unwrap();
    assert!(!l.to_string().contains("home-of-somebody") && l["note"].is_string());
    std::fs::remove_file(p.layouts()).unwrap();
    assert_eq!(call(&ask, "designs_list", json!({})).unwrap()["rev"], 0);
}

#[test]
fn every_ready_made_item_drafted_back_is_unchanged() {
    let p = Player::new(true);
    let asks = both(&p);
    let mut n = 0;
    for kind in Kind::ALL {
        for (i, (id, item)) in guide::ready_made(kind).iter().enumerate() {
            let ask = &asks[i % 2].1;
            let read = call(ask, "design_read", json!({"kind": kind.name(), "id": id})).unwrap();
            assert!(read.get("rev").is_none());
            let a = call(ask, "design_draft", json!({"document": read["document"]})).unwrap();
            // The first check and the app's parsers agree on what is fine.
            let odd: Vec<&Value> = a["found"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| f["what"] != "dangerous_action")
                .collect();
            assert!(odd.is_empty(), "{id}: {odd:?}");
            let id = a["draft"].as_str().unwrap();
            let d = p.drafts().read(id).unwrap().unwrap();
            assert_eq!(without_app(d.document.clone()), item["document"]);
            assert_eq!((d.kind, d.round), (kind, 1));
            p.drafts().remove(id).unwrap();
            n += 1;
        }
    }
    assert!(n > 130, "{n}");
}

#[test]
fn a_draft_waits_iterates_and_tells_what_became_of_it() {
    let p = Player::new(true);
    for (what, ask) in both(&p) {
        let doc = example(&ask);
        let a = call(&ask, "design_draft", json!({"document": doc})).unwrap();
        assert_eq!(
            (&a["found"], &a["round"], &a["kind"]),
            (&json!([]), &json!(1), &json!("design"))
        );
        let id = a["draft"].as_str().unwrap().to_string();
        let status = |id: &str| call(&ask, "design_draft_status", json!({"draft": id}));
        assert_eq!(status(&id).unwrap()["state"], "waiting", "{what}");

        // The app reads it and answers.
        let store = p.drafts();
        let d = &store.list().unwrap()[0];
        assert_eq!((d.id.as_str(), &d.document), (id.as_str(), &doc));
        let mut r = DraftResult::new(d, DraftState::Shown);
        r.parts = vec![Finding::new(
            "panels.0.elements.1",
            "overlap",
            "on another element\u{202e}\n",
        )];
        assert!(store.write_result(r.clone()).unwrap());
        let s = status(&id).unwrap();
        assert_eq!(s["state"], "shown");
        assert_eq!(s["parts"][0]["detail"], "on another element");

        // Handed in again: the same draft, and the old answer no longer counts.
        let mut second = doc.clone();
        second["layouts"][0]["name"] = "Mining tablet 2".into();
        // As a JSON text, as some clients send an object.
        let a = call(
            &ask,
            "design_draft",
            json!({"document": second.to_string(), "draft": id}),
        )
        .unwrap();
        assert_eq!((&a["draft"], &a["round"]), (&json!(id), &json!(2)));
        assert_eq!(status(&id).unwrap()["state"], "waiting");
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(
            !store.write_result(r.clone()).unwrap(),
            "an answer to round 1 is stale"
        );
        let e = call(
            &ask,
            "design_draft",
            json!({"document": read_doc(&ask, "look"), "draft": id}),
        );
        assert!(e.unwrap_err().contains("another kind"));

        // The player saves it.
        let d = store.read(&id).unwrap().unwrap();
        assert_eq!(d.name, "Mining tablet 2");
        let mut r = DraftResult::new(&d, DraftState::Saved);
        r.saved_as = Some("design-new1".into());
        assert!(store.write_result(r).unwrap());
        assert!(store.read(&id).unwrap().is_none());
        let s = status(&id).unwrap();
        assert_eq!(
            (&s["state"], &s["saved_as"]),
            (&json!("saved"), &json!("design-new1"))
        );
        let e = call(&ask, "design_draft", json!({"document": doc, "draft": id})).unwrap_err();
        assert!(e.contains("not waiting any more"), "{e}");
        assert_eq!(
            call(&ask, "design_draft_status", json!({})).unwrap(),
            json!({"drafts": []})
        );
    }
}

fn read_doc(ask: &Ask, kind: &str) -> Value {
    let id = &fixture()["exports"][kind]["id"];
    call(ask, "design_read", json!({"kind": kind, "id": id})).unwrap()["document"].clone()
}

#[test]
fn a_change_names_the_item_and_the_revision_it_was_read_at() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let read = call(
        &ask,
        "design_read",
        json!({"kind": "design", "id": "design-1a2b"}),
    )
    .unwrap();
    let draft = |more: Value| {
        let mut a = Map::from_iter([("document".to_string(), read["document"].clone())]);
        a.extend(more.as_object().unwrap().clone());
        call(&ask, "design_draft", a.into())
    };
    let r = json!({"id": "design-1a2b", "rev": 12});
    let a = draft(json!({"replaces": r, "own": read["own"]})).unwrap();
    // The one panel that is gone; nothing about the revision.
    assert_eq!(a["found"].as_array().unwrap().len(), 1, "{a}");
    assert_eq!(a["found"][0]["what"], "unknown_panel");
    let d = p
        .drafts()
        .read(a["draft"].as_str().unwrap())
        .unwrap()
        .unwrap();
    let rep = d.replaces.unwrap();
    assert_eq!((rep.id.as_str(), rep.rev), ("design-1a2b", 12));
    assert_eq!(d.own["u1"], "panel-7f3a");

    // The player saved something since: told, and the revision is kept for the app to ask.
    let mut doc = fixture()["layouts"].clone();
    doc["rev"] = 13.into();
    p.save(&doc);
    let b = draft(json!({"draft": a["draft"]})).unwrap();
    assert_eq!(b["found"][0]["what"], "changed_since");
    let d = p
        .drafts()
        .read(a["draft"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        (d.replaces.unwrap().rev, d.own.len()),
        (12, 3),
        "kept from round 1"
    );

    for bad in [
        json!({"replaces": {"id": "nope", "rev": 12}}),
        json!({"replaces": {"id": "panel-7f3a", "rev": 12}}),
        json!({"replaces": {"id": "builtin-design-on-foot", "rev": 12}}),
        json!({"replaces": {"id": "../design-1a2b", "rev": 12}}),
        json!({"replaces": {"id": "design-1a2b"}}),
        json!({"replaces": {"id": "design-1a2b", "rev": -1}}),
        json!({"replaces": {"id": "design-1a2b", "rev": 12, "save": true}}),
        json!({"replaces": "design-1a2b"}),
        json!({"own": {"u0": "panel-b2"}}),
        json!({"replaces": r, "own": {"u9": "panel-b2"}}),
        json!({"replaces": r, "own": {"u0": "panel-gone"}}),
        json!({"replaces": r, "own": {"u0": "look-9c"}}),
        json!({"replaces": r, "own": {"u00": "panel-b2"}}),
        json!({"replaces": r, "own": {"u0": "panel-b2", "u1": "panel-b2"}}),
        json!({"save": true}),
    ] {
        assert!(draft(bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(p.drafts().list().unwrap().len(), 1);
}

#[test]
fn nothing_an_assistant_calls_changes_the_players_designs_or_settings() {
    let p = Player::new(true);
    let files = || {
        (
            std::fs::read(p.layouts()).unwrap(),
            std::fs::metadata(p.layouts()).unwrap().modified().unwrap(),
            std::fs::read(p.dirs.config_toml()).unwrap(),
            std::fs::read_dir(&p.dirs.config).unwrap().count(),
        )
    };
    let before = files();
    for (what, ask) in both(&p) {
        let doc = read_doc(&ask, "design");
        let a = call(
            &ask,
            "design_draft",
            json!({"document": doc, "replaces": {"id": "design-1a2b", "rev": 12}}),
        )
        .unwrap();
        for (tool, args) in [
            ("design_guide", json!({})),
            ("designs_list", json!({})),
            ("design_read", json!({"kind": "panel", "id": "panel-b2"})),
            (
                "design_draft",
                json!({"document": doc, "draft": a["draft"]}),
            ),
            ("design_draft_status", json!({"draft": a["draft"]})),
            ("design_draft_status", json!({})),
        ] {
            call(&ask, tool, args).unwrap();
            assert!(files() == before, "{what} {tool}");
        }
        assert!(call(&ask, "design_draft", json!({"document": {}})).is_err());
        assert!(files() == before);
    }
}

/// Lists inside each other, `n` levels.
fn deep(n: usize) -> String {
    format!("{}{}", "[".repeat(n), "]".repeat(n))
}

#[test]
fn drafts_over_a_cap_are_refused_before_they_are_read() {
    let p = Player::new(true);
    for (what, ask) in both(&p) {
        let mut large = example(&ask);
        large["panels"][0]["title"] = "x".repeat(256 * 1024).into();
        let mut nested = example(&ask);
        nested["panels"][0]["elements"] = serde_json::from_str(&deep(40)).unwrap();
        let text = format!("{{\"format\": {}}}", deep(100_000));
        for (doc, why) in [
            (large.clone(), "larger than 256 KB"),
            (large.to_string().into(), "larger than 256 KB"),
            (nested.clone(), "inside each other"),
            (nested.to_string().into(), "inside each other"),
            (text.into(), "inside each other"),
            (json!("{ nope"), "not JSON"),
            (json!([1]), "an object"),
            (json!(5), "an object"),
            (json!({}), "format"),
        ] {
            let e = call(&ask, "design_draft", json!({ "document": doc })).unwrap_err();
            assert!(e.contains(why), "{what}: {e}");
        }
        // Brackets in a text are no nesting.
        let mut fine = example(&ask);
        fine["panels"][0]["title"] = "[[[[\"{{".into();
        call(&ask, "design_draft", json!({"document": fine.to_string()})).unwrap();
        for (key, v) in [
            ("version", json!(2)),
            ("format", json!("other")),
            ("kind", json!("overlay")),
            ("kind", json!("<b>")),
            ("layouts", json!([])),
            ("layouts", json!([{}, {}])),
            ("layouts", json!(["x"])),
        ] {
            let mut d = example(&ask);
            d[key] = v;
            let e = call(&ask, "design_draft", json!({ "document": d })).unwrap_err();
            assert!(!e.contains("<b>"), "{e}");
        }
    }
    // Deeper than the JSON reader takes: the transport's own error, and the server goes on.
    let ask = stdio(&p);
    let raw = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"design_draft\",\"arguments\":{{\"document\":{}}}}}}}\n",
        deep(5000)
    );
    let mut out = Vec::new();
    starorg_mcp::stdio::serve(&p.server(), raw.as_bytes(), &mut out, |_| {}).unwrap();
    assert!(String::from_utf8(out).unwrap().contains("-32700"));
    assert!(call(&ask, "designs_list", json!({})).is_ok());
}

#[test]
fn dangerous_actions_identity_signals_and_unknown_parts_are_told_by_place() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let identity = "identity.handle";
    let mut d = example(&ask);
    d["panels"][0]["elements"] = json!([
        {"kind": "button", "at": [0, 0, 4, 4], "action": "v_power_set_off", "label": "Lights"},
        {"kind": "button", "at": [4, 0, 4, 4], "action": "v_not_there"},
        {"kind": "readout", "at": [8, 0, 4, 4], "signal": identity},
        {"kind": "readout", "at": [12, 0, 4, 4], "signal": "ship.nope"},
        {"kind": "compass", "at": [16, 0, 4, 4], "signal": "ship.speed"},
        {"kind": "hologram", "at": [20, 0, 4, 4]},
        {"kind": "text", "at": [0, 4, 30, 4], "text": "x", "onclick": "alert(1)", "url": "https://example.org"},
        {"kind": "text", "at": [0, 8, 4, 4], "text": "x".repeat(200)},
        {"kind": "stack", "at": [0, 12, 4, 4], "cases": [{"when": {"signal": identity, "is": "x"}, "elements": [
            {"kind": "toggle", "at": [0, 0, 4, 4], "when": {"all": []}, "on": "v_self_destruct", "off": "v_lights"}
        ]}]}
    ]);
    d["layouts"][0]["pages"][0]["panels"][1]["panel"] = "u7".into();
    d["layouts"][0]["hints"]["look"] = "../look".into();
    let a = call(&ask, "design_draft", json!({ "document": d })).unwrap();
    let found: Vec<(&str, &str)> = a["found"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap(), f["what"].as_str().unwrap()))
        .collect();
    for want in [
        ("panels.0.elements.0.action", "dangerous_action"),
        ("panels.0.elements.1.action", "unlisted_action"),
        ("panels.0.elements.2.signal", "identity_signal"),
        ("panels.0.elements.3.signal", "unknown_signal"),
        ("panels.0.elements.4.signal", "wrong_signal"),
        ("panels.0.elements.5.kind", "unknown_kind"),
        ("panels.0.elements.6.at", "bad_place"),
        ("panels.0.elements.6.onclick", "unknown_field"),
        ("panels.0.elements.6.url", "unknown_field"),
        ("panels.0.elements.7.text", "too_long"),
        ("panels.0.elements.8.cases.0.when.signal", "identity_signal"),
        ("panels.0.elements.8.cases.0.elements.0.when", "bad_rule"),
        (
            "panels.0.elements.8.cases.0.elements.0.on",
            "dangerous_action",
        ),
        ("layouts.0.pages.0.panels.1.panel", "unknown_panel"),
        ("layouts.0.hints.look", "bad_value"),
    ] {
        assert!(found.contains(&want), "{want:?} in {found:?}");
    }
    // The document goes to the app as it came; what was odd in it is not echoed.
    assert!(!a.to_string().contains("alert(1)") && !a.to_string().contains("example.org"));
    let stored = p
        .drafts()
        .read(a["draft"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(stored.document, d);

    // A flood of faults stays a short answer.
    d["panels"][0]["elements"] = (0..2000).map(|_| json!({"kind": "x"})).collect();
    let a = call(&ask, "design_draft", json!({ "document": d })).unwrap();
    let found = a["found"].as_array().unwrap();
    assert_eq!(found.len(), 41);
    assert_eq!(found[40]["what"], "more");
}

#[test]
fn sixteen_wait_at_most_and_old_ones_go() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let doc = example(&ask);
    let add = || call(&ask, "design_draft", json!({ "document": doc }));
    let ids: Vec<String> = (0..MAX_WAITING)
        .map(|_| add().unwrap()["draft"].as_str().unwrap().into())
        .collect();
    assert!(add().unwrap_err().contains("16 drafts wait"));
    // Another round of one of them is no seventeenth.
    call(
        &ask,
        "design_draft",
        json!({"document": doc, "draft": ids[3]}),
    )
    .unwrap();
    let old = SystemTime::now() - MAX_AGE - std::time::Duration::from_secs(60);
    let dir = p.drafts().dir().to_path_buf();
    let age = |name: String| {
        let f = std::fs::File::options()
            .write(true)
            .open(dir.join(name))
            .unwrap();
        f.set_modified(old).unwrap();
    };
    age(format!("{}.json", ids[0]));
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    age("notes.txt".into());
    add().unwrap();
    assert!(p.drafts().read(&ids[0]).unwrap().is_none());
    assert!(dir.join("notes.txt").exists(), "not ours, not touched");
    assert_eq!(p.drafts().list().unwrap().len(), MAX_WAITING);
    // An answer goes after the same time.
    let d = p.drafts().read(&ids[1]).unwrap().unwrap();
    p.drafts()
        .write_result(DraftResult::new(&d, DraftState::Discarded))
        .unwrap();
    age(format!("{}.result.json", ids[1]));
    p.drafts().clean_up().unwrap();
    assert!(p.drafts().result(&ids[1]).unwrap().is_none());
    let e = call(&ask, "design_draft_status", json!({"draft": ids[1]})).unwrap_err();
    assert!(e.contains("no draft with that id"));
}

#[test]
fn ids_that_are_paths_and_planted_files_get_nowhere() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let doc = example(&ask);
    for id in [
        "../../config/cockpit-layouts",
        "draft-0123456789abcde/",
        "draft-0123456789ABCDEF",
        "draft-0123456789abcdef.result",
        "draft-..............",
        "/etc/passwd",
        "",
        "C:\\x",
        "draft-0123456789abcdé",
    ] {
        assert!(p.drafts().read(id).is_err() || id.is_empty(), "{id}");
        assert!(p.drafts().remove(id).is_err(), "{id}");
        if !id.is_empty() {
            for (t, a) in [
                ("design_draft", json!({"document": doc, "draft": id})),
                ("design_draft_status", json!({"draft": id})),
            ] {
                let e = call(&ask, t, a).unwrap_err();
                assert!(!e.contains("home-of-somebody"), "{e}");
            }
        }
    }
    let good = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    let good = good["draft"].as_str().unwrap();
    let dir = p.drafts().dir().to_path_buf();
    // A draft file that is not what it says, too large, or no JSON.
    let bytes = std::fs::read(dir.join(format!("{good}.json"))).unwrap();
    std::fs::write(dir.join("draft-00000000000000aa.json"), &bytes).unwrap();
    std::fs::write(dir.join("draft-00000000000000ab.json"), vec![b'['; 2 << 20]).unwrap();
    std::fs::write(dir.join("draft-00000000000000ac.json"), "[".repeat(5000)).unwrap();
    std::fs::create_dir(dir.join("draft-00000000000000ad.json")).unwrap();
    let mut deep_doc: Value = serde_json::from_slice(&bytes).unwrap();
    deep_doc["id"] = "draft-00000000000000ae".into();
    deep_doc["document"]["x"] = serde_json::from_str(&deep(60)).unwrap();
    std::fs::write(
        dir.join("draft-00000000000000ae.json"),
        deep_doc.to_string(),
    )
    .unwrap();
    let ids: Vec<String> = p
        .drafts()
        .list()
        .unwrap()
        .into_iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(ids, [good]);
    let e = call(
        &ask,
        "design_draft_status",
        json!({"draft": "draft-00000000000000ac"}),
    )
    .unwrap_err();
    assert_eq!(e, "that draft cannot be read");
}

#[test]
fn thousands_of_files_neither_hang_nor_hide_the_error() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let doc = example(&ask);
    let dir = p.drafts().dir().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..5000 {
        std::fs::write(dir.join(format!("junk-{i}")), "").unwrap();
    }
    let e = call(&ask, "design_draft", json!({ "document": doc })).unwrap_err();
    assert!(e.contains("too many other files"), "{e}");
    assert!(!e.contains("home-of-somebody"), "{e}");
    let st = call(&ask, "design_draft_status", json!({})).unwrap();
    assert_eq!(st["note"], drafts::CROWDED);
    assert!(p.drafts().crowded());
    let e = call(&ask, "design_picture", json!({"kind": "look", "id": "hud"})).unwrap_err();
    assert!(e.contains("too many other files"), "{e}");
    // Once they are gone it works again, with nothing to reset.
    let stamp = p.drafts().stamp();
    for i in 0..5000 {
        std::fs::remove_file(dir.join(format!("junk-{i}"))).unwrap();
    }
    assert!(!p.drafts().crowded());
    assert_ne!(p.drafts().stamp(), stamp, "the app hears of it");
    call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    let st = call(&ask, "design_draft_status", json!({})).unwrap();
    assert_eq!(st.get("note"), None);
    assert_eq!(st["drafts"].as_array().unwrap().len(), 1);
}

/// The smallest thing that passes for a PNG here.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUg==";

/// The app's side: answers the pictures asked for until one was answered.
fn app_draws(d: Drafts, answer: fn(&str) -> PictureAnswer) -> std::thread::JoinHandle<Value> {
    std::thread::spawn(move || {
        for _ in 0..200 {
            if let Some(r) = d.pictures().unwrap().first() {
                assert!(d.answer_picture(answer(&r.id)).unwrap());
                assert!(d.pictures().unwrap().is_empty(), "answered once");
                return serde_json::to_value(r).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("no picture was asked for")
    })
}

#[test]
fn a_picture_is_drawn_by_the_app_and_comes_back_as_an_image() {
    let p = Player::new(true);
    let before = std::fs::read(p.layouts()).unwrap();
    for (what, ask) in both(&p) {
        let doc = example(&ask);
        let id = call(&ask, "design_draft", json!({ "document": doc })).unwrap()["draft"].clone();
        for (args, shape, page, width) in [
            (json!({"draft": id}), Value::Null, 1, 960),
            (
                json!({"kind": "design", "id": "design-1a2b", "shape": "tall", "page": 2, "width": 400}),
                "tall".into(),
                2,
                400,
            ),
            (json!({"kind": "look", "id": "hud"}), Value::Null, 1, 960),
        ] {
            let app = app_draws(p.drafts(), |id| {
                PictureAnswer::new(id, Some(PNG.into()), None)
            });
            let a = ask(&request(
                "tools/call",
                json!({"name": "design_picture", "arguments": args}),
            ));
            let asked = app.join().unwrap();
            assert_eq!(asked["shape"], shape, "{what}");
            assert_eq!(asked["page"], page);
            assert_eq!(asked["width"], width);
            assert_eq!(asked["document"]["format"], "starorg-codex-layout");
            let c = a["result"]["content"].as_array().unwrap();
            assert_eq!(
                c[0],
                json!({"type": "image", "data": PNG, "mimeType": "image/png"}),
                "{what}: {a}"
            );
            assert_eq!(c[1]["type"], "text");
            assert!(!c[1]["text"].as_str().unwrap().contains(PNG));
            assert_eq!(a["result"]["isError"], false);
        }
        let app = app_draws(p.drafts(), |id| {
            PictureAnswer::new(id, None, Some("The file holds no design.".into()))
        });
        let e = call(&ask, "design_picture", json!({"draft": id})).unwrap_err();
        app.join().unwrap();
        assert!(e.contains("The file holds no design."), "{e}");
    }
    assert_eq!(std::fs::read(p.layouts()).unwrap(), before);
    let left = std::fs::read_dir(p.drafts().dir())
        .unwrap()
        .filter(|e| {
            let n = e.as_ref().unwrap().file_name();
            n.to_string_lossy().starts_with("picture-")
        })
        .count();
    assert_eq!(left, 0, "nothing stays behind");
}

#[test]
fn picture_requests_and_answers_are_checked() {
    let p = Player::new(true);
    let ask = stdio(&p);
    for args in [
        json!({}),
        json!({"kind": "design"}),
        json!({"kind": "design", "id": "../x"}),
        json!({"draft": "../x"}),
        json!({"draft": "draft-00000000000000aa"}),
        json!({"draft": "draft-00000000000000aa", "kind": "look", "id": "hud"}),
        json!({"kind": "look", "id": "hud", "width": 1281}),
        json!({"kind": "look", "id": "hud", "width": 9.5}),
        json!({"kind": "look", "id": "hud", "page": 0}),
        json!({"kind": "look", "id": "hud", "shape": "round"}),
    ] {
        assert!(
            call(&ask, "design_picture", args.clone()).is_err(),
            "{args}"
        );
    }
    let d = p.drafts();
    assert!(!d.dir().exists(), "refused before anything is written");

    let doc = example(&ask);
    let new = || d.ask_picture(doc.clone(), None, 1, 960);
    let id = new().unwrap();
    for bad in [
        "",
        "AAAA",
        "iVBORw0KGgo",
        "iVBORw0KGgoA<svg",
        PNG.trim_end(),
    ] {
        let ok = d.answer_picture(PictureAnswer::new(&id, Some(bad.into()), None));
        assert_eq!(ok.is_ok(), bad == PNG, "{bad}");
    }
    let huge = format!("{PNG}{}", "A".repeat(pictures::MAX_PNG_CHARS));
    assert!(
        d.answer_picture(PictureAnswer::new(&id, Some(huge), None))
            .is_err()
    );
    assert!(
        d.answer_picture(PictureAnswer::new("../x", None, None))
            .is_err()
    );
    assert!(
        !d.answer_picture(PictureAnswer::new("picture-00000000000000aa", None, None))
            .unwrap(),
        "nobody asked"
    );
    // A planted answer that is not a picture is no answer.
    std::fs::write(
        d.dir().join(format!("{id}.answer.json")),
        json!({"format": pictures::ANSWER_FORMAT, "version": 1, "id": id, "png": "<svg>"})
            .to_string(),
    )
    .unwrap();
    let wait = std::time::Duration::from_millis(150);
    assert_eq!(d.await_picture(&id, wait).unwrap(), None);
    assert_eq!(std::fs::read_dir(d.dir()).unwrap().count(), 0);
    // No app: no answer, and nothing is left.
    let id = new().unwrap();
    assert_eq!(d.await_picture(&id, wait).unwrap(), None);
    assert_eq!(std::fs::read_dir(d.dir()).unwrap().count(), 0);
    // Four at once; those of a tool that died are swept.
    let ids: Vec<String> = (0..4).map(|_| new().unwrap()).collect();
    assert!(new().is_err());
    let old = SystemTime::now() - std::time::Duration::from_secs(60);
    for id in &ids {
        let f = std::fs::File::options()
            .write(true)
            .open(d.dir().join(format!("{id}.request.json")))
            .unwrap();
        f.set_modified(old).unwrap();
    }
    assert!(d.pictures().unwrap().is_empty());
    new().unwrap();
    assert_eq!(std::fs::read_dir(d.dir()).unwrap().count(), 1);
}

#[test]
fn the_shapes_are_the_apps() {
    let p = Player::new(true);
    let s = call(&stdio(&p), "design_guide", json!({"topic": "screens"})).unwrap();
    let shapes: Vec<&str> = s["shapes"]
        .as_object()
        .unwrap_or_else(|| panic!("{s}"))
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(shapes, pictures::SHAPES);
}

#[test]
fn the_watchers_stamp_follows_drafts_not_answers() {
    let p = Player::new(true);
    let (ask, d) = (stdio(&p), p.drafts());
    let doc = example(&ask);
    let none = d.stamp();
    assert_eq!(none, d.stamp());
    let id = call(&ask, "design_draft", json!({ "document": doc })).unwrap()["draft"].clone();
    let one = d.stamp();
    assert_ne!(none, one);
    let draft = d.read(id.as_str().unwrap()).unwrap().unwrap();
    d.write_result(DraftResult::new(&draft, DraftState::Shown))
        .unwrap();
    assert_eq!(one, d.stamp(), "the app's own answer is no news");
    d.write_result(DraftResult::new(&draft, DraftState::Discarded))
        .unwrap();
    assert_eq!(none, d.stamp());
}

#[cfg(unix)]
#[test]
fn links_are_never_followed() {
    use std::os::unix::fs::symlink;
    let p = Player::new(true);
    let ask = stdio(&p);
    let doc = example(&ask);
    let good = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    let good = good["draft"].as_str().unwrap().to_string();
    let store = p.drafts();
    let dir = store.dir().to_path_buf();
    // A valid draft outside the folder, reached by a link inside it.
    let outside = p.dirs.data.join("outside.json");
    let mut v: Value =
        serde_json::from_slice(&std::fs::read(dir.join(format!("{good}.json"))).unwrap()).unwrap();
    v["id"] = "draft-00000000000000aa".into();
    std::fs::write(&outside, v.to_string()).unwrap();
    symlink(&outside, dir.join("draft-00000000000000aa.json")).unwrap();
    assert!(store.read("draft-00000000000000aa").is_err());
    assert_eq!(store.list().unwrap().len(), 1);
    store.remove("draft-00000000000000aa").unwrap();
    assert!(outside.exists(), "the link went, not its target");

    // An answer planted as a link to the player's designs: replaced, never written through.
    let before = std::fs::read(p.layouts()).unwrap();
    symlink(p.layouts(), dir.join(format!("{good}.result.json"))).unwrap();
    assert!(call(&ask, "design_draft_status", json!({"draft": good})).is_err());
    let d = store.read(&good).unwrap().unwrap();
    assert!(
        store
            .write_result(DraftResult::new(&d, DraftState::Shown))
            .unwrap()
    );
    assert_eq!(std::fs::read(p.layouts()).unwrap(), before);
    assert_eq!(
        store.result(&good).unwrap().unwrap().state,
        DraftState::Shown
    );

    // The folder itself a link: nothing is read or written there.
    let real = p.dirs.data.join("elsewhere");
    std::fs::rename(&dir, &real).unwrap();
    symlink(&real, &dir).unwrap();
    let count = || std::fs::read_dir(&real).unwrap().count();
    let had = count();
    assert!(store.list().is_err() && store.read(&good).is_err() && store.clean_up().is_err());
    let e = call(&ask, "design_draft", json!({ "document": doc })).unwrap_err();
    assert!(
        e.contains("not a plain folder") && !e.contains("home-of-somebody"),
        "{e}"
    );
    assert_eq!(count(), had);
}
