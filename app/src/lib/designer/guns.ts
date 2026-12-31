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
  /** How many guns of this name are in this state. */
  n: number;
  word: string;
  tone?: Tone;
}
export type GunList = { t: 'missing'; r: MissingReading } | { t: 'none' } | { t: 'list'; rows: GunRow[]; total: number };

export function gunsOf(values: TelemetrySignals | null): GunList {
  const total = readSignal(values, 'ship.guns.total');
  // Some seats send no list: that is not "no guns".
  if (total.t === 'na') return { t: 'none' };
  if (isMissing(total)) return { t: 'missing', r: total };
  const guns: { name: string; state: string }[] = [];
  for (let i = 1; i <= GUN_SLOTS; i++) {
    const s = readSignal(values, `ship.gun${i}.state`);
    if (s.t !== 'state') continue;
    const n = readSignal(values, `ship.gun${i}.name`);
    guns.push({ name: n.t === 'text' && n.v ? n.v : `Gun ${i}`, state: s.key });
  }
  const count = total.t === 'number' ? total.v : guns.length;
  const rows = gunGroups(guns, GUN_SLOTS).groups.map(({ name, state, n }): GunRow => ({ name, n, ...gunWord(state) }));
  return rows.length ? { t: 'list', rows, total: Math.max(count, guns.length) } : { t: 'none' };
}

/**
 * Guns of one name and state as one entry with their number, in the game's order: `max` entries at
 * most, and how many guns are in none of them.
 */
export function gunGroups(guns: readonly { name: string; state: string }[], max: number): { groups: { name: string; state: string; n: number }[]; more: number } {
  const all: { name: string; state: string; n: number }[] = [];
  guns.forEach((g, i) => {
    const name = g.name || `Gun ${i + 1}`;
    const same = all.find((x) => x.name === name && x.state === g.state);
    if (same) same.n++;
    else all.push({ name, state: g.state, n: 1 });
  });
  const groups = all.slice(0, max);
  return { groups, more: guns.length - groups.reduce((n, g) => n + g.n, 0) };
}

/** Line height of a row, the gap between two columns and the smallest type, em and CSS px. */
const LINE = 1.55;
const GAP_EM = 1.4;
const MIN_PX = 11;
/** Room to spare draws the rows larger, up to this much. */
const GROW = 1.6;
/** `size` xl is a list to read from afar: the rows fill the box, up to this much. */
const GROW_LARGE = 3;
/** How wide an entry is in its own type size (estimated, as fit.ts does): number, name, state. */
const rowEm = (r: GunRow): number => ((r.n > 1 ? 4 : 0) + r.name.length) * 0.6 + 0.6 + r.word.length * 0.6;

/**
 * How many of the entries are drawn in a box, in one column or two; the guns of the rest are
 * "+3 more" in the last cell. `px`: the type size, the look's own; larger where every row still
 * fits, smaller (to 11 px) where a long name would be cut. `large`: as large as the box allows. `wide`: how wide the look's face runs.
 */
export function gunsFit(o: { w: number; h: number; px: number; rows: readonly GunRow[]; total: number; max: number; large?: boolean; wide?: number }): { shown: number; more: number; columns: 1 | 2; px: number } {
  const em = Math.max(12, ...o.rows.map(rowEm)) * (o.wide ?? 1);
  const wide = (columns: number) => o.w / (em * columns + GAP_EM * (columns - 1));
  const base = (columns: number) => Math.max(Math.min(o.px, MIN_PX), Math.min(o.px, wide(columns)));
  const lines = (px: number) => Math.max(1, Math.floor(o.h / (px * LINE)));
  const guns = (n: number) => o.rows.slice(0, n).reduce((k, r) => k + r.n, 0);
  const listed = Math.min(o.rows.length, o.max);
  const cellsFor = listed + (guns(listed) < o.total ? 1 : 0);
  // Two columns only when one does not hold them and each still holds the longest entry.
  const columns = cellsFor > lines(base(1)) && wide(2) >= Math.min(o.px, MIN_PX) ? 2 : 1;
  const px = base(columns);
  const cells = lines(px) * columns;
  const shown = cellsFor <= cells ? listed : Math.max(1, Math.min(listed, cells - 1));
  const more = o.total - guns(shown);
  const rows = Math.ceil((shown + (more ? 1 : 0)) / columns);
  return { shown, more, columns, px: Math.max(px, Math.floor(Math.min(o.px * (o.large ? GROW_LARGE : GROW), o.h / (rows * LINE), wide(columns)))) };
}
