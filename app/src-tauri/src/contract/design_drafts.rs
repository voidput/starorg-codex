//! An assistant's cockpit drafts in contract form (docs/plans/specs/mcp-cockpit-designs.md). The
//! MCP servers write them into the drafts folder (`starorg_mcp::designs::drafts`); the main window
//! reads them here, parses each as an import (TypeScript), shows it and answers. Mirrored in
//! `app/src/lib/contract/designDrafts.ts`.
//!
//! - `design_drafts_get`: whether the switch is on, the drafts that wait (oldest first) and the
//!   pictures asked for. While the switch is on it also starts the folder's watch: one listing of
//!   the folder every [`EVERY`], told to the main window as [`DESIGN_DRAFTS_EVENT`] when something
//!   for the app changed. The watch ends by itself once the switch is off; off, nothing runs and
//!   nothing is read. It also writes the pixels of the monitor the game overlay shows on
//!   (`monitor.json`, [`overlay_monitor`]: no name, no place), for an assistant's overlay.
//! - `design_draft_answer`: what became of one round of a draft, short of saving it. `false`: the
//!   assistant has handed in a newer round, or the draft is gone; nothing was written.
//! - `design_draft_save`: the player's save of the round they saw, `cockpit_layouts_save` and the
//!   answer as one step with the drafts locked (`Drafts::finish`). `null`: that round is no longer
//!   the one that waits; nothing was saved.
//!   A save or a discard also takes the draft off a display ([`crate::draft_display`]).
//! - `design_picture_answer`: a drawing for `design_picture`, or why there is none.
//!
//! The watch also tells which draft's comments changed, without the drafts themselves
//! ([`super::design_draft_live`], where the comments, earlier rounds and the display are).
//!
//! Main window only (the display windows and paired devices are refused by their allowlists).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use starorg_core::config::GameOverlayPrefs;
use starorg_mcp::designs::check::Finding;
use starorg_mcp::designs::drafts::{
    Draft, DraftResult, DraftState, Drafts, Finished, Kind, MonitorSize, Replaces,
};
use starorg_mcp::designs::pictures::{PictureAnswer, PictureRequest};
use starorg_mcp::store::ToolError;
use tauri::Emitter;

use super::cockpit::{
    COCKPIT_LAYOUTS_EVENT, CockpitBackend, CockpitDoc, CockpitLayoutsEvent, CockpitLayoutsSave,
    CockpitLayoutsView,
};
use super::design_draft_live::{
    DESIGN_DRAFT_COMMENTS_EVENT, DesignDraftCommentCounts, DesignDraftCommentsEvent,
    DesignDraftRoundInfo, follow,
};
use super::types::*;
use super::{Backend, BackendState, run};

/// Event for the main window: drafts or pictures changed, or the switch went off; read them again.
pub const DESIGN_DRAFTS_EVENT: &str = "design-drafts";
/// How often the folder is listed while the switch is on: an assistant waits for its picture.
const EVERY: Duration = Duration::from_secs(1);
/// The same while the folder is full of foreign files, which makes a listing long.
const EVERY_CROWDED: Duration = Duration::from_secs(10);

/// One draft that waits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DesignDraft {
    pub id: String,
    pub kind: Kind,
    /// From the document, cleaned; only to show.
    pub name: String,
    /// Unix seconds.
    pub created: u64,
    pub updated: u64,
    pub round: u32,
    /// The player went back: the earlier round this one is a copy of.
    pub restored: Option<u32>,
    /// The kept rounds before this one, newest first.
    pub rounds: Vec<DesignDraftRoundInfo>,
    pub comments: DesignDraftCommentCounts,
    /// An assistant waits for the player's word on this draft now.
    pub waiting: bool,
    /// The player's item it is a change of, and the file revision the assistant read.
    pub replaces: Option<Replaces>,
    /// With `replaces` of a design: the document's own refs (`u0`, `l0`) to the player's items.
    pub own: BTreeMap<String, String>,
    /// This round already has an answer (shown or unreadable).
    pub answered: bool,
    /// The Share file. Untrusted: read it as an import.
    pub document: Json,
}

/// One picture an assistant waits for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DesignPicture {
    pub id: String,
    /// A screen shape; none: the design's own.
    pub shape: Option<String>,
    /// 1 is the first.
    pub page: u32,
    /// The tab open in each place with several panels, 1 the first; none: that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<u32>,
    pub width: u32,
    /// The Share file. Untrusted: read it as an import.
    pub document: Json,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DesignDraftsView {
    /// The player's switch. Off: everything else is empty.
    pub on: bool,
    /// The folder holds so many foreign files that drafts may be missed.
    pub too_many: bool,
    pub drafts: Vec<DesignDraft>,
    pub pictures: Vec<DesignPicture>,
}

/// `design_draft_answer`: what the window made of one round.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftAnswer {
    pub id: String,
    pub round: u32,
    pub state: DraftState,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub parts: Vec<Finding>,
}

/// `design_draft_save`: the document with the draft in it, for the round the player saw.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftSave {
    pub id: String,
    pub round: u32,
    /// The id of the item in `save.doc` that the draft became.
    pub saved_as: String,
    pub save: CockpitLayoutsSave,
}

/// `design_picture_answer`: a PNG as base64, or why there is none.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignPictureAnswer {
    pub id: String,
    #[serde(default)]
    pub png: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

impl From<ToolError> for AppError {
    fn from(e: ToolError) -> Self {
        AppError::new(ErrorCode::Internal, e.0)
    }
}

fn has(doc: &CockpitDoc, kind: Kind, id: &str) -> bool {
    match kind {
        Kind::Design => doc.layouts.iter().any(|l| l["id"] == id),
        Kind::Panel => doc.panels.contains_key(id),
        Kind::Look => doc.looks.contains_key(id),
        Kind::Overlay => doc.overlay_designs.contains_key(id),
    }
}

/// The drafts half of the backend.
pub trait DesignDraftsBackend: CockpitBackend {
    /// The drafts folder while the player's switch is on, read now; else none.
    fn design_drafts_folder(&self) -> Option<Drafts>;

    fn design_drafts_get(&self) -> CmdResult<DesignDraftsView> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(DesignDraftsView::default());
        };
        let mut drafts: Vec<DesignDraft> = folder
            .list()?
            .into_iter()
            .map(|d| view(&folder, d))
            .collect();
        // A new round keeps its place: nothing moves under the mouse.
        drafts.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
        Ok(DesignDraftsView {
            on: true,
            too_many: folder.crowded(),
            drafts,
            pictures: folder.pictures()?.into_iter().map(picture).collect(),
        })
    }

    fn design_draft_answer(&self, a: DesignDraftAnswer) -> CmdResult<bool> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(false);
        };
        if a.state == DraftState::Saved {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "A draft is saved with design_draft_save.",
            ));
        }
        let Some(d) = folder.read(&a.id)? else {
            return Ok(false);
        };
        Ok(folder.write_result(DraftResult {
            round: a.round,
            error: a.error,
            parts: a.parts,
            ..DraftResult::new(&d, a.state)
        })?)
    }

    fn design_draft_save(&self, a: DesignDraftSave) -> CmdResult<Option<CockpitLayoutsView>> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(None);
        };
        let r = folder.finish(&a.id, a.round, |d| {
            if !has(&a.save.doc, d.kind, &a.saved_as) {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "The document to save does not hold the draft.",
                ));
            }
            Ok((self.cockpit_layouts_save(a.save)?, a.saved_as))
        })?;
        Ok(match r {
            Finished::Saved(v) => Some(v),
            Finished::Moved => None,
        })
    }

    fn design_picture_answer(&self, a: DesignPictureAnswer) -> CmdResult<bool> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(false);
        };
        Ok(folder.answer_picture(PictureAnswer::new(&a.id, a.png, a.error))?)
    }
}

pub(super) fn view(folder: &Drafts, d: Draft) -> DesignDraft {
    let answered = matches!(folder.result(&d.id), Ok(Some(r)) if r.round == d.round);
    let comments = folder.comments(&d.id).unwrap_or_default();
    DesignDraft {
        answered,
        rounds: folder.rounds(&d).into_iter().map(Into::into).collect(),
        comments: DesignDraftCommentCounts::of(&comments.list),
        waiting: folder.waited_for(&d.id),
        ..DesignDraft::bare(d)
    }
}

impl DesignDraft {
    /// The draft alone, without what the folder says about it.
    pub(super) fn bare(d: Draft) -> Self {
        Self {
            answered: false,
            rounds: Vec::new(),
            comments: DesignDraftCommentCounts::default(),
            waiting: false,
            id: d.id,
            kind: d.kind,
            name: d.name,
            created: d.created,
            updated: d.updated,
            round: d.round,
            restored: d.restored,
            replaces: d.replaces,
            own: d.own,
            document: d.document,
        }
    }
}

fn picture(r: PictureRequest) -> DesignPicture {
    DesignPicture {
        id: r.id,
        shape: r.shape,
        page: r.page,
        tab: r.tab,
        width: r.width,
        document: r.document,
    }
}

/// Whether the folder's watch runs (one for the app).
#[derive(Default)]
pub struct DraftsWatch(Arc<Mutex<bool>>);

/// What the watch tells.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    /// A draft, a round, a picture, or the switch went off.
    Drafts,
    /// The comments of this draft, or whether an assistant waits for them.
    Comments(String),
}

/// How the folder looked last.
struct Seen {
    drafts: u64,
    comments: BTreeMap<String, u64>,
}

impl Seen {
    fn now(folder: &Drafts) -> Self {
        Self {
            drafts: folder.stamp(),
            comments: folder.comment_stamps(),
        }
    }

    /// What is different in `now`.
    fn changes(&self, now: &Self) -> Vec<Change> {
        let ids: std::collections::BTreeSet<&String> =
            self.comments.keys().chain(now.comments.keys()).collect();
        let comments = ids
            .into_iter()
            .filter(|id| self.comments.get(*id) != now.comments.get(*id))
            .map(|id| Change::Comments(id.clone()));
        (self.drafts != now.drafts)
            .then_some(Change::Drafts)
            .into_iter()
            .chain(comments)
            .collect()
    }
}

impl DraftsWatch {
    /// Starts the watch when it is not running and the switch is on. `tell` is called on every
    /// change from now on, and once when the switch went off.
    fn start(&self, b: &Arc<dyn Backend>, every: Duration, tell: impl Fn(Change) + Send + 'static) {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if *running {
            return;
        }
        let Some(folder) = b.design_drafts_folder() else {
            return;
        };
        let seen = Seen::now(&folder);
        let flag = self.0.clone();
        let b: Weak<dyn Backend> = Arc::downgrade(b);
        *running = std::thread::Builder::new()
            .name("starorg-design-drafts".into())
            .spawn(move || {
                let folder = || b.upgrade()?.design_drafts_folder();
                watch(&folder, &flag, every, seen, &tell);
                tell(Change::Drafts);
            })
            .is_ok();
    }
}

/// Until the switch is off or the app ends.
fn watch(
    folder: &dyn Fn() -> Option<Drafts>,
    running: &Mutex<bool>,
    every: Duration,
    mut seen: Seen,
    tell: &dyn Fn(Change),
) {
    let mut wait = every;
    loop {
        std::thread::sleep(wait);
        let folder = {
            // Under the lock, so a switch turned on again just now finds either a watch that goes
            // on or none.
            let mut running = running.lock().unwrap_or_else(PoisonError::into_inner);
            match folder() {
                Some(f) => f,
                None => {
                    *running = false;
                    return;
                }
            }
        };
        let now = Seen::now(&folder);
        wait = if folder.crowded() {
            every.max(EVERY_CROWDED)
        } else {
            every
        };
        for c in seen.changes(&now) {
            tell(c);
        }
        seen = now;
    }
}

/// A monitor as [`overlay_monitor`] looks at it: its name, its corner in physical px (as the game
/// overlay's settings keep it), its real pixels.
pub struct MonitorSeen {
    pub name: Option<String>,
    pub at: (i64, i64),
    pub pixels: (u32, u32),
}

/// The monitor the game overlay shows on, as the game overlay finds it: the chosen one by name and
/// corner (or the only one of that name), else the main one, else the first.
pub fn overlay_monitor(
    prefs: &GameOverlayPrefs,
    seen: &[MonitorSeen],
    main: Option<usize>,
) -> Option<MonitorSize> {
    let chosen = prefs.monitor_at().and_then(|at| {
        let same = |m: &&MonitorSeen| m.name == prefs.monitor_name;
        let mut named = seen
            .iter()
            .filter(same)
            .filter(|_| prefs.monitor_name.is_some());
        let only = named.next().filter(|_| named.next().is_none());
        seen.iter().filter(same).find(|m| m.at == at).or(only)
    });
    let (m, chosen) = match chosen {
        Some(m) => (m, true),
        None => (main.and_then(|i| seen.get(i)).or(seen.first())?, false),
    };
    Some(MonitorSize {
        w: m.pixels.0,
        h: m.pixels.1,
        chosen,
    })
}

/// Reads the drafts, and watches the folder from then on while the switch is on.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_drafts_get<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    watch: tauri::State<'_, DraftsWatch>,
) -> CmdResult<DesignDraftsView> {
    let now = crate::main_monitor::now(&app);
    let seen: Vec<MonitorSeen> = now
        .list
        .iter()
        .zip(&now.pixels)
        .map(|(m, px)| MonitorSeen {
            name: crate::display::monitor_name(m),
            at: (i64::from(m.position().x), i64::from(m.position().y)),
            pixels: *px,
        })
        .collect();
    let main = now.main;
    // Before the folder is read: what changes in between is told.
    watch.start(&state.0, EVERY, move |c| match c {
        Change::Drafts => {
            let _ = app.emit_to("main", DESIGN_DRAFTS_EVENT, ());
            crate::draft_display::follow(&app);
        }
        Change::Comments(id) => {
            let e = DesignDraftCommentsEvent { id };
            let _ = app.emit_to("main", DESIGN_DRAFT_COMMENTS_EVENT, e);
        }
    });
    run(&state, move |b| {
        if let Some(folder) = b.design_drafts_folder()
            && let Some(m) = overlay_monitor(&b.game_overlay_prefs(), &seen, main)
        {
            // An assistant then asks the player; nothing else depends on it.
            let _ = folder.put_monitor(m);
        }
        b.design_drafts_get()
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_answer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: DesignDraftAnswer,
) -> CmdResult<bool> {
    let over = req.state == DraftState::Discarded;
    let r = run(&state, move |b| b.design_draft_answer(req)).await;
    if over {
        follow(app).await;
    }
    r
}

/// Saves, then tells every window, as `cockpit_layouts_save` does.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_save<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: DesignDraftSave,
) -> CmdResult<Option<CockpitLayoutsView>> {
    let r = run(&state, move |b| b.design_draft_save(req)).await;
    if let Ok(Some(v)) = &r {
        let _ = app.emit(
            COCKPIT_LAYOUTS_EVENT,
            CockpitLayoutsEvent {
                from: window.label().to_owned(),
                rev: v.doc.rev,
            },
        );
        follow(app).await;
    }
    r
}

#[tauri::command(rename_all = "snake_case")]
pub async fn design_picture_answer(
    state: tauri::State<'_, BackendState>,
    req: DesignPictureAnswer,
) -> CmdResult<bool> {
    run(&state, move |b| b.design_picture_answer(req)).await
}

/// Command names, in handler order (the TS side's `DESIGN_DRAFT_COMMANDS` matches).
pub const DESIGN_DRAFT_COMMAND_NAMES: &[&str] = &[
    "design_drafts_get",
    "design_draft_answer",
    "design_draft_save",
    "design_picture_answer",
];

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::contract::mock::MockBackend;
    use serde_json::json;

    /// `samples.gen.json`: off (the mock), and one draft of a change with one picture.
    pub(crate) fn design_draft_samples() -> Vec<(&'static str, Json)> {
        let off = MockBackend::default().design_drafts_get().unwrap();
        let document = json!({"format": "starorg-codex-layout", "version": 1, "kind": "look", "name": "Night shift", "looks": [{}]});
        let on = DesignDraftsView {
            on: true,
            too_many: false,
            drafts: vec![DesignDraft {
                id: "draft-00112233445566aa".into(),
                kind: Kind::Look,
                name: "Night shift".into(),
                created: 1_767_000_000,
                updated: 1_767_000_060,
                round: 2,
                restored: None,
                rounds: vec![DesignDraftRoundInfo {
                    round: 1,
                    updated: 1_767_000_000,
                    name: "Night".into(),
                }],
                comments: DesignDraftCommentCounts {
                    open: 1,
                    seen: 1,
                    answered: 1,
                },
                waiting: true,
                replaces: Some(Replaces {
                    id: "look-1".into(),
                    rev: 3,
                }),
                own: BTreeMap::from([("l0".into(), "look-1".into())]),
                answered: true,
                document: document.clone(),
            }],
            pictures: vec![DesignPicture {
                id: "picture-00112233445566bb".into(),
                shape: Some("wide".into()),
                page: 1,
                tab: None,
                width: 960,
                document,
            }],
        };
        vec![
            ("design_drafts_get", json!(off)),
            ("design_drafts_waiting", json!(on)),
            ("design_draft_answer", json!(false)),
            ("design_draft_save", Json::Null),
            ("design_picture_answer", json!(false)),
            ("design_drafts_event", json!(DESIGN_DRAFTS_EVENT)),
        ]
    }

    #[test]
    fn ts_mirror_lists_every_variant_and_command() {
        use super::super::tests::{app_src, names, ts_union};
        let ts = std::fs::read_to_string(app_src().join("designDrafts.ts"))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(ts_union(&ts, "DesignDraftKind"), names(&Kind::ALL));
        assert_eq!(
            ts_union(&ts, "DesignDraftState"),
            names(&[
                DraftState::Shown,
                DraftState::Unreadable,
                DraftState::Saved,
                DraftState::Discarded,
            ])
        );
        let list = DESIGN_DRAFT_COMMAND_NAMES
            .iter()
            .map(|n| format!("  '{n}',\n"))
            .collect::<String>();
        assert!(ts.contains(&format!("export const DESIGN_DRAFT_COMMANDS = [\n{list}]")));
        assert!(ts.contains(&format!("DESIGN_DRAFTS_EVENT = '{DESIGN_DRAFTS_EVENT}'")));
        assert!(ts.contains(&format!(
            "PICTURE_MAX_SIDE = {};",
            starorg_mcp::designs::pictures::MAX_SIDE
        )));
        assert!(ts.contains(&format!(
            "PICTURE_MAX_CHARS = {};",
            starorg_mcp::designs::pictures::MAX_PNG_CHARS
        )));
        for n in DESIGN_DRAFT_COMMAND_NAMES {
            assert!(super::super::COMMAND_NAMES.contains(n), "{n}");
        }
    }

    /// The mock's document with a real drafts folder.
    pub(crate) struct WithFolder(
        MockBackend,
        pub(crate) starorg_core::appdirs::AppDirs,
        pub(crate) Mutex<bool>,
    );

    impl CockpitBackend for WithFolder {
        fn cockpit_store(&self) -> super::super::cockpit::CockpitStore<'_> {
            self.0.cockpit_store()
        }
    }

    impl DesignDraftsBackend for WithFolder {
        fn design_drafts_folder(&self) -> Option<Drafts> {
            self.2.lock().unwrap().then(|| Drafts::new(&self.1))
        }
    }

    fn put(b: &WithFolder, id: Option<String>) -> Draft {
        Drafts::new(&b.1)
            .put(starorg_mcp::designs::drafts::NewDraft {
                id,
                round: None,
                kind: Kind::Look,
                name: "Night".into(),
                replaces: None,
                own: BTreeMap::new(),
                found: vec![],
                document: json!({"format": "starorg-codex-layout"}),
            })
            .unwrap()
    }

    pub(crate) fn world(t: &tempfile::TempDir) -> WithFolder {
        WithFolder(
            MockBackend::default(),
            starorg_core::appdirs::AppDirs::under(t.path()),
            Mutex::new(true),
        )
    }

    fn save_of(b: &WithFolder, d: &Draft, round: u32) -> DesignDraftSave {
        let mut doc = b.cockpit_layouts_get().unwrap().doc;
        let base_rev = doc.rev;
        doc.looks
            .insert("look-new".into(), json!({"name": "Night"}));
        DesignDraftSave {
            id: d.id.clone(),
            round,
            saved_as: "look-new".into(),
            save: CockpitLayoutsSave { doc, base_rev },
        }
    }

    #[test]
    fn only_the_round_the_player_saw_is_saved() {
        let t = tempfile::tempdir().unwrap();
        let b = world(&t);
        let d = put(&b, None);
        let v = b.design_drafts_get().unwrap();
        assert!(v.on && !v.too_many && !v.drafts[0].answered);
        assert_eq!((v.drafts[0].round, v.drafts[0].kind), (1, Kind::Look));
        let shown = |round| DesignDraftAnswer {
            id: d.id.clone(),
            round,
            state: DraftState::Shown,
            error: None,
            parts: vec![],
        };
        assert!(b.design_draft_answer(shown(1)).unwrap());
        assert!(b.design_drafts_get().unwrap().drafts[0].answered);
        // A newer round came in: neither an answer nor a save of the old one counts.
        put(&b, Some(d.id.clone()));
        assert!(!b.design_drafts_get().unwrap().drafts[0].answered);
        assert!(!b.design_draft_answer(shown(1)).unwrap());
        assert_eq!(b.design_draft_save(save_of(&b, &d, 1)).unwrap(), None);
        assert_eq!(b.cockpit_layouts_get().unwrap().doc.rev, 0);
        // A save the layouts refuse leaves the draft, and one without the draft in it is refused.
        let mut stale = save_of(&b, &d, 2);
        stale.save.base_rev = 9;
        assert_eq!(
            b.design_draft_save(stale).unwrap_err().code,
            ErrorCode::Stale
        );
        let mut other = save_of(&b, &d, 2);
        other.saved_as = "look-other".into();
        assert!(b.design_draft_save(other).is_err());
        let mut saved = shown(2);
        saved.state = DraftState::Saved;
        assert!(b.design_draft_answer(saved).is_err());
        assert_eq!(b.design_drafts_get().unwrap().drafts.len(), 1);

        let v = b.design_draft_save(save_of(&b, &d, 2)).unwrap().unwrap();
        assert_eq!(v.doc.rev, 1);
        assert!(b.design_drafts_get().unwrap().drafts.is_empty());
        assert_eq!(b.design_draft_save(save_of(&b, &d, 2)).unwrap(), None);
        // Off: nothing is read, nothing is taken.
        *b.2.lock().unwrap() = false;
        assert_eq!(b.design_drafts_get().unwrap(), DesignDraftsView::default());
        assert!(!b.design_draft_answer(shown(2)).unwrap());
    }

    #[test]
    fn drafts_keep_their_place_when_a_new_round_comes() {
        let t = tempfile::tempdir().unwrap();
        let b = world(&t);
        for _ in 0..3 {
            put(&b, None);
        }
        let ids = || -> Vec<String> {
            let v = b.design_drafts_get().unwrap();
            v.drafts.into_iter().map(|d| d.id).collect()
        };
        let before = ids();
        put(&b, Some(before[0].clone()));
        assert_eq!(ids(), before);
    }

    #[test]
    fn the_watch_tells_of_changes_and_ends_with_the_switch() {
        let t = tempfile::tempdir().unwrap();
        let b = world(&t);
        let on = Mutex::new(true);
        let folder = || on.lock().unwrap().then(|| Drafts::new(&b.1));
        let running = Mutex::new(true);
        let told = std::sync::atomic::AtomicUsize::new(0);
        let count = || told.load(std::sync::atomic::Ordering::SeqCst);
        let seen = Seen::now(&Drafts::new(&b.1));
        let comments = Mutex::new(Vec::new());
        let wait_for = |n| {
            for _ in 0..500 {
                if count() >= n {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("told {} times, not {n}", count());
        };
        std::thread::scope(|s| {
            let tell = |c| match c {
                Change::Drafts => {
                    told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                Change::Comments(id) => comments.lock().unwrap().push(id),
            };
            let (running, folder) = (&running, &folder);
            let h = s.spawn(move || watch(folder, running, Duration::from_millis(10), seen, &tell));
            std::thread::sleep(Duration::from_millis(80));
            assert_eq!(count(), 0, "quiet while nothing changes");
            let d = put(&b, None);
            wait_for(1);
            // A comment is told by its draft, and sends no drafts again.
            let say = |text: &str| {
                let n = starorg_mcp::designs::comments::NewComment {
                    comment: None,
                    round: 1,
                    on: starorg_mcp::designs::comments::On::all(),
                    text: text.into(),
                };
                Drafts::new(&b.1).put_comment(&d.id, n).unwrap().unwrap()
            };
            say("Bigger");
            let until = std::time::Instant::now() + Duration::from_secs(5);
            while comments.lock().unwrap().is_empty() {
                assert!(std::time::Instant::now() < until, "comments are told");
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(*comments.lock().unwrap(), std::slice::from_ref(&d.id));
            assert_eq!(count(), 1);
            put(&b, Some(d.id));
            wait_for(2);
            *on.lock().unwrap() = false;
            h.join().unwrap();
            assert!(!*running.lock().unwrap(), "can be started again");
        });
    }

    #[test]
    fn the_monitor_for_an_assistant_is_the_game_overlays_with_no_name() {
        let seen = [
            MonitorSeen {
                name: Some("DELL U2723QE".into()),
                at: (0, 0),
                pixels: (3840, 2160),
            },
            MonitorSeen {
                name: Some("LG 45GR95QE".into()),
                at: (3840, 0),
                pixels: (5120, 2160),
            },
            MonitorSeen {
                name: Some("LG 45GR95QE".into()),
                at: (8960, 0),
                pixels: (3440, 1440),
            },
        ];
        let mut p = GameOverlayPrefs::default();
        let size = |w, h, chosen| Some(MonitorSize { w, h, chosen });
        // Nothing chosen: the main one; without a main one, the first.
        assert_eq!(overlay_monitor(&p, &seen, Some(1)), size(5120, 2160, false));
        assert_eq!(overlay_monitor(&p, &seen, None), size(3840, 2160, false));
        // Chosen by name and corner; two of one model differ by their corner.
        (p.monitor_name, p.monitor_x, p.monitor_y) =
            (Some("LG 45GR95QE".into()), Some(8960), Some(0));
        assert_eq!(overlay_monitor(&p, &seen, Some(0)), size(3440, 1440, true));
        // Moved, and two of that name: the main one, as the game overlay does.
        p.monitor_x = Some(1);
        assert_eq!(overlay_monitor(&p, &seen, Some(0)), size(3840, 2160, false));
        // Moved, and the only one of its name: still that one.
        (p.monitor_name, p.monitor_x) = (Some("DELL U2723QE".into()), Some(7));
        assert_eq!(overlay_monitor(&p, &seen, Some(1)), size(3840, 2160, true));
        assert_eq!(overlay_monitor(&p, &[], Some(0)), None);
        // What goes into the folder: the pixels and whether it was chosen, nothing else.
        let t = tempfile::tempdir().unwrap();
        let dirs = starorg_core::appdirs::AppDirs::under(t.path());
        let folder = Drafts::new(&dirs);
        folder.put_monitor(size(5120, 2160, true).unwrap()).unwrap();
        let text = std::fs::read_to_string(folder.dir().join("monitor.json")).unwrap();
        assert_eq!(text, r#"{"w":5120,"h":2160,"chosen":true}"#);
    }

    #[test]
    fn only_the_main_window_reads_and_answers_drafts() {
        for n in DESIGN_DRAFT_COMMAND_NAMES {
            for w in crate::display::DISPLAY_LABELS {
                assert!(!crate::display::display_may_call(w, n), "{w} {n}");
            }
            assert!(crate::display::display_may_call("main", n));
            assert!(!crate::lan::project::REMOTE_SERVED.contains(n), "{n}");
        }
    }
}
