//! The refinery orders file in contract form (docs/plans/specs/refinery-orders.md): the player's
//! own work orders in `refinery-orders.json` beside `app.json` in the app's config folder, owned
//! by Rust so the telemetry bridge can serve them (`/api/refinery`). Mirrored in
//! `app/src/lib/contract/refinery.ts`.
//!
//! - `refinery_orders_get` reads it: no file is an empty list (`none`); a file made by a newer
//!   version is not read (`newer`) and never written over; one that is not a list of this shape
//!   reads as empty (`damaged`) and is kept beside it as `refinery-orders.damaged-<unix ms>.json`
//!   by the next save.
//! - `refinery_orders_save` replaces the whole list, atomically. Only the main window calls
//!   either, one save at a time, so there is no revision to compare.
//! - The rules (countdown, READY from Game.log) stay in `app/src/lib/refinery.ts`. Rust checks
//!   shape and caps, and works out each order's status for the bridge ([`bridge_view`]).
//! - The note is the player's own and is never served by the bridge.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::types::*;
use super::{BackendState, run};

/// The file's name, in the app's config folder beside `app.json`.
pub const REFINERY_FILE: &str = "refinery-orders.json";
/// The prefix of a damaged file kept by a save ([`super::cockpit::keep_aside`]).
const REFINERY_DAMAGED: &str = "refinery-orders.damaged";
/// The file version this build reads and writes.
pub const REFINERY_VERSION: u32 = 1;
/// Largest file read. 100 orders with every field full of 4-byte characters stay under it.
const MAX_BYTES: u64 = 1024 * 1024;
/// As in `lib/refinery.ts`.
pub const MAX_ORDERS: usize = 100;
pub const MAX_SEEN: usize = 200;
const ID_MAX: usize = 40;
const STATION_MAX: usize = 80;
const TEXT_MAX: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefineryOrderState {
    /// The refinery is still working on it.
    Pending,
    /// Game.log said it is done, or the player did.
    Ready,
}

/// One work order as the player typed it (`lib/refinery.ts` `RefineryOrder`, same names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefineryOrder {
    pub id: String,
    pub station: String,
    pub ores: String,
    pub note: String,
    /// When the refinery said it would be done (Unix ms).
    pub ready_at_ms: i64,
    pub created_ms: i64,
    pub state: RefineryOrderState,
}

/// The list, and the Game.log notices already applied to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefineryList {
    pub orders: Vec<RefineryOrder>,
    pub seen: Vec<String>,
}

/// What was found on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefineryFileState {
    /// No file yet.
    None,
    Ok,
    /// Made by a newer version: not read, never written over.
    Newer,
    /// Not a list of this shape: read as empty; a save keeps a copy.
    Damaged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefineryView {
    pub list: RefineryList,
    pub state: RefineryFileState,
}

/// The file: the list and its version.
#[derive(Serialize, Deserialize)]
struct Doc {
    v: u32,
    #[serde(flatten)]
    list: RefineryList,
}

/// Where the list lives: the file (real backend) or memory (the mock).
pub enum RefineryStore<'a> {
    File(PathBuf),
    Memory(&'a Mutex<Option<Vec<u8>>>),
}

/// The refinery orders half of the backend.
pub trait RefineryBackend {
    fn refinery_store(&self) -> RefineryStore<'_>;

    fn refinery_orders_get(&self) -> CmdResult<RefineryView> {
        let _g = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        read(&self.refinery_store())
    }

    fn refinery_orders_save(&self, req: RefineryList) -> CmdResult<()> {
        let _g = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        save(&self.refinery_store(), req)
    }

    /// The orders for the bridge; `None` when the file cannot be read by this version.
    fn refinery_for_bridge(&self) -> Option<Vec<RefineryOrder>> {
        let v = self.refinery_orders_get().ok()?;
        matches!(v.state, RefineryFileState::None | RefineryFileState::Ok).then_some(v.list.orders)
    }
}

/// One read or save at a time in this process.
static FILE: Mutex<()> = Mutex::new(());

fn invalid(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, msg)
}

fn io(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Internal, e.to_string())
}

/// Caps and fields that may not be empty.
fn check(list: &RefineryList) -> CmdResult<()> {
    let over = |s: &str, max: usize| s.chars().count() > max;
    if list.orders.len() > MAX_ORDERS {
        return Err(invalid(format!(
            "At most {MAX_ORDERS} refinery orders can be saved."
        )));
    }
    if list.seen.len() > MAX_SEEN || list.seen.iter().any(|s| over(s, TEXT_MAX)) {
        return Err(invalid("The list of applied refinery notices is too long."));
    }
    let mut ids = std::collections::BTreeSet::new();
    for o in &list.orders {
        if o.id.is_empty() || over(&o.id, ID_MAX) || !ids.insert(o.id.as_str()) {
            return Err(invalid("Each refinery order needs an id of its own."));
        }
        if o.station.trim().is_empty() || over(&o.station, STATION_MAX) {
            return Err(invalid("Each refinery order needs a station."));
        }
        if over(&o.ores, TEXT_MAX) || over(&o.note, TEXT_MAX) {
            return Err(invalid("A refinery order's ores or note is too long."));
        }
    }
    Ok(())
}

fn parse(bytes: &[u8]) -> (RefineryList, RefineryFileState) {
    let damaged = (RefineryList::default(), RefineryFileState::Damaged);
    let Ok(raw) = serde_json::from_slice::<Json>(bytes) else {
        return damaged;
    };
    match raw.get("v").and_then(Json::as_u64) {
        Some(v) if v > u64::from(REFINERY_VERSION) => {
            return (RefineryList::default(), RefineryFileState::Newer);
        }
        Some(v) if v == u64::from(REFINERY_VERSION) => {}
        _ => return damaged,
    }
    match serde_json::from_value::<Doc>(raw) {
        Ok(d) if check(&d.list).is_ok() => (d.list, RefineryFileState::Ok),
        _ => damaged,
    }
}

fn read(store: &RefineryStore<'_>) -> CmdResult<RefineryView> {
    let bytes = match store {
        RefineryStore::File(path) => {
            match starorg_core::fsutil::read_limited(path, MAX_BYTES) {
                Ok(b) => b,
                // Over the cap: as damaged.
                Err(e) if e.kind() == std::io::ErrorKind::Other && path.exists() => {
                    Some(Vec::new())
                }
                Err(e) => return Err(io(e)),
            }
        }
        RefineryStore::Memory(m) => m.lock().unwrap_or_else(PoisonError::into_inner).clone(),
    };
    let (list, state) = match bytes {
        None => (RefineryList::default(), RefineryFileState::None),
        Some(b) => parse(&b),
    };
    Ok(RefineryView { list, state })
}

fn save(store: &RefineryStore<'_>, list: RefineryList) -> CmdResult<()> {
    check(&list)?;
    let now = read(store)?;
    if now.state == RefineryFileState::Newer {
        return Err(AppError::new(
            ErrorCode::NeedsDecision,
            "The refinery orders file was made by a newer version of the app; this version does not write over it.",
        ));
    }
    let doc = Doc {
        v: REFINERY_VERSION,
        list,
    };
    let bytes = serde_json::to_vec_pretty(&doc).map_err(io)?;
    match store {
        RefineryStore::File(path) => {
            if now.state == RefineryFileState::Damaged {
                super::cockpit::keep_aside(path, REFINERY_DAMAGED)?;
            }
            starorg_core::fsutil::write_atomic(path, &bytes).map_err(io)?;
        }
        RefineryStore::Memory(m) => {
            *m.lock().unwrap_or_else(PoisonError::into_inner) = Some(bytes);
        }
    }
    Ok(())
}

/// `/api/refinery`'s body: station, due time and status of each order, READY first, then time
/// up, then running soonest first (the card's order). Never the note or the ores. Times are
/// Unix seconds, as on the other routes.
pub fn bridge_view(orders: Option<Vec<RefineryOrder>>, now_ms: i64) -> Json {
    let Some(mut orders) = orders else {
        return json!({"available": false});
    };
    let rank = |o: &RefineryOrder| -> usize {
        match o.state {
            RefineryOrderState::Ready => 0,
            RefineryOrderState::Pending if now_ms >= o.ready_at_ms => 1,
            RefineryOrderState::Pending => 2,
        }
    };
    orders.sort_by_key(|o| (rank(o), o.ready_at_ms, o.created_ms));
    let count = |r: usize| orders.iter().filter(|o| rank(o) == r).count();
    let next = orders.iter().find(|o| rank(o) == 2).map(|o| o.ready_at_ms);
    let rows: Vec<Json> = orders
        .iter()
        .map(|o| {
            let left_ms = if rank(o) == 2 {
                o.ready_at_ms.saturating_sub(now_ms)
            } else {
                0
            };
            json!({
                "id": o.id,
                "station": o.station,
                "status": (["ready", "due", "running"][rank(o)]),
                "ready_at": o.ready_at_ms as f64 / 1000.0,
                // Whole seconds, rounded up: 0 only once it is due.
                "left_s": left_ms.saturating_add(999) / 1000,
            })
        })
        .collect();
    json!({
        "available": true,
        "orders": rows,
        "ready": count(0),
        "due": count(1),
        "running": count(2),
        "next_ready_at": next.map(|ms| ms as f64 / 1000.0),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn refinery_orders_get(state: tauri::State<'_, BackendState>) -> CmdResult<RefineryView> {
    run(&state, move |b| b.refinery_orders_get()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn refinery_orders_save(
    state: tauri::State<'_, BackendState>,
    req: RefineryList,
) -> CmdResult<()> {
    run(&state, move |b| b.refinery_orders_save(req)).await
}

/// Command names, in handler order (the TS side's `REFINERY_COMMANDS` matches).
pub const REFINERY_COMMAND_NAMES: &[&str] = &["refinery_orders_get", "refinery_orders_save"];

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::contract::mock::MockBackend;

    pub(crate) fn order(id: &str, station: &str, ready_at_ms: i64, ready: bool) -> RefineryOrder {
        RefineryOrder {
            id: id.into(),
            station: station.into(),
            ores: "Mockite 24 SCU".into(),
            note: "private note".into(),
            ready_at_ms,
            created_ms: 1_000,
            state: if ready {
                RefineryOrderState::Ready
            } else {
                RefineryOrderState::Pending
            },
        }
    }

    pub(crate) fn list(orders: Vec<RefineryOrder>) -> RefineryList {
        RefineryList {
            orders,
            seen: vec!["1000|test station|1".into()],
        }
    }

    fn file_store() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join(REFINERY_FILE);
        (dir, path)
    }

    #[test]
    fn a_saved_list_reads_back_and_no_file_is_empty() {
        let (_d, path) = file_store();
        let mem = Mutex::new(None);
        for s in [
            RefineryStore::File(path.clone()),
            RefineryStore::Memory(&mem),
        ] {
            let v = read(&s).unwrap();
            assert_eq!(v.state, RefineryFileState::None);
            assert_eq!(v.list, RefineryList::default());
            let l = list(vec![order("r1", "Test Station", 5_000, false)]);
            save(&s, l.clone()).unwrap();
            let v = read(&s).unwrap();
            assert_eq!((v.state, v.list), (RefineryFileState::Ok, l));
            // Clearing the list keeps an empty file, so old window storage is not needed again.
            save(&s, RefineryList::default()).unwrap();
            assert_eq!(read(&s).unwrap().state, RefineryFileState::Ok);
        }
        assert!(path.exists());
    }

    #[test]
    fn a_newer_file_is_never_written_over() {
        let (_d, path) = file_store();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let newer = br#"{"v": 2, "orders": "other"}"#;
        std::fs::write(&path, newer).unwrap();
        let s = RefineryStore::File(path.clone());
        assert_eq!(read(&s).unwrap().state, RefineryFileState::Newer);
        assert_eq!(
            save(&s, list(vec![])).unwrap_err().code,
            ErrorCode::NeedsDecision
        );
        assert_eq!(std::fs::read(&path).unwrap(), newer);
    }

    #[test]
    fn a_damaged_file_reads_empty_and_is_kept_by_the_next_save() {
        let (_d, path) = file_store();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let s = RefineryStore::File(path.clone());
        for bad in [
            "",
            "not json",
            r#"{"orders": []}"#,
            r#"{"v": 1, "orders": [7], "seen": []}"#,
        ] {
            std::fs::write(&path, bad).unwrap();
            let v = read(&s).unwrap();
            assert_eq!(v.state, RefineryFileState::Damaged, "{bad:?}");
            assert!(v.list.orders.is_empty());
        }
        std::fs::write(&path, "my orders, broken").unwrap();
        save(&s, list(vec![order("r1", "A", 1, false)])).unwrap();
        assert_eq!(read(&s).unwrap().state, RefineryFileState::Ok);
        let kept: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(REFINERY_DAMAGED)
            })
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(&kept[0]).unwrap(), b"my orders, broken");
    }

    #[test]
    fn a_list_over_the_caps_is_refused_and_writes_nothing() {
        let m = Mutex::new(None);
        let s = RefineryStore::Memory(&m);
        let many = (0..=MAX_ORDERS)
            .map(|i| order(&format!("r{i}"), "A", 1, false))
            .collect();
        let long = RefineryOrder {
            note: "x".repeat(TEXT_MAX + 1),
            ..order("r1", "A", 1, false)
        };
        for bad in [
            list(many),
            list(vec![order("r1", " ", 1, false)]),
            list(vec![order("", "A", 1, false)]),
            list(vec![order("r1", "A", 1, false), order("r1", "B", 1, false)]),
            list(vec![long]),
            RefineryList {
                orders: vec![],
                seen: vec!["k".into(); MAX_SEEN + 1],
            },
        ] {
            assert_eq!(save(&s, bad).unwrap_err().code, ErrorCode::Invalid);
        }
        assert!(m.lock().unwrap().is_none());
    }

    #[test]
    fn the_largest_list_fits_the_read_cap() {
        let wide = "\u{1F680}";
        let orders = (0..MAX_ORDERS)
            .map(|i| RefineryOrder {
                station: wide.repeat(STATION_MAX),
                ores: wide.repeat(TEXT_MAX),
                note: wide.repeat(TEXT_MAX),
                ..order(&format!("r{i}"), "A", i64::MAX, false)
            })
            .collect();
        let (_d, path) = file_store();
        let s = RefineryStore::File(path);
        let l = RefineryList {
            orders,
            seen: vec![wide.repeat(TEXT_MAX); MAX_SEEN],
        };
        save(&s, l).unwrap();
        assert_eq!(read(&s).unwrap().state, RefineryFileState::Ok);
    }

    #[test]
    fn the_bridge_gets_station_time_and_status_but_no_note() {
        let v = bridge_view(
            Some(vec![
                order("late", "C", 90_500, false),
                order("soon", "A", 20_000, false),
                order("up", "B", 10_000, false),
                order("done", "D", 99_000, true),
            ]),
            10_000,
        );
        let rows: Vec<(&str, &str, i64)> = v["orders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| {
                (
                    o["id"].as_str().unwrap(),
                    o["status"].as_str().unwrap(),
                    o["left_s"].as_i64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("done", "ready", 0),
                ("up", "due", 0),
                ("soon", "running", 10),
                ("late", "running", 81),
            ]
        );
        assert_eq!(
            (&v["ready"], &v["due"], &v["running"], &v["next_ready_at"]),
            (&json!(1), &json!(1), &json!(2), &json!(20.0))
        );
        assert_eq!(v["orders"][3]["ready_at"], json!(90.5));
        let text = v.to_string();
        assert!(!text.contains("private note") && !text.contains("Mockite"));
        assert_eq!(bridge_view(None, 0), json!({"available": false}));
        assert_eq!(bridge_view(Some(vec![]), 0)["next_ready_at"], Json::Null);
    }

    /// `samples.gen.json`: one synthetic order, saved and read back.
    pub(crate) fn refinery_samples() -> Vec<(&'static str, Json)> {
        let b = MockBackend::default();
        let saved = b.refinery_orders_save(list(vec![order(
            "r1",
            "Test Station",
            1_700_000_000_000,
            false,
        )]));
        vec![
            ("refinery_orders_save", json!(saved.unwrap())),
            (
                "refinery_orders_get",
                json!(b.refinery_orders_get().unwrap()),
            ),
        ]
    }

    #[test]
    fn ts_mirror_lists_every_variant_and_command() {
        use super::super::tests::{app_src, names, ts_union};
        let ts = std::fs::read_to_string(app_src().join("refinery.ts")).unwrap();
        assert_eq!(
            ts_union(&ts, "RefineryFileState"),
            names(&[
                RefineryFileState::None,
                RefineryFileState::Ok,
                RefineryFileState::Newer,
                RefineryFileState::Damaged,
            ])
        );
        let list = REFINERY_COMMAND_NAMES
            .iter()
            .map(|n| format!("'{n}'"))
            .collect::<Vec<_>>()
            .join(", ");
        assert!(ts.contains(&format!("REFINERY_COMMANDS = [{list}]")));
        for n in REFINERY_COMMAND_NAMES {
            assert!(super::super::COMMAND_NAMES.contains(n), "{n}");
        }
        let lib = std::fs::read_to_string(app_src().join("../refinery.ts")).unwrap();
        assert!(lib.contains(&format!("MAX_ORDERS = {MAX_ORDERS};")));
        assert!(lib.contains(&format!("MAX_SEEN = {MAX_SEEN};")));
    }

    /// The note is private: only the main window reads the list.
    #[test]
    fn only_the_main_window_reads_or_saves() {
        use crate::display::{DISPLAY_LABEL, display_may_call};
        for n in REFINERY_COMMAND_NAMES {
            assert!(display_may_call("main", n));
            assert!(!display_may_call(DISPLAY_LABEL, n), "{n}");
            assert!(!crate::lan::project::REMOTE_SERVED.contains(n), "{n}");
        }
    }
}
