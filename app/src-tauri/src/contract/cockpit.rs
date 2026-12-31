//! The cockpit layouts file in contract form (docs/plans/specs/telemetry-interactive-cockpit.md
//! section 5, "Storage"; docs/plans/specs/v2-panel-designer.md section 6): the user's panels,
//! looks and layouts in `cockpit-layouts.json` beside `app.json` in the app's config folder,
//! owned by Rust. Mirrored in `app/src/lib/contract/cockpit.ts`.
//!
//! - `cockpit_layouts_get` reads it: no file is an empty document at `rev` 0 (`state: none`); a
//!   file made by a newer version is not read (`newer`) and never written over; a file that is
//!   not a document of this shape, or over the size cap, reads as empty (`damaged`) and is kept
//!   beside it as `cockpit-layouts.damaged-<unix ms>.json` by the next save (every earlier copy
//!   kept too).
//! - `cockpit_layouts_save { doc, base_rev }` writes it atomically (the same write as `app.json`,
//!   `fsutil::write_json`) with `rev = base_rev + 1`, and refuses (`stale`) when the file's
//!   `rev` is not `base_rev`: another window saved in between. It tells every window
//!   ([`COCKPIT_LAYOUTS_EVENT`]).
//! - Rust checks the envelope and the caps only: `v`, ids, counts, each panel and look an
//!   object, 1 MiB at most as written. The content is rebuilt by allowlist in TypeScript on
//!   every load (`parsePanel`, `parseLook` with `source: 'stored'`), so a hand-edited file can
//!   never bring more than a panel document may hold.
//! - The file holds panel positions, element bindings (signal ids), action names and colours:
//!   nothing about the player. The display window may read it; only the main window saves.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use tauri::Emitter;

use super::types::*;
use super::{BackendState, run};

/// The file's name, in the app's config folder beside `app.json`.
pub const COCKPIT_LAYOUTS_FILE: &str = "cockpit-layouts.json";
/// Where a damaged file is kept when a save replaces it: this prefix, the time in Unix ms, a
/// counter when that name is taken, then `.json`. Earlier copies are never replaced.
pub const COCKPIT_LAYOUTS_DAMAGED: &str = "cockpit-layouts.damaged";
/// Largest document, as written (and largest file read).
pub const COCKPIT_LAYOUTS_MAX_BYTES: usize = 1024 * 1024;
/// The document version this build reads and writes.
pub const COCKPIT_DOC_VERSION: u32 = 1;
pub const MAX_PANELS: usize = 256;
pub const MAX_LOOKS: usize = 64;
/// As the cockpit spec's import cap (8.2).
pub const MAX_LAYOUTS: usize = 16;
pub const MAX_ID_CHARS: usize = 64;

/// Event name of [`CockpitLayoutsEvent`]: a window saved the file; the others read it again.
pub const COCKPIT_LAYOUTS_EVENT: &str = "cockpit-layouts";

/// The document: `{ v: 1, rev, panels, looks, layouts }`. Panel and look bodies are kept as
/// JSON objects; TypeScript rebuilds them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CockpitDoc {
    pub v: u32,
    pub rev: u64,
    #[serde(default)]
    pub panels: BTreeMap<String, Json>,
    #[serde(default)]
    pub looks: BTreeMap<String, Json>,
    #[serde(default)]
    pub layouts: Vec<Json>,
    /// Panel overlay sources by slot (`panel-1`..`panel-8`; docs/plans/specs/v2-panel-designer.md
    /// 7): `{ name, panel, look, w, h, crime_stat, teammates }`, served by the stream overlay
    /// (crate::overlay::panels) only while its switch is on.
    #[serde(default)]
    pub overlays: BTreeMap<String, Json>,
    /// Overlay designs by slot (`overlay-1`..`overlay-8`; docs/plans/specs/overlay-designer.md),
    /// served by the stream overlay (crate::overlay::designs) only while its switch is on. A field
    /// of its own: a version without it leaves it out, where a slot it does not know in `overlays`
    /// would read as a damaged file.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overlay_designs: BTreeMap<String, Json>,
    /// What the last Replace of an assistant's draft wrote over, so the player can bring it back
    /// (docs/plans/specs/mcp-cockpit-designs.md). In this file, so one write does both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Json>,
    /// The header row above every page (docs/plans/specs/cockpit-controls.md, 2):
    /// `{ default?: panel id, by_window?: { [window]: panel id | null } }`. One panel for all
    /// displays; a window named in `by_window` has its own, or none (`null`). Absent: no header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Json>,
}

/// The panel a window's header names (`"device"`: a paired device), whether or not it is there.
pub fn header_ref<'a>(doc: &'a CockpitDoc, window: &str) -> Option<&'a str> {
    let h = doc.headers.as_ref()?;
    match h.get("by_window").and_then(|w| w.get(window)) {
        Some(own) => own.as_str(),
        None => h.get("default").and_then(Json::as_str),
    }
}

impl CockpitDoc {
    pub fn empty() -> CockpitDoc {
        CockpitDoc {
            v: COCKPIT_DOC_VERSION,
            rev: 0,
            panels: BTreeMap::new(),
            looks: BTreeMap::new(),
            layouts: Vec::new(),
            overlays: BTreeMap::new(),
            overlay_designs: BTreeMap::new(),
            before: None,
            headers: None,
        }
    }
}

/// What was found on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CockpitFileState {
    /// No file yet: the empty document.
    None,
    Ok,
    /// Made by a newer version: not read, never written over.
    Newer,
    /// Not a document of this shape, or over the cap: read as empty; a save keeps a copy.
    Damaged,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CockpitLayoutsView {
    pub doc: CockpitDoc,
    pub state: CockpitFileState,
}

/// `cockpit_layouts_save`: the whole document and the `rev` it was made from. `doc.rev` is
/// ignored; the saved one is `base_rev + 1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CockpitLayoutsSave {
    pub doc: CockpitDoc,
    pub base_rev: u64,
}

/// [`COCKPIT_LAYOUTS_EVENT`]'s payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CockpitLayoutsEvent {
    /// The label of the window that saved.
    pub from: String,
    pub rev: u64,
}

/// Where the document lives: the file (real backend) or memory (the mock).
pub enum CockpitStore<'a> {
    File(PathBuf),
    Memory(&'a Mutex<Option<Vec<u8>>>),
}

/// The layouts half of the backend.
pub trait CockpitBackend {
    fn cockpit_store(&self) -> CockpitStore<'_>;

    fn cockpit_layouts_get(&self) -> CmdResult<CockpitLayoutsView> {
        // The lock is for the bytes only: a save does not wait while they are parsed.
        let found = {
            let _g = SAVES.lock().unwrap_or_else(PoisonError::into_inner);
            read_bytes(&self.cockpit_store())?
        };
        Ok(view_of(found).0)
    }

    fn cockpit_layouts_save(&self, req: CockpitLayoutsSave) -> CmdResult<CockpitLayoutsView> {
        let _g = SAVES.lock().unwrap_or_else(PoisonError::into_inner);
        save(&self.cockpit_store(), req)
    }
}

/// One save (or read) at a time in this process, so a `base_rev` check and its write are one
/// step.
static SAVES: Mutex<()> = Mutex::new(());

fn invalid(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, msg)
}

fn io(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Internal, e.to_string())
}

/// An id: 1 to 64 of `a-z A-Z 0-9 _ -`.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_CHARS
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The envelope and caps of a document (not its content).
pub fn check_envelope(doc: &CockpitDoc) -> Result<(), AppError> {
    if doc.v != COCKPIT_DOC_VERSION {
        return Err(invalid(format!(
            "Cockpit layouts version {} cannot be saved by this version (it writes {COCKPIT_DOC_VERSION}).",
            doc.v
        )));
    }
    for (what, map, cap) in [
        ("panels", &doc.panels, MAX_PANELS),
        ("looks", &doc.looks, MAX_LOOKS),
    ] {
        if map.len() > cap {
            return Err(invalid(format!("At most {cap} {what} can be saved.")));
        }
        for (id, body) in map {
            if !valid_id(id) {
                return Err(invalid(format!("Not an id for {what}: {:?}", short(id))));
            }
            if !body.is_object() {
                return Err(invalid(format!("{what}.{id} is not an object.")));
            }
        }
    }
    if doc.layouts.len() > MAX_LAYOUTS {
        return Err(invalid(format!(
            "At most {MAX_LAYOUTS} layouts can be saved."
        )));
    }
    if doc.layouts.iter().any(|l| !l.is_object()) {
        return Err(invalid("Each layout is an object."));
    }
    if doc.before.as_ref().is_some_and(|b| !b.is_object()) {
        return Err(invalid("before is not an object."));
    }
    if doc.headers.as_ref().is_some_and(|h| !h.is_object()) {
        return Err(invalid("headers is not an object."));
    }
    for (id, body) in &doc.overlays {
        if !crate::designer::panel_overlay::is_panel_slot(id) {
            return Err(invalid(format!(
                "Not a panel overlay slot: {:?}",
                short(id)
            )));
        }
        if !body.is_object() {
            return Err(invalid(format!("overlays.{id} is not an object.")));
        }
    }
    for (id, body) in &doc.overlay_designs {
        if !crate::designer::overlay_design::is_design_slot(id) {
            return Err(invalid(format!(
                "Not an overlay design slot: {:?}",
                short(id)
            )));
        }
        if !body.is_object() {
            return Err(invalid(format!("overlay_designs.{id} is not an object.")));
        }
    }
    Ok(())
}

fn short(s: &str) -> String {
    s.chars().take(24).collect()
}

/// Bytes as found: a document of this version, a newer one, or damaged.
fn parse(bytes: &[u8]) -> (CockpitDoc, CockpitFileState) {
    let Ok(raw) = serde_json::from_slice::<Json>(bytes) else {
        return (CockpitDoc::empty(), CockpitFileState::Damaged);
    };
    match raw.get("v").and_then(Json::as_u64) {
        Some(v) if v > u64::from(COCKPIT_DOC_VERSION) => {
            return (CockpitDoc::empty(), CockpitFileState::Newer);
        }
        Some(v) if v == u64::from(COCKPIT_DOC_VERSION) => {}
        _ => return (CockpitDoc::empty(), CockpitFileState::Damaged),
    }
    match serde_json::from_value::<CockpitDoc>(raw) {
        Ok(doc) if check_envelope(&doc).is_ok() => (doc, CockpitFileState::Ok),
        _ => (CockpitDoc::empty(), CockpitFileState::Damaged),
    }
}

/// What the store holds.
enum Found {
    Nothing,
    Bytes(Vec<u8>),
    /// A file over the cap, not read.
    TooLarge,
}

fn read_bytes(store: &CockpitStore<'_>) -> CmdResult<Found> {
    let bytes = match store {
        CockpitStore::File(path) => {
            match starorg_core::fsutil::read_limited(path, COCKPIT_LAYOUTS_MAX_BYTES as u64) {
                Ok(b) => b,
                // Over the cap: as damaged.
                Err(e) if e.kind() == std::io::ErrorKind::Other && path.exists() => {
                    return Ok(Found::TooLarge);
                }
                Err(e) => return Err(io(e)),
            }
        }
        CockpitStore::Memory(m) => m.lock().unwrap_or_else(PoisonError::into_inner).clone(),
    };
    Ok(match bytes {
        None => Found::Nothing,
        Some(b) if b.len() > COCKPIT_LAYOUTS_MAX_BYTES => Found::TooLarge,
        Some(b) => Found::Bytes(b),
    })
}

/// The view, and whether the file is damaged (kept by the next save).
fn view_of(found: Found) -> (CockpitLayoutsView, bool) {
    let (doc, state) = match found {
        Found::Nothing => (CockpitDoc::empty(), CockpitFileState::None),
        Found::TooLarge => (CockpitDoc::empty(), CockpitFileState::Damaged),
        Found::Bytes(b) => parse(&b),
    };
    (
        CockpitLayoutsView { doc, state },
        state == CockpitFileState::Damaged,
    )
}

fn read_view(store: &CockpitStore<'_>) -> CmdResult<(CockpitLayoutsView, bool)> {
    Ok(view_of(read_bytes(store)?))
}

fn save(store: &CockpitStore<'_>, req: CockpitLayoutsSave) -> CmdResult<CockpitLayoutsView> {
    let (now, damaged) = read_view(store)?;
    if now.state == CockpitFileState::Newer {
        return Err(AppError::new(
            ErrorCode::NeedsDecision,
            "The cockpit layouts file was made by a newer version of the app; this version does not write over it.",
        ));
    }
    if now.doc.rev != req.base_rev {
        return Err(AppError::new(
            ErrorCode::Stale,
            format!(
                "The cockpit layouts changed in another window (now revision {}, this edit started from {}). Load them again and redo the change.",
                now.doc.rev, req.base_rev
            ),
        ));
    }
    let mut doc = req.doc;
    check_envelope(&doc)?;
    doc.rev = req.base_rev.saturating_add(1);
    let bytes = serde_json::to_vec_pretty(&doc).map_err(io)?;
    if bytes.len() > COCKPIT_LAYOUTS_MAX_BYTES {
        return Err(invalid(format!(
            "The cockpit layouts would take {} KiB; at most {} KiB can be saved.",
            bytes.len().div_ceil(1024),
            COCKPIT_LAYOUTS_MAX_BYTES / 1024
        )));
    }
    match store {
        CockpitStore::File(path) => {
            if damaged {
                keep_aside(path, COCKPIT_LAYOUTS_DAMAGED)?;
            }
            starorg_core::fsutil::write_atomic(path, &bytes).map_err(io)?;
        }
        CockpitStore::Memory(m) => {
            *m.lock().unwrap_or_else(PoisonError::into_inner) = Some(bytes);
        }
    }
    Ok(CockpitLayoutsView {
        doc,
        state: CockpitFileState::Ok,
    })
}

/// The damaged file moved aside under a name of its own (an earlier copy is never replaced).
pub(super) fn keep_aside(path: &Path, prefix: &str) -> CmdResult<()> {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let aside = (0..1000u32)
        .map(|n| {
            let name = if n == 0 {
                format!("{prefix}-{ms}.json")
            } else {
                format!("{prefix}-{ms}-{n}.json")
            };
            path.with_file_name(name)
        })
        .find(|p| !p.exists())
        .ok_or_else(|| io("too many damaged copies with the same time"))?;
    match std::fs::rename(path, &aside) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(e)),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cockpit_layouts_get(
    state: tauri::State<'_, BackendState>,
) -> CmdResult<CockpitLayoutsView> {
    run(&state, move |b| b.cockpit_layouts_get()).await
}

/// Saves, then tells every window.
#[tauri::command(rename_all = "snake_case")]
pub async fn cockpit_layouts_save<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: CockpitLayoutsSave,
) -> CmdResult<CockpitLayoutsView> {
    let r = run(&state, move |b| b.cockpit_layouts_save(req)).await;
    if let Ok(v) = &r {
        let _ = app.emit(
            COCKPIT_LAYOUTS_EVENT,
            CockpitLayoutsEvent {
                from: window.label().to_owned(),
                rev: v.doc.rev,
            },
        );
    }
    r
}

/// Command names, in handler order (the TS side's `COCKPIT_COMMANDS` matches).
pub const COCKPIT_COMMAND_NAMES: &[&str] = &["cockpit_layouts_get", "cockpit_layouts_save"];

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::contract::mock::MockBackend;
    use serde_json::json;

    fn panel() -> Json {
        json!({"format": "starorg-codex-panel", "version": 1, "name": "Speed", "size": {"default": [6, 4]}, "elements": []})
    }

    fn doc_with(panels: usize) -> CockpitDoc {
        let mut d = CockpitDoc::empty();
        for i in 0..panels {
            d.panels.insert(format!("p{i}"), panel());
        }
        d
    }

    fn save_req(doc: CockpitDoc, base_rev: u64) -> CockpitLayoutsSave {
        CockpitLayoutsSave { doc, base_rev }
    }

    fn file_store() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join(COCKPIT_LAYOUTS_FILE);
        (dir, path)
    }

    /// The MCP server reads this file in every version of the app that ships with it.
    #[test]
    fn the_mcp_server_reads_the_file_as_the_app_writes_it() {
        use starorg_mcp::designs::drafts::Kind;
        use starorg_mcp::designs::layouts::{self, Layouts, State};
        assert_eq!(layouts::FILE, COCKPIT_LAYOUTS_FILE);
        assert_eq!(layouts::MAX_BYTES, COCKPIT_LAYOUTS_MAX_BYTES);
        assert_eq!(layouts::DOC_VERSION, u64::from(COCKPIT_DOC_VERSION));
        assert_eq!(
            (
                layouts::MAX_PANELS,
                layouts::MAX_LOOKS,
                layouts::MAX_LAYOUTS
            ),
            (MAX_PANELS, MAX_LOOKS, MAX_LAYOUTS)
        );
        for id in ["a", "A_b-9", "", "a.b", "../a", "é", "a b", "__proto__"] {
            assert_eq!(layouts::valid_id(id), valid_id(id), "{id}");
        }
        for n in [MAX_ID_CHARS, MAX_ID_CHARS + 1] {
            assert_eq!(layouts::valid_id(&"a".repeat(n)), valid_id(&"a".repeat(n)));
        }
        let t = tempfile::tempdir().unwrap();
        let dirs = starorg_core::appdirs::AppDirs::under(t.path());
        let s = CockpitStore::File(dirs.config.join(COCKPIT_LAYOUTS_FILE));
        save(&s, save_req(doc_with(2), 0)).unwrap();
        let l = Layouts::load(&dirs).unwrap();
        assert_eq!((l.state, l.rev), (State::Ok, 1));
        assert!(l.has(Kind::Panel, "p1") && !l.has(Kind::Panel, "p2"));
    }

    #[test]
    fn no_file_is_an_empty_document_and_saves_count_up() {
        let (_d, path) = file_store();
        let s = CockpitStore::File(path.clone());
        let v = read_view(&s).unwrap().0;
        assert_eq!(v.state, CockpitFileState::None);
        assert_eq!(v.doc, CockpitDoc::empty());
        let saved = save(&s, save_req(doc_with(1), 0)).unwrap();
        assert_eq!(saved.doc.rev, 1);
        assert!(path.exists(), "the parent folder is made");
        let again = read_view(&s).unwrap().0;
        assert_eq!(again.state, CockpitFileState::Ok);
        assert_eq!(again.doc, saved.doc);
        let next = save(&s, save_req(doc_with(2), 1)).unwrap();
        assert_eq!(next.doc.rev, 2);
        assert_eq!(read_view(&s).unwrap().0.doc.panels.len(), 2);
    }

    #[test]
    fn a_stale_base_rev_is_refused_and_writes_nothing() {
        let (_d, path) = file_store();
        let s = CockpitStore::File(path.clone());
        save(&s, save_req(doc_with(1), 0)).unwrap();
        save(&s, save_req(doc_with(2), 1)).unwrap();
        let before = std::fs::read(&path).unwrap();
        for base in [0, 1, 3, u64::MAX] {
            let e = save(&s, save_req(doc_with(5), base)).unwrap_err();
            assert_eq!(e.code, ErrorCode::Stale, "{base}");
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // The doc's own rev is not what counts.
        let mut d = doc_with(3);
        d.rev = 2;
        assert_eq!(save(&s, save_req(d, 0)).unwrap_err().code, ErrorCode::Stale);
    }

    #[test]
    fn the_size_cap_holds_on_save_and_on_read() {
        let (_d, path) = file_store();
        let s = CockpitStore::File(path.clone());
        let mut d = CockpitDoc::empty();
        let big = "x".repeat(COCKPIT_LAYOUTS_MAX_BYTES);
        d.panels.insert("big".into(), json!({ "name": big }));
        let e = save(&s, save_req(d, 0)).unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid);
        assert!(!path.exists(), "nothing written");
        // A file over the cap on disk reads as damaged and is kept aside by the next save.
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, vec![b' '; COCKPIT_LAYOUTS_MAX_BYTES + 1]).unwrap();
        let v = read_view(&s).unwrap().0;
        assert_eq!(v.state, CockpitFileState::Damaged);
        assert_eq!(v.doc.rev, 0);
        save(&s, save_req(doc_with(1), 0)).unwrap();
        let kept = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(COCKPIT_LAYOUTS_DAMAGED)
            });
        assert!(kept, "the oversized file is kept aside");
        assert_eq!(read_view(&s).unwrap().0.state, CockpitFileState::Ok);
    }

    #[test]
    fn the_envelope_is_checked_not_the_content() {
        let ok = |d: &CockpitDoc| check_envelope(d).is_ok();
        assert!(ok(&doc_with(MAX_PANELS)));
        assert!(!ok(&doc_with(MAX_PANELS + 1)));
        let mut d = CockpitDoc::empty();
        d.v = 2;
        assert!(!ok(&d));
        for bad in ["", "has space", "dot.id", "../x", &"a".repeat(65), "ünï"] {
            let mut d = CockpitDoc::empty();
            d.panels.insert(bad.to_string(), panel());
            assert!(!ok(&d), "{bad:?}");
        }
        let mut d = CockpitDoc::empty();
        d.looks.insert("l1".into(), json!("not an object"));
        assert!(!ok(&d));
        let mut d = CockpitDoc::empty();
        d.panels.insert("p".into(), json!([1, 2]));
        assert!(!ok(&d));
        let mut d = CockpitDoc::empty();
        d.layouts = vec![json!({}); MAX_LAYOUTS + 1];
        assert!(!ok(&d));
        d.layouts = vec![json!(3)];
        assert!(!ok(&d));
        let mut d = CockpitDoc::empty();
        d.before = Some(json!([]));
        assert!(!ok(&d));
        d.before = Some(json!({"any": "object"}));
        assert!(ok(&d));
        // A kept version of a design that was deleted then.
        d.before = Some(
            json!({"at": 1, "kind": "design", "id": "design-a", "name": "A",
            "panels": {"panel-a": {}, "panel-b": null}, "looks": {}, "design": null}),
        );
        assert!(ok(&d));
        // Content is TypeScript's: any object passes here.
        let mut d = CockpitDoc::empty();
        d.panels.insert(
            "Panel_1-a".into(),
            json!({"anything": {"goes": [1, "two"]}}),
        );
        d.looks.insert("hud-copy".into(), json!({}));
        d.layouts = vec![json!({"name": "Flight deck"})];
        assert!(ok(&d));
    }

    #[test]
    fn newer_and_damaged_files() {
        let (_d, path) = file_store();
        let s = CockpitStore::File(path.clone());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let newer = br#"{"v": 2, "rev": 9, "panels": {}, "looks": {}, "layouts": [], "pages": 1}"#;
        std::fs::write(&path, newer).unwrap();
        let v = read_view(&s).unwrap().0;
        assert_eq!(v.state, CockpitFileState::Newer);
        let e = save(&s, save_req(doc_with(1), 0)).unwrap_err();
        assert_eq!(e.code, ErrorCode::NeedsDecision);
        assert_eq!(std::fs::read(&path).unwrap(), newer, "never written over");
        for damaged in [
            &b"not json"[..],
            br#"[1, 2]"#,
            br#"{"rev": 3}"#,
            br#"{"v": 1, "rev": "x"}"#,
            br#"{"v": 1, "rev": 1, "panels": {"bad id": {}}}"#,
            br#"{"v": 1, "rev": 1, "panels": {"p": 7}}"#,
        ] {
            std::fs::write(&path, damaged).unwrap();
            let v = read_view(&s).unwrap().0;
            assert_eq!(v.state, CockpitFileState::Damaged, "{damaged:?}");
            assert_eq!(v.doc, CockpitDoc::empty());
        }
        // A save from rev 0 replaces it and keeps the old bytes aside.
        save(&s, save_req(doc_with(1), 0)).unwrap();
        let copies = || {
            let mut v: Vec<Vec<u8>> = std::fs::read_dir(path.parent().unwrap())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.starts_with(COCKPIT_LAYOUTS_DAMAGED) && n.ends_with(".json")
                })
                .map(|e| std::fs::read(e.path()).unwrap())
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            copies(),
            vec![br#"{"v": 1, "rev": 1, "panels": {"p": 7}}"#.to_vec()]
        );
        // Damaged again: the next save keeps this copy too, and the earlier one stays.
        std::fs::write(&path, b"broken again").unwrap();
        save(&s, save_req(doc_with(1), 0)).unwrap();
        let both = copies();
        assert_eq!(both.len(), 2, "an earlier copy is never replaced");
        assert!(both.contains(&b"broken again".to_vec()));
    }

    #[test]
    fn memory_store_behaves_as_the_file() {
        let m = Mutex::new(None);
        let s = CockpitStore::Memory(&m);
        assert_eq!(read_view(&s).unwrap().0.state, CockpitFileState::None);
        save(&s, save_req(doc_with(1), 0)).unwrap();
        assert_eq!(
            save(&s, save_req(doc_with(1), 0)).unwrap_err().code,
            ErrorCode::Stale
        );
        assert_eq!(read_view(&s).unwrap().0.doc.rev, 1);
    }

    /// `samples.gen.json`: the mock's empty document, then one save of one synthetic panel and
    /// look.
    #[test]
    fn the_header_choice_is_kept_and_an_old_file_has_none() {
        let b = MockBackend::default();
        let mut doc = doc_with(1);
        let old = json!(doc);
        assert!(old.get("headers").is_none(), "nothing new in an old file");
        assert_eq!(serde_json::from_value::<CockpitDoc>(old).unwrap(), doc);
        doc.headers = Some(json!({"default": "p0", "by_window": {"display-2": null, "main": "x"}}));
        let v = b.cockpit_layouts_save(save_req(doc, 0)).unwrap();
        let d = b.cockpit_layouts_get().unwrap().doc;
        assert_eq!(d.headers, v.doc.headers);
        assert_eq!(header_ref(&d, "display"), Some("p0"));
        assert_eq!(header_ref(&d, "display-2"), None);
        assert_eq!(header_ref(&d, "main"), Some("x"));
        let mut bad = d;
        bad.headers = Some(json!("p0"));
        assert!(b.cockpit_layouts_save(save_req(bad, 1)).is_err());
    }

    pub(crate) fn cockpit_samples() -> Vec<(&'static str, Json)> {
        let b = MockBackend::default();
        let empty = b.cockpit_layouts_get().unwrap();
        let mut doc = doc_with(1);
        doc.looks.insert(
            "look-1".into(),
            json!({"format": "starorg-codex-look", "version": 1, "name": "Copy of HUD"}),
        );
        doc.layouts.push(json!({"name": "Flight deck"}));
        let saved = b.cockpit_layouts_save(save_req(doc, 0)).unwrap();
        vec![
            ("cockpit_layouts_get", json!(empty)),
            ("cockpit_layouts_save", json!(saved)),
            ("cockpit_layouts_event", json!(COCKPIT_LAYOUTS_EVENT)),
        ]
    }

    #[test]
    fn ts_mirror_lists_every_variant_and_command() {
        use super::super::tests::{app_src, names, ts_union};
        let ts = std::fs::read_to_string(app_src().join("cockpit.ts")).unwrap();
        assert_eq!(
            ts_union(&ts, "CockpitFileState"),
            names(&[
                CockpitFileState::None,
                CockpitFileState::Ok,
                CockpitFileState::Newer,
                CockpitFileState::Damaged,
            ])
        );
        let start = ts
            .find("export const COCKPIT_COMMANDS = [")
            .expect("cockpit.ts has COCKPIT_COMMANDS");
        let rest = &ts[start..];
        let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
        let listed: Vec<&str> = body
            .split(',')
            .map(|s| s.trim().trim_matches('\''))
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(listed, COCKPIT_COMMAND_NAMES);
        assert!(ts.contains(&format!(
            "COCKPIT_LAYOUTS_EVENT = '{COCKPIT_LAYOUTS_EVENT}'"
        )));
        assert!(ts.contains(&format!(
            "COCKPIT_LAYOUTS_MAX_BYTES = {COCKPIT_LAYOUTS_MAX_BYTES}"
        )));
        for n in COCKPIT_COMMAND_NAMES {
            assert!(super::super::COMMAND_NAMES.contains(n), "{n}");
        }
    }

    /// cockpit spec section 9 (as read for this step): the display window may read the file,
    /// only the main window saves; a paired device gets neither.
    #[test]
    fn the_display_reads_and_only_the_main_window_saves() {
        use crate::display::{DISPLAY_LABEL, display_may_call};
        assert!(display_may_call(DISPLAY_LABEL, "cockpit_layouts_get"));
        assert!(!display_may_call(DISPLAY_LABEL, "cockpit_layouts_save"));
        assert!(display_may_call("main", "cockpit_layouts_save"));
        for n in COCKPIT_COMMAND_NAMES {
            assert!(!crate::lan::project::REMOTE_SERVED.contains(n), "{n}");
        }
    }
}
