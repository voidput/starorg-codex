/**
 * The player's refinery orders, kept in a file the app owns (Rust: contract/refinery.rs), so the
 * telemetry bridge can serve station, due time and status. The rules are in lib/refinery.ts.
 * Main window only.
 */
import type { RefineryOrder } from '../refinery';
import { call } from './client';

export interface RefineryList {
  orders: RefineryOrder[];
  /** Game.log notices already applied (`noticeKey`). */
  seen: string[];
}

/** `none`: no file yet; `newer`: made by a newer version, never written over; `damaged`: read as empty, kept beside it by the next save. */
export type RefineryFileState = 'none' | 'ok' | 'newer' | 'damaged';

export interface RefineryView {
  list: RefineryList;
  state: RefineryFileState;
}

export interface RefineryCommandMap {
  refinery_orders_get: [Record<string, never>, RefineryView];
  refinery_orders_save: [{ req: RefineryList }, null];
}

/** Same order as `REFINERY_COMMAND_NAMES` in contract/refinery.rs. */
export const REFINERY_COMMANDS = ['refinery_orders_get', 'refinery_orders_save'] as const satisfies readonly (keyof RefineryCommandMap)[];

export const refineryApi = {
  get: () => call('refinery_orders_get', {}),
  save: (req: RefineryList) => call('refinery_orders_save', { req }),
};
