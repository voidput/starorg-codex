/**
 * Game log watches (Settings > Add-ons > Plugins > Live telemetry > Game log watches): words and
 * checks for the form, and which watches a design uses that are not set up on this PC. The rules
 * are Rust's (`starorg_core::telemetry::watches`); it checks again on save. Pure; node tests
 * (tests/logwatches.test.ts).
 */
import type { TelemetryLogWatch, TelemetryLogWatches, TelemetryLogWatchResult } from './contract/telemetry';

export const WATCH_ANCHOR = 'telemetry-log-watches';
export const WATCH_ACTIVE_DEFAULT_S = 10;

/** The slot of a watch signal (`game.log.watch3.count` is 3), else null. */
export function watchSlot(id: string): number | null {
  const m = /^game\.log\.watch([1-8])(?:\.|$)/.exec(id);
  return m ? Number(m[1]) : null;
}

/** The watches these signals need that are not set up here, in order. */
export function missingWatches(ids: Iterable<string>, have: readonly Pick<TelemetryLogWatch, 'slot'>[]): number[] {
  const need = new Set<number>();
  for (const id of ids) {
    const s = watchSlot(id);
    if (s !== null && !have.some((w) => w.slot === s)) need.add(s);
  }
  return [...need].sort((a, b) => a - b);
}

/** "watch 3", "watches 1, 3 and 4". */
export function watchList(slots: readonly number[]): string {
  if (slots.length === 1) return `watch ${slots[0]}`;
  return `watches ${slots.slice(0, -1).join(', ')} and ${slots[slots.length - 1]}`;
}

export const nextSlot = (v: TelemetryLogWatches): number | null => {
  for (let i = 1; i <= v.max; i++) if (!v.watches.some((w) => w.slot === i)) return i;
  return null;
};

export function patternProblem(pattern: string, v: Pick<TelemetryLogWatches, 'pattern_min' | 'pattern_max'>): string | null {
  const p = pattern.trim();
  if ([...p].length > v.pattern_max) return `The pattern is ${v.pattern_max} characters at most.`;
  if ([...p].filter((c) => c !== '*' && !/\s/.test(c)).length < v.pattern_min) return `The pattern needs at least ${v.pattern_min} characters besides * and spaces.`;
  return null;
}

/** "Matched 3 lines, the last at 21:04." */
export function resultText(r: TelemetryLogWatchResult, clock: (ms: number) => string): string {
  if (!r.found) return 'There is no Game.log to test against. Start the game once.';
  if (!r.matched) return 'Matched no line of the current Game.log.';
  const when = r.last_ms === null ? '' : r.matched === 1 ? `, at ${clock(r.last_ms)}` : `, the last at ${clock(r.last_ms)}`;
  return `Matched ${r.matched.toLocaleString('en-US')} ${r.matched === 1 ? 'line' : 'lines'}${when}.`;
}

export const summaryText = (v: TelemetryLogWatches | null): string => (v ? (v.watches.length ? `${v.watches.length} of ${v.max}` : 'None') : '');
