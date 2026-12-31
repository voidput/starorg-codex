//! Made-up rows only.

use super::*;
use std::path::Path;

pub(in crate::gamelog::trades) fn row(t_ms: i64, side: Side, quantity: u64, total: u64) -> Row {
    Row {
        channel: "LIVE".into(),
        run_ms: 1000,
        t_ms,
        side,
        commodity: "aaaaaaaa-0000-4000-8000-00000000000a".into(),
        quantity,
        unit: Unit::CentiScu,
        mode: None,
        total,
        auto_load: false,
        shop: "SCShop_Test_Admin".into(),
        place: None,
        outcome: Outcome::Requested,
    }
}

fn buy(t_ms: i64) -> Row {
    row(t_ms, Side::Buy, 100, 987_654)
}

fn refused(mut r: Row) -> Row {
    r.outcome = Outcome::Refused {
        reason: "InvalidQuantityError".into(),
    };
    r
}

fn mark(name: &str) -> Scanned {
    Scanned {
        name: name.into(),
        bytes: 5,
    }
}

fn open(dir: &Path) -> TradeStore {
    TradeStore::new(Some(dir.to_path_buf()))
}

fn times(s: &mut TradeStore) -> Vec<i64> {
    s.rows().iter().map(|r| r.t_ms).collect()
}

#[test]
fn rows_come_back_from_the_file_in_time_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    assert_eq!(s.usage(), (0, 0));
    let mut sell = refused(row(5000, Side::Sell, 3, 400));
    sell.unit = Unit::Item;
    sell.mode = Some("Entities".into());
    sell.place = Some("Test_Station".into());
    assert_eq!(s.add(vec![sell.clone(), buy(4000)]), 2);
    assert_eq!(s.error, None);
    let mut again = open(dir.path());
    assert!(again.rows() == [buy(4000), sell]);
    let size = std::fs::metadata(dir.path().join(FILE_NAME)).unwrap().len();
    assert_eq!(again.usage(), (size, 1));
    assert!(!dir.path().join("trades.json.tmp").exists());
}

#[test]
fn a_row_read_again_only_gains_a_refusal_or_a_place() {
    let mut s = TradeStore::new(None);
    s.add(vec![buy(4000)]);
    let rev = s.revision;
    assert_eq!(s.add(vec![buy(4000)]), 0);
    assert_eq!(s.revision, rev);
    let mut placed = buy(4000);
    placed.place = Some("Test_Station".into());
    assert_eq!(s.add(vec![placed.clone()]), 1);
    assert_eq!(s.add(vec![refused(buy(4000))]), 1);
    assert_eq!(s.revision, rev + 2);
    // Neither is taken back or replaced.
    let mut other = buy(4000);
    other.place = Some("Other_Station".into());
    assert_eq!(s.add(vec![buy(4000), other]), 0);
    assert!(s.rows() == [refused(placed)]);
}

#[test]
fn each_part_of_the_key_makes_another_row() {
    let base = buy(4000);
    let change = |f: fn(&mut Row)| {
        let mut r = base.clone();
        f(&mut r);
        r
    };
    let rows = vec![
        base.clone(),
        change(|r| r.channel = "PTU".into()),
        change(|r| r.t_ms += 1),
        change(|r| r.side = Side::Sell),
        change(|r| r.commodity = "bbbbbbbb-0000-4000-8000-00000000000b".into()),
        change(|r| r.quantity += 1),
        change(|r| r.total += 1),
        change(|r| r.shop = "SCShop_Test_Other".into()),
    ];
    let mut s = TradeStore::new(None);
    assert_eq!(s.add(rows), 8);
}

#[test]
fn a_clear_holds_for_logs_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    s.add_read(vec![buy(4000), buy(6000)], mark("LIVE/a.log"));
    s.clear(5000).unwrap();
    assert!(s.rows().is_empty());
    for s in [&mut s, &mut open(dir.path())] {
        assert_eq!(s.cleared_ms(), Some(5000));
        assert!(!s.wants(&mark("LIVE/a.log")));
        // At the Clear, and a refusal that comes after it.
        assert_eq!(s.add(vec![buy(5000), refused(buy(4000))]), 0);
        assert_eq!(s.add(vec![buy(5001)]), 1);
        assert_eq!(times(s), [5001]);
        s.clear(4000).unwrap();
        assert_eq!(s.cleared_ms(), Some(5000), "never back");
    }
}

#[test]
fn a_clear_that_cannot_be_written_clears_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    s.add(vec![buy(4000)]);
    let rev = s.revision;
    // A folder where the new file is written first.
    let tmp = dir.path().join("trades.json.tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(s.clear(5000).unwrap_err().contains("cannot write"));
    assert_eq!((times(&mut s), s.cleared_ms()), (vec![4000], None));
    assert_eq!((s.revision, s.error.clone()), (rev, None));
    assert_eq!(times(&mut open(dir.path())), [4000]);
    std::fs::remove_dir(&tmp).unwrap();
    s.clear(5000).unwrap();
    assert!(open(dir.path()).rows().is_empty());
}

#[test]
fn a_clear_deletes_a_bad_file_too() {
    let bad = r#"{"format":1,"trades":[{"total":987654"#;
    // Set aside by an earlier write, or still in place.
    for earlier in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), bad).unwrap();
        let mut s = open(dir.path());
        assert!(s.rows().is_empty());
        if earlier {
            s.add(vec![buy(4000)]);
            assert!(dir.path().join(BAD_NAME).exists());
        }
        s.clear(5000).unwrap();
        assert_eq!(s.error, None);
        assert!(!dir.path().join(BAD_NAME).exists());
        assert_eq!(open(dir.path()).cleared_ms(), Some(5000));
    }
}

#[test]
fn a_bad_file_stays_when_a_clear_fails() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FILE_NAME), "{not json").unwrap();
    let mut s = open(dir.path());
    // It cannot be deleted as a file.
    std::fs::create_dir(dir.path().join(BAD_NAME)).unwrap();
    assert!(s.clear(5000).unwrap_err().contains("cannot delete"));
    std::fs::remove_dir(dir.path().join(BAD_NAME)).unwrap();
    std::fs::create_dir(dir.path().join("trades.json.tmp")).unwrap();
    assert!(s.clear(5000).unwrap_err().contains("cannot write"));
    assert!(s.error.as_deref().unwrap().contains(BAD_NAME));
    std::fs::remove_dir(dir.path().join("trades.json.tmp")).unwrap();
    // Still set aside, not lost, by the next trade.
    s.add(vec![buy(4000)]);
    let kept = std::fs::read_to_string(dir.path().join(BAD_NAME)).unwrap();
    assert_eq!(kept, "{not json");
}

#[test]
fn the_oldest_rows_go_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let n = MAX_ROWS as i64;
    s.add((0..n + 5).map(buy).collect());
    assert_eq!((s.rows().len(), s.rows()[0].t_ms), (MAX_ROWS, 5));
    // Rows as long as the parser lets them be do not fit: the file stays under its cap.
    let big = |i| {
        let mut r = refused(buy(i));
        r.shop = "s".repeat(80);
        r.place = Some("p".repeat(60));
        r.mode = Some("m".repeat(40));
        r.outcome = Outcome::Refused {
            reason: "r".repeat(60),
        };
        r
    };
    s.add((n + 5..2 * n + 5).map(big).collect());
    let kept = times(&mut s);
    assert!(kept.len() < MAX_ROWS && kept.len() > MAX_ROWS / 2);
    assert_eq!(kept.last(), Some(&(2 * n + 4)));
    let size = std::fs::metadata(dir.path().join(FILE_NAME)).unwrap().len();
    assert!(size as usize <= MAX_FILE_BYTES);
    assert_eq!(times(&mut open(dir.path())), kept);
}

#[test]
fn a_file_that_is_no_trade_log_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let bad = r#"{"format":1,"trades":"987654"}"#;
    std::fs::write(dir.path().join(FILE_NAME), bad).unwrap();
    let mut s = open(dir.path());
    assert!(s.rows().is_empty());
    let error = s.error.clone().unwrap();
    assert!(error.contains(BAD_NAME) && !error.contains("987654"));
    // Untouched until there is something to write.
    let kept = |name: &str| std::fs::read_to_string(dir.path().join(name)).ok();
    assert_eq!(kept(FILE_NAME).as_deref(), Some(bad));
    s.add(vec![buy(4000)]);
    assert_eq!(kept(BAD_NAME).as_deref(), Some(bad));
    assert_eq!(s.error, None);
    assert_eq!(times(&mut open(dir.path())), [4000]);
}

#[test]
fn a_newer_format_is_never_written() {
    let row = serde_json::to_string(&buy(4000)).unwrap();
    for (text, shown) in [
        (format!(r#"{{"format":2,"trades":[{row}],"new":1}}"#), 1),
        // One this version cannot parse is not a bad file either.
        (r#"{"format":2,"trades":{"a":1}}"#.to_owned(), 0),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), &text).unwrap();
        let mut s = open(dir.path());
        assert_eq!(s.rows().len(), shown);
        assert!(s.error.as_ref().unwrap().contains("newer version"));
        s.add(vec![buy(7000)]);
        s.add_read(vec![], mark("LIVE/a.log"));
        assert!(s.clear(9000).is_err());
        assert_eq!(s.rows().len(), shown + 1);
        let now = std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        assert_eq!(now, text);
        assert!(!dir.path().join(BAD_NAME).exists());
    }
}

#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    let dir = tempfile::tempdir().unwrap();
    // A folder in its place: reading it fails, for root and on Windows too.
    let path = dir.path().join(FILE_NAME);
    std::fs::create_dir(&path).unwrap();
    let mut s = open(dir.path());
    assert_eq!(s.add(vec![buy(4000)]), 1);
    assert!(s.error.as_ref().unwrap().contains("cannot read"));
    assert!(s.clear(9000).is_err());
    assert_eq!(times(&mut s), [4000], "kept in memory");
    assert!(path.is_dir());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_row_with_an_impossible_amount_in_the_file_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut item_buy = buy(1);
    item_buy.unit = Unit::Item;
    let rows = [
        row(2, Side::Buy, 0, 5),
        row(3, Side::Sell, 5, u64::MAX),
        item_buy,
        buy(4),
    ];
    let text = serde_json::json!({"format": 1, "trades": rows}).to_string();
    std::fs::write(dir.path().join(FILE_NAME), text).unwrap();
    assert_eq!(times(&mut open(dir.path())), [4]);
}

#[test]
fn an_old_log_is_marked_even_without_a_trade() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    assert!(s.wants(&mark("LIVE/a.log")));
    assert_eq!(s.add_read(vec![], mark("LIVE/a.log")), 0);
    let mut again = open(dir.path());
    assert!(!again.wants(&mark("LIVE/a.log")));
    assert!(again.wants(&mark("PTU/a.log")));
}

#[test]
fn debug_text_names_nothing() {
    let mut s = TradeStore::new(None);
    s.add(vec![buy(4000)]);
    let rows = format!("{:?}", s.rows());
    let debug = format!("{s:?} {rows}");
    for secret in ["987654", "aaaaaaaa", "SCShop"] {
        assert!(!debug.contains(secret), "{secret}");
    }
}
