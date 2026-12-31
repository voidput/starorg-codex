//! The Trade log in contract form (docs/plans/specs/trade-log.md): the commodity trades of
//! Game.log, what they add up to, reading the older logs and Clear. Self-contained like
//! [`super::settings_backup`]: types, the [`TradeLogBackend`] half of the backend and the commands
//! live here. Mirrored in `app/src/lib/contract/tradelog.ts`.
//!
//! - While the plugin is off every command is refused, before anything is read. The file stays.
//! - Everything is a **request**: the log has no line that a trade went through, only one when the
//!   server turned it down. A refused row is in no sum.
//! - `result` is the *estimated trading result*, never a profit: sells matched to the buys the log
//!   knows ([`starorg_telemetry::gamelog::trades::ledger`]). What was sold with no known purchase
//!   stands apart in `other_sales`.
//! - Quantities are hundredths of an SCU, or a count for loose items. Totals are whole aUEC.
//! - A commodity's name comes from the app's game data by its record id when the view is built. It
//!   is never stored and never taken from the log.
//! - **Amounts go to the app's own window only**: no other window, paired device, server, Activity
//!   line or `Debug` text of these types gets one.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use starorg_telemetry::gamelog::trades::ledger::{self, Ledger};
use starorg_telemetry::gamelog::trades::store::Row;
use starorg_telemetry::gamelog::trades::{Outcome, Side, Unit};

use super::types::*;
use super::{BackendState, run};
use crate::tradelog::{NoOldLogs, Status, TradeLogHost, TradeSource};

/// `trade_log_view`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeLogRequest {
    /// `null`: the channel followed, or the one of the newest trade when that has none.
    pub channel: Option<String>,
    /// The `stamp` of the ledger the page holds: when nothing changed the answer has none.
    pub have: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TradeLogReader {
    /// Not running.
    #[default]
    Stopped,
    Starting,
    /// No game channel was found.
    NoChannel,
    /// The channel has no Game.log.
    NoLog,
    /// A long log is still being read.
    CatchingUp,
    Following,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TradeLogOldState {
    /// Not asked for since the plugin started.
    #[default]
    Idle,
    Reading,
    Done,
}

/// "Read older game logs". While `reading`, `files` is 0 until the folder was looked at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeLogOldLogs {
    pub state: TradeLogOldState,
    /// Whose older logs.
    pub channel: Option<String>,
    /// Files not read before this pass; those done are in the next two.
    pub files: u32,
    pub files_read: u32,
    /// Files that could not be read. Asking again tries them again.
    pub files_failed: u32,
}

/// The reader. No amount in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogStatus {
    pub reader: TradeLogReader,
    /// The channel followed.
    pub channel: Option<String>,
    pub old_logs: TradeLogOldLogs,
    /// Why the file is not read or not written, with its path.
    pub error: Option<String>,
}

/// What a sell that was not refused came to.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogResult {
    /// Hundredths of an SCU with a known purchase.
    pub matched_quantity: u64,
    /// aUEC they were bought for.
    pub cost: u64,
    /// The part of the total that is a sale with no known purchase.
    pub other_sales: u64,
    /// The estimated trading result; `null` when nothing was matched.
    pub result: Option<i64>,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogRow {
    /// The game session (one Game.log): the time of its first line, Unix ms.
    pub run_ms: i64,
    pub t_ms: i64,
    pub side: Side,
    /// Record id.
    pub commodity: String,
    /// Its display name, or "Unknown commodity (1a2b3c4d)".
    pub name: String,
    pub quantity: u64,
    pub unit: Unit,
    /// A sell's `transactionMode`, as the log names it.
    pub mode: Option<String>,
    /// aUEC for all of it.
    pub total: u64,
    pub auto_load: bool,
    /// The shop's class name.
    pub shop: String,
    /// The place's name in the log, when it was known.
    pub place: Option<String>,
    /// The server's reason, as the log names it; `null`: no refusal seen.
    pub refused: Option<String>,
    /// Of a sell that was not refused.
    pub result: Option<TradeLogResult>,
}

/// aUEC but for the two counts.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
pub struct TradeLogSums {
    /// Every row, the refused ones too.
    pub trades: u32,
    pub refused: u32,
    pub bought: u64,
    pub sold: u64,
    /// The estimated trading result.
    pub result: i64,
    /// Sales with no known purchase: in `sold`, not in `result`.
    pub other_sales: u64,
}

/// A commodity bought and not seen sold.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogHeld {
    pub commodity: String,
    pub name: String,
    /// Hundredths of an SCU, and what they were bought for.
    pub quantity: u64,
    pub cost: u64,
    /// The same of stock bought more than 30 days ago: it is matched to no sell any more.
    pub stale_quantity: u64,
    pub stale_cost: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogSession {
    pub run_ms: i64,
    pub sums: TradeLogSums,
}

/// One channel's trades.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogLedger {
    /// `null`: no channel is known yet.
    pub channel: Option<String>,
    /// Every channel with trades, and the one followed, by name.
    pub channels: Vec<String>,
    pub sums: TradeLogSums,
    pub held_cost: u64,
    pub stale_cost: u64,
    /// By name.
    pub held: Vec<TradeLogHeld>,
    /// Newest first.
    pub sessions: Vec<TradeLogSession>,
    /// Newest first.
    pub rows: Vec<TradeLogRow>,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TradeLogView {
    pub status: TradeLogStatus,
    /// Of the ledger as it is now ([`TradeLogRequest::have`]).
    pub stamp: String,
    /// `null`: the page holds it already.
    pub ledger: Option<TradeLogLedger>,
}

/// The type's name alone: amounts, commodities and places stay out of every `Debug` text.
macro_rules! no_amounts {
    ($($t:ident),*) => {
        $(impl fmt::Debug for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(stringify!($t))
            }
        })*
    };
}
no_amounts!(
    TradeLogResult,
    TradeLogRow,
    TradeLogSums,
    TradeLogHeld,
    TradeLogSession,
    TradeLogLedger,
    TradeLogView
);

/// Display names by record id (lower case).
pub type Names = HashMap<String, String>;

/// How a commodity the game data does not have reads.
pub fn unknown_name(id: &str) -> String {
    let short: String = id.chars().take(8).collect();
    format!("Unknown commodity ({short})")
}

fn name_of(names: &Names, id: &str) -> String {
    names
        .get(&id.to_ascii_lowercase())
        .cloned()
        .unwrap_or_else(|| unknown_name(id))
}

fn sums(s: &ledger::Sums) -> TradeLogSums {
    TradeLogSums {
        trades: s.trades,
        refused: s.refused,
        bought: s.bought,
        sold: s.sold,
        result: s.result,
        other_sales: s.other_sales,
    }
}

fn row_view(r: &Row, result: Option<&ledger::SellResult>, names: &Names) -> TradeLogRow {
    TradeLogRow {
        run_ms: r.run_ms,
        t_ms: r.t_ms,
        side: r.side,
        commodity: r.commodity.clone(),
        name: name_of(names, &r.commodity),
        quantity: r.quantity,
        unit: r.unit,
        mode: r.mode.clone(),
        total: r.total,
        auto_load: r.auto_load,
        shop: r.shop.clone(),
        place: r.place.clone(),
        refused: match &r.outcome {
            Outcome::Requested => None,
            Outcome::Refused { reason } => Some(reason.clone()),
        },
        result: result.map(|x| TradeLogResult {
            matched_quantity: x.matched_quantity,
            cost: x.cost,
            other_sales: x.other_sales,
            result: x.result,
        }),
    }
}

/// `rows`: the channel's, oldest first.
fn ledger_view(
    channel: Option<String>,
    channels: Vec<String>,
    rows: &[Row],
    names: &Names,
    now_ms: i64,
) -> TradeLogLedger {
    let Ledger {
        results,
        channels: worked,
    } = ledger::ledger(rows, now_ms);
    let mut out = TradeLogLedger {
        channel,
        channels,
        sums: TradeLogSums::default(),
        held_cost: 0,
        stale_cost: 0,
        held: Vec::new(),
        sessions: Vec::new(),
        rows: rows
            .iter()
            .zip(&results)
            .rev()
            .map(|(r, x)| row_view(r, x.as_ref(), names))
            .collect(),
    };
    // At most one: the rows are of one channel.
    for c in worked {
        out.sums = sums(&c.sums);
        out.held_cost = c.held_cost;
        out.stale_cost = c.stale_cost;
        out.held = c
            .held
            .into_iter()
            .map(|h| TradeLogHeld {
                name: name_of(names, &h.commodity),
                commodity: h.commodity,
                quantity: h.quantity,
                cost: h.cost,
                stale_quantity: h.stale_quantity,
                stale_cost: h.stale_cost,
            })
            .collect();
        out.held
            .sort_by(|a, b| (&a.name, &a.commodity).cmp(&(&b.name, &b.commodity)));
        out.sessions = c
            .sessions
            .iter()
            .map(|s| TradeLogSession {
                run_ms: s.run_ms,
                sums: sums(&s.sums),
            })
            .collect();
    }
    out
}

/// Held stock gets old with time alone: looked at again this often.
const AGE_STEP_MS: i64 = 60 * 60 * 1000;

/// The Trade log half of the backend.
pub trait TradeLogBackend {
    /// `[experimental] trade_log`.
    fn trade_log_switch(&self) -> bool;
    fn trade_log_set_switch(&self, on: bool) -> CmdResult<()>;
    fn trade_log_host(&self) -> &Arc<TradeLogHost>;
    fn trade_log_now_ms(&self) -> i64;
    /// The active channel: the one whose game runs, else the one the app opens on.
    fn trade_log_source(&self) -> Option<TradeSource>;
    /// The display names of these record ids (lower case): from the cached game data of `channel`,
    /// what it does not have from the install's other channels. Never an extraction.
    fn trade_log_names(&self, channel: &str, ids: &BTreeSet<String>) -> Names;
    /// After a Clear: Settings > Storage and help measures again, Activity notes it (real backend).
    fn trade_log_cleared(&self) {}

    fn trade_log_status(&self) -> TradeLogStatus {
        let Status {
            reader,
            channel,
            old_logs,
        } = self.trade_log_host().status();
        let mut store = self.trade_log_host().store();
        // Reads the file at the first question, so that its error is known.
        store.rows();
        TradeLogStatus {
            reader,
            channel,
            old_logs,
            error: store.error.clone(),
        }
    }

    /// The trades of one channel, worked out. The page asks every few seconds.
    fn trade_log_view(&self, req: TradeLogRequest) -> CmdResult<TradeLogView> {
        on(self.trade_log_switch())?;
        let status = self.trade_log_status();
        let (rows, channels, channel, revision) = {
            let mut store = self.trade_log_host().store();
            let all = store.rows();
            let mut channels: BTreeSet<&str> = all.iter().map(|r| r.channel.as_str()).collect();
            let followed = status.channel.as_deref();
            let channel = req.channel.or_else(|| {
                followed
                    .filter(|c| channels.contains(c))
                    .or_else(|| all.last().map(|r| r.channel.as_str()))
                    .or(followed)
                    .map(str::to_owned)
            });
            channels.extend(followed);
            let rows: Vec<Row> = all
                .iter()
                .filter(|r| Some(&r.channel) == channel.as_ref())
                .cloned()
                .collect();
            let channels: Vec<String> = channels.into_iter().map(str::to_owned).collect();
            (rows, channels, channel, store.revision)
        };
        let ids: BTreeSet<String> = rows
            .iter()
            .map(|r| r.commodity.to_ascii_lowercase())
            .collect();
        let names = match &channel {
            Some(c) if !ids.is_empty() => self.trade_log_names(c, &ids),
            _ => Names::new(),
        };
        let now = self.trade_log_now_ms();
        let stamp = format!(
            "{revision}/{}/{}/{}/{}",
            channel.as_deref().unwrap_or_default(),
            channels.join(","),
            names.len(),
            now.div_euclid(AGE_STEP_MS)
        );
        let ledger = (req.have.as_ref() != Some(&stamp))
            .then(|| ledger_view(channel, channels, &rows, &names, now));
        Ok(TradeLogView {
            status,
            stamp,
            ledger,
        })
    }

    /// Reads the older logs of the channel followed, in the background. While they are read it
    /// changes nothing.
    fn trade_log_read_old(&self) -> CmdResult<TradeLogStatus> {
        on(self.trade_log_switch())?;
        self.trade_log_host().read_old().map_err(|e| match e {
            NoOldLogs::NotRunning => AppError::new(ErrorCode::Busy, "Trade log is not running."),
            NoOldLogs::NoChannel => {
                AppError::new(ErrorCode::NotFound, "No game channel was found yet.")
            }
        })?;
        Ok(self.trade_log_status())
    }

    /// Forgets every trade for good: one made before now is not added again, whichever log it is
    /// read from. Fails (nothing cleared) when the file cannot be changed.
    fn trade_log_clear(&self) -> CmdResult<TradeLogStatus> {
        on(self.trade_log_switch())?;
        let now = self.trade_log_now_ms();
        let done = self.trade_log_host().store().clear(now);
        done.map_err(|e| AppError::new(ErrorCode::Busy, format!("Trade log not cleared: {e}")))?;
        self.trade_log_cleared();
        Ok(self.trade_log_status())
    }
}

fn on(switch: bool) -> CmdResult<()> {
    if switch {
        return Ok(());
    }
    Err(AppError::new(ErrorCode::Invalid, "Trade log is off."))
}

macro_rules! trade_log_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty)? ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty,)?
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg)?)).await
            }
        )*
    };
}

trade_log_commands! {
    trade_log_view(req: TradeLogRequest) -> TradeLogView;
    trade_log_read_old() -> TradeLogStatus;
    trade_log_clear() -> TradeLogStatus;
}

/// Command names, in handler order (the TS side's `TRADE_LOG_COMMANDS` matches).
pub const TRADE_LOG_COMMAND_NAMES: &[&str] =
    &["trade_log_view", "trade_log_read_old", "trade_log_clear"];
