/**
 * The guns by name (`guns` element, and the classic combat view): the seat's first eight guns
 * from `ship.gun1` to `ship.gun8`, and how many more it has. The game says of a gun only that it
 * has power and that it can fire: no heat, no ammunition, so no word here claims either. Pure;
 * tests/designerguns.test.ts.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import type { Tone } from './panel.ts';
import { isMissing, readSignal, type MissingReading } from './values.ts';

/** Guns with signals of their own (`GUN_SLOTS`, crates/starorg-telemetry/src/publish.rs). */
export const GUN_SLOTS = 8;
export const GUN_SIGNALS: readonly string[] = [...Array.from({ length: GUN_SLOTS }, (_, i) => [`ship.gun${i + 1}.name`, `ship.gun${i + 1}.state`]).flat(), 'ship.guns.total'];

/** What a state is called, and how it is drawn: the word always says it, never colour alone. */
export const GUN_WORD: Readonly<Record<string, { word: string; tone?: Tone }>> = {
  ready: { word: 'Ready' },
  not_ready: { word: 'Not ready', tone: 'dim' },
  off: { word: 'Off', tone: 'warn' },
};
export const gunWord = (state: string | null | undefined): { word: string; tone?: Tone } => GUN_WORD[state ?? ''] ?? { word: 'Not known', tone: 'dim' };

export interface GunRow {
  name: string;
  word: string;
  tone?: Tone;
}
export type GunList = { t: 'missing'; r: MissingReading } | { t: 'none' } | { t: 'list'; rows: GunRow[]; total: number };

export function gunsOf(values: TelemetrySignals | null): GunList {
  const total = readSignal(values, 'ship.guns.total');
  // Some seats send no list: that is not "no guns".
  if (total.t === 'na') return { t: 'none' };
  if (isMissing(total)) return { t: 'missing', r: total };
  const rows: GunRow[] = [];
  for (let i = 1; i <= GUN_SLOTS; i++) {
    const s = readSignal(values, `ship.gun${i}.state`);
    if (s.t !== 'state') continue;
    const n = readSignal(values, `ship.gun${i}.name`);
    rows.push({ name: n.t === 'text' && n.v ? n.v : `Gun ${i}`, ...gunWord(s.key) });
  }
  const count = total.t === 'number' ? total.v : rows.length;
  return rows.length ? { t: 'list', rows, total: Math.max(count, rows.length) } : { t: 'none' };
}

/** Line height of a row, and how wide a name with its state is, in its own type size. */
const LINE = 1.55;
const ROW_EM = 22;
/** Room to spare draws the rows larger, up to this much. */
const GROW = 1.6;

/**
 * How many of `total` guns are drawn in a box, in one column or two; the rest is "+3 more" in the
 * last cell. `px`: the type size, the look's own or larger where every row still fits.
 */
export function gunsFit(o: { w: number; h: number; px: number; total: number; rows: number }): { shown: number; more: number; columns: 1 | 2; px: number } {
  const lines = Math.max(1, Math.floor(o.h / (o.px * LINE)));
  const listed = Math.min(o.total, o.rows);
  // Two columns only when one does not hold them and each still holds a name and a state.
  const columns = listed > lines && o.w >= o.px * ROW_EM * 2 ? 2 : 1;
  const cells = Math.min(lines * columns, o.rows);
  const larger = (lines: number) => Math.max(o.px, Math.floor(Math.min(o.px * GROW, o.h / (lines * LINE), o.w / columns / ROW_EM)));
  if (o.total <= cells) return { shown: o.total, more: 0, columns, px: larger(Math.ceil(o.total / columns)) };
  // "+3 more" needs a cell of the box, unless the cap left one free.
  const shown = Math.max(1, lines * columns > cells ? cells : cells - 1);
  return { shown, more: o.total - shown, columns, px: larger(Math.ceil((shown + 1) / columns)) };
}
