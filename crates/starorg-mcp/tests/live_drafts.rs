//! Comments that steer an assistant, the rounds behind a draft and the wait for the player
//! (docs/plans/specs/mcp-cockpit-designs.md, "Live drafts, comments and a draft on a display"):
//! the files as hostile input, what the tools may do with them, and that a wait holds nobody up.

use serde_json::{Map, Value, json};
use starorg_core::appdirs::AppDirs;
use starorg_core::config::update_mcp_design_drafts;
use starorg_mcp::designs::comments::{
    Answered, Comment, CommentState, CommentsState, MAX_COMMENTS, NewAnswer, NewComment, On,
    OnPage, OnPanel, OnPart, What,
};
use starorg_mcp::designs::drafts::{
    Draft, DraftResult, DraftState, Drafts, Finished, Kind, NewDraft,
};
use starorg_mcp::designs::rounds::KEPT;
use starorg_mcp::designs::wait::{Patience, Waiting};
use starorg_mcp::http::{HttpServer, new_token};
use starorg_mcp::protocol::Server;
use starorg_mcp::store::{StoreConfig, ToolError};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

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

struct Player {
    _t: tempfile::TempDir,
    dirs: AppDirs,
}

impl Player {
    fn new() -> Self {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(&t.path().join("home-of-somebody"));
        update_mcp_design_drafts(&dirs, true).unwrap();
        Self { _t: t, dirs }
    }

    fn drafts(&self) -> Drafts {
        Drafts::new(&self.dirs)
    }

    fn server(&self) -> Server {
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

    /// A new draft, or the next round of `of`.
    fn put(&self, of: Option<&str>, name: &str) -> Draft {
        self.put_kind(Kind::Design, of, name)
    }

    fn put_kind(&self, kind: Kind, of: Option<&str>, name: &str) -> Draft {
        self.drafts()
            .put(NewDraft {
                id: of.map(Into::into),
                round: None,
                kind,
                name: name.into(),
                replaces: None,
                own: Default::default(),
                found: vec![],
                document: json!({"format": "starorg-codex-layout", "name": name}),
            })
            .unwrap()
    }

    fn say(&self, d: &Draft, text: &str) -> Comment {
        self.drafts()
            .put_comment(&d.id, new_comment(text))
            .unwrap()
            .unwrap()
    }

    fn state(&self, d: &Draft) -> Vec<CommentState> {
        let c = self.drafts().comments(&d.id).unwrap();
        c.list.iter().map(|c| c.state).collect()
    }

    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.drafts().dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn file(&self, name: String) -> std::path::PathBuf {
        self.drafts().dir().join(name)
    }

    fn age(&self, name: String, secs: u64) {
        let f = std::fs::File::options()
            .write(true)
            .open(self.file(name))
            .unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(secs))
            .unwrap();
    }
}

fn new_comment(text: &str) -> NewComment {
    NewComment {
        comment: None,
        round: 1,
        on: On::all(),
        text: text.into(),
    }
}

fn answer(c: &Comment, text: &str, round: Option<u32>) -> Vec<NewAnswer> {
    vec![NewAnswer {
        comment: c.id.clone(),
        text: text.into(),
        round,
    }]
}

fn on_part() -> On {
    On {
        what: What::Part,
        shape: Some("strip".into()),
        page: Some(OnPage {
            at: 0,
            name: "Flight".into(),
        }),
        panel: Some(OnPanel {
            reference: "u0".into(),
            name: "Speed".into(),
            place: [0, 0, 400, 1000],
        }),
        part: Some(OnPart {
            kind: "gauge".into(),
            name: "Gauge: Speed".into(),
            at: [0, 0, 12, 10],
            reads: Some("ship.speed".into()),
        }),
        area: None,
    }
}

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

const NOW: &(dyn Fn() -> bool + Sync) = &|| false;

/// `design_draft_wait` as a transport runs it.
fn wait(s: &Server, a: Value) -> Result<Value, String> {
    let w = Waiting {
        patience: Patience::Wait,
        cancelled: NOW,
    };
    s.tools
        .call_with("design_draft_wait", &args(a), &w)
        .map_err(|e| e.0)
}

fn tool(s: &Server, name: &str, a: Value) -> Result<Value, String> {
    s.tools.call(name, &args(a)).map_err(|e| e.0)
}

// ---- Comments ------------------------------------------------------------------------------

#[test]
fn a_comment_keeps_its_place_and_its_words_within_the_grammar() {
    let p = Player::new();
    let (d, store) = (p.put(None, "Night"), p.drafts());
    let mut n = new_comment("  Bigger,\r\nplease\u{202e}\u{7}\tnow ");
    n.on = on_part();
    let c = store.put_comment(&d.id, n).unwrap().unwrap();
    assert_eq!(c.text, "Bigger,\nplease now");
    assert_eq!((c.state, c.round), (CommentState::Open, 1));
    assert_eq!(store.comments(&d.id).unwrap().list, [c]);
    // The last page a design can have.
    let mut n = new_comment("Here too");
    n.on = on_part();
    n.on.page.as_mut().unwrap().at = 9;
    let c = store.put_comment(&d.id, n).unwrap().unwrap();
    assert_eq!(c.on.page.unwrap().at, 9);

    let mut long = "a\n".repeat(30);
    long.push('b');
    let c = p.say(&d, &long);
    assert_eq!(c.text.matches('\n').count(), 20);
    let full = "ä".repeat(1000);
    assert_eq!(p.say(&d, &full).text, full);
    let had = store.comments(&d.id).unwrap().list.len();
    for (what, n) in [
        ("empty", new_comment(" \n ")),
        ("too long", new_comment(&"x".repeat(1001))),
        (
            "a round to come",
            NewComment {
                round: 2,
                ..new_comment("x")
            },
        ),
        (
            "round 0",
            NewComment {
                round: 0,
                ..new_comment("x")
            },
        ),
        (
            "no such comment",
            NewComment {
                comment: Some("c-00000000".into()),
                ..new_comment("x")
            },
        ),
        (
            "a path as comment",
            NewComment {
                comment: Some("../x".into()),
                ..new_comment("x")
            },
        ),
    ] {
        assert!(store.put_comment(&d.id, n).is_err(), "{what}");
    }
    type Spoil = (&'static str, fn(&mut On));
    let wrong: [Spoil; 12] = [
        ("a part without its panel", |o| o.panel = None),
        ("a shape there is not", |o| o.shape = Some("round".into())),
        ("a ref that is a path", |o| {
            o.panel.as_mut().unwrap().reference = "../u0".into()
        }),
        ("a panel over the edge", |o| {
            o.panel.as_mut().unwrap().place = [900, 0, 200, 10]
        }),
        ("numbers that would overflow", |o| {
            o.panel.as_mut().unwrap().place = [65535, 0, 65535, 10]
        }),
        ("page 25", |o| o.page.as_mut().unwrap().at = 24),
        ("a part over the grid", |o| {
            o.part.as_mut().unwrap().at = [20, 0, 5, 5]
        }),
        ("a part of no size", |o| {
            o.part.as_mut().unwrap().at = [20, 0, 0, 5]
        }),
        ("a kind with a space", |o| {
            o.part.as_mut().unwrap().kind = "a b".into()
        }),
        ("a signal with a slash", |o| {
            o.part.as_mut().unwrap().reads = Some("a/b".into())
        }),
        ("an area beside a part", |o| o.area = Some([0, 0, 10, 10])),
        ("all of it and a part", |o| o.what = What::All),
    ];
    for (what, spoil) in wrong {
        let mut on = on_part();
        spoil(&mut on);
        let n = NewComment {
            on,
            ..new_comment("x")
        };
        assert!(store.put_comment(&d.id, n).is_err(), "{what}");
    }
    for (a, good) in [
        ([0, 0, 10, 10], true),
        ([0, 0, 9, 10], false),
        ([0, 995, 10, 10], false),
    ] {
        let on = On {
            what: What::Area,
            page: on_part().page,
            area: Some(a),
            ..On::all()
        };
        let r = store.put_comment(
            &d.id,
            NewComment {
                on,
                ..new_comment("x")
            },
        );
        assert_eq!(r.is_ok(), good, "{a:?}");
    }
    assert_eq!(store.comments(&d.id).unwrap().list.len(), had + 1);
    // Every kind of draft has its own places.
    let of = |what: What, page: bool, shape: bool| On {
        what,
        shape: shape.then(|| "strip".into()),
        page: on_part().page.filter(|_| page),
        panel: on_part().panel.filter(|_| what == What::Panel),
        part: None,
        area: (what == What::Area).then_some([0, 0, 100, 100]),
    };
    for (kind, on, good) in [
        (Kind::Look, On::all(), true),
        (Kind::Look, of(What::Area, false, false), false),
        (Kind::Panel, of(What::Area, false, false), true),
        (Kind::Panel, of(What::Area, true, false), false),
        (Kind::Panel, of(What::All, false, true), false),
        (Kind::Design, of(What::Panel, true, true), true),
        (Kind::Design, of(What::Panel, false, true), false),
        (Kind::Overlay, of(What::Panel, true, false), true),
        (Kind::Overlay, of(What::Page, true, true), false),
    ] {
        let d = p.put_kind(kind, None, "Kinds");
        let n = NewComment {
            on: on.clone(),
            ..new_comment("x")
        };
        assert_eq!(store.put_comment(&d.id, n).is_ok(), good, "{kind:?} {on:?}");
        store.remove(&d.id).unwrap();
    }
    // A draft that is gone, and ids that are no draft's.
    assert_eq!(
        store.put_comment("draft-00000000000000aa", new_comment("x")),
        Ok(None)
    );
    for bad in ["../../x", "draft-1", "", "draft-00000000000000AA"] {
        assert!(store.put_comment(bad, new_comment("x")).is_err());
        assert!(store.comments(bad).is_err() && store.reopen_comment(bad, "c-1").is_err());
        assert!(
            store.delete_comments(bad, &[]).is_err() && store.answer_comments(bad, vec![]).is_err()
        );
        assert!(store.read_round(bad, 1).is_err() && store.go_back(bad, 2, 1).is_err());
    }
}

#[test]
fn the_forty_first_comment_is_refused_and_drops_no_other() {
    let p = Player::new();
    let (d, store) = (p.put(None, "Night"), p.drafts());
    // The longest there can be, of the widest characters: the file holds them all.
    let wide = "\u{1f680}".repeat(1000);
    let first = p.say(&d, &wide);
    for _ in 1..MAX_COMMENTS {
        p.say(&d, &wide);
    }
    store.take_comments(&d.id, &|| false).unwrap();
    for c in store.comments(&d.id).unwrap().list {
        let a = store.answer_comments(&d.id, answer(&c, &"\u{1f680}".repeat(600), Some(1)));
        assert_eq!(a.unwrap(), [(c.id, Answered::Answered)]);
    }
    let e = store.put_comment(&d.id, new_comment("x")).unwrap_err();
    assert!(e.0.contains("delete some first"), "{}", e.0);
    assert_eq!(store.comments(&d.id).unwrap().list.len(), MAX_COMMENTS);
    assert!(
        store
            .delete_comments(&d.id, std::slice::from_ref(&first.id))
            .unwrap()
    );
    assert!(!store.delete_comments(&d.id, &[first.id]).unwrap());
    p.say(&d, "x");
    let all: Vec<String> = store
        .comments(&d.id)
        .unwrap()
        .list
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert!(store.delete_comments(&d.id, &all).unwrap());
    assert!(!p.file(format!("{}.comments.json", d.id)).exists());
}

#[test]
fn damaged_newer_and_planted_comment_files_do_no_harm() {
    let p = Player::new();
    let (d, store) = (p.put(None, "Night"), p.drafts());
    p.say(&d, "first");
    let c = p.say(&d, "second");
    let path = p.file(format!("{}.comments.json", d.id));
    let good: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let read = |v: &Value| {
        std::fs::write(&path, v.to_string()).unwrap();
        store.comments(&d.id).unwrap()
    };
    // One bad comment is left out and the others stay.
    for spoil in [
        json!({"id": "../x"}),
        json!({"text": ""}),
        json!({"text": "x".repeat(1001)}),
        json!({"state": "done"}),
        json!({"state": "answered"}),
        json!({"round": 0}),
        json!({"on": {"what": "part"}}),
        json!({"id": c.id}),
        json!({"answer": {"text": "y".repeat(601), "at": 1}}),
    ] {
        let mut v = good.clone();
        for (k, x) in spoil.as_object().unwrap() {
            v["comments"][0][k] = x.clone();
        }
        let r = read(&v);
        assert_eq!((r.state, r.list.len()), (CommentsState::Ok, 1), "{spoil}");
    }
    // Hidden characters planted in a file come out cleaned.
    let mut v = good.clone();
    v["comments"][0]["answer"] = json!({"text": "do\u{202e}ne\nnow", "at": 1});
    v["comments"][0]["on"] = json!({"what": "page", "page": {"at": 0, "name": "a\u{0}b\n"}});
    let r = read(&v).list.remove(0);
    assert_eq!(r.answer.unwrap().text, "done now");
    assert_eq!(r.on.page.unwrap().name, "ab");
    // More than there may be: the first forty.
    let mut v = good.clone();
    v["comments"] = (0..60)
        .map(|i| {
            let mut c = good["comments"][0].clone();
            c["id"] = format!("c-{i:08x}").into();
            c
        })
        .collect();
    assert_eq!(read(&v).list.len(), MAX_COMMENTS);

    // A newer version's is told and never written over.
    let mut v = good.clone();
    v["version"] = 2.into();
    assert_eq!(read(&v).state, CommentsState::Newer);
    assert!(store.put_comment(&d.id, new_comment("x")).is_err());
    assert!(
        store
            .delete_comments(&d.id, std::slice::from_ref(&c.id))
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), v.to_string());
    let s = p.server();
    let st = tool(&s, "design_draft_status", json!({"draft": d.id})).unwrap();
    assert_eq!(st["comments"], json!([]), "{st}");

    // A damaged one reads as none, and the next comment replaces it.
    for v in [
        json!([]),
        json!({"format": "x"}),
        json!({"format": good["format"], "version": 1, "id": "draft-00000000000000aa", "comments": []}),
    ] {
        assert_eq!(read(&v).state, CommentsState::Damaged, "{v}");
    }
    std::fs::write(&path, vec![b' '; 400 * 1024]).unwrap();
    assert_eq!(store.comments(&d.id).unwrap().state, CommentsState::Damaged);
    p.say(&d, "again");
    assert_eq!(store.comments(&d.id).unwrap().list.len(), 1);
}

#[cfg(unix)]
#[test]
fn links_in_place_of_side_files_are_not_followed() {
    use std::os::unix::fs::symlink;
    let p = Player::new();
    let store = p.drafts();
    let d = p.put(None, "One");
    p.say(&d, "x");
    let outside = p.dirs.data.join("outside.json");
    let name = |n: &str| p.file(format!("{}.{n}.json", d.id));
    std::fs::rename(name("comments"), &outside).unwrap();
    symlink(&outside, name("comments")).unwrap();
    symlink(&outside, name("round-1")).unwrap();
    symlink(&outside, name("waiting")).unwrap();
    let before = std::fs::read(&outside).unwrap();
    let c = store.comments(&d.id).unwrap();
    assert_eq!((c.state, c.list.len()), (CommentsState::Damaged, 0));
    assert!(!store.waited_for(&d.id));
    // Keeping the round and the next comment take the links' places, not their targets'.
    let two = p.put(Some(&d.id), "Two");
    p.say(&two, "y");
    assert_eq!(store.rounds(&two)[0].name, "One");
    store.remove(&d.id).unwrap();
    assert_eq!(std::fs::read(&outside).unwrap(), before);
}

#[test]
fn two_programs_at_once_lose_nothing() {
    let p = Player::new();
    let d = p.put(None, "Night");
    // Forty writers of one folder queue for the lock; "in use" means ask again.
    fn again<T>(f: impl Fn() -> Result<T, ToolError>) -> T {
        for _ in 0..50 {
            match f() {
                Ok(v) => return v,
                Err(e) => assert!(e.0.contains("in use"), "{}", e.0),
            }
        }
        panic!("never got the lock");
    }
    std::thread::scope(|s| {
        s.spawn(|| {
            let store = p.drafts();
            for i in 0..MAX_COMMENTS {
                again(|| store.put_comment(&d.id, new_comment(&format!("wish {i}"))));
            }
        });
        s.spawn(|| {
            let store = p.drafts();
            let until = Instant::now() + Duration::from_secs(60);
            let mut done = 0;
            while done < MAX_COMMENTS && Instant::now() < until {
                let seen = again(|| store.take_comments(&d.id, &|| false)).unwrap();
                for c in seen {
                    let r = again(|| store.answer_comments(&d.id, answer(&c, "done", None)));
                    assert_eq!(r[0].1, Answered::Answered);
                    done += 1;
                }
            }
        });
    });
    let list = p.drafts().comments(&d.id).unwrap().list;
    assert_eq!(list.len(), MAX_COMMENTS);
    for (i, c) in list.iter().enumerate() {
        assert_eq!(
            (c.text.clone(), c.state),
            (format!("wish {i}"), CommentState::Answered)
        );
    }
}

#[test]
fn an_answer_never_lands_on_changed_words() {
    let p = Player::new();
    let (d, store, s) = (p.put(None, "Night"), p.drafts(), p.server());
    let c = p.say(&d, "Bigger");
    let reply = |text: &str, round: Value| {
        let mut a = json!({"comment": c.id, "text": text});
        if !round.is_null() {
            a["round"] = round;
        }
        tool(
            &s,
            "design_comment_answer",
            json!({"draft": d.id, "answers": [a]}),
        )
    };
    let result = |v: Result<Value, String>| v.unwrap()["answers"][0]["result"].clone();
    // Not read yet: no answer.
    assert_eq!(result(reply("Done", Value::Null)), "changed_since");
    let st = tool(&s, "design_draft_status", json!({"draft": d.id})).unwrap();
    assert_eq!(
        (&st["comments"][0]["text"], &st["comments"][0]["state"]),
        (&json!("Bigger"), &json!("seen"))
    );
    // The player changes the words while the assistant works.
    let edit = NewComment {
        comment: Some(c.id.clone()),
        ..new_comment("Smaller")
    };
    assert_eq!(
        store.put_comment(&d.id, edit).unwrap().unwrap().state,
        CommentState::Open
    );
    assert_eq!(result(reply("Made it bigger", 1.into())), "changed_since");
    assert_eq!(store.comments(&d.id).unwrap().list[0].answer, None);
    tool(&s, "design_draft_status", json!({"draft": d.id})).unwrap();
    assert_eq!(result(reply("Made it\nsmaller", 1.into())), "answered");
    let now = || store.comments(&d.id).unwrap().list.remove(0);
    let a = now().answer.unwrap();
    assert_eq!((a.text.as_str(), a.round), ("Made it smaller", Some(1)));
    // The same answer again changes nothing; reopening keeps it, new words drop it.
    let before = now();
    assert_eq!(result(reply("Made it smaller", 1.into())), "answered");
    assert_eq!(now(), before);
    assert!(store.reopen_comment(&d.id, &c.id).unwrap());
    assert_eq!(
        (now().state, now().answer.is_some()),
        (CommentState::Open, true)
    );
    let st = tool(&s, "design_draft_status", json!({"draft": d.id})).unwrap();
    assert_eq!(st["comments"][0]["your_answer"]["text"], "Made it smaller");
    // Refused whole, nothing written: rounds that are not there, too long, twice, not an id.
    for (what, answers) in [
        (
            "round 2",
            json!([{"comment": c.id, "text": "x", "round": 2}]),
        ),
        (
            "round 0",
            json!([{"comment": c.id, "text": "x", "round": 0}]),
        ),
        (
            "too long",
            json!([{"comment": c.id, "text": "x".repeat(601)}]),
        ),
        ("no words", json!([{"comment": c.id, "text": " "}])),
        (
            "twice",
            json!([{"comment": c.id, "text": "x"}, {"comment": c.id, "text": "y"}]),
        ),
        ("not an id", json!([{"comment": "c-1/../x", "text": "x"}])),
        (
            "a state",
            json!([{"comment": c.id, "text": "x", "state": "open"}]),
        ),
        ("none", json!([])),
        ("21", json!(vec![json!({"comment": c.id, "text": "x"}); 21])),
    ] {
        let r = tool(
            &s,
            "design_comment_answer",
            json!({"draft": d.id, "answers": answers}),
        );
        assert!(r.is_err(), "{what}: {r:?}");
        assert_eq!(now().state, CommentState::Seen, "{what}");
    }
    store
        .delete_comments(&d.id, std::slice::from_ref(&c.id))
        .unwrap();
    assert_eq!(result(reply("x", Value::Null)), "gone");
    // Saved: the last comment can be read, and takes no answer.
    p.say(&d, "Thanks");
    store
        .finish(&d.id, 1, |_| Ok::<_, ToolError>(((), "look-1".into())))
        .unwrap();
    let st = tool(&s, "design_draft_status", json!({"draft": d.id})).unwrap();
    assert_eq!(
        (&st["state"], &st["comments"][0]["text"]),
        (&json!("saved"), &json!("Thanks"))
    );
    assert!(
        reply("x", Value::Null)
            .unwrap_err()
            .contains("not waiting any more")
    );
}

#[test]
fn comments_come_with_the_tools_answers_and_are_seen_only_with_their_text() {
    let p = Player::new();
    let (s, store) = (p.server(), p.drafts());
    let doc = tool(&s, "design_guide", json!({"topic": "example"})).unwrap()["document"].clone();
    let one = tool(&s, "design_draft", json!({ "document": doc })).unwrap();
    assert_eq!(one["comments"], json!([]));
    assert!(one.get("next").is_none(), "{one}");
    let id = one["draft"].as_str().unwrap();
    let d = store.read(id).unwrap().unwrap();
    let mut n = new_comment("Bigger, please");
    n.on = on_part();
    let c = store.put_comment(id, n).unwrap().unwrap();
    // The list counts and marks nothing.
    let all = tool(&s, "design_draft_status", json!({})).unwrap();
    assert_eq!(all["drafts"][0]["open_comments"], 1);
    assert_eq!(all["drafts"][0]["unanswered_comments"], 1);
    assert_eq!(p.state(&d), [CommentState::Open]);
    let two = tool(
        &s,
        "design_draft",
        json!({"document": doc, "draft": id, "round": 1}),
    )
    .unwrap();
    assert_eq!(
        two["comments"],
        json!([{"comment": c.id, "state": "seen", "round": 1, "about": "part", "shape": "strip",
            "page": {"at": 0, "name": "Flight"}, "panel": {"ref": "u0", "name": "Speed"},
            "part": {"kind": "gauge", "name": "Gauge: Speed", "at": [0, 0, 12, 10], "reads": "ship.speed"},
            "text": "Bigger, please"}])
    );
    assert!(
        two["next"]
            .as_str()
            .unwrap()
            .contains("design_comment_answer")
    );
    assert_eq!(p.state(&d), [CommentState::Seen]);
    // The document only when asked for, and as it was handed in.
    let st = tool(&s, "design_draft_status", json!({"draft": id})).unwrap();
    assert!(st.get("document").is_none() && st.get("restored").is_none());
    let st = tool(
        &s,
        "design_draft_status",
        json!({"draft": id, "with_document": true}),
    )
    .unwrap();
    assert_eq!(st["document"], doc);
    assert!(tool(&s, "design_draft_status", json!({"with_document": true})).is_err());
    // No answer of a tool names a path of this PC.
    for v in [&one, &two, &st, &all] {
        assert!(!v.to_string().contains("home-of-somebody"));
    }
}

// ---- Rounds --------------------------------------------------------------------------------

#[test]
fn five_rounds_are_kept_and_going_back_makes_a_new_one() {
    let p = Player::new();
    let store = p.drafts();
    let id = p.put(None, "Look 1").id;
    for n in 2..=8 {
        p.put(Some(&id), &format!("Look {n}"));
    }
    let now = store.read(&id).unwrap().unwrap();
    let kept: Vec<(u32, String)> = store
        .rounds(&now)
        .into_iter()
        .map(|r| (r.round, r.name))
        .collect();
    let want: Vec<(u32, String)> = (3..=7).rev().map(|n| (n, format!("Look {n}"))).collect();
    assert_eq!((kept, want.len()), (want, KEPT));
    assert_eq!(store.read_round(&id, 4).unwrap().unwrap().name, "Look 4");
    for gone in [2, 8, 9] {
        assert_eq!(store.read_round(&id, gone).unwrap(), None, "{gone}");
    }
    // Only from the round that is current: the player has not seen another.
    assert_eq!(store.go_back(&id, 7, 4).unwrap(), None);
    assert!(store.go_back(&id, 8, 2).is_err(), "not kept any more");
    assert_eq!(store.read(&id).unwrap().unwrap(), now);
    let back = store.go_back(&id, 8, 4).unwrap().unwrap();
    assert_eq!(
        (back.round, back.restored, back.name.as_str()),
        (9, Some(4), "Look 4")
    );
    assert_eq!(
        (back.created, &back.document["name"]),
        (now.created, &json!("Look 4"))
    );
    assert_eq!(store.read(&id).unwrap().unwrap(), back);
    // The one gone back from is kept, so that can be undone; the next round is the assistant's own.
    assert_eq!(store.rounds(&back)[0].round, 8);
    let st = tool(&p.server(), "design_draft_status", json!({"draft": id})).unwrap();
    assert_eq!((&st["round"], &st["restored"]), (&json!(9), &json!(4)));
    assert_eq!(p.put(Some(&id), "Look 10").restored, None);
    // An old round is not saved, and neither is it discarded.
    let old = store.finish(&id, 9, |_| Ok::<_, ToolError>(((), "look-1".into())));
    assert_eq!(old.unwrap(), Finished::Moved);
    assert!(
        !store
            .write_result(DraftResult::new(&back, DraftState::Discarded))
            .unwrap()
    );
    assert!(store.read(&id).unwrap().is_some());
}

#[test]
fn bad_rounds_are_left_out_and_history_that_fails_stops_no_round() {
    let p = Player::new();
    let store = p.drafts();
    let id = p.put(None, "One").id;
    p.put(Some(&id), "Two");
    let three = p.put(Some(&id), "Three");
    let of = |n: &str| p.file(format!("{id}.round-{n}.json"));
    // Somebody else's round under this name, a number that is none, one from the future.
    std::fs::copy(of("1"), of("2")).unwrap();
    std::fs::copy(of("1"), of("01")).unwrap();
    std::fs::write(of("99999999999"), "{}").unwrap();
    std::fs::write(of("4294967295"), "{}").unwrap();
    let rounds: Vec<u32> = store.rounds(&three).iter().map(|r| r.round).collect();
    assert_eq!(rounds, [1]);
    assert!(store.read_round(&id, 2).is_err());
    assert!(store.go_back(&id, 3, 2).is_err());
    // A folder where the kept round goes: the new round is taken all the same.
    std::fs::create_dir(of("3")).unwrap();
    let four = p.put(Some(&id), "Four");
    assert_eq!(
        (four.round, store.read(&id).unwrap().unwrap().name.as_str()),
        (4, "Four")
    );
    std::fs::remove_dir(of("3")).unwrap();
    p.put(Some(&id), "Five");
    assert!(
        !of("4294967295").exists(),
        "a round that cannot be is no history"
    );
}

#[test]
fn sweep_takes_side_files_with_their_draft() {
    let p = Player::new();
    let store = p.drafts();
    let begin = || {
        let id = p.put(None, "One").id;
        let d = p.put(Some(&id), "Two");
        p.say(&d, "x");
        std::fs::write(p.file(format!("{id}.waiting.json")), "{}").unwrap();
        d
    };
    let has = |d: &Draft| -> Vec<String> {
        let of = format!("{}.", d.id);
        p.names()
            .iter()
            .filter_map(|n| n.strip_prefix(&of).map(Into::into))
            .collect()
    };
    let all = ["comments.json", "json", "round-1.json", "waiting.json"];
    // Saved, discarded: at once; the comments stay beside the answer.
    let saved = begin();
    assert_eq!(has(&saved), all);
    store
        .finish(&saved.id, 2, |_| Ok::<_, ToolError>(((), "look-1".into())))
        .unwrap();
    assert_eq!(has(&saved), ["comments.json", "result.json"]);
    let discarded = begin();
    assert!(
        store
            .write_result(DraftResult::new(&discarded, DraftState::Discarded))
            .unwrap()
    );
    assert_eq!(has(&discarded), ["comments.json", "result.json"]);
    let removed = begin();
    store.remove(&removed.id).unwrap();
    assert!(has(&removed).is_empty());
    // Too old, and the answers with their comments when their time comes.
    let old = begin();
    let fortnight = 15 * 24 * 60 * 60;
    p.age(format!("{}.json", old.id), fortnight);
    p.age(format!("{}.result.json", saved.id), fortnight);
    // Files of a draft nobody has, leftovers of a write, and one that is not ours.
    for n in ["comments", "round-7", "waiting"] {
        std::fs::write(p.file(format!("draft-00000000000000aa.{n}.json")), "{}").unwrap();
        let left = format!(".draft-00000000000000aa.{n}.json.tmp-1f");
        std::fs::write(p.file(left.clone()), "").unwrap();
        p.age(left, 300);
    }
    std::fs::write(p.file("draft-00000000000000aa.notes.json".into()), "{}").unwrap();
    let live = begin();
    store.clean_up().unwrap();
    assert!(has(&old).is_empty(), "{:?}", has(&old));
    assert!(has(&saved).is_empty());
    assert_eq!(has(&discarded), ["comments.json", "result.json"]);
    assert_eq!(has(&live), all);
    let rest: Vec<String> = p
        .names()
        .into_iter()
        .filter(|n| n.contains("00aa"))
        .collect();
    assert_eq!(rest, ["draft-00000000000000aa.notes.json"]);
}

/// Versions 2.1 and 2.2, copied: how they read a file name and a draft.
mod version_1 {
    use serde::Deserialize;
    use serde_json::Value;

    pub fn entry_name(name: &str) -> Option<(String, bool)> {
        let name = name.strip_suffix(".json")?;
        let (id, result) = match name.strip_suffix(".result") {
            Some(id) => (id, true),
            None => (name, false),
        };
        let hex16 = |h: &str| {
            h.len() == 16
                && h.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        id.strip_prefix("draft-")
            .is_some_and(hex16)
            .then(|| (id.into(), result))
    }

    #[derive(Deserialize)]
    #[allow(dead_code)]
    pub struct Draft {
        pub format: String,
        pub version: u32,
        pub id: String,
        pub kind: String,
        pub name: String,
        pub created: u64,
        pub updated: u64,
        pub round: u32,
        #[serde(default)]
        pub replaces: Option<Value>,
        #[serde(default)]
        pub own: std::collections::BTreeMap<String, String>,
        #[serde(default)]
        pub found: Vec<Value>,
        pub document: Value,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum State {
        Shown,
        Unreadable,
        Saved,
        Discarded,
    }

    #[derive(Deserialize)]
    #[allow(dead_code)]
    pub struct DraftResult {
        pub format: String,
        pub version: u32,
        pub id: String,
        pub round: u32,
        pub state: State,
    }
}

#[test]
fn older_versions_take_no_notice_of_the_new_files() {
    let p = Player::new();
    let store = p.drafts();
    let id = p.put(None, "One").id;
    let two = p.put(Some(&id), "Two");
    let stamp = store.stamp();
    p.say(&two, "x");
    std::fs::write(p.file(format!("{id}.waiting.json")), "{}").unwrap();
    assert_eq!(store.stamp(), stamp, "comments send no documents again");
    let back = store.go_back(&id, 2, 1).unwrap().unwrap();
    assert_ne!(store.stamp(), stamp);
    store
        .write_result(DraftResult::new(&back, DraftState::Shown))
        .unwrap();
    let known: Vec<(String, bool)> = p
        .names()
        .iter()
        .filter_map(|n| version_1::entry_name(n))
        .collect();
    assert_eq!(
        known,
        [(id.clone(), false), (id.clone(), true)],
        "{:?}",
        p.names()
    );
    let read = |n: String| std::fs::read(p.file(n)).unwrap();
    let d: version_1::Draft = serde_json::from_slice(&read(format!("{id}.json"))).unwrap();
    assert_eq!(
        (d.round, d.format, d.version),
        (3, back.format, back.version)
    );
    let r: version_1::DraftResult =
        serde_json::from_slice(&read(format!("{id}.result.json"))).unwrap();
    assert!(matches!(r.state, version_1::State::Shown));
    // A draft of an older server has no history and no comments: both read as none.
    let mut old: Value = serde_json::from_slice(&read(format!("{id}.json"))).unwrap();
    old.as_object_mut().unwrap().remove("restored");
    old["id"] = "draft-00000000000000aa".into();
    std::fs::write(
        p.file("draft-00000000000000aa.json".into()),
        old.to_string(),
    )
    .unwrap();
    let old = store.read("draft-00000000000000aa").unwrap().unwrap();
    assert!(old.restored.is_none() && store.rounds(&old).is_empty());
    assert_eq!(store.comments(&old.id).unwrap().list, []);
}

#[test]
fn the_comment_stamps_tell_which_draft_and_when_a_wait_begins_or_ends() {
    let p = Player::new();
    let store = p.drafts();
    let (a, b) = (p.put(None, "One"), p.put(None, "Two"));
    assert!(store.comment_stamps().is_empty());
    p.say(&a, "x");
    let one = store.comment_stamps();
    assert_eq!(one.keys().collect::<Vec<_>>(), [&a.id]);
    p.put(Some(&b.id), "Three");
    assert_eq!(store.comment_stamps(), one, "a round is not a comment");
    let name = format!("{}.waiting.json", a.id);
    let w = json!({"format": "starorg-codex-design-draft-waiting", "version": 1, "id": a.id, "by": "00112233445566aa"});
    std::fs::write(p.file(name.clone()), w.to_string()).unwrap();
    let two = store.comment_stamps();
    assert!(two != one && store.waited_for(&a.id) && !store.waited_for(&b.id));
    p.age(name.clone(), 5);
    assert_eq!(store.comment_stamps(), two, "written again: no news");
    p.age(name.clone(), 20);
    assert!(store.comment_stamps() == one && !store.waited_for(&a.id));
    // From the future: does not count for ever.
    let f = std::fs::File::options()
        .write(true)
        .open(p.file(name))
        .unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(3600))
        .unwrap();
    assert!(store.comment_stamps() == one && !store.waited_for(&a.id));
}

// ---- The wait ------------------------------------------------------------------------------

/// Runs `then` a moment after the wait began (its waiting file is there).
fn while_waiting(p: &Player, d: &Draft, a: Value, then: impl FnOnce() + Send) -> (Value, Duration) {
    let s = p.server();
    std::thread::scope(|scope| {
        let h = scope.spawn(|| {
            let t = Instant::now();
            (wait(&s, a).unwrap(), t.elapsed())
        });
        let until = Instant::now() + Duration::from_secs(5);
        while !p.drafts().waited_for(&d.id) {
            assert!(
                Instant::now() < until,
                "the app is not told that an assistant waits"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        then();
        h.join().unwrap()
    })
}

#[test]
fn a_wait_ends_with_what_the_player_does() {
    let p = Player::new();
    let store = p.drafts();
    let d = p.put(None, "One");
    let ask = json!({"draft": d.id, "seconds": 20});
    // A comment that is there: at once. Lost on the way: it comes again.
    p.say(&d, "Bigger");
    let t = Instant::now();
    let v = wait(&p.server(), ask.clone()).unwrap();
    assert!(t.elapsed() < Duration::from_secs(2));
    assert_eq!(
        (&v["happened"], &v["round"], &v["comments"][0]["text"]),
        (&json!("comments"), &json!(1), &json!("Bigger"))
    );
    let v = wait(&p.server(), json!({"draft": d.id, "seconds": 1})).unwrap();
    assert_eq!(
        (&v["happened"], &v["comments"][0]["text"]),
        (&json!("nothing"), &json!("Bigger"))
    );
    // Read, not answered: that is what there is to do, not another wait.
    let next = v["next"].as_str().unwrap();
    assert!(next.contains("still have no answer") && next.contains("design_comment_answer"));
    // One that comes while it waits.
    let (v, took) = while_waiting(&p, &d, ask.clone(), || drop(p.say(&d, "Smaller")));
    assert_eq!(
        (&v["happened"], v["comments"].as_array().unwrap().len()),
        (&json!("comments"), 2)
    );
    assert!(took < Duration::from_secs(10), "{took:?}");
    assert!(!store.waited_for(&d.id), "over: nobody waits");
    // Another round, and the player going back.
    let (v, _) = while_waiting(&p, &d, ask.clone(), || drop(p.put(Some(&d.id), "Two")));
    assert_eq!(
        (&v["happened"], &v["round"]),
        (&json!("new_round"), &json!(2))
    );
    let (v, _) = while_waiting(&p, &d, ask.clone(), || {
        drop(store.go_back(&d.id, 2, 1).unwrap().unwrap())
    });
    assert_eq!(
        (&v["happened"], &v["round"], &v["restored"]),
        (&json!("went_back"), &json!(3), &json!(1))
    );
    // It happened between two waits: the round the assistant knows tells.
    let v = wait(
        &p.server(),
        json!({"draft": d.id, "round": 2, "seconds": 20}),
    )
    .unwrap();
    assert_eq!(
        (&v["happened"], &v["restored"]),
        (&json!("went_back"), &json!(1))
    );
    // Saved, with a last comment: both are told, now and later.
    let (v, _) = while_waiting(&p, &d, ask.clone(), || {
        store
            .finish(&d.id, 3, |_| Ok::<_, ToolError>(((), "look-9".into())))
            .unwrap();
    });
    assert_eq!(
        (&v["happened"], &v["saved_as"]),
        (&json!("saved"), &json!("look-9"))
    );
    assert_eq!(v["comments"].as_array().unwrap().len(), 2);
    assert_eq!(wait(&p.server(), ask).unwrap()["happened"], "saved");
    // Discarded, and gone.
    let d = p.put(None, "Other");
    let ask = json!({"draft": d.id, "seconds": 20});
    let (v, _) = while_waiting(&p, &d, ask, || {
        assert!(
            store
                .write_result(DraftResult::new(&d, DraftState::Discarded))
                .unwrap()
        );
    });
    assert_eq!(v["happened"], "discarded");
    let d = p.put(None, "Third");
    let ask = json!({"draft": d.id, "seconds": 20});
    let (v, _) = while_waiting(&p, &d, ask, || store.remove(&d.id).unwrap());
    assert_eq!(v["happened"], "gone");
    for bad in [
        json!({"draft": "draft-00000000000000aa"}),
        json!({"draft": "../x"}),
        json!({"draft": d.id, "seconds": 46}),
        json!({"draft": d.id, "seconds": 0}),
        json!({}),
    ] {
        let t = Instant::now();
        assert!(wait(&p.server(), bad.clone()).is_err(), "{bad}");
        assert!(t.elapsed() < Duration::from_secs(2), "{bad}");
    }
}

#[test]
fn a_new_chat_finds_the_comments_that_were_read_and_never_answered() {
    let p = Player::new();
    let d = p.put(None, "One");
    let c = p.say(&d, "Make it green");
    // Another chat read it and ended.
    wait(&p.server(), json!({"draft": d.id, "seconds": 1})).unwrap();
    let s = p.server();
    let all = tool(&s, "design_draft_status", json!({})).unwrap();
    let one = &all["drafts"][0];
    assert_eq!(
        (&one["open_comments"], &one["unanswered_comments"]),
        (&json!(0), &json!(1))
    );
    assert!(all["next"].as_str().unwrap().contains("with `draft`"));
    let st = tool(&s, "design_draft_status", json!({"draft": d.id})).unwrap();
    assert_eq!(st["comments"][0]["text"], "Make it green");
    // Answered: nothing is left to do, and a quiet wait says what it always said.
    p.drafts()
        .answer_comments(&d.id, answer(&c, "Done", Some(1)))
        .unwrap();
    let all = tool(&s, "design_draft_status", json!({})).unwrap();
    assert_eq!(all["drafts"][0]["unanswered_comments"], 0);
    assert!(all.get("next").is_none());
    let v = wait(&s, json!({"draft": d.id, "seconds": 1})).unwrap();
    assert_eq!(
        (&v["happened"], &v["comments"]),
        (&json!("nothing"), &json!([]))
    );
    assert!(v["next"].as_str().unwrap().contains("check my comments"));
}

#[test]
fn a_hand_in_after_the_player_went_back_is_refused_with_the_truth() {
    let p = Player::new();
    let s = p.server();
    let doc = tool(&s, "design_guide", json!({"topic": "example"})).unwrap()["document"].clone();
    let id = tool(&s, "design_draft", json!({ "document": doc })).unwrap()["draft"].clone();
    let next = |round: u32| {
        tool(
            &s,
            "design_draft",
            json!({"document": doc, "draft": id, "round": round}),
        )
    };
    next(1).unwrap();
    next(2).unwrap();
    let back = p.drafts().go_back(id.as_str().unwrap(), 3, 1).unwrap();
    assert_eq!(back.unwrap().round, 4);
    let e = next(3).unwrap_err();
    assert!(
        e.contains("the player went back to version 1, which is round 4 now"),
        "{e}"
    );
    assert!(
        e.contains("with_document true") && !e.contains("without"),
        "{e}"
    );
    assert_eq!(p.drafts().list().unwrap().len(), 1);
    assert_eq!(next(4).unwrap()["round"], 5);
}

#[test]
fn a_wait_for_a_round_that_is_not_there_is_refused() {
    let p = Player::new();
    let d = p.put(None, "One");
    p.put(Some(&d.id), "Two");
    p.say(&d, "Bigger");
    let t = Instant::now();
    let e = wait(
        &p.server(),
        json!({"draft": d.id, "round": 7, "seconds": 20}),
    )
    .unwrap_err();
    assert!(e.contains("the newest round is 2"), "{e}");
    assert!(t.elapsed() < Duration::from_secs(2));
    assert_eq!(p.state(&d), [CommentState::Open], "nothing was read");
}

#[test]
fn the_guide_says_how_to_read_a_place() {
    let p = Player::new();
    let v = tool(&p.server(), "design_guide", json!({"topic": "steering"})).unwrap();
    let place = &v["place"];
    let says = |k: &str, w: &str| place[k].as_str().unwrap().contains(w);
    assert!(says("page", "at 0 is page 1 of design_picture"));
    assert!(says("area", "[x, y, w, h] in thousandths of the page"));
    assert!(says("your_answer", "opened the comment again"));
    let check = v["check_my_comments"].as_str().unwrap();
    assert!(check.contains("design_draft_status with draft"));
}

#[test]
fn a_wait_ends_with_the_switch_and_a_cancelled_one_reads_nothing() {
    let p = Player::new();
    let s = p.server();
    let d = p.put(None, "One");
    let stop = AtomicBool::new(false);
    let cancelled = || stop.load(Ordering::SeqCst);
    let a = args(json!({"draft": d.id, "seconds": 20}));
    std::thread::scope(|scope| {
        let h = scope.spawn(|| {
            let w = Waiting {
                patience: Patience::Wait,
                cancelled: &cancelled,
            };
            s.tools.call_with("design_draft_wait", &a, &w)
        });
        std::thread::sleep(Duration::from_millis(300));
        stop.store(true, Ordering::SeqCst);
        p.say(&d, "Bigger");
        assert!(h.join().unwrap().is_err());
    });
    assert_eq!(p.state(&d), [CommentState::Open], "nobody heard it");
    // Outside a transport, and with too many waits: one look, no time.
    let quiet = p.put(None, "Quiet");
    let a = args(json!({"draft": quiet.id}));
    let t = Instant::now();
    assert_eq!(
        s.tools.call("design_draft_wait", &a).unwrap()["happened"],
        "nothing"
    );
    let w = Waiting {
        patience: Patience::Busy,
        cancelled: NOW,
    };
    assert_eq!(
        s.tools.call_with("design_draft_wait", &a, &w).unwrap()["happened"],
        "busy"
    );
    assert!(t.elapsed() < Duration::from_secs(1));
    assert!(!p.drafts().waited_for(&quiet.id));
    std::thread::scope(|scope| {
        let h = scope.spawn(|| wait(&s, json!({"draft": quiet.id, "seconds": 20})));
        std::thread::sleep(Duration::from_millis(300));
        update_mcp_design_drafts(&p.dirs, false).unwrap();
        let e = h.join().unwrap().unwrap_err();
        assert!(e.contains("unknown tool"), "{e}");
    });
}

fn wait_call(id: u64, draft: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": "design_draft_wait", "arguments": {"draft": draft, "seconds": 20}}})
}

fn ping(id: u64) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "ping"})
}

/// What a tool's answer holds.
fn inner(a: &Value) -> Value {
    serde_json::from_str(
        a["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{a}")),
    )
    .unwrap()
}

#[test]
fn over_stdio_a_wait_holds_up_nothing() {
    let p = Player::new();
    let (s, d) = (p.server(), p.put(None, "One"));
    let (input, mut to) = std::io::pipe().unwrap();
    let (from, output) = std::io::pipe().unwrap();
    std::thread::scope(|scope| {
        let server =
            scope.spawn(|| starorg_mcp::stdio::serve(&s, BufReader::new(input), output, |_| {}));
        let mut lines = BufReader::new(from).lines();
        let mut next =
            || -> Value { serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap() };
        writeln!(to, "{}", wait_call(1, &d.id)).unwrap();
        writeln!(to, "{}", ping(2)).unwrap();
        assert_eq!(next()["id"], 2, "answered while the wait runs");
        p.say(&d, "Bigger");
        let a = next();
        assert_eq!(
            (&a["id"], inner(&a)["happened"].clone()),
            (&json!(1), json!("comments"))
        );
        // In a batch it takes no time, and its answer has its place.
        writeln!(to, "{}", json!([wait_call(3, &d.id), ping(4)])).unwrap();
        let a = next();
        assert_eq!(
            (inner(&a[0])["happened"].clone(), &a[1]["id"]),
            (json!("nothing"), &json!(4))
        );
        // Two at most; the third is told so at once. A cancel right behind the call finds it.
        for id in 5..=7 {
            writeln!(to, "{}", wait_call(id, &d.id)).unwrap();
        }
        let a = next();
        assert_eq!(
            (&a["id"], inner(&a)["happened"].clone()),
            (&json!(7), json!("busy"))
        );
        for id in [5, 6] {
            writeln!(to, "{}", json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}})).unwrap();
        }
        std::thread::sleep(Duration::from_millis(600));
        p.say(&d, "Smaller");
        writeln!(to, "{}", ping(8)).unwrap();
        assert_eq!(next()["id"], 8, "a cancelled wait answers nothing");
        assert_eq!(p.state(&d), [CommentState::Seen, CommentState::Open]);
        // Their places are free again; the end of the input ends the last one.
        let other = p.put(None, "Other");
        writeln!(to, "{}", wait_call(9, &other.id)).unwrap();
        writeln!(to, "{}", ping(10)).unwrap();
        assert_eq!(next()["id"], 10);
        let t = Instant::now();
        drop(to);
        server.join().unwrap().unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert!(lines.next().is_none(), "no answer after the end");
    });
}

fn post(addr: SocketAddr, token: &str, session: Option<&str>, m: &Value) -> TcpStream {
    let body = m.to_string();
    let mut c = TcpStream::connect(addr).unwrap();
    let session = session.map_or(String::new(), |s| format!("Mcp-Session-Id: {s}\r\n"));
    write!(c, "POST /mcp HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\n{session}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    c
}

fn rest(mut c: TcpStream) -> (String, Value) {
    c.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (head.into(), serde_json::from_str(body).unwrap_or_default())
}

#[test]
fn over_http_two_waits_leave_room_and_end_with_their_client() {
    let p = Player::new();
    let d = p.put(None, "One");
    let token = new_token().unwrap();
    let mut srv = HttpServer::start(p.server(), 0, token.clone(), None).unwrap();
    let addr = srv.addr();
    let hello = || -> String {
        let (head, _) = rest(post(
            addr,
            &token,
            None,
            &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize"}),
        ));
        head.lines()
            .find_map(|l| l.strip_prefix("Mcp-Session-Id: "))
            .unwrap()
            .into()
    };
    let (mine, other) = (hello(), hello());
    let start = |session: Option<&str>, id| {
        let c = post(addr, &token, session, &wait_call(id, &d.id));
        std::thread::sleep(Duration::from_millis(300));
        c
    };
    let busy = || {
        let (_, a) = rest(post(addr, &token, None, &wait_call(99, &d.id)));
        inner(&a)["happened"] == "busy"
    };
    let free_soon = |why: &str| {
        // A place is free when a third wait would run: ask with a wait that is cancelled at once.
        let until = Instant::now() + Duration::from_secs(5);
        while busy_probe(addr, &token, &mine, &d.id) {
            assert!(Instant::now() < until, "{why}: its place is not free");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let one = start(Some(&mine), 1);
    let two = start(None, 2);
    assert!(busy(), "a third one does not wait");
    assert_eq!(
        rest(post(addr, &token, None, &ping(3))).1["id"],
        3,
        "others are answered"
    );
    // The client goes: its place is free and the comment stays unread.
    drop(two);
    free_soon("closed");
    assert_eq!(p.state(&d), []);
    // A cancel counts from the same session only.
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}});
    for (session, ends) in [
        (Some(other.as_str()), false),
        (None, false),
        (Some(mine.as_str()), true),
    ] {
        let (head, _) = rest(post(addr, &token, session, &cancel));
        assert!(head.starts_with("HTTP/1.1 202"), "{head}");
        std::thread::sleep(Duration::from_millis(400));
        one.set_nonblocking(true).unwrap();
        let answered = one.peek(&mut [0u8; 1]).is_ok();
        one.set_nonblocking(false).unwrap();
        assert_eq!(answered, ends, "{session:?}");
    }
    let (head, _) = rest(one);
    assert!(
        head.starts_with("HTTP/1.1 202"),
        "cancelled, so no answer: {head}"
    );
    // The answer of one that runs to its end.
    let three = start(Some(&mine), 4);
    p.say(&d, "Bigger");
    assert_eq!(inner(&rest(three).1)["comments"][0]["text"], "Bigger");
    // The server stops: nobody is kept.
    let four = start(Some(&mine), 5);
    let t = Instant::now();
    srv.stop();
    let _ = rest(four);
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
}

/// Whether both places are taken, without keeping one: a short wait of a second.
fn busy_probe(addr: SocketAddr, token: &str, session: &str, draft: &str) -> bool {
    let mut m = wait_call(98, draft);
    m["params"]["arguments"]["seconds"] = 1.into();
    inner(&rest(post(addr, token, Some(session), &m)).1)["happened"] == "busy"
}
