//! Made-up ids, shops and amounts in the shapes of real lines.

use super::*;
use crate::gamelog::GameLog;

pub(super) const A: &str = "AAAAAAAA-0000-4000-8000-00000000000a";
pub(super) const T0: i64 = 1_767_323_045_000; // 2026-01-02T03:04:05Z

pub(super) fn buy(price: &str, qty: &str) -> String {
    format!(
        "[Notice] <CEntityComponentCommodityUIProvider::SendCommodityBuyRequest> Sending \
         SShopCommodityBuyRequest - playerId[770001] shopId[770002] shopName[SCShop_Test_Admin] \
         kioskId[770003] price[{price}] shopPricePerCentiSCU[1.500000] resourceGUID[{A}] \
         autoLoading[1] quantity[{qty}] Cargo Box Data: boxSize[32.000000] | unitAmount[2] \
         [Team_CoreGameplayFeatures][Shops][UI]"
    )
}

pub(super) fn sell(mode: &str, amount: &str, qty: &str) -> String {
    format!(
        "[Notice] <CEntityComponentCommodityUIProvider::SendCommoditySellRequest> Sending \
         SShopCommoditySellRequest - playerId[770001] shopId[770002] shopName[SCShop_Test_Admin] \
         kioskId[770003] amount[{amount}] resourceGUID[{A}] autoLoading[0] quantity[{qty}] \
         transactionMode[{mode}] Cargo Box Data:  [boxSize[32] | unitAmount[2]] \
         [Team_CoreGameplayFeatures][Shops][UI]"
    )
}

pub(super) fn error(kind: &str) -> String {
    format!(
        "[Error] <CEntityComponentCommodityUIProvider::RmToken_CommodityTransactionResponse> \
         Commodity Transaction Response Error - playerId[770001] result[InvalidQuantityError] \
         type[{kind}] [Team_CoreGameplayFeatures][Shops]"
    )
}

pub(super) fn place(p: &str) -> String {
    format!(
        "[Notice] <RequestLocationInventory> Player[TestPilot_1] requested inventory for \
         Location[{p}] [Team_X][Inventory]"
    )
}

fn fold(lines: &[(i64, String)]) -> Vec<Trade> {
    let mut t = Trades::default();
    for (at, l) in lines {
        t.line(l, Some(T0 + at), Some(T0));
    }
    t.list().cloned().collect()
}

#[test]
fn a_buy_and_a_sell_in_the_same_unit() {
    let got = fold(&[
        (0, place("Test_Station")),
        (1, buy("9600.000000", "6400.000000 cSCU")),
        (2, sell("Warehouse", "12800.000000", "64")),
    ]);
    let want = Trade {
        seq: 1,
        run_ms: Some(T0),
        t_ms: Some(T0 + 1),
        side: Side::Buy,
        commodity: A.to_lowercase(),
        quantity: 6400,
        unit: Unit::CentiScu,
        mode: None,
        total: 9600,
        auto_load: true,
        shop: "SCShop_Test_Admin".into(),
        place: Some("Test_Station".into()),
        outcome: Outcome::Requested,
    };
    assert!(got[0] == want);
    let sold = Trade {
        seq: 2,
        t_ms: Some(T0 + 2),
        side: Side::Sell,
        mode: Some("Warehouse".into()),
        total: 12800,
        auto_load: false,
        ..want
    };
    assert!(got[1] == sold);
}

#[test]
fn loose_items_are_not_scu() {
    for (mode, want) in [
        ("Entities", (1, Unit::Item)),
        ("ResourceContainer", (100, Unit::CentiScu)),
        ("Location", (100, Unit::CentiScu)),
    ] {
        let got = &fold(&[(0, sell(mode, "500", "1"))])[0];
        assert_eq!((got.quantity, got.unit), want, "{mode}");
        assert_eq!(got.mode.as_deref(), Some(mode));
    }
}

fn refused(lines: &[(i64, String)]) -> Vec<bool> {
    let out = fold(lines);
    out.iter()
        .map(|t| t.outcome != Outcome::Requested)
        .collect()
}

#[test]
fn an_error_refuses_the_oldest_unanswered_request_of_its_side() {
    let one = [(0, sell("Warehouse", "100", "1")), (900, error("Selling"))];
    assert_eq!(
        fold(&one)[0].outcome,
        Outcome::Refused {
            reason: "InvalidQuantityError".into()
        }
    );
    let a = (0, sell("Warehouse", "100", "1"));
    let b = (500, sell("Warehouse", "200", "2"));
    let c = (600, buy("300", "100 cSCU"));
    let abc = [a.clone(), b, c];
    let with = |more: &[(i64, String)]| refused(&[&abc[..], more].concat());
    let e = |at| (at, error("Selling"));
    assert_eq!(with(&[e(900)]), [true, false, false]);
    assert_eq!(with(&[e(900), e(1400)]), [true, true, false]);
    assert_eq!(with(&[e(900), e(1400), e(1500)]), [true, true, false]);
    assert_eq!(with(&[(900, error("Unknown"))]), [false; 3]);
    // A retry some seconds later has its own answer.
    let retry = [a, (5_000, sell("Warehouse", "200", "2")), e(6_000)];
    assert_eq!(refused(&retry), [false, true]);
}

#[test]
fn the_error_of_an_unreadable_request_is_not_put_on_another() {
    let got = refused(&[
        (0, sell("Warehouse", "100", "1")),
        (2_000, sell("Warehouse", "0", "0")),
        (2_900, error("Selling")),
        (3_100, error("Selling")),
    ]);
    // The first error is the oldest one's; the second has only the unreadable request left.
    assert_eq!(got, [true]);
    let got = refused(&[
        (0, sell("Warehouse", "100", "1")),
        (5_000, sell("Warehouse", "0", "0")),
        (5_900, error("Selling")),
    ]);
    assert_eq!(got, [false]);
}

#[test]
fn a_late_or_early_error_is_not_its() {
    for at in [REFUSAL_MS + 1, -1] {
        let got = fold(&[(0, buy("300", "100 cSCU")), (at, error("Buying"))]);
        assert_eq!(got[0].outcome, Outcome::Requested, "{at}");
    }
}

#[test]
fn a_stock_line_is_neither_a_trade_nor_a_receipt() {
    let stock = "[Notice] <CEntityComponentCommodityUIProvider::AddPlayerCommodityItem> \
                 AddingCommodityBox - playerId[770001] shopId[770002] shopName[SCShop_Test_Admin] \
                 commodityName[ResourceType.Other] Cargo Box Data:  [boxSize[32] | unitAmount[2]]";
    let got = fold(&[(0, buy("300", "100 cSCU")), (1, stock.into())]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].commodity, A.to_lowercase());
    assert_eq!(got[0].outcome, Outcome::Requested);
}

#[test]
fn the_place_is_dropped_when_you_move() {
    for moved in [
        "[Notice] <Quantum Drive Arrived - Arrived at Final Destination> x",
        "[Notice] <Join PU> address[192.0.2.7]",
        "[Notice] <Update Shard Id> New Shard Id: x",
        "Loading screen for pu : SC_Frontend closed after 3 seconds",
    ] {
        let got = fold(&[
            (0, place("Test_Station")),
            (1, moved.into()),
            (2, buy("300", "100 cSCU")),
        ]);
        assert_eq!(got[0].place, None, "{moved}");
    }
}

#[test]
fn a_line_that_does_not_parse_is_no_trade() {
    let good = buy("300", "100 cSCU");
    assert_eq!(fold(&[(0, good.clone())]).len(), 1);
    for bad in [
        buy("0", "100 cSCU"),
        buy("-5", "100 cSCU"),
        buy("NaN", "100 cSCU"),
        buy("inf", "100 cSCU"),
        buy("300", "100"),
        buy("300", "100 SCU"),
        good.replace(A, "not-a-guid"),
        good.replace("resourceGUID", "other"),
        good.replace("SCShop_Test_Admin", "a b"),
        good.split("quantity").next().unwrap().into(),
        sell("Warehouse", "", "1"),
        sell("Warehouse", "5", "1 cSCU"),
    ] {
        assert!(fold(&[(0, bad.clone())]).is_empty(), "{bad}");
    }
}

#[test]
fn the_list_is_bounded_and_carries_no_id() {
    let mut t = Trades::default();
    for i in 0..TRADES_CAP as i64 + 5 {
        t.line(&buy("300", "100 cSCU"), Some(T0 + i), None);
    }
    assert_eq!(t.list().len(), TRADES_CAP);
    assert_eq!(t.list().next().unwrap().seq, 6);
    let json = serde_json::to_string(t.list().next().unwrap()).unwrap();
    assert!(!json.contains("7700"), "{json}");
}

pub(super) fn stamped(ms: &str, body: &str) -> String {
    format!("<2026-01-02T03:04:{ms}Z> {body}\n")
}

fn trades(log: &GameLog) -> Vec<Trade> {
    log.trades().unwrap().list().cloned().collect()
}

#[test]
fn a_log_read_again_adds_nothing_and_another_log_has_its_own_run() {
    let first = [
        stamped("05.000", "Log started on Fri Jan  2 03:04:05 2026"),
        stamped("06.000", &sell("Warehouse", "100", "1")),
        stamped("06.900", &error("Selling")),
        // Same goods a moment later: a second trade.
        stamped("09.000", &sell("Warehouse", "100", "1")),
    ]
    .concat();
    let mut log = GameLog::new(false);
    log.set_trades(true);
    log.feed_bytes(first.as_bytes());
    let once = trades(&log);
    assert_eq!(once.len(), 2);
    assert!(once.iter().all(|t| t.run_ms == Some(T0)));
    log.reset();
    log.feed_bytes(first.as_bytes());
    assert!(trades(&log) == once);
    log.reset();
    log.feed_bytes(first.replace("03:04", "04:04").as_bytes());
    let all = trades(&log);
    assert_eq!(all.len(), 4);
    assert_eq!(all[2].run_ms, Some(T0 + 3_600_000));
}

/// Amounts must not reach the view (LAN devices), the events (bridge), the version that sends
/// both, or a debug text; and nothing is read before someone asks.
#[test]
fn trades_are_off_until_asked_for_and_stay_out_of_everything_else() {
    let line = stamped("06.000", &buy("987654.000000", "100 cSCU"));
    let mut log = GameLog::new(false);
    log.feed_bytes(stamped("05.000", "Log started on Fri Jan  2 03:04:05 2026").as_bytes());
    log.feed_bytes(line.as_bytes());
    assert!(log.trades().is_none());
    let view = |log: &GameLog| serde_json::to_value(log.view("game_log", true, 0)).unwrap();
    let before = (log.version(), view(&log));
    log.set_trades(true);
    log.feed_bytes(line.as_bytes());
    assert_eq!(trades(&log)[0].total, 987_654);
    assert_eq!((log.version(), view(&log)), before);
    let debug = format!("{log:?} {:?}", trades(&log));
    for secret in ["987654", "aaaaaaaa", "SCShop", "7700"] {
        assert!(!debug.contains(secret), "{secret}");
    }
    log.set_trades(false);
    assert!(log.trades().is_none());
}
