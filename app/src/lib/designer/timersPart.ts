/**
 * What the Timers part draws (`timers`; docs/plans/specs/v21-timers-sounds-links.md 1): the
 * executive hangars and the timers the player started, the first to change first, each with its
 * state as the Timers page words it and the time left counting down. Its source is fixed:
 * `timers.*`, which the app publishes from this PC's clock with Live telemetry off too
 * (src-tauri/src/timers/signals.rs). A name the player typed is never in it: an own countdown is
 * "Own countdown, 45 min". Pure; tests/designertimers.test.ts.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { clockLeft } from '../timers.ts';
import type { Tone } from './panel.ts';
import { isMissing, readSignal, type MissingReading, type Reading } from './values.ts';
import { MIN_WORD_PX, textWidth } from './fit.ts';

/** Timers after the hangars with signals of their own (`NEXT_SLOTS`, src-tauri/src/timers/signals.rs). */
export const TIMER_SLOTS = 6;
/** The most rows a part shows: the hangars and the six. */
export const MAX_TIMER_ROWS = TIMER_SLOTS + 1;
export const HANGAR_NAME = 'Executive hangars';
export const TIMERS_SIGNALS: readonly string[] = ['timers.hangar', 'timers.hangar.at', 'timers.count', ...Array.from({ length: TIMER_SLOTS }, (_, i) => ['name', 'state', 'at'].map((f) => `timers.next${i + 1}.${f}`)).flat()];
/** The ready-made panel's title (builtins/panels/timers.ts): not a title the player gave. */
export const READY_TIMERS_TITLE = 'Timers';

export interface TimerRow {
  name: string;
  /** The state and the time left, as the Timers page says them: "Open, closes in 41:07", "25:12 left", "Ready". */
  word: string;
  tone?: Tone;
  /** When it changes next (Unix ms). */
  at: number;
}
export type TimersView = { t: 'missing'; r: MissingReading } | { t: 'none' } | { t: 'list'; rows: TimerRow[] };

const num = (r: Reading): number | null => (r.t === 'number' ? r.v : null);

/** One row's words at `now`. A door that should have changed already reads its next state until the app says so. */
export function timerWord(state: string, at: number, now: number): { word: string; tone?: Tone } {
  const left = clockLeft(at - now);
  switch (state) {
    case 'open':
      return { word: `Open, closes in ${left}` };
    case 'closed':
      return { word: `Closed, opens in ${left}`, tone: 'dim' };
    case 'running':
      return at > now ? { word: `${left} left` } : { word: 'Ready' };
    case 'ready':
      return { word: 'Ready' };
    case 'imploded':
      return { word: 'Imploded', tone: 'warn' };
    default:
      return { word: 'Not known', tone: 'dim' };
  }
}

/**
 * The rows at `now`: the hangars (unless `started`: only what the player started), then the
 * started timers, the first to change first; `rows` at most.
 */
export function timersOf(values: TelemetrySignals | null, now: number, o: { started?: boolean; rows?: number } = {}): TimersView {
  const hangar = readSignal(values, 'timers.hangar');
  if (isMissing(hangar)) return { t: 'missing', r: hangar };
  const rows: TimerRow[] = [];
  const hAt = num(readSignal(values, 'timers.hangar.at'));
  if (!o.started && hangar.t === 'state' && hAt !== null) rows.push({ name: HANGAR_NAME, at: hAt, ...timerWord(hangar.key, hAt, now) });
  for (let i = 1; i <= TIMER_SLOTS; i++) {
    const [n, s, at] = [readSignal(values, `timers.next${i}.name`), readSignal(values, `timers.next${i}.state`), num(readSignal(values, `timers.next${i}.at`))];
    if (n.t !== 'text' || s.t !== 'state' || at === null) continue;
    rows.push({ name: n.v, at, ...timerWord(s.key, at, now) });
  }
  // Over: before the rest, the oldest first. The hangars' place is by their time too.
  rows.sort((a, b) => a.at - b.at);
  const max = Math.max(1, Math.min(o.rows ?? MAX_TIMER_ROWS, MAX_TIMER_ROWS));
  return rows.length ? { t: 'list', rows: rows.slice(0, max) } : { t: 'none' };
}

/** How many started timers there are beyond the slots ("+2 more"). */
export function timersMore(values: TelemetrySignals | null, shown: number, started: boolean): number {
  const c = num(readSignal(values, 'timers.count'));
  return c === null ? 0 : Math.max(0, c + (started ? 0 : 1) - shown);
}

/** What the part says with nothing to list. */
export const TIMERS_EMPTY = 'No timer started. Start one on the Timers page';

/** Why it cannot read: the timers are the app's own, so never "no data from the game". */
export function timersMissingText(r: MissingReading): string {
  return r.t === 'na' ? 'The timers cannot be read. See the Timers page' : r.t === 'unknown_signal' ? 'Needs a newer version' : 'Timers not read yet';
}

/**
 * Over the live game (and wherever a part is quiet, as a team part on a stream) it draws nothing
 * while it has nothing to show (team.ts `teamHidden`, nav.ts `navGone`): no timer started in a part
 * that leaves out the hangars, or no timers read at all.
 */
export function timersGone(values: TelemetrySignals | null, now: number, started: boolean, quiet: boolean): boolean {
  if (!quiet) return false;
  return timersOf(values, now, { started }).t !== 'list';
}

/** The rows in one sentence for a screen reader. */
export const spokenTimers = (v: TimersView): string => (v.t === 'list' ? v.rows.map((r) => `${r.name}: ${r.word}`).join('; ') : '');

/** A row is this many times its type high (customPanel.css `.cp-guns li`). */
const LINE = 1.55;
/** Room between a name and its state, em. */
const GAP_EM = 1.2;

/**
 * How many rows fit in `w` by `h` px and at which size: the look's size, larger where the room is
 * there (up to twice), smaller down to the smallest legible one where the longest row is too wide.
 * At least one row; the rest "+n more".
 */
export function timersFit(o: { w: number; h: number; px: number; rows: readonly TimerRow[]; wide?: number }): { shown: number; px: number } {
  const n = Math.max(1, o.rows.length);
  const chars = Math.max(12, ...o.rows.map((r) => r.name.length + r.word.length));
  const byWidth = o.w / ((textWidth(chars, 1) + GAP_EM) * (o.wide ?? 1));
  const px = Math.max(MIN_WORD_PX, Math.min(o.px * 2, byWidth, o.h / (n * LINE)));
  const lines = Math.max(1, Math.floor(o.h / (Math.max(MIN_WORD_PX, Math.min(o.px, byWidth)) * LINE)));
  // Too many: the last line says how many more.
  const shown = o.rows.length <= lines ? o.rows.length : Math.max(1, lines - 1);
  return { shown, px: shown < o.rows.length ? Math.max(MIN_WORD_PX, Math.min(o.px, byWidth)) : Math.round(px * 10) / 10 };
}
