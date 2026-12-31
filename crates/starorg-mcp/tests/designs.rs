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

const TOOLS: [&str; 8] = [
    "design_guide",
    "designs_list",
    "design_read",
    "design_draft",
    "design_picture",
    "design_draft_status",
    "design_draft_wait",
    "design_comment_answer",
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
            assert_eq!(names.len(), 30, "{what}");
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
        assert_eq!(names()[30..], TOOLS, "{what}");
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
fn only_drafts_and_answers_write_and_they_say_so() {
    let p = Player::new(true);
    let a = stdio(&p)(&request("tools/list", json!({})));
    for t in &a["result"]["tools"].as_array().unwrap()[30..] {
        let an = &t["annotations"];
        let writes =
            ["design_draft", "design_comment_answer"].contains(&t["name"].as_str().unwrap());
        assert_eq!(an["readOnlyHint"], !writes, "{t}");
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
    assert_eq!(kinds.len(), 48);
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
    doc["overlay_designs"]["overlay-2"]["source"] = "CANARY".into();
    doc["overlay_designs"]["overlay-2"]["pages"][0]["parts"][0]["note"] = "CANARY".into();
    doc["overlay_designs"]["overlay-9"] = json!({"kind": "overlay", "name": "CANARY"});
    p.save(&doc);
    for (what, ask) in both(&p) {
        let l = call(&ask, "designs_list", json!({})).unwrap();
        assert_eq!(l["rev"], 12, "{what}");
        assert_eq!(l["yours"]["designs"][0]["id"], "design-1a2b");
        assert_eq!(l["yours"]["designs"][0]["name"], "Night desk");
        assert!(l["yours"]["designs"][0]["shape"].is_string());
        assert_eq!(l["yours"]["panels"].as_array().unwrap().len(), 2);
        assert_eq!(l["yours"]["looks"][0]["name"], "My orange");
        assert_eq!(l["ready_made"]["designs"].as_array().unwrap().len(), 19);
        assert_eq!(
            l["yours"]["overlays"],
            json!([{"id": "overlay-2", "name": "My stream", "canvas": [1920, 1080],
                "pages": fixture()["exports"]["overlay"]["document"]["overlays"][0]["pages"].as_array().unwrap().len()}])
        );
        assert_eq!(l["ready_made"]["overlays"].as_array().unwrap().len(), 13);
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
    // Nothing about the revision, nor about the panel that is gone: the design had it before, and
    // Replace keeps it. The same document as a new design has nothing to keep it from.
    assert_eq!(a["found"], json!([]), "{a}");
    assert_eq!((&a["replaces"], &a["own"]), (&r, &read["own"]));
    let new = draft(json!({})).unwrap();
    assert_eq!(new["found"][0]["what"], "unknown_panel", "{new}");
    assert_eq!(new.get("replaces"), None);
    p.drafts().remove(new["draft"].as_str().unwrap()).unwrap();
    let d = p
        .drafts()
        .read(a["draft"].as_str().unwrap())
        .unwrap()
        .unwrap();
    let rep = d.replaces.unwrap();
    assert_eq!((rep.id.as_str(), rep.rev), ("design-1a2b", 12));
    assert_eq!(d.own["u1"], "panel-7f3a");

    // Of the player's too, but this design does not use it.
    let mut doc = fixture()["layouts"].clone();
    doc["panels"]["panel-spare"] = doc["panels"]["panel-b2"].clone();
    p.save(&doc);
    // The player saved something since: told, and the revision is kept for the app to ask.
    doc["rev"] = 13.into();
    p.save(&doc);
    let b = draft(json!({"draft": a["draft"]})).unwrap();
    assert_eq!(b["found"][0]["what"], "changed_since");
    let d = p
        .drafts()
        .read(a["draft"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(d.replaces.unwrap().rev, 12, "kept from round 1");
    // The refs are places in a list that is new with every round: u0 may be another panel now.
    assert!(d.own.is_empty(), "never kept");
    assert_eq!(b["own"], json!({}), "and said");
    let c = draft(json!({"draft": a["draft"], "own": {"u0": "panel-7f3a"}})).unwrap();
    assert_eq!(c["own"], json!({"u0": "panel-7f3a"}));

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
        json!({"replaces": r, "own": {"u0": "panel-spare"}}),
        json!({"round": 1}),
        json!({"draft": a["draft"], "round": 0}),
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

/// The names of places are drawn on the player's own PC alone: a draft may show one, no rule may ask.
#[test]
fn a_value_of_this_pc_is_drawn_and_in_no_rule() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let mut doc = guide::ready_made(Kind::Panel)["builtin-place"]["document"].clone();
    let draft = |d: &Value| call(&ask, "design_draft", json!({"document": d})).unwrap();
    assert_eq!(draft(&doc)["found"], json!([]));
    doc["panels"][0]["elements"][0]["show"] = json!({"signal": "pc.place", "is": "Mock Station"});
    let found = draft(&doc)["found"].clone();
    let f = &found[0];
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
    assert_eq!(f["what"], "bad_rule");
    assert_eq!(f["path"], "panels.0.elements.0.show.signal");
}

/// The server the player is on: a draft may show the values for it, in no rule, and the identity
/// signals of the same thing are still refused by name.
#[test]
fn the_server_parts_are_accepted_and_the_identity_ones_are_not() {
    let mut doc = guide::ready_made(Kind::Panel)["builtin-place"]["document"].clone();
    let found = |doc: &Value| {
        // One player each: only so many drafts may wait.
        let p = Player::new(true);
        let ask = stdio(&p);
        let a = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
        let f = a["found"].as_array().unwrap().iter();
        f.map(|f| {
            let s = |k: &str| f[k].as_str().unwrap().to_owned();
            (s("path"), s("what"))
        })
        .collect::<Vec<_>>()
    };
    let part = |id: &str| json!([{"kind": "readout", "at": [0, 0, 24, 12], "signal": id}]);
    let at = |path: &str, what: &str| vec![(path.to_owned(), what.to_owned())];
    for id in [
        "pc.shard",
        "pc.region",
        "pc.server",
        "pc.region.code",
        "pc.shard.number",
        "pc.shard.id",
        "pc.channel",
        "pc.server.time",
        "pc.queue.eta",
    ] {
        doc["panels"][0]["elements"] = part(id);
        assert_eq!(found(&doc), [], "{id}");
        doc["panels"][0]["elements"][0]["show"] = json!({"signal": id, "is": "Mock"});
        let want = at("panels.0.elements.0.show.signal", "bad_rule");
        assert_eq!(found(&doc), want, "{id}");
    }
    for id in ["identity.shard", "identity.shard_id"] {
        doc["panels"][0]["elements"] = part(id);
        let want = at("panels.0.elements.0.signal", "identity_signal");
        assert_eq!(found(&doc), want, "{id}");
    }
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

    // An indicator's press: one of its two actions at least, and a hold is never a dangerous one.
    d["panels"][0]["elements"] = json!([
        {"kind": "lamp", "at": [0, 0, 4, 4], "signal": "control.gear", "press": {}},
        {"kind": "lamps", "at": [4, 0, 4, 4], "items": [
            {"signal": "control.gear", "press": {"tap": "v_lights", "hold": "v_self_destruct"}},
            {"signal": "control.gear", "press": {"tap": "v_self_destruct"}},
            {"signal": "control.gear", "press": {"hold": "v_lights"}},
        ]},
    ]);
    let a = call(&ask, "design_draft", json!({ "document": d })).unwrap();
    let press: Vec<(&str, &str, bool)> = a["found"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["path"].as_str().unwrap().contains(".press"))
        .map(|f| {
            (
                f["path"].as_str().unwrap(),
                f["what"].as_str().unwrap(),
                f["detail"].as_str().unwrap().contains("dropped"),
            )
        })
        .collect();
    assert_eq!(
        press,
        [
            ("panels.0.elements.0.press", "missing", true),
            (
                "panels.0.elements.1.items.0.press.hold",
                "dangerous_action",
                true
            ),
            (
                "panels.0.elements.1.items.1.press.tap",
                "dangerous_action",
                false
            ),
        ]
    );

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
            (json!({"draft": id, "tab": 3}), Value::Null, 1, 960),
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
            assert_eq!(asked["tab"], args["tab"], "only when it is not the first");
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
    let new = || d.ask_picture(doc.clone(), None, 1, None, 960);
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

#[test]
fn every_shared_bad_example_is_found() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let good = example(&ask);
    let bad: Value = serde_json::from_str(include_str!("fixtures/bad-examples.json")).unwrap();
    let mut missed = Vec::new();
    for x in bad["examples"].as_array().unwrap() {
        let mut d = good.clone();
        let at = x["at"].as_array().unwrap();
        let mut o = &mut d;
        for k in at {
            o = match k.as_u64() {
                Some(i) => &mut o[i as usize],
                None => &mut o[k.as_str().unwrap()],
            };
        }
        *o = x["value"].clone();
        let a = call(&ask, "design_draft", json!({ "document": d })).unwrap();
        if a["found"].as_array().unwrap().is_empty() {
            missed.push(x["what"].to_string());
        }
        p.drafts().remove(a["draft"].as_str().unwrap()).unwrap();
    }
    assert!(missed.is_empty(), "{missed:#?}");
    // Where `null` says something it is fine.
    let mut d = good;
    d["layouts"][0]["logic"] = json!({"on": true, "rules": [], "default": null});
    let a = call(&ask, "design_draft", json!({ "document": d })).unwrap();
    assert_eq!(a["found"], json!([]));
}

#[test]
fn page_groups_and_tabs_are_checked_like_every_other_name() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let good = example(&ask);
    let page = |id: &str, more: Value| {
        let mut v = json!({"id": id, "name": id, "panels": [], "forms": {}});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let found = |pages: Value| {
        let mut d = good.clone();
        d["layouts"][0]["pages"] = pages;
        d["layouts"][0].as_object_mut().unwrap().remove("logic");
        let a = call(&ask, "design_draft", json!({ "document": d })).unwrap();
        p.drafts().remove(a["draft"].as_str().unwrap()).unwrap();
        whats(&a["found"])
    };
    let tabs = |refs: Value| json!({"panels": [{"id": "p1", "panel": "u0", "tabs": refs}]});
    assert_eq!(
        found(json!([
            page("a", tabs(json!(["builtin-speed"]))),
            page("b", json!({"parent": "a"})),
            page("c", json!({"shared": true}))
        ])),
        []
    );
    let at = |path: &str, what: &str| (format!("layouts.0.pages.{path}"), what.to_owned());
    assert_eq!(
        found(json!([
            page("a", tabs(json!(["nowhere"]))),
            page("b", json!({"parent": "a"})),
            page("c", json!({"parent": "b"})),
            page("d", json!({"parent": "gone"})),
            page("e", json!({"parent": "e"}))
        ])),
        [
            at("0.panels.0.tabs.0", "unknown_panel"),
            at("2.parent", "unknown_page"),
            at("3.parent", "unknown_page"),
            at("4.parent", "unknown_page")
        ]
    );
    assert_eq!(
        found(json!([page(
            "a",
            tabs(json!(["builtin-speed", "u0", "u0", "u0", "u0", "u0"]))
        )])),
        [
            at("0.panels.0.tabs", "too_many"),
            at("0.panels.0.tabs.1", "twice"),
            at("0.panels.0.tabs.2", "twice"),
            at("0.panels.0.tabs.3", "twice"),
            at("0.panels.0.tabs.4", "twice"),
            at("0.panels.0.tabs.5", "twice")
        ]
    );
    // Twice in one place, and always at hand beside a page above: the app drops these.
    assert_eq!(
        found(json!([
            page("a", tabs(json!(["builtin-speed", "builtin-speed"]))),
            page("b", json!({"parent": "a", "shared": true})),
            page("c", json!({"parent": "gone", "shared": true}))
        ])),
        [
            at("0.panels.0.tabs.1", "twice"),
            at("1.shared", "not_read"),
            at("2.parent", "unknown_page")
        ]
    );
}

#[test]
fn a_stream_overlay_is_drafted_changed_and_checked() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let read = call(
        &ask,
        "design_read",
        json!({"kind": "overlay", "id": "overlay-2"}),
    )
    .unwrap();
    assert_eq!(read["own"], json!({"l0": "look-9c", "u0": "panel-7f3a"}));
    assert_eq!(read["not_included"], json!(["panel-gone"]));
    let mut doc = read["document"].clone();
    assert!(!doc.to_string().contains("crime_stat") && doc["overlays"][0].get("sound").is_none());
    let change = json!({"id": "overlay-2", "rev": read["rev"]});
    let a = call(
        &ask,
        "design_draft",
        json!({"document": doc, "replaces": change, "own": read["own"]}),
    )
    .unwrap();
    assert_eq!((&a["kind"], &a["found"]), (&json!("overlay"), &json!([])));
    assert_eq!(a["own"], read["own"]);
    let d = p
        .drafts()
        .read(a["draft"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(d.kind, Kind::Overlay);

    let part = |x: Value| {
        let mut p =
            json!({"id": "a", "panel": "builtin-speed", "x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2});
        for (k, v) in x.as_object().unwrap() {
            p[k] = v.clone();
        }
        p
    };
    let alerts = json!({"id": "b", "alerts": true, "x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2});
    let mut twice = alerts.clone();
    twice["id"] = "c".into();
    for (what, parts) in [
        ("bad_place", json!([part(json!({"x": 0.9}))])),
        ("bad_value", json!([part(json!({})), part(json!({}))])),
        ("bad_value", json!([part(json!({"alerts": true}))])),
        ("bad_value", json!([part(json!({"x": 2}))])),
        ("too_many", json!([alerts, twice])),
        ("unknown_panel", json!([part(json!({"panel": "u7"}))])),
        (
            "bad_rule",
            json!([part(json!({"show": {"signal": "game.in_ship"}}))]),
        ),
        (
            "identity_signal",
            json!([part(
                json!({"show": {"signal": "identity.handle", "is": "x"}})
            )]),
        ),
        ("unknown_field", json!([part(json!({"url": "x"}))])),
    ] {
        doc["overlays"][0]["pages"] = json!([{"id": "p", "name": "P", "parts": parts}]);
        doc["overlays"][0].as_object_mut().unwrap().remove("logic");
        let a = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
        let found: Vec<&str> = a["found"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["what"].as_str().unwrap())
            .collect();
        assert!(found.contains(&what), "{what}: {found:?}");
        p.drafts().remove(a["draft"].as_str().unwrap()).unwrap();
    }
    doc["overlays"][0]["pages"] = json!([{"id": "p", "name": "P", "parts": []}]);
    doc["overlays"][0]["crime_stat"] = true.into();
    doc["overlays"][0]["logic"] = json!({"on": true, "rules": [], "default": "nope"});
    doc["layouts"] = json!([{"kind": "design"}]);
    let a = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    let at = |p: &str| {
        a["found"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == p)
    };
    assert!(
        at("overlays.0.crime_stat") && at("overlays.0.logic.default") && at("layouts"),
        "{a}"
    );
}

fn put_file(p: &Player, name: &str, v: &Value) {
    std::fs::write(p.drafts().dir().join(name), v.to_string()).unwrap();
}

#[test]
fn a_saved_draft_whose_file_stayed_is_gone_all_the_same() {
    let p = Player::new(true);
    let (ask, d) = (stdio(&p), p.drafts());
    let doc = example(&ask);
    for state in [DraftState::Saved, DraftState::Discarded] {
        let a = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
        let id = a["draft"].as_str().unwrap();
        let file = d.dir().join(format!("{id}.json"));
        let bytes = std::fs::read(&file).unwrap();
        let draft = d.read(id).unwrap().unwrap();
        assert!(d.write_result(DraftResult::new(&draft, state)).unwrap());
        // As after a crash between the two steps.
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(d.read(id).unwrap(), None);
        assert!(d.list().unwrap().is_empty());
        assert!(!d.write_result(DraftResult::new(&draft, state)).unwrap());
        let again = call(&ask, "design_draft", json!({"document": doc, "draft": id}));
        assert!(again.unwrap_err().contains("not waiting any more"));
        let st = call(&ask, "design_draft_status", json!({"draft": id})).unwrap();
        assert_eq!(st["state"], state.name());
        d.clean_up().unwrap();
        assert!(!file.exists(), "swept");
        assert!(d.result(id).unwrap().is_some());
    }
}

#[test]
fn finish_saves_the_round_the_player_saw_or_nothing() {
    use starorg_mcp::designs::drafts::Finished;
    use starorg_mcp::store::ToolError;
    let p = Player::new(true);
    let (ask, d) = (stdio(&p), p.drafts());
    let doc = example(&ask);
    let a = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    let id = a["draft"].as_str().unwrap();
    let never = |_: &drafts::Draft| -> Result<((), String), ToolError> { panic!("not saved") };
    assert_eq!(d.finish(id, 2, never), Ok(Finished::Moved));
    // A save that fails leaves the draft waiting.
    let e = d.finish(id, 1, |_| Err::<((), String), _>(ToolError("full".into())));
    assert_eq!(e.unwrap_err().0, "full");
    assert!(d.read(id).unwrap().is_some());
    // While the save runs no round can come in.
    let r = d.finish(id, 1, |x| {
        assert_eq!(x.round, 1);
        let late = call(&ask, "design_draft", json!({"document": doc, "draft": id}));
        assert!(late.unwrap_err().contains("in use"));
        Ok::<_, ToolError>((7, "design-new".to_string()))
    });
    assert_eq!(r, Ok(Finished::Saved(7)));
    assert_eq!(d.read(id).unwrap(), None);
    let st = call(&ask, "design_draft_status", json!({"draft": id})).unwrap();
    assert_eq!(
        (&st["state"], &st["saved_as"]),
        (&"saved".into(), &"design-new".into())
    );
    assert_eq!(d.finish(id, 1, never), Ok(Finished::Moved));
}

#[test]
fn two_assistants_on_one_draft_do_not_write_over_each_other() {
    let p = Player::new(true);
    for (what, ask) in both(&p) {
        let doc = example(&ask);
        let id = call(&ask, "design_draft", json!({ "document": doc })).unwrap()["draft"].clone();
        let next = |round: u64| {
            call(
                &ask,
                "design_draft",
                json!({"document": doc, "draft": id, "round": round}),
            )
        };
        assert_eq!(next(1).unwrap()["round"], 2, "{what}");
        let e = next(1).unwrap_err();
        assert!(
            e.contains("round 2 now: another round was handed in"),
            "{e}"
        );
        assert!(
            e.contains("with_document true") && !e.contains("without"),
            "{e}"
        );
        assert_eq!(next(2).unwrap()["round"], 3);
    }
}

#[test]
fn a_draft_that_ran_out_is_expired_not_shown() {
    let p = Player::new(true);
    let (ask, d) = (stdio(&p), p.drafts());
    let doc = example(&ask);
    for state in [DraftState::Shown, DraftState::Unreadable] {
        let a = call(&ask, "design_draft", json!({ "document": doc })).unwrap();
        let id = a["draft"].as_str().unwrap();
        let draft = d.read(id).unwrap().unwrap();
        d.write_result(DraftResult::new(&draft, state)).unwrap();
        std::fs::remove_file(d.dir().join(format!("{id}.json"))).unwrap();
        let st = call(&ask, "design_draft_status", json!({"draft": id})).unwrap();
        assert_eq!(st["state"], "expired", "{st}");
    }
}

#[test]
fn unreadable_files_take_no_place_from_good_drafts() {
    let p = Player::new(true);
    let (ask, d) = (stdio(&p), p.drafts());
    let doc = example(&ask);
    call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    for i in 0..40 {
        put_file(&p, &format!("draft-{i:016x}.json"), &json!({"broken": i}));
    }
    assert_eq!(d.list().unwrap().len(), 1);
    call(&ask, "design_draft", json!({ "document": doc })).unwrap();
    assert_eq!(d.list().unwrap().len(), 2);
}

#[test]
fn leftovers_of_an_interrupted_write_are_swept() {
    let p = Player::new(true);
    let (ask, d) = (stdio(&p), p.drafts());
    call(&ask, "design_draft", json!({ "document": example(&ask) })).unwrap();
    let old = SystemTime::now() - std::time::Duration::from_secs(300);
    let write = |name: &str, aged: bool| {
        let f = std::fs::File::create(d.dir().join(name)).unwrap();
        if aged {
            f.set_modified(old).unwrap();
        }
    };
    let ours = [
        ".draft-00000000000000aa.json.tmp-1f",
        ".draft-00000000000000aa.result.json.tmp-1f",
        ".picture-00000000000000aa.answer.json.tmp-1f",
    ];
    for n in ours {
        write(n, true);
    }
    write(".draft-00000000000000ab.json.tmp-1f", false);
    write(".notes.json.tmp-1f", true);
    d.clean_up().unwrap();
    for n in ours {
        assert!(!d.dir().join(n).exists(), "{n}");
    }
    assert!(d.dir().join(".draft-00000000000000ab.json.tmp-1f").exists());
    assert!(d.dir().join(".notes.json.tmp-1f").exists());
}

#[test]
fn a_design_that_cannot_come_back_says_so() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let mut doc = fixture()["layouts"].clone();
    // 120 panels of the player's own on five pages.
    let panel = doc["panels"]["panel-b2"].clone();
    let mut pages = Vec::new();
    for page in 0..5 {
        let mut panels = Vec::new();
        for i in 0..24 {
            let id = format!("own-{page}-{i}");
            doc["panels"][&id] = panel.clone();
            panels.push(json!({"id": format!("p{i}"), "panel": id}));
        }
        pages.push(
            json!({"id": format!("page-{page}"), "name": "Many", "panels": panels, "forms": {}}),
        );
    }
    doc["layouts"][0]["pages"] = pages.into();
    // And a panel with an element of a later version.
    doc["panels"]["panel-7f3a"]["elements"][0] =
        json!({"kind": "hologram", "at": [0, 0, 4, 4, {"x": "left out"}], "depth": 3});
    p.save(&doc);
    let read =
        |kind: &str, id: &str| call(&ask, "design_read", json!({"kind": kind, "id": id})).unwrap();
    let a = read("design", "design-1a2b");
    assert_eq!(a["too_large"], true);
    assert!(
        a["note"].as_str().unwrap().contains("at most 96"),
        "{}",
        a["note"]
    );
    let b = read("panel", "panel-7f3a");
    assert_eq!(b["newer_parts"], json!(["hologram"]));
    assert_eq!(
        b["document"]["panels"][0]["elements"][0],
        json!({"kind": "hologram", "at": [0, 0, 4, 4]})
    );
    let e = call(
        &ask,
        "design_draft",
        json!({"document": b["document"], "replaces": {"id": "panel-7f3a", "rev": 12}}),
    )
    .unwrap_err();
    assert!(e.contains("newer version"), "{e}");
    let c = read("panel", "panel-b2");
    assert_eq!((c.get("newer_parts"), c.get("too_large")), (None, None));
    // `own` is for a design.
    let e = call(
        &ask,
        "design_draft",
        json!({"document": c["document"], "replaces": {"id": "panel-b2", "rev": 12}, "own": {"u0": "panel-b2"}}),
    );
    assert!(e.unwrap_err().contains("for a design"));
}

#[test]
fn what_a_hand_edited_file_hides_in_known_fields_stays_here() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let mut doc = fixture()["layouts"].clone();
    let secret = json!({"diary": "SECRET"});
    let panel = &mut doc["panels"]["panel-b2"];
    panel["title"] = secret.clone();
    panel["size"]["default"] = json!([12, 6, secret]);
    panel["elements"][0]["label"] = json!(["SECRET"]);
    panel["elements"][0]["show"] =
        json!({"all": [{"signal": "game.in_ship", "is": true, "note": "SECRET"}], "why": secret});
    panel["elements"][0]["at"] = json!([0, 0, 14, 18, "x", [secret]]);
    panel["elements"][3]["items"] =
        json!([{"when": {"signal": secret, "between": [1, secret]}, "text": "Fine"}, "SECRET"]);
    p.save(&doc);
    let a = call(
        &ask,
        "design_read",
        json!({"kind": "panel", "id": "panel-b2"}),
    )
    .unwrap();
    assert!(!a.to_string().contains("SECRET"), "{a}");
    assert_eq!(
        a["document"]["panels"][0]["elements"][0]["show"],
        json!({"all": [{"signal": "game.in_ship", "is": true}]})
    );
}

// ---- Overlays over the game -----------------------------------------------------------------

/// An overlay over the game on a monitor of `w` by `h`: teammates without the player's own row,
/// vitals, a part a size larger.
fn game_overlay(w: u64, h: u64, parts: Value) -> Value {
    json!({"format": "starorg-codex-layout", "version": 1, "kind": "overlay", "name": "Over the game",
        "panels": [{"format": "starorg-codex-panel", "version": 1, "name": "Teammates", "size": {"default": [8, 9]},
            "elements": [{"kind": "party", "at": [0, 0, 24, 24], "size": "compact", "hide_me": true}]}],
        "looks": [],
        "overlays": [{"kind": "overlay", "id": "d0", "name": "Over the game", "w": w, "h": h, "look": "hud",
            "pages": [{"id": "page-1", "name": "Page 1", "parts": parts}]}]})
}

fn good_parts() -> Value {
    json!([
        {"id": "team", "panel": "u0", "x": 0.02, "y": 0.3, "w": 0.15, "h": 0.3},
        {"id": "strip", "panel": "builtin-party-strip", "x": 0.3, "y": 0.04, "w": 0.3, "h": 0.08},
        {"id": "vitals", "panel": "builtin-vitals", "x": 0.02, "y": 0.72, "w": 0.15, "h": 0.22, "scale": 1.5},
        {"id": "fleet", "panel": "builtin-fleet", "x": 0.8, "y": 0.3, "w": 0.17, "h": 0.25, "scale": 0.8}
    ])
}

fn whats(v: &Value) -> Vec<(String, String)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap().into(),
                f["what"].as_str().unwrap().into(),
            )
        })
        .collect()
}

#[test]
fn the_guide_tells_both_uses_of_an_overlay_and_the_tools_say_so() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let o = call(&ask, "design_guide", json!({"topic": "overlays"})).unwrap();
    let what = o["what"].as_str().unwrap();
    assert!(
        what.contains("on a stream") && what.contains("over the game"),
        "{what}"
    );
    assert!(o["canvas"].as_str().unwrap().contains("7680"));
    let game = o["game_advice"].to_string();
    for needle in [
        "middle",
        "scale",
        "3 %",
        "Six parts",
        "builtin-party",
        "hide_me",
        "builtin-my-squad",
        "my_squad_only",
        "CrimeStat",
        "design_picture",
    ] {
        assert!(game.contains(needle), "{needle}: {game}");
    }
    // The worked example is a whole file the check takes without a word.
    let ex = o["game_example"].clone();
    assert_eq!(ex["overlays"][0]["w"], 3840);
    let d = call(&ask, "design_draft", json!({"document": ex})).unwrap();
    assert_eq!(d["found"], json!([]), "{d}");
    assert_eq!(d["advice"]["found"], json!([]), "{d}");
    // tools/list names the game.
    let tl = ask(&request("tools/list", json!({})));
    let text = tl["result"]["tools"].to_string();
    assert!(text.contains("over the game"), "{text}");
    let init = ask(&request(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}),
    ));
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("over the game")
    );
}

#[test]
fn the_players_monitor_is_told_when_the_app_wrote_it_and_asked_for_otherwise() {
    let p = Player::new(true);
    let ask = stdio(&p);
    for (tool, args) in [
        ("design_guide", json!({})),
        ("design_guide", json!({"topic": "overlays"})),
        ("designs_list", json!({"kind": "overlay"})),
    ] {
        let m = call(&ask, tool, args.clone()).unwrap()["monitor"].clone();
        assert!(
            m.as_str().unwrap().contains("ask the player"),
            "{tool} {args}: {m}"
        );
    }
    assert!(
        call(&ask, "designs_list", json!({"kind": "panel"}))
            .unwrap()
            .get("monitor")
            .is_none()
    );
    p.drafts()
        .put_monitor(starorg_mcp::designs::drafts::MonitorSize {
            w: 5120,
            h: 2160,
            chosen: true,
        })
        .unwrap();
    for (tool, args) in [
        ("design_guide", json!({})),
        ("design_guide", json!({"topic": "overlays"})),
        ("designs_list", json!({})),
    ] {
        let m = call(&ask, tool, args.clone()).unwrap()["monitor"].clone();
        let m = m.as_str().unwrap();
        assert!(
            m.starts_with("the player's monitor: 5120 x 2160 (the one chosen"),
            "{tool}: {m}"
        );
        assert!(m.contains("w 5120, h 2160"));
    }
    // A damaged or foreign file is no monitor.
    std::fs::write(
        p.drafts().dir().join("monitor.json"),
        r#"{"w":0,"h":2160,"chosen":false}"#,
    )
    .unwrap();
    let m = call(&ask, "designs_list", json!({})).unwrap()["monitor"].clone();
    assert!(m.as_str().unwrap().contains("ask the player"), "{m}");
    assert!(
        p.drafts()
            .put_monitor(starorg_mcp::designs::drafts::MonitorSize {
                w: 20000,
                h: 1,
                chosen: false
            })
            .is_err()
    );
}

#[test]
fn team_parts_scale_hide_me_and_a_large_canvas_are_taken_with_exact_errors_otherwise() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(7680, 3240, good_parts())}),
    )
    .unwrap();
    assert_eq!(d["found"], json!([]), "{d}");
    // One over each limit, and hide_me put on the part instead of the party element.
    let mut parts = good_parts();
    parts[0]["hide_me"] = true.into();
    parts[2]["scale"] = 3.5.into();
    parts[3]["scale"] = 0.3.into();
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(7681, 2160, parts)}),
    )
    .unwrap();
    let f = d["found"].as_array().unwrap();
    let by = |path: &str| {
        f.iter()
            .find(|x| x["path"] == path)
            .unwrap_or_else(|| panic!("{path}: {d}"))
    };
    assert_eq!(by("overlays.0.w")["what"], "bad_value");
    assert_eq!(
        by("overlays.0.pages.0.parts.0.hide_me")["what"],
        "unknown_field"
    );
    assert!(
        by("overlays.0.pages.0.parts.0.hide_me")["detail"]
            .as_str()
            .unwrap()
            .contains("party element")
    );
    assert_eq!(
        by("overlays.0.pages.0.parts.2.scale")["detail"],
        "3.5: a number from 0.4 to 3"
    );
    assert_eq!(
        by("overlays.0.pages.0.parts.3.scale")["detail"],
        "0.3: a number from 0.4 to 3"
    );
    // Not every unknown field gets the hint.
    let mut parts = good_parts();
    parts[0]["hide_you"] = true.into();
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(3840, 2160, parts)}),
    )
    .unwrap();
    assert_eq!(d["found"][0]["detail"], "not read", "{d}");
}

#[test]
fn advice_for_the_game_is_given_with_the_draft_and_is_not_an_error() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let parts = json!([
        {"id": "centre", "panel": "builtin-vitals", "x": 0.4, "y": 0.4, "w": 0.2, "h": 0.2},
        {"id": "edge", "panel": "builtin-hull", "x": 0.005, "y": 0.5, "w": 0.1, "h": 0.1},
        {"id": "small", "panel": "builtin-speed", "x": 0.8, "y": 0.1, "w": 0.1, "h": 0.1, "scale": 0.5},
        {"id": "a", "panel": "builtin-fuel", "x": 0.05, "y": 0.05, "w": 0.1, "h": 0.1},
        {"id": "b", "panel": "builtin-g", "x": 0.05, "y": 0.2, "w": 0.1, "h": 0.1},
        {"id": "c", "panel": "builtin-boost", "x": 0.8, "y": 0.3, "w": 0.1, "h": 0.1},
        {"id": "d", "panel": "builtin-heading", "x": 0.8, "y": 0.5, "w": 0.1, "h": 0.1}
    ]);
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(3840, 2160, parts)}),
    )
    .unwrap();
    assert_eq!(d["found"], json!([]), "advice is not found: {d}");
    assert!(d["advice"]["about"].as_str().unwrap().starts_with("Advice"));
    assert_eq!(
        whats(&d["advice"]["found"]),
        [
            ("overlays.0.pages.0.parts".into(), "many_parts".into()),
            ("overlays.0.pages.0.parts.0".into(), "over_centre".into()),
            ("overlays.0.pages.0.parts.1".into(), "near_edge".into()),
            ("overlays.0.pages.0.parts.2".into(), "small_text".into()),
        ]
    );
    let f = d["advice"]["found"].as_array().unwrap();
    assert!(
        f[0]["detail"]
            .as_str()
            .unwrap()
            .starts_with("7 parts on one page")
    );
    assert!(
        f[2]["detail"].as_str().unwrap().contains("within 65 px"),
        "{}",
        f[2]
    );
    assert!(f[3]["detail"].as_str().unwrap().contains("50%"), "{}", f[3]);
    // The draft was taken; a design gets no advice block.
    assert_eq!(p.drafts().list().unwrap().len(), 1);
    let d = call(&ask, "design_draft", json!({"document": example(&ask)})).unwrap();
    assert!(d.get("advice").is_none());
    // Over the edge, and a canvas not of the player's monitor's shape.
    p.drafts()
        .put_monitor(starorg_mcp::designs::drafts::MonitorSize {
            w: 5120,
            h: 2160,
            chosen: false,
        })
        .unwrap();
    let parts =
        json!([{"id": "out", "panel": "builtin-hull", "x": 0.95, "y": 0.5, "w": 0.1, "h": 0.1}]);
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(1920, 1080, parts)}),
    )
    .unwrap();
    assert_eq!(
        whats(&d["found"]),
        [("overlays.0.pages.0.parts.0".into(), "bad_place".into())]
    );
    assert_eq!(
        whats(&d["advice"]["found"]),
        [("overlays.0".into(), "not_the_monitor".into())]
    );
    assert!(
        d["advice"]["found"][0]["detail"]
            .as_str()
            .unwrap()
            .contains("(5120 x 2160)")
    );
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(5120, 2160, good_parts())}),
    )
    .unwrap();
    assert_eq!(d["advice"]["found"], json!([]), "{d}");
}

#[test]
fn a_wide_overlay_is_pictured_whole_and_smaller_and_the_answer_says_by_how_much() {
    let p = Player::new(true);
    let ask = stdio(&p);
    for (w, h, width, drawn, png) in [
        (5120, 2160, None, 0.1875, "AAAA"),
        (5120, 2160, Some(1280), 0.25, "AAAB"),
        (3840, 1080, Some(1280), 0.3333, "AAAC"),
        (1280, 720, Some(1280), 1.0, "AAAD"),
    ] {
        let id = call(
            &ask,
            "design_draft",
            json!({"document": game_overlay(w, h, good_parts())}),
        )
        .unwrap()["draft"]
            .clone();
        let app = app_draws(p.drafts(), |id| {
            PictureAnswer::new(id, Some("iVBORw0KGgo=".into()), None)
        });
        let mut args = json!({"draft": id});
        if let Some(width) = width {
            args["width"] = width.into();
        }
        let a = ask(&request(
            "tools/call",
            json!({"name": "design_picture", "arguments": args}),
        ));
        let asked = app.join().unwrap();
        assert_eq!(asked["document"]["overlays"][0]["w"], w);
        let text: Value =
            serde_json::from_str(a["result"]["content"][1]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text["canvas"], json!([w, h]), "{png}");
        assert!(
            (text["drawn_at"].as_f64().unwrap() - drawn).abs() < 0.001,
            "{png}: {text}"
        );
        let note = text["note"].as_str().unwrap();
        assert!(note.contains("made-up teammates"));
        assert_eq!(note.contains("Drawn whole at"), drawn < 1.0, "{note}");
    }
}

#[test]
fn the_player_is_told_what_to_do_next_and_the_assistant_that_it_cannot() {
    let p = Player::new(true);
    let ask = stdio(&p);
    let d = call(
        &ask,
        "design_draft",
        json!({"document": game_overlay(3840, 2160, good_parts())}),
    )
    .unwrap();
    let note = d["note"].as_str().unwrap();
    for needle in [
        "Overlays & screens > Cockpits",
        "Save as new",
        "Overlays & screens > Designer > Overlays",
        "Show in game",
        "Arrange on screen",
        "You cannot save, show, arrange or turn on anything",
    ] {
        assert!(note.contains(needle), "{needle}: {note}");
    }
    let s = call(&ask, "design_draft_status", json!({"draft": d["draft"]})).unwrap();
    assert_eq!(s["state"], "waiting");
    assert!(s["next"].as_str().unwrap().contains("Show in game"), "{s}");
    // A design is told the way to save it, not the game.
    let d = call(&ask, "design_draft", json!({"document": example(&ask)})).unwrap();
    assert!(
        d["note"]
            .as_str()
            .unwrap()
            .contains("Overlays & screens > Cockpits")
    );
    assert!(!d["note"].as_str().unwrap().contains("Show in game"));
}
