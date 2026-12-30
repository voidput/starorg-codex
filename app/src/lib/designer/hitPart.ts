/**
 * `hit` of a bar, an arc or levels ("Flash on a hit"): the cockpit's damage flash
 * (lib/cockpit/damageFlash.ts, unchanged) fed from what a panel has: the signals.
 *
 * A new baseline, so nothing flashes: the first reading, another ship, seat or link state
 * (`HIT_SIGNALS`), old values, no value, and a pause in the readings (a window that was hidden).
 * A replay's position is not among the signals: a seek inside one recording that lands on a lower
 * hull in the same seat of the same ship looks like a hit, unless its readings paused.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { DamageTracker, type DamageView } from '../cockpit/damageFlash.ts';
import type { Tone } from './panel.ts';
import { readSignal, type Reading } from './values.ts';

/** What tells one ship and seat from another (panel_overlay.rs `HIT_SIGNALS`). */
export const HIT_SIGNALS = ['ship.class', 'game.mode', 'game.link'] as const;
/** Readings further apart than this are no hit: the time between was not seen. */
export const HIT_GAP_MS = 3000;
/** How long the lost part is drawn: past its fade, and long enough to see where nothing fades (reduced motion, a look without motion). */
export const HIT_SHOWN_MS = 1200;
/** The signal that blinks and turns critical. */
const HULL = 'ship.hull';

export const NO_HIT: DamageView = { loss: null, n: 0, flicker: 0, critical: false };

const word = (r: Reading): string => (r.t === 'state' ? r.key : r.t === 'text' ? r.v : r.t);

/** Whose hull this is: a change is a new baseline. */
export const hitKey = (values: TelemetrySignals | null): string => HIT_SIGNALS.map((id) => word(readSignal(values, id))).join('|');

export interface HitReading {
  signal: string;
  /** 0..1; null: none. */
  level: number | null;
  values: TelemetrySignals | null;
  stale: boolean;
  /** The panel's clock (it moves with the readings). */
  now: number;
}

/** The trackers of one element, one for each of its levels. */
export class HitPart {
  private parts = new Map<number, { t: DamageTracker; seq: number; now: number; sig: string }>();
  private clock: () => number;
  constructor(clock: () => number = Date.now) {
    this.clock = clock;
  }

  of(i: number, r: HitReading): DamageView {
    let p = this.parts.get(i);
    if (!p || p.sig !== r.signal) this.parts.set(i, (p = { t: new DamageTracker(r.signal === HULL), seq: 0, now: r.now, sig: r.signal }));
    if (Math.abs(r.now - p.now) > HIT_GAP_MS) p.t.reset();
    p.now = r.now;
    return p.t.push({ value: r.level, key: hitKey(r.values), stale: r.stale, seq: ++p.seq, at: this.clock(), replay: null });
  }
}

/** The tone with the hull's own: critical from 25 % down until it is back at 30 %, with its word. */
export const hitTone = (v: DamageView, tone: Tone | null): Tone | null => (v.critical ? 'danger' : tone);
/** Which of two equal blinks plays: the other one each time, so a new one starts over. */
export const hitBlink = (v: DamageView): 'a' | 'b' | undefined => (v.flicker ? (v.flicker % 2 ? 'a' : 'b') : undefined);
