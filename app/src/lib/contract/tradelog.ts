/**
 * The Trade log in contract form (app/src-tauri/src/contract/trade_log.rs): the commodity trades of
 * Game.log, what they add up to, reading the older logs and Clear. Re-exported by types.ts.
 *
 * Every row is a request: the log has no line that a trade went through, only one when the server
 * turned it down. `result` is the estimated trading result, never a profit. Times are Unix ms,
 * quantities hundredths of an SCU (or a count for `item`), money whole aUEC.
 */
import { call } from './client';

export type TradeLogReader = 'stopped' | 'starting' | 'no-channel' | 'no-log' | 'catching-up' | 'following';
export type TradeLogOldState = 'idle' | 'reading' | 'done';
export type TradeLogSide = 'buy' | 'sell';
export type TradeLogUnit = 'centi_scu' | 'item';

export interface TradeLogRequest {
  /** null: the channel followed, or the one of the newest trade when that has none. */
  channel: string | null;
  /** The `stamp` of the ledger the page holds: when nothing changed the answer has none. */
  have: string | null;
}

/** "Read older game logs". While `reading`, `files` is 0 until the folder was looked at. */
export interface TradeLogOldLogs {
  state: TradeLogOldState;
  channel: string | null;
  /** Files not read before this pass; those done are in the next two. */
  files: number;
  files_read: number;
  /** Files that could not be read. Asking again tries them again. */
  files_failed: number;
}

export interface TradeLogStatus {
  reader: TradeLogReader;
  /** The channel followed. */
  channel: string | null;
  old_logs: TradeLogOldLogs;
  /** Why the file is not read or not written, with its path. */
  error: string | null;
}

export interface TradeLogResult {
  /** Hundredths of an SCU with a known purchase, and what they were bought for. */
  matched_quantity: number;
  cost: number;
  /** The part of the total that is a sale with no known purchase. */
  other_sales: number;
  /** The estimated trading result; null when nothing was matched. */
  result: number | null;
}

export interface TradeLogRow {
  /** The game session (one Game.log): the time of its first line. */
  run_ms: number;
  t_ms: number;
  side: TradeLogSide;
  /** Record id. */
  commodity: string;
  /** Its display name, or "Unknown commodity (1a2b3c4d)". */
  name: string;
  quantity: number;
  unit: TradeLogUnit;
  /** A sell's `transactionMode`, as the log names it. */
  mode: string | null;
  total: number;
  auto_load: boolean;
  /** The shop's class name. */
  shop: string;
  /** The place's name in the log, when it was known. */
  place: string | null;
  /** The server's reason, as the log names it; null: no refusal seen. */
  refused: string | null;
  /** Of a sell that was not refused. */
  result: TradeLogResult | null;
}

export interface TradeLogSums {
  /** Every row, the refused ones too. */
  trades: number;
  refused: number;
  bought: number;
  sold: number;
  /** The estimated trading result. */
  result: number;
  /** Sales with no known purchase: in `sold`, not in `result`. */
  other_sales: number;
}

/** A commodity bought and not seen sold. */
export interface TradeLogHeld {
  commodity: string;
  name: string;
  quantity: number;
  cost: number;
  /** The same of stock bought more than 30 days ago: it is matched to no sell any more. */
  stale_quantity: number;
  stale_cost: number;
}

export interface TradeLogSession {
  run_ms: number;
  sums: TradeLogSums;
}

/** One channel's trades. */
export interface TradeLogLedger {
  /** null: no channel is known yet. */
  channel: string | null;
  /** Every channel with trades, and the one followed, by name. */
  channels: string[];
  sums: TradeLogSums;
  held_cost: number;
  stale_cost: number;
  /** By name. */
  held: TradeLogHeld[];
  /** Newest first. */
  sessions: TradeLogSession[];
  /** Newest first. */
  rows: TradeLogRow[];
}

export interface TradeLogView {
  status: TradeLogStatus;
  /** Of the ledger as it is now (`have`). */
  stamp: string;
  /** null: the page holds it already. */
  ledger: TradeLogLedger | null;
}

export interface TradeLogCommandMap {
  trade_log_view: [{ req: TradeLogRequest }, TradeLogView];
  trade_log_read_old: [Record<string, never>, TradeLogStatus];
  trade_log_clear: [Record<string, never>, TradeLogStatus];
}

/** Same order as `TRADE_LOG_COMMAND_NAMES` in contract/trade_log.rs. */
export const TRADE_LOG_COMMANDS = ['trade_log_view', 'trade_log_read_old', 'trade_log_clear'] as const satisfies readonly (keyof TradeLogCommandMap)[];

const none = {} as Record<string, never>;

export const tradeLogApi = {
  /** `have`: the stamp of the ledger on show; the answer has no ledger while it is the same. */
  view: (channel: string | null = null, have: string | null = null) => call('trade_log_view', { req: { channel, have } }),
  /** Starts reading the older logs of the channel followed; the view says how far it is. */
  readOld: () => call('trade_log_read_old', none),
  /** Forgets every trade of every channel for good. */
  clear: () => call('trade_log_clear', none),
};
