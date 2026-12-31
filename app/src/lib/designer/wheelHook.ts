/**
 * Where the code of a wheel menu (wheelMenu.ts) is found by the shared parser and walkers. The app
 * brings it; the overlay pages never do (they draw no keys and have no bytes to spare), so there the
 * kind reads as one of a newer version: it draws nothing and sends nothing.
 */
import type { ButtonEntry, Ctx, ElOpts, Raw, WheelMenuEl } from './panel.ts';
import type { Rule } from './rules.ts';

export interface WheelCode {
  /** Its slices and options read and cleaned; null: not a wheel menu. */
  read(o: Raw, path: string, ctx: Ctx, opts: ElOpts): Omit<WheelMenuEl, 'at'> | null;
  /** Every action at every level, and every rule. */
  actions(e: WheelMenuEl, path: string, dangerous: readonly string[]): ButtonEntry[];
  rules(e: WheelMenuEl): Rule[];
  /** The smallest touch of a slice, all rings considered, with none left to "More". */
  touch(e: WheelMenuEl, w: number, h: number): number;
}
export const wheelHook: { code: WheelCode | null } = { code: null };
