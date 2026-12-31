//! Made-up trades: 1 SCU is 100 of a row's quantity.

use super::super::Outcome;
use super::super::store::tests::row;
use super::*;

const DAY: i64 = 24 * 60 * 60 * 1000;

fn trade(run_ms: i64, t_ms: i64, side: Side, scu: u64, total: u64) -> Row {
    Row {
        run_ms,
        ..row(t_ms, side, scu * 100, total)
    }
}

use Side::{Buy, Sell};

fn refuse(mut r: Row) -> Row {
    r.outcome = Outcome::Refused {
        reason: "InvalidQuantityError".into(),
    };
    r
}

/// (matched SCU, cost, other sales, result) of row `i`.
fn sold(l: &Ledger, i: usize) -> (u64, u64, u64, Option<i64>) {
    let r = l.results[i].unwrap();
    (r.matched_quantity / 100, r.cost, r.other_sales, r.result)
}

/// (held, stale) cost of the only channel.
fn left(l: &Ledger) -> (u64, u64) {
    assert_eq!(l.channels.len(), 1);
    (l.channels[0].held_cost, l.channels[0].stale_cost)
}

/// The worked example of the spec.
#[test]
fn a_lost_cargo_does_not_change_the_next_runs_result() {
    let rows = [
        trade(1, 1, Buy, 100, 600_000),
        trade(DAY, DAY + 1, Buy, 100, 700_000),
        trade(DAY, DAY + 2, Sell, 100, 750_000),
    ];
    let l = ledger(&rows, 2 * DAY);
    assert!(l.results[0].is_none() && l.results[1].is_none());
    assert_eq!(sold(&l, 2), (100, 700_000, 0, Some(50_000)));
    assert_eq!(l.channels[0].sums.result, 50_000);
    assert_eq!(left(&l), (600_000, 0));
    let l = ledger(&rows, 1 + STALE_MS + 1);
    assert_eq!(l.channels[0].sums.result, 50_000);
    // The lost cargo is one lot with the empty rest of the second run.
    assert_eq!(left(&l), (0, 600_000));
}

#[test]
fn a_sell_takes_its_own_run_first_then_older_stock_then_nothing() {
    let rows = [
        trade(1, 1, Buy, 10, 1_000),
        trade(2, DAY, Buy, 10, 2_000),
        trade(3, 2 * DAY, Buy, 10, 9_000),
        trade(3, 2 * DAY + 1, Sell, 15, 30_000),
        trade(3, 2 * DAY + 2, Sell, 20, 20_000),
    ];
    let l = ledger(&rows, 3 * DAY);
    // 10 of its own run, 5 of the 20 older ones at their average.
    assert_eq!(sold(&l, 3), (15, 9_750, 0, Some(20_250)));
    // The 15 older ones left; 5 with no known purchase.
    assert_eq!(sold(&l, 4), (15, 2_250, 5_000, Some(12_750)));
    assert_eq!(left(&l), (0, 0));
    let sums = l.channels[0].sums;
    assert_eq!((sums.bought, sums.sold), (12_000, 50_000));
    assert_eq!((sums.result, sums.other_sales), (33_000, 5_000));
    assert!(l.channels[0].held.is_empty());
}

#[test]
fn a_loss_is_negative_and_nothing_matched_is_no_result() {
    let l = ledger(&[trade(1, 1, Buy, 1, 500), trade(1, 2, Sell, 1, 300)], DAY);
    assert_eq!(sold(&l, 1), (1, 500, 0, Some(-200)));
    let l = ledger(&[trade(1, 2, Sell, 1, 300)], DAY);
    assert_eq!(sold(&l, 0), (0, 0, 300, None));
    assert_eq!(l.channels[0].sums.result, 0);
}

#[test]
fn older_stock_is_matched_up_to_30_days_after_its_newest_buy() {
    for (at, matched) in [(DAY + STALE_MS, true), (DAY + STALE_MS + 1, false)] {
        let rows = [
            trade(1, 1, Buy, 1, 100),
            trade(2, DAY, Buy, 1, 300),
            trade(3, at, Sell, 1, 1_000),
        ];
        let l = ledger(&rows, at);
        if matched {
            assert_eq!(sold(&l, 2), (1, 200, 0, Some(800)));
            assert_eq!(left(&l), (200, 0));
            let l = ledger(&rows, at + 1);
            assert_eq!(left(&l), (0, 200), "held stock is looked at as of now");
        } else {
            assert_eq!(sold(&l, 2), (0, 0, 1_000, None));
            assert_eq!(left(&l), (0, 400));
        }
    }
}

#[test]
fn a_new_buy_does_not_bring_stale_stock_back() {
    let at = STALE_MS + 10;
    let rows = [
        trade(1, 1, Buy, 1, 100),
        trade(2, at, Buy, 1, 300),
        trade(3, at + 1, Sell, 2, 1_000),
    ];
    let l = ledger(&rows, at + 1);
    assert_eq!(sold(&l, 2), (1, 300, 500, Some(200)));
    let held = &l.channels[0].held[0];
    assert_eq!((held.quantity, held.cost), (0, 0));
    assert_eq!((held.stale_quantity, held.stale_cost), (100, 100));
}

#[test]
fn loose_items_are_never_matched() {
    let mut item = trade(1, 2, Sell, 0, 700);
    (item.quantity, item.unit) = (3, Unit::Item);
    let l = ledger(&[trade(1, 1, Buy, 1, 100), item], DAY);
    assert_eq!(sold(&l, 1), (0, 0, 700, None));
    assert_eq!(left(&l), (100, 0));
}

#[test]
fn a_refused_row_is_counted_and_in_no_sum() {
    let rows = [
        refuse(trade(1, 1, Buy, 1, 100)),
        trade(1, 2, Sell, 1, 300),
        refuse(trade(1, 3, Sell, 1, 300)),
    ];
    let l = ledger(&rows, DAY);
    assert!(l.results[0].is_none() && l.results[2].is_none());
    let want = Sums {
        trades: 3,
        refused: 2,
        bought: 0,
        sold: 300,
        result: 0,
        other_sales: 300,
    };
    assert!(l.channels[0].sums == want);
    assert_eq!(left(&l), (0, 0));
}

#[test]
fn channels_and_commodities_stay_apart_and_sessions_are_newest_first() {
    let mut ptu = trade(1, 1, Buy, 1, 100);
    ptu.channel = "PTU".into();
    let mut other = trade(1, 2, Buy, 1, 200);
    other.commodity = "bbbbbbbb-0000-4000-8000-00000000000b".into();
    let rows = [
        ptu,
        other,
        trade(5, 6, Sell, 1, 1_000),
        trade(7, 8, Buy, 1, 400),
        trade(7, 9, Sell, 1, 500),
    ];
    let l = ledger(&rows, DAY);
    assert_eq!(sold(&l, 2), (0, 0, 1_000, None));
    let names: Vec<_> = l.channels.iter().map(|c| c.channel.as_str()).collect();
    assert_eq!(names, ["LIVE", "PTU"]);
    let live = &l.channels[0];
    let runs: Vec<_> = live
        .sessions
        .iter()
        .map(|s| (s.run_ms, s.sums.trades, s.sums.result))
        .collect();
    assert_eq!(runs, [(7, 2, 100), (5, 1, 0), (1, 1, 0)]);
    assert_eq!(live.held.len(), 1);
    assert_eq!(live.held_cost, 200);
    assert_eq!(l.channels[1].held_cost, 100);
}

#[test]
fn the_order_of_the_rows_does_not_matter() {
    // A buy and its sell in one millisecond too.
    let rows = [
        trade(1, 5, Sell, 1, 300),
        trade(1, 5, Buy, 2, 100),
        trade(1, 1, Buy, 1, 80),
    ];
    let l = ledger(&rows, DAY);
    assert_eq!(sold(&l, 0), (1, 60, 0, Some(240)));
    assert_eq!(left(&l), (120, 0));
    assert!(ledger(&[], DAY).channels.is_empty());
}

/// Odd numbers that do not divide: the parts add up to the whole, and an empty lot cost nothing.
#[test]
fn no_auec_is_lost_or_made() {
    let mut seed = 7u64;
    let mut random = |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % below
    };
    for _ in 0..200 {
        let mut t = 0;
        let rows: Vec<Row> = (0..60)
            .map(|_| {
                t += random(3 * DAY as u64) as i64;
                let side = if random(2) == 0 { Buy } else { Sell };
                Row {
                    run_ms: t / (5 * DAY),
                    ..row(t, side, 1 + random(1_000), 1 + random(1_000_000))
                }
            })
            .collect();
        let l = ledger(&rows, t);
        let c = &l.channels[0];
        let sells = || l.results.iter().flatten();
        let cost: u64 = sells().map(|s| s.cost).sum();
        assert_eq!(c.sums.bought, cost + c.held_cost + c.stale_cost);
        let matched = (c.sums.sold - c.sums.other_sales) as i64;
        assert_eq!(c.sums.result, matched - cost as i64);
        let bought: u64 = rows
            .iter()
            .filter(|r| r.side == Buy)
            .map(|r| r.quantity)
            .sum();
        let gone: u64 = sells().map(|s| s.matched_quantity).sum();
        let h = c.held.first();
        assert_eq!(
            bought,
            gone + h.map_or(0, |h| h.quantity + h.stale_quantity)
        );
        assert!(h.is_none_or(|h| h.quantity > 0 || h.cost == 0));
        let runs: i64 = c.sessions.iter().map(|s| s.sums.result).sum();
        assert_eq!(runs, c.sums.result);
    }
}

/// As many rows of the largest amount as the store keeps.
#[test]
fn the_largest_sums_fit() {
    let n = super::super::store::MAX_ROWS as i64;
    let most = 1_000_000_000_000_000;
    let rows: Vec<Row> = (0..n).map(|t| row(t, Buy, most, most)).collect();
    assert_eq!(left(&ledger(&rows, n)), (n as u64 * most, 0));
}

#[test]
fn debug_text_names_nothing() {
    let l = ledger(&[trade(1, 1, Sell, 1, 987_654)], DAY);
    assert_eq!(format!("{l:?}"), "Ledger(1)");
}
