//! Trade log contract tests: samples, the TS mirror, off refuses everything, what the view adds
//! up to, and that no amount leaves the app's own window.

use super::mock::MockBackend;
use super::tests::{app_src, names, ts_union};
use super::trade_log::*;
use super::types::ErrorCode;
use crate::tradelog::Status;
use serde_json::{Value, json};
use starorg_telemetry::gamelog::trades::{Side, Unit};

fn on_mock() -> MockBackend {
    let b = MockBackend::default();
    b.trade_log_set_switch(true).unwrap();
    b
}

fn view(b: &MockBackend, channel: Option<&str>) -> TradeLogView {
    b.trade_log_view(TradeLogRequest {
        channel: channel.map(Into::into),
        have: None,
    })
    .unwrap()
}

fn ledger(b: &MockBackend, channel: Option<&str>) -> TradeLogLedger {
    view(b, channel).ledger.unwrap()
}

/// Merged into samples.gen.json by `tests::samples`; the browser mock starts from them.
pub(super) fn trade_log_samples() -> Vec<(&'static str, Value)> {
    let b = on_mock();
    let first = view(&b, None);
    let ptu = view(&b, Some("PTU"));
    let read = b.trade_log_read_old().unwrap();
    let older = view(&b, None);
    let cleared = b.trade_log_clear().unwrap();
    vec![
        ("trade_log_view", json!(first)),
        (
            "trade_log_views",
            json!({"LIVE": first, "PTU": ptu, "older": older, "empty": view(&b, None)}),
        ),
        ("trade_log_read_old", json!(read)),
        ("trade_log_clear", json!(cleared)),
    ]
}

#[test]
fn off_answers_nothing() {
    let b = MockBackend::default();
    let all = [
        b.trade_log_view(TradeLogRequest::default()).err(),
        b.trade_log_read_old().err(),
        b.trade_log_clear().err(),
    ];
    assert_eq!(all.len(), TRADE_LOG_COMMAND_NAMES.len());
    for e in all {
        let e = e.unwrap();
        assert_eq!(
            (e.code, e.message.as_str()),
            (ErrorCode::Invalid, "Trade log is off.")
        );
    }
    b.trade_log_set_switch(true).unwrap();
    assert!(!ledger(&b, None).rows.is_empty(), "nothing was cleared");
}

#[test]
fn the_view_lists_the_newest_trade_first_with_what_each_sell_came_to() {
    let l = ledger(&on_mock(), None);
    assert_eq!(l.channel.as_deref(), Some("LIVE"));
    assert_eq!(l.channels, ["LIVE", "PTU"]);
    assert!(l.rows.windows(2).all(|w| w[0].t_ms > w[1].t_ms));
    let sell = |name: &str, run: i64| {
        l.rows
            .iter()
            .find(|r| r.side == Side::Sell && r.name == name && r.run_ms == run)
            .and_then(|r| r.result.clone())
            .unwrap()
    };
    let (second, first) = (l.sessions[0].run_ms, l.sessions[1].run_ms);
    assert!(l.sessions.len() == 2 && second > first);
    let whole = sell("Example ore", first);
    assert_eq!((whole.result, whole.other_sales), (Some(67_200), 0));
    // 32 of 48 SCU: two thirds of the 340,800, less the 195,200 they cost.
    let part = sell("Example ore", second);
    assert_eq!(part.matched_quantity, 3_200);
    assert_eq!((part.result, part.other_sales), (Some(32_000), 113_600));
    for (name, total) in [("Example scrap", 122_400), ("Example gem", 26_600)] {
        let none = sell(name, second);
        assert_eq!((none.result, none.other_sales), (None, total), "{name}");
    }
    assert!(l.rows.iter().any(|r| r.unit == Unit::Item));
    assert!(l.rows.iter().any(|r| r.place.is_none()));
    let refused = l.rows.iter().find(|r| r.refused.is_some()).unwrap();
    assert_eq!(refused.refused.as_deref(), Some("InvalidQuantityError"));

    // The refused one is counted and in no sum.
    let s = &l.sums;
    assert_eq!((s.trades, s.refused), (9, 1));
    assert_eq!(s.bought, 384_000 + 48_000 + 195_200 + 88_000);
    assert_eq!(s.sold, 451_200 + 340_800 + 122_400 + 26_600);
    assert_eq!((s.result, s.other_sales), (99_200, 262_600));
    let by_session: i64 = l.sessions.iter().map(|x| x.sums.result).sum();
    assert_eq!(by_session, s.result);
    let held: Vec<(&str, u64)> = l.held.iter().map(|h| (h.name.as_str(), h.cost)).collect();
    assert_eq!(
        held,
        [
            ("Example food", 48_000),
            ("Unknown commodity (1a2b3c4d)", 88_000)
        ]
    );
    assert_eq!((l.held_cost, l.stale_cost), (136_000, 0));

    // A channel's sums hold no other channel's trade.
    let ptu = ledger(&on_mock(), Some("PTU"));
    assert_eq!((ptu.sums.trades, ptu.sums.result), (2, -800));
    let none = ledger(&on_mock(), Some("EPTU"));
    assert!(none.rows.is_empty() && none.sums == TradeLogSums::default());
}

#[test]
fn a_ledger_the_page_holds_is_not_sent_again() {
    let b = on_mock();
    let v = view(&b, None);
    let ask = |channel: Option<&str>| {
        b.trade_log_view(TradeLogRequest {
            channel: channel.map(Into::into),
            have: Some(v.stamp.clone()),
        })
        .unwrap()
    };
    assert!(ask(None).ledger.is_none() && ask(Some("LIVE")).ledger.is_none());
    assert!(ask(Some("PTU")).ledger.is_some());
    b.trade_log_read_old().unwrap();
    let newer = ask(None);
    assert!(newer.stamp != v.stamp && newer.ledger.unwrap().rows.len() == 11);
}

#[test]
fn a_clear_empties_every_channel_for_good() {
    let b = on_mock();
    b.trade_log_clear().unwrap();
    b.trade_log_read_old().unwrap();
    let l = ledger(&b, None);
    assert!(l.rows.is_empty() && l.held.is_empty() && l.sessions.is_empty());
    assert_eq!(l.channels, ["LIVE"], "the one followed");
}

#[test]
fn over_ipc() {
    let v = super::tests::ipc_on(on_mock(), "trade_log_view", json!({"req": {}})).unwrap();
    assert_eq!(v["ledger"]["channel"], json!("LIVE"));
    assert_eq!(v["status"]["reader"], json!("following"));
    let e = super::tests::ipc("trade_log_clear", json!({})).unwrap_err();
    assert_eq!(e["message"], json!("Trade log is off."));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    use TradeLogOldState as O;
    use TradeLogReader as R;
    let ts = std::fs::read_to_string(app_src().join("tradelog.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "TradeLogReader"),
        names(&[
            R::Stopped,
            R::Starting,
            R::NoChannel,
            R::NoLog,
            R::CatchingUp,
            R::Following
        ])
    );
    assert_eq!(
        ts_union(&ts, "TradeLogOldState"),
        names(&[O::Idle, O::Reading, O::Done])
    );
    assert_eq!(
        ts_union(&ts, "TradeLogSide"),
        names(&[Side::Buy, Side::Sell])
    );
    assert_eq!(
        ts_union(&ts, "TradeLogUnit"),
        names(&[Unit::CentiScu, Unit::Item])
    );
    for n in TRADE_LOG_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
        assert!(ts.contains(&format!("'{n}'")), "{n}");
    }
}

/// Only the app's own window may ask: no display, game overlay or paired device.
#[test]
fn no_other_window_and_no_device_may_ask() {
    let remote = crate::lan::project::remote_not_served();
    for n in TRADE_LOG_COMMAND_NAMES {
        assert!(remote.contains(n), "{n}");
        for label in [crate::display::DISPLAY_LABEL, crate::game_overlay::LABEL] {
            assert!(!crate::display::display_may_call(label, n), "{label}: {n}");
        }
    }
    let command = |n: &&str| n.starts_with("trade");
    assert_eq!(
        super::COMMAND_NAMES.iter().filter(|n| command(n)).count(),
        TRADE_LOG_COMMAND_NAMES.len(),
        "a new command belongs in the list above"
    );
}

#[test]
fn no_debug_text_has_an_amount_a_commodity_or_a_place() {
    let b = on_mock();
    let v = view(&b, None);
    let l = v.ledger.clone().unwrap();
    let status: Status = b.trade_log_host().status();
    let text = format!(
        "{v:?} {l:?} {:?} {:?} {:?} {:?} {:?} {:?} {status:?}",
        l.rows,
        l.sums,
        l.held,
        l.sessions,
        l.rows.iter().find_map(|r| r.result.clone()),
        v.status,
    );
    assert!(text.contains("TradeLogRow"));
    for word in ["451200", "67200", "Example", "a1000001", "SCShop"] {
        assert!(!text.contains(word), "{word}");
    }
    assert!(!text.contains("99200") && !text.contains("136000"));
}

/// Privacy, by the code: what sends or serves data, the diagnostics report and what writes to a
/// screen over the game do not know the trades.
#[test]
fn nothing_that_sends_data_knows_the_trades() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fn files(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if p.is_dir() {
            for e in std::fs::read_dir(p).unwrap() {
                files(&e.unwrap().path(), out);
            }
        } else if p.extension().is_some_and(|e| e == "rs" || e == "json") {
            out.push(p.to_path_buf());
        }
    }
    let mut senders = Vec::new();
    for p in [
        "crates/starorg-bridge/src",
        "crates/starorg-lan/src",
        "crates/starorg-relay",
        "crates/starorg-mcp/src",
        "crates/starorg-net/src",
        "crates/starorg-cli/src",
        "crates/starorg-signals/src",
        "app/src-tauri/display-commands.json",
        "app/src-tauri/game-overlay-commands.json",
        "app/src-tauri/src/bridge",
        "app/src-tauri/src/bridge.rs",
        "app/src-tauri/src/display.rs",
        "app/src-tauri/src/game_overlay",
        "app/src-tauri/src/lan",
        "app/src-tauri/src/lan.rs",
        "app/src-tauri/src/relay.rs",
        "app/src-tauri/src/mcp.rs",
        "app/src-tauri/src/overlay",
        "app/src-tauri/src/overlay.rs",
        "app/src-tauri/src/plugins/sandbox/services",
        "app/src-tauri/src/signal_feed.rs",
        "app/src-tauri/src/telemetry.rs",
        "app/src-tauri/src/telemetry_hub.rs",
        "app/src-tauri/src/contract/real/diag.rs",
    ] {
        let at = root.join(p);
        assert!(at.exists(), "{p}");
        files(&at, &mut senders);
    }
    for f in senders {
        let text = std::fs::read_to_string(&f).unwrap();
        for word in [
            "trade_log",
            "TradeLog",
            "tradelog",
            "telemetry/trades",
            "gamelog::trades",
            "set_trades",
            ".trades()",
        ] {
            assert!(!text.contains(word), "{word} in {}", f.display());
        }
    }
}
