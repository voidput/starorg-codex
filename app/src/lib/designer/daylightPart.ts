/**
 * What the "Light at a place" part draws (`daylight`; docs/plans/specs/nav-game-overlay.md,
 * "Daylight"): light or night at the destination picked on the Navigation page, how long it lasts
 * and the next hours as a bar, from `nav.sun*`. It needs no /showlocation. The destination is the
 * player's choice of place, so these are identity class like the rest of `nav.*`: shown only where
 * the player shows Navigation (a switch per place), never on a stream (panel_overlay.rs drops the
 * part there). Pure; tests/designertimers.test.ts.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { span } from '../daylight.ts';
import { isMissing, readSignal, type MissingReading, type Reading } from './values.ts';

export const DAYLIGHT_SIGNALS: readonly string[] = ['nav.step', 'nav.dest', 'nav.dest.body', 'nav.sun', 'nav.sun.rise', 'nav.sun.set', 'nav.sun.day'];
/** The ready-made panel's title (builtins/panels/daylight.ts): not a title the player gave. */
export const READY_DAYLIGHT_TITLE = 'Light at a place';
/** How far ahead the bar reaches at most: a long day is cut to its next 12 hours. */
export const BAR_MAX_MS = 12 * 3_600_000;

export type DaylightView =
  | { t: 'missing'; r: MissingReading }
  | { t: 'words'; head: string; note: string }
  | {
      t: 'light';
      light: boolean;
      /** "Light, 36 min left", "Night, 1 h 12 min until sunrise", "Always light". */
      head: string;
      /** The place, and its body. */
      place: string;
      /** Lit stretches of the bar, as shares of it (0 is now). */
      lit: [number, number][];
      /** Hours the bar spans. */
      hours: number;
    };

const num = (r: Reading): number | null => (r.t === 'number' ? r.v : null);

/** The first `t + n days` after `now`. */
const after = (t: number, now: number, day: number): number => now + ((((t - now) % day) + day) % day || day);

export function daylightOf(values: TelemetrySignals | null, now: number): DaylightView {
  const step = readSignal(values, 'nav.step');
  if (isMissing(step)) return { t: 'missing', r: step };
  const dest = readSignal(values, 'nav.dest');
  if (dest.t !== 'text') return { t: 'words', head: 'Pick a destination', note: 'On the Navigation page of the app' };
  const body = readSignal(values, 'nav.dest.body');
  const place = body.t === 'text' ? `${dest.v}, ${body.v}` : dest.v;
  const sun = readSignal(values, 'nav.sun');
  if (sun.t !== 'state') return { t: 'words', head: 'No day and night here', note: place };
  const lit0 = sun.key === 'light';
  const [rise0, set0, dayS] = [num(readSignal(values, 'nav.sun.rise')), num(readSignal(values, 'nav.sun.set')), num(readSignal(values, 'nav.sun.day'))];
  const day = dayS !== null && dayS > 0 ? dayS * 1000 : null;
  if (rise0 === null || set0 === null || day === null) {
    return { t: 'light', light: lit0, head: lit0 ? 'Always light' : 'Always dark', place, lit: lit0 ? [[0, 1]] : [], hours: 0 };
  }
  // The answer's moments roll on by whole days, so the part counts down between answers.
  const [rise, set] = [after(rise0, now, day), after(set0, now, day)];
  const light = set < rise;
  const left = Math.min(rise, set) - now;
  const len = Math.min(day, BAR_MAX_MS);
  const share = (t: number) => Math.min(1, Math.max(0, (t - now) / len));
  // Every lit stretch within the bar: from now (or a sunrise) to the sunset after it.
  const lit: [number, number][] = [];
  let [r, s] = light ? [now, set] : [rise, set > rise ? set : set + day];
  while (r < now + len) {
    lit.push([share(r), share(s)]);
    r = after(rise, s, day);
    s = after(set, r, day);
  }
  return {
    t: 'light',
    light,
    head: light ? `Light, ${span(left)} left` : `Night, ${span(left)} until sunrise`,
    place,
    lit: lit.filter(([a, b]) => b > a),
    hours: Math.round((len / 3_600_000) * 10) / 10,
  };
}

/**
 * Over the live game it draws nothing while it has nothing to show, as the heading strip (nav.ts
 * `navGone`): no destination, or the position hidden there.
 */
export function daylightGone(values: TelemetrySignals | null, live: boolean): boolean {
  return live && readSignal(values, 'nav.dest').t !== 'text';
}

/** The part in one sentence for a screen reader. */
export function spokenDaylight(v: DaylightView): string {
  if (v.t === 'missing') return '';
  if (v.t === 'words') return `${v.head}. ${v.note}`;
  return `${v.place}: ${v.head}`;
}
