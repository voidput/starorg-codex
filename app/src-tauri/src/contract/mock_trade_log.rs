//! The Trade log on the mock backend: made-up trades in memory, off at first as in a new config.
//! No file is read or written and no thread runs. The rows cover what the page can show: a sell
//! with a known purchase, one with a part of it, one with none, loose items, a refused request, a
//! commodity the game data does not have, no known place, two game sessions and a second channel.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use starorg_telemetry::gamelog::trades::store::Row;
use starorg_telemetry::gamelog::trades::{Outcome, Side, Unit};

use super::mock::MockBackend;
use super::trade_log::*;
use super::types::{CmdResult, ErrorCode};
use crate::tradelog::{Status, TradeLogHost, TradeSource};

/// Where the mock says the trades are (kept in memory, never written).
pub const DIR: &str = "/synthetic/data/telemetry/trades";

/// 2026-11-14T20:10:00Z, the mock's own evening.
const NOW_MS: i64 = 1_794_687_000_000;
const MIN: i64 = 60_000;
/// The two game sessions of LIVE: two evenings before, and this one.
const FIRST: i64 = NOW_MS - 2 * 24 * 60 * MIN - 70 * MIN;
const SECOND: i64 = NOW_MS - 95 * MIN;
/// Of PTU.
const TEST: i64 = NOW_MS - 6 * 24 * 60 * MIN;
/// In an older log.
const OLD: i64 = NOW_MS - 9 * 24 * 60 * MIN;

const ORE: &str = "a1000001-0000-4000-8000-000000000001";
const FOOD: &str = "a1000002-0000-4000-8000-000000000002";
const GEM: &str = "a1000003-0000-4000-8000-000000000003";
const SCRAP: &str = "a1000004-0000-4000-8000-000000000004";
/// In no game data.
const NEW: &str = "1a2b3c4d-0000-4000-8000-000000000005";
const NAMES: [(&str, &str); 4] = [
    (ORE, "Example ore"),
    (FOOD, "Example food"),
    (GEM, "Example gem"),
    (SCRAP, "Example scrap"),
];

pub struct MockTradeLog {
    on: AtomicBool,
    host: Arc<TradeLogHost>,
}

/// A request of LIVE's session `run`, `min` minutes into it; `scu` whole SCU.
fn row(run: i64, min: i64, side: Side, commodity: &str, scu: u64, total: u64) -> Row {
    Row {
        channel: "LIVE".into(),
        run_ms: run,
        t_ms: run + min * MIN,
        side,
        commodity: commodity.into(),
        quantity: scu * 100,
        unit: Unit::CentiScu,
        mode: (side == Side::Sell).then(|| "ResourceContainer".into()),
        total,
        auto_load: side == Side::Buy,
        shop: "SCShop_Example_Admin".into(),
        place: Some("Example_Station".into()),
        outcome: Outcome::Requested,
    }
}

fn rows() -> Vec<Row> {
    use Side::{Buy, Sell};
    let nowhere = |r: Row| Row { place: None, ..r };
    vec![
        // Two evenings ago: all sold, then a hold that was never seen sold.
        row(FIRST, 12, Buy, ORE, 64, 384_000),
        row(FIRST, 41, Sell, ORE, 64, 451_200),
        row(FIRST, 55, Buy, FOOD, 32, 48_000),
        // This evening: of the 48 SCU sold, 32 were bought.
        nowhere(row(SECOND, 9, Buy, ORE, 32, 195_200)),
        Row {
            outcome: Outcome::Refused {
                reason: "InvalidQuantityError".into(),
            },
            ..row(SECOND, 10, Buy, ORE, 96, 585_600)
        },
        row(SECOND, 38, Sell, ORE, 48, 340_800),
        // Never bought: salvaged.
        nowhere(row(SECOND, 44, Sell, SCRAP, 18, 122_400)),
        Row {
            quantity: 7,
            unit: Unit::Item,
            mode: Some("Entities".into()),
            ..row(SECOND, 52, Sell, GEM, 1, 26_600)
        },
        row(SECOND, 71, Buy, NEW, 16, 88_000),
        Row {
            channel: "PTU".into(),
            ..row(TEST, 20, Buy, FOOD, 8, 11_200)
        },
        Row {
            channel: "PTU".into(),
            ..row(TEST, 35, Sell, FOOD, 8, 10_400)
        },
    ]
}

/// What "Read older game logs" finds.
fn old_rows() -> Vec<Row> {
    vec![
        row(OLD, 15, Side::Buy, SCRAP, 24, 144_000),
        row(OLD, 48, Side::Sell, SCRAP, 24, 163_200),
    ]
}

impl Default for MockTradeLog {
    fn default() -> Self {
        let host = TradeLogHost::new(None);
        host.store().add(rows());
        host.set_status(Status {
            reader: TradeLogReader::Following,
            channel: Some("LIVE".into()),
            ..Status::default()
        });
        Self {
            on: AtomicBool::new(false),
            host: Arc::new(host),
        }
    }
}

impl MockTradeLog {
    /// Bytes and files for the Storage card.
    pub fn usage(&self) -> (u64, u64) {
        self.host.store().usage()
    }
}

impl TradeLogBackend for MockBackend {
    fn trade_log_switch(&self) -> bool {
        self.trade_log.on.load(Ordering::Relaxed)
    }

    fn trade_log_set_switch(&self, on: bool) -> CmdResult<()> {
        self.trade_log.on.store(on, Ordering::Relaxed);
        Ok(())
    }

    fn trade_log_host(&self) -> &Arc<TradeLogHost> {
        &self.trade_log.host
    }

    fn trade_log_now_ms(&self) -> i64 {
        NOW_MS
    }

    fn trade_log_source(&self) -> Option<TradeSource> {
        Some(TradeSource {
            channel: "LIVE".into(),
            dir: PathBuf::from("/synthetic/StarCitizen/LIVE"),
        })
    }

    fn trade_log_names(&self, _channel: &str, ids: &BTreeSet<String>) -> Names {
        NAMES
            .iter()
            .filter(|(id, _)| ids.contains(*id))
            .map(|(id, n)| ((*id).into(), (*n).into()))
            .collect()
    }

    /// At once: three files, one of which could not be read.
    fn trade_log_read_old(&self) -> CmdResult<TradeLogStatus> {
        if !self.trade_log_switch() {
            return Err(super::types::AppError::new(
                ErrorCode::Invalid,
                "Trade log is off.",
            ));
        }
        let host = &self.trade_log.host;
        host.store().add(old_rows());
        host.set_status(Status {
            old_logs: TradeLogOldLogs {
                state: TradeLogOldState::Done,
                channel: Some("LIVE".into()),
                files: 3,
                files_read: 2,
                files_failed: 1,
            },
            ..host.status()
        });
        Ok(self.trade_log_status())
    }
}
