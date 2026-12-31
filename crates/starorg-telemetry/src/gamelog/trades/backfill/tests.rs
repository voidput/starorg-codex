//! Made-up logs in a temporary folder.

use super::super::store::FILE_NAME;
use super::super::tests::{T0, buy, error, place, sell, stamped};
use super::*;
use crate::gamelog::trades::store::TradeStore;

/// One buy, and one sell that was refused.
fn text() -> String {
    [
        stamped("05.000", "Log started on Fri Jan  2 03:04:05 2026"),
        stamped("06.000", &place("Test_Station")),
        stamped("07.000", &buy("9600", "6400 cSCU")),
        stamped("08.000", &sell("Warehouse", "12800", "64")),
        stamped("08.900", &error("Selling")),
    ]
    .concat()
}

/// An hour later.
fn later() -> String {
    text().replace("03:04", "04:04")
}

struct Folders {
    dir: tempfile::TempDir,
}

impl Folders {
    fn new(logs: &[(&str, String)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let f = Self { dir };
        std::fs::create_dir(f.logs()).unwrap();
        for (name, text) in logs {
            std::fs::write(f.logs().join(name), text).unwrap();
        }
        f
    }
    fn logs(&self) -> PathBuf {
        self.dir.path().join("logbackups")
    }
    fn store(&self) -> TradeStore {
        TradeStore::new(Some(self.dir.path().join("trades")))
    }
}

fn run(b: &mut TradeBackfill, store: &mut TradeStore) -> usize {
    let mut n = 0;
    while !b.is_done() {
        if let Some(Step::Read(rows, mark)) = b.step() {
            n += store.add_read(rows, mark);
        }
    }
    n
}

#[test]
fn old_logs_are_read_once() {
    let f = Folders::new(&[("a.log", text()), ("b.LOG", later()), ("c.txt", text())]);
    std::fs::create_dir(f.logs().join("d.log")).unwrap();
    let mut store = f.store();
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    assert_eq!((b.files, b.files_read), (2, 0));
    assert_eq!(run(&mut b, &mut store), 4);
    assert_eq!((b.files, b.files_read, b.files_failed), (2, 2, 0));
    let rows = store.rows();
    assert_eq!(rows[0].run_ms, T0);
    assert_eq!(rows[2].run_ms, T0 + 3_600_000);
    assert!(!rows[0].refused() && rows[1].refused());
    for mut store in [store, f.store()] {
        let b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
        assert!(b.is_done() && b.files == 0);
        assert_eq!(store.rows().len(), 4);
    }
}

#[test]
fn a_log_that_was_read_live_adds_nothing_as_a_backup() {
    let f = Folders::new(&[("a.log", text())]);
    let mut store = f.store();
    let mut live = TradeFold::new("LIVE");
    live.bytes(text().as_bytes());
    assert_eq!(store.add(live.drain()), 2);
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    assert_eq!(run(&mut b, &mut store), 0);
    assert_eq!(store.rows().len(), 2);
}

#[test]
fn a_file_of_the_same_name_in_another_channel_is_read_too() {
    let f = Folders::new(&[("a.log", text())]);
    let mut store = f.store();
    for channel in ["LIVE", "PTU"] {
        let mut b = TradeBackfill::plan(&f.logs(), channel, |s| store.wants(s));
        assert_eq!(run(&mut b, &mut store), 2, "{channel}");
    }
}

#[test]
fn a_clear_holds_for_old_logs_even_while_they_are_read() {
    let f = Folders::new(&[("a.log", text() + &later())]);
    let mut store = f.store();
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    store.clear(T0 + 60_000).unwrap();
    assert_eq!(run(&mut b, &mut store), 2);
    assert!(store.rows().iter().all(|r| r.t_ms > T0 + 60_000));
}

#[test]
fn a_stopped_pass_marks_only_the_files_it_finished() {
    let junk = "x\n".repeat(READ_CHUNK as usize / 2 + 1);
    let f = Folders::new(&[("a.log", junk + &text())]);
    let mut store = f.store();
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    assert!(b.step().is_none(), "one chunk of two");
    assert!(!b.is_done());
    drop(b);
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    assert_eq!(b.files, 1);
    assert_eq!(run(&mut b, &mut store), 2);
}

#[test]
fn a_file_is_read_up_to_the_size_cap() {
    let f = Folders::new(&[("a.log", text() + later().trim_end())]);
    let mut store = f.store();
    // Whole, its last line without a newline included.
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    assert_eq!(run(&mut b, &mut store), 4);
    assert!(store.rows()[3].refused());
    // Cut inside the second log's buy.
    let mut store = TradeStore::new(None);
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    b.file_max = (text().len() + later().find("autoLoading").unwrap()) as u64;
    assert_eq!(run(&mut b, &mut store), 2);
    assert_eq!(b.files_read, 1);
}

#[test]
fn a_failed_read_can_be_asked_for_again() {
    let f = Folders::new(&[("a.log", text())]);
    let away = f.dir.path().join("away.log");
    let mut store = f.store();
    for _ in 0..5 {
        let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
        std::fs::rename(f.logs().join("a.log"), &away).unwrap();
        assert_eq!(run(&mut b, &mut store), 0);
        assert_eq!((b.files_read, b.files_failed), (0, 1));
        std::fs::rename(&away, f.logs().join("a.log")).unwrap();
    }
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    assert_eq!(run(&mut b, &mut store), 2);
    let none = TradeBackfill::plan(&f.dir.path().join("none"), "LIVE", |s| store.wants(s));
    assert!(none.is_done());
}

#[test]
fn the_file_holds_no_id_and_no_player() {
    let f = Folders::new(&[("a.log", text())]);
    let mut store = f.store();
    let mut b = TradeBackfill::plan(&f.logs(), "LIVE", |s| store.wants(s));
    run(&mut b, &mut store);
    let file = std::fs::read_to_string(f.dir.path().join("trades").join(FILE_NAME)).unwrap();
    assert!(file.contains("Test_Station"));
    for secret in ["7700", "TestPilot"] {
        assert!(!file.contains(secret), "{secret}");
    }
}
