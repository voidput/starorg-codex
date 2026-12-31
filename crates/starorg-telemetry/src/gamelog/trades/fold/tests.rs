//! Made-up lines only (the shapes of [`super::super::tests`]).

use super::super::tests::{T0, buy, error, place, sell, stamped};
use super::super::{Outcome, Side};
use super::*;
use crate::gamelog::GameLog;

fn text() -> String {
    [
        stamped("05.000", "Log started on Fri Jan  2 03:04:05 2026"),
        stamped("06.000", &place("Test_Station")),
        stamped("07.000", &buy("9600.000000", "6400.000000 cSCU")),
        stamped("08.000", &sell("Warehouse", "12800.000000", "64")),
        stamped("08.900", &error("Selling")),
        // Without a stamp of its own: the time of the line before.
        format!("{}\n", sell("Entities", "50", "1")),
    ]
    .concat()
}

fn read(text: &str, reset: bool) -> Read1 {
    Read1 {
        reset,
        data: text.as_bytes().to_vec(),
        ..Read1::default()
    }
}

/// The same rows as the telemetry reader's own fold gives, however the bytes are cut.
#[test]
fn the_rows_are_the_game_logs_trades() {
    let mut log = GameLog::new(false);
    log.set_trades(true);
    log.feed_bytes(text().as_bytes());
    let want: Vec<Row> = log
        .trades()
        .unwrap()
        .list()
        .filter_map(|t| Row::of("LIVE", t))
        .collect();
    assert_eq!(want.len(), 3);
    assert!(want.iter().all(|r| r.run_ms == T0));
    let text = text().replace('\n', "\r\n");
    for size in [1, 7, 100, text.len()] {
        let mut f = TradeFold::new("LIVE");
        for part in text.as_bytes().chunks(size) {
            f.bytes(part);
        }
        assert!(f.drain() == want, "{size}");
        assert!(f.drain().is_empty());
    }
}

#[test]
fn a_refusal_after_the_row_was_taken_sends_the_row_again() {
    let text = text();
    let at = text.find("<2026-01-02T03:04:08.900Z>").unwrap();
    let mut f = TradeFold::new("LIVE");
    f.apply(&read(&text[..at], true));
    let first = f.drain();
    assert_eq!(first.len(), 2);
    assert!(!first[1].refused());
    f.apply(&read(&text[at..], false));
    let then = f.drain();
    assert!(then[0].same(&first[1]) && then[0].refused());
    assert_eq!(then.len(), 2);
}

#[test]
fn another_log_starts_over_and_keeps_what_was_not_taken() {
    let mut f = TradeFold::new("PTU");
    f.apply(&read(&text(), true));
    f.apply(&read(&text().replace("03:04", "04:04"), true));
    let rows = f.drain();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[3].run_ms, T0 + 3_600_000);
    assert!(rows.iter().all(|r| r.channel == "PTU"));
    // The half line of the log before is not put in front of the new one.
    f.apply(&read("half a li", true));
    f.apply(&read(&text(), true));
    let rows = f.drain();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].run_ms, T0);
}

#[test]
fn a_trade_before_any_log_time_is_no_row() {
    let mut f = TradeFold::new("LIVE");
    f.bytes(format!("{}\n", buy("300", "100 cSCU")).as_bytes());
    assert!(f.drain().is_empty());
}

#[test]
fn the_last_line_is_read_at_the_end_only() {
    let text = stamped("06.000", &buy("300", "100 cSCU"));
    let mut f = TradeFold::new("LIVE");
    f.bytes(text.trim_end().as_bytes());
    assert!(f.drain().is_empty());
    f.end();
    assert_eq!(f.drain().len(), 1);
}

#[test]
fn an_over_long_line_is_skipped_whole_or_in_parts() {
    let long = format!(
        "{} {}\n",
        stamped("06.000", &buy("300", "100 cSCU")).trim_end(),
        "x".repeat(LINE_MAX)
    );
    let next = stamped("07.000", &sell("Warehouse", "400", "1"));
    for size in [1 << 16, 4 << 20] {
        let mut f = TradeFold::new("LIVE");
        for part in (long.clone() + &next).as_bytes().chunks(size) {
            f.bytes(part);
        }
        let rows = f.drain();
        assert_eq!(rows.len(), 1, "{size}");
        assert_eq!(rows[0].side, Side::Sell);
        assert_eq!(rows[0].outcome, Outcome::Requested);
    }
}

#[test]
fn debug_text_names_nothing() {
    let mut f = TradeFold::new("LIVE");
    f.bytes(text().as_bytes());
    let debug = format!("{f:?} {:?}", f.drain());
    for secret in ["9600", "12800", "aaaaaaaa", "SCShop", "Test_Station"] {
        assert!(!debug.contains(secret), "{secret}");
    }
}
