//! Steering a draft over the contract: earlier rounds, comments, and a draft on a display.

use super::super::design_drafts::{DesignDraftAnswer, DesignDraftsView, tests::world};
use super::*;
use crate::contract::mock::MockBackend;
use crate::display::{DISPLAY_LABELS, on_window_event};
use crate::draft_display::{DRAFT_DISPLAY_EVENT, DraftDisplayEvent};
use serde_json::{Value as Json, json};
use starorg_core::appdirs::AppDirs;
use starorg_mcp::designs::comments::{Answer, Answered, NewAnswer, OnPage, OnPanel, OnPart, What};
use starorg_mcp::designs::drafts::{DraftState, Drafts, Kind, NewDraft};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tauri::Manager;

fn put(dirs: &AppDirs, id: Option<&str>, name: &str) -> Draft {
    Drafts::new(dirs)
        .put(NewDraft {
            id: id.map(Into::into),
            round: None,
            kind: Kind::Look,
            name: name.into(),
            replaces: None,
            own: BTreeMap::new(),
            found: vec![],
            document: json!({"format": "starorg-codex-layout", "name": name}),
        })
        .unwrap()
}

fn comment(id: &str, state: CommentState, answer: Option<Answer>) -> Comment {
    Comment {
        id: id.into(),
        made: 1_767_000_000,
        changed: 1_767_000_030,
        round: 1,
        on: On {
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
        },
        text: "Bigger, please".into(),
        state,
        answer,
    }
}

/// `samples.gen.json`: a comment on a part, one on an area and one on the whole, by state; a kept
/// round; a draft on a display as that display is told of it.
pub(crate) fn live_samples() -> Vec<(&'static str, Json)> {
    let part = comment("c-0a1b2c3d", CommentState::Open, None);
    let mut area = comment("c-1a1b2c3d", CommentState::Seen, None);
    area.on = On {
        what: What::Area,
        page: area.on.page.take(),
        area: Some([100, 200, 300, 400]),
        ..On::all()
    };
    let mut all = comment(
        "c-2a1b2c3d",
        CommentState::Answered,
        Some(Answer {
            text: "Amber now".into(),
            at: 1_767_000_060,
            round: Some(2),
        }),
    );
    all.on = On::all();
    let round = DesignDraft {
        id: "draft-00112233445566aa".into(),
        kind: Kind::Look,
        name: "Night".into(),
        created: 1_767_000_000,
        updated: 1_767_000_000,
        round: 1,
        restored: None,
        rounds: vec![],
        comments: DesignDraftCommentCounts::default(),
        waiting: false,
        replaces: None,
        own: BTreeMap::new(),
        answered: true,
        document: json!({"format": "starorg-codex-layout", "version": 1, "kind": "look", "name": "Night", "looks": [{}]}),
    };
    let shown = DesignDraftOnDisplay {
        slot: Slot::FIRST,
        id: round.id.clone(),
        live: false,
        opened: true,
        round: Some(1),
        draft: None,
    };
    let there = DesignDraftOnDisplay {
        draft: Some(DesignDraft {
            answered: false,
            ..round.clone()
        }),
        ..shown.clone()
    };
    let list = DesignDraftComments {
        state: CommentsState::Ok,
        comments: vec![part.clone(), area, all],
        waiting: true,
    };
    vec![
        ("design_draft_round", json!(round)),
        ("design_draft_go_back", Json::Null),
        ("design_draft_comments", json!(list)),
        ("design_draft_comment_put", json!(part)),
        ("design_draft_comment_reopen", json!(true)),
        ("design_draft_comments_delete", json!(true)),
        ("design_draft_show", json!(shown)),
        ("design_draft_hide", json!(true)),
        ("design_draft_on_display", json!(there)),
        (
            "design_draft_comments_event",
            json!(DesignDraftCommentsEvent { id: round.id }),
        ),
        (
            "design_draft_display_event",
            json!(DraftDisplayEvent {
                slot: Slot::FIRST,
                showing: true
            }),
        ),
    ]
}

#[test]
fn ts_mirror_lists_every_command_event_and_cap() {
    use super::super::tests::{app_src, names, ts_union};
    use starorg_mcp::designs::comments as c;
    let ts = std::fs::read_to_string(app_src().join("designDrafts.ts"))
        .unwrap()
        .replace("\r\n", "\n");
    let list = DESIGN_DRAFT_LIVE_COMMAND_NAMES
        .iter()
        .map(|n| format!("  '{n}',\n"))
        .collect::<String>();
    for want in [
        format!("export const DESIGN_DRAFT_LIVE_COMMANDS = [\n{list}]"),
        format!("DESIGN_DRAFT_COMMENTS_EVENT = '{DESIGN_DRAFT_COMMENTS_EVENT}'"),
        format!("DESIGN_DRAFT_DISPLAY_EVENT = '{DRAFT_DISPLAY_EVENT}'"),
        format!("MAX_COMMENTS = {};", c::MAX_COMMENTS),
        format!("MAX_COMMENT_CHARS = {};", c::MAX_COMMENT),
        format!("MAX_COMMENT_BREAKS = {};", c::MAX_BREAKS),
        format!("MAX_PLACE_NAME = {};", c::MAX_NAME),
        format!("KEPT_ROUNDS = {};", starorg_mcp::designs::rounds::KEPT),
    ] {
        assert!(ts.contains(&want), "{want}");
    }
    let all = [What::All, What::Page, What::Panel, What::Part, What::Area];
    assert_eq!(ts_union(&ts, "DesignCommentWhat"), names(&all));
    let states = [
        CommentState::Open,
        CommentState::Seen,
        CommentState::Answered,
    ];
    assert_eq!(ts_union(&ts, "DesignCommentState"), names(&states));
    let files = [
        CommentsState::Ok,
        CommentsState::Damaged,
        CommentsState::Newer,
    ];
    assert_eq!(ts_union(&ts, "DesignCommentsFile"), names(&files));
    for n in DESIGN_DRAFT_LIVE_COMMAND_NAMES {
        assert!(super::super::COMMAND_NAMES.contains(n), "{n}");
    }
}

/// Comments, rounds and the display are the main window's; a display hides and asks for itself.
/// No paired device, overlay, bridge or plugin has any of it.
#[test]
fn no_other_window_or_device_steers() {
    let read = |p: &str| {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap()
    };
    let routes = ["src/bridge.rs", "src/overlay.rs", "src/lan.rs"].map(read);
    let overlay = read("game-overlay-commands.json");
    for n in DESIGN_DRAFT_LIVE_COMMAND_NAMES {
        let own = DISPLAY_MAY_CALL.contains(n);
        for w in DISPLAY_LABELS {
            assert_eq!(crate::display::display_may_call(w, n), own, "{w} {n}");
        }
        assert!(crate::display::display_may_call("main", n));
        assert!(!crate::display::display_may_call(
            crate::game_overlay::LABEL,
            n
        ));
        assert!(!overlay.contains(n), "{n}");
        assert!(!crate::lan::project::REMOTE_SERVED.contains(n), "{n}");
        assert!(crate::lan::project::remote_not_served().contains(n), "{n}");
        for r in &routes {
            assert!(!r.contains(n) && !r.contains("draft_display"), "{n}");
        }
    }
}

#[test]
fn comments_and_rounds_reach_the_window_and_only_with_the_switch_on() {
    let t = tempfile::tempdir().unwrap();
    let b = world(&t);
    let id = put(&b.1, None, "One").id;
    let new = |text: &str, comment: Option<String>| DesignDraftCommentPut {
        id: id.clone(),
        comment,
        round: 1,
        on: On::all(),
        text: text.into(),
    };
    let c = b
        .design_draft_comment_put(new("Bigger", None))
        .unwrap()
        .unwrap();
    b.design_draft_comment_put(new("Warmer", None)).unwrap();
    put(&b.1, Some(&id), "Two");
    let folder = Drafts::new(&b.1);
    folder.take_comments(&id, &|| false).unwrap();
    let a = NewAnswer {
        comment: c.id.clone(),
        text: "Done".into(),
        round: Some(2),
    };
    assert_eq!(
        folder.answer_comments(&id, vec![a]).unwrap()[0].1,
        Answered::Answered
    );
    let v = b.design_drafts_get().unwrap();
    let d = &v.drafts[0];
    assert_eq!((d.round, d.restored, d.waiting), (2, None, false));
    assert_eq!((d.rounds.len(), d.rounds[0].name.as_str()), (1, "One"));
    let n = |open, seen, answered| DesignDraftCommentCounts {
        open,
        seen,
        answered,
    };
    assert_eq!(d.comments, n(0, 1, 1));
    // Going back: only from the newest, and what comes out is a round like any other.
    let back = |round, to| {
        let id = id.clone();
        b.design_draft_go_back(DesignDraftGoBack { id, round, to })
    };
    assert_eq!(back(1, 1).unwrap(), None);
    assert!(back(2, 7).is_err());
    let d = back(2, 1).unwrap().unwrap();
    assert_eq!((d.round, d.restored, d.name.as_str()), (3, Some(1), "One"));
    assert_eq!(
        (d.answered, d.comments, d.rounds.len()),
        (false, n(0, 1, 1), 2)
    );
    let of = |round| DesignDraftRoundRequest {
        id: id.clone(),
        round,
    };
    assert_eq!(b.design_draft_round(of(2)).unwrap().unwrap().name, "Two");
    assert_eq!(b.design_draft_round(of(3)).unwrap(), None);
    // The player's words again; what is refused is said in words for the player.
    let r = DesignDraftCommentRef {
        id: id.clone(),
        comment: c.id.clone(),
    };
    assert!(b.design_draft_comment_reopen(r.clone()).unwrap());
    let e = b
        .design_draft_comment_put(new(&"x".repeat(1001), None))
        .unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (ErrorCode::Invalid, "A comment has at most 1000 characters.")
    );
    b.design_draft_comment_put(new("Much bigger", Some(c.id.clone())))
        .unwrap();
    let list = || b.design_draft_comments(DesignDraftRef { id: id.clone() });
    assert_eq!(list().unwrap().comments[0].text, "Much bigger");
    let gone = DesignDraftCommentsDelete {
        id: id.clone(),
        comments: vec![c.id],
    };
    assert!(b.design_draft_comments_delete(gone.clone()).unwrap());
    assert!(!b.design_draft_comments_delete(gone).unwrap());
    assert_eq!(list().unwrap().comments.len(), 1);
    // Off: nothing is read, nothing is written.
    *b.2.lock().unwrap() = false;
    assert_eq!(b.design_drafts_get().unwrap(), DesignDraftsView::default());
    assert_eq!(list().unwrap(), DesignDraftComments::default());
    assert_eq!(b.design_draft_comment_put(new("x", None)).unwrap(), None);
    assert_eq!(back(3, 2).unwrap(), None);
    assert_eq!(b.design_draft_round(of(2)).unwrap(), None);
    assert!(!b.design_draft_comment_reopen(r).unwrap());
    assert_eq!(folder.comments(&id).unwrap().list.len(), 1);
}

// ---- On a display --------------------------------------------------------------------------

type Window = tauri::WebviewWindow<tauri::test::MockRuntime>;
type Told = Arc<Mutex<Vec<Json>>>;

/// The app with a drafts folder, the main window and the displays `open` (0 is the first).
fn app(t: &tempfile::TempDir) -> (tauri::App<tauri::test::MockRuntime>, Window, AppDirs, Told) {
    use tauri::Listener;
    use tauri::test::{mock_builder, mock_context, noop_assets};
    let dirs = AppDirs::under(t.path());
    let app = crate::builder(
        mock_builder(),
        crate::commands::DiscoveryConfig::default(),
        BackendState::new(MockBackend::default().with_drafts_in(dirs.clone())),
    )
    .build(mock_context(noop_assets()))
    .unwrap();
    let main = window(&app, "main");
    let told = Told::default();
    let log = told.clone();
    app.listen_any(DRAFT_DISPLAY_EVENT, move |e| {
        let v: Json = serde_json::from_str(e.payload()).unwrap();
        let mut log = log.lock().unwrap();
        // Sent to two windows; heard here twice.
        if log.last() != Some(&v) {
            log.push(v);
        }
    });
    (app, main, dirs, told)
}

fn window(app: &tauri::App<tauri::test::MockRuntime>, label: &str) -> Window {
    tauri::WebviewWindowBuilder::new(app, label, Default::default())
        .build()
        .unwrap()
}

fn invoke(w: &Window, cmd: &str, body: Json) -> Result<Json, Json> {
    use tauri::test::{INVOKE_KEY, get_ipc_response};
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    get_ipc_response(
        w,
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|r| r.deserialize::<Json>().unwrap())
}

fn ok(w: &Window, cmd: &str, body: Json) -> Json {
    invoke(w, cmd, body).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

/// Whether the display's keys are dead: every command that acts is refused for the draft.
fn dead(w: &Window) -> bool {
    let of = |cmd: &str, body: Json| {
        invoke(w, cmd, body)
            .is_err_and(|e| e["message"] == "This display shows a draft: its keys do nothing.")
    };
    let press = json!({"req": {"action": "v_lights", "hold_ms": null, "confirmed": true}});
    let all = [
        of("telemetry_trigger", press),
        of("relay_need_help", json!({"req": {}})),
        of("open_lab", json!({"req": {}})),
    ];
    assert!(all.iter().all(|x| *x == all[0]), "{}: {all:?}", w.label());
    all[0]
}

fn show(main: &Window, id: &str, slot: usize) -> Json {
    ok(
        main,
        "design_draft_show",
        json!({"req": {"id": id, "slot": slot, "live": false}}),
    )
}

fn asks(w: &Window) -> Json {
    ok(w, "design_draft_on_display", json!({}))
}

/// Every file in the app's folders with its content, without the drafts themselves.
fn files(dirs: &AppDirs) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dirs.config.clone(), dirs.data.clone(), dirs.cache.clone()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                let b = std::fs::read(&p).unwrap();
                out.insert(p, b);
            }
        }
    }
    out
}

#[test]
fn a_draft_on_a_display_is_dead_and_leaves_nothing_behind() {
    let t = tempfile::tempdir().unwrap();
    let (app, main, dirs, told) = app(&t);
    let [one, two] = [DISPLAY_LABELS[0], DISPLAY_LABELS[1]].map(|l| window(&app, l));
    let d = put(&dirs, None, "One");
    let before = files(&dirs);
    assert_eq!(asks(&main), Json::Null);
    assert!(!dead(&one) && !dead(&two) && !dead(&main));

    let s = show(&main, &d.id, 1);
    assert_eq!(
        (&s["slot"], &s["opened"], &s["round"]),
        (&json!(1), &json!(false), &json!(1))
    );
    assert!(
        dead(&one),
        "from the first moment, before its page has heard"
    );
    assert!(!dead(&two) && !dead(&main), "only that display");
    assert_eq!(asks(&main)["draft"], Json::Null);
    assert_eq!((&asks(&main)["slot"], asks(&two)), (&json!(1), Json::Null));
    let got = asks(&one);
    assert_eq!(
        (&got["round"], &got["draft"]["name"]),
        (&json!(1), &json!("One"))
    );
    // It has this round: not sent again.
    let got = ok(&one, "design_draft_on_display", json!({"round": 1}));
    assert_eq!((&got["round"], &got["draft"]), (&json!(1), &Json::Null));
    // Another display and a paired device's label stop nothing.
    assert_eq!(ok(&two, "design_draft_hide", json!({})), false);
    assert!(
        invoke(
            &two,
            "design_draft_show",
            json!({"req": {"id": d.id, "slot": 2}})
        )
        .is_err()
    );
    assert!(dead(&one));

    // Stopped on the display itself: refused until it has heard that there is nothing.
    assert_eq!(ok(&one, "design_draft_hide", json!({})), true);
    assert_eq!(asks(&main), Json::Null);
    assert!(dead(&one), "its page may still draw the draft");
    assert_eq!(asks(&one), Json::Null);
    assert!(!dead(&one));
    assert_eq!(ok(&main, "design_draft_hide", json!({})), false);
    assert_eq!(files(&dirs), before, "nothing was written anywhere");
    assert_eq!(
        *told.lock().unwrap(),
        [
            json!({"slot": 1, "showing": true}),
            json!({"slot": 1, "showing": false})
        ]
    );
    // A new start of the app knows nothing of it.
    show(&main, &d.id, 1);
    let (_again, main, ..) = self::app(&t);
    assert_eq!(asks(&main), Json::Null);
}

#[test]
fn a_draft_leaves_its_display_when_it_is_over() {
    let t = tempfile::tempdir().unwrap();
    let (app, main, dirs, told) = app(&t);
    let [one, two] = [DISPLAY_LABELS[0], DISPLAY_LABELS[1]].map(|l| window(&app, l));
    let store = Drafts::new(&dirs);
    let last = || told.lock().unwrap().last().cloned().unwrap();
    let off = json!({"slot": 1, "showing": false});

    // Moved to another display: the first one ends, the second one begins.
    let d = put(&dirs, None, "One");
    show(&main, &d.id, 1);
    show(&main, &d.id, 2);
    assert!(dead(&one) && dead(&two));
    assert_eq!((asks(&one), &asks(&two)["id"]), (Json::Null, &json!(d.id)));
    assert!(!dead(&one) && dead(&two));
    show(&main, &d.id, 1);
    assert_eq!(asks(&two), Json::Null);

    // A new round is told; one that cannot be read keeps the draft on.
    told.lock().unwrap().clear();
    put(&dirs, Some(&d.id), "Two");
    crate::draft_display::follow(app.handle());
    crate::draft_display::follow(app.handle());
    assert_eq!(*told.lock().unwrap(), [json!({"slot": 1, "showing": true})]);
    assert_eq!(asks(&one)["draft"]["name"], "Two");
    let file = store.dir().join(format!("{}.json", d.id));
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, "{").unwrap();
    let got = asks(&one);
    assert_eq!(
        (&got["round"], &got["draft"], &got["id"]),
        (&Json::Null, &Json::Null, &json!(d.id))
    );
    std::fs::write(&file, good).unwrap();

    // Discarded by the player, for the round they saw.
    let discard = |round| {
        let a = json!({"id": d.id, "round": round, "state": "discarded"});
        ok(&main, "design_draft_answer", json!({ "req": a }))
    };
    assert_eq!(discard(1), false);
    assert!(asks(&one)["draft"].is_object());
    assert_eq!(discard(2), true);
    assert_eq!((last(), asks(&main)), (off.clone(), Json::Null));
    assert!(dead(&one));
    assert_eq!(asks(&one), Json::Null);
    assert!(!dead(&one));

    // Removed behind the app's back: the display's own question finds it.
    let d = put(&dirs, None, "Three");
    show(&main, &d.id, 1);
    store.remove(&d.id).unwrap();
    assert_eq!(asks(&one), Json::Null);
    assert!(!dead(&one) && last() == off);
    assert_eq!(show(&main, &d.id, 1), Json::Null, "no such draft");

    // The switch off.
    let d = put(&dirs, None, "Four");
    show(&main, &d.id, 1);
    let switch = |on: bool| {
        ok(
            &main,
            "set_mcp_design_drafts",
            json!({"req": {"enabled": on}}),
        )
    };
    switch(false);
    assert_eq!(asks(&one), Json::Null);
    switch(true);
    assert_eq!(asks(&one), Json::Null, "it does not come back by itself");

    // Closed by hand; one opened for a draft is closed after it, unless something goes on it.
    show(&main, &d.id, 1);
    on_window_event(&one.as_ref().window(), &tauri::WindowEvent::Destroyed);
    assert_eq!((asks(&main), last()), (Json::Null, off));
    let three = show(&main, &d.id, 3);
    assert_eq!(three["opened"], true);
    let w = window(&app, DISPLAY_LABELS[2]);
    assert_eq!(
        show(&main, &d.id, 3)["opened"],
        true,
        "shown again: still ours to close"
    );
    assert_eq!(
        ok(&main, "design_draft_hide", json!({"keep_open": true})),
        true
    );
    assert!(app.get_webview_window(DISPLAY_LABELS[2]).is_some());
    assert!(dead(&w));
    assert_eq!(asks(&w), Json::Null);
    assert_eq!(show(&main, &d.id, 3)["opened"], false);
    // It never opened: the mark goes and blocks nothing later.
    drop(w);
    let state = app.state::<DraftDisplay>();
    ok(&main, "design_draft_hide", json!({}));
    assert!(state.shown().is_none());
}

/// What the player's save and discard take is the round they name, however the draft came there.
#[test]
fn going_back_does_not_loosen_the_round_check() {
    let t = tempfile::tempdir().unwrap();
    let b = world(&t);
    let id = put(&b.1, None, "One").id;
    put(&b.1, Some(&id), "Two");
    let back = DesignDraftGoBack {
        id: id.clone(),
        round: 2,
        to: 1,
    };
    assert_eq!(b.design_draft_go_back(back).unwrap().unwrap().round, 3);
    let discard = |round| {
        b.design_draft_answer(DesignDraftAnswer {
            id: id.clone(),
            round,
            state: DraftState::Discarded,
            error: None,
            parts: vec![],
        })
    };
    assert!(!discard(1).unwrap() && !discard(2).unwrap());
    assert!(discard(3).unwrap());
}
