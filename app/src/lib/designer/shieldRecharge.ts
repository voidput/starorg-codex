/**
 * When each shield face starts to recharge (`shield` element): the words and figures of
 * `ship.faceN.recharge` and `ship.faceN.recharge_in`, worked out in
 * crates/starorg-telemetry/src/shields.rs, and where they go in the ring. Pure;
 * tests/designershieldrecharge.test.ts.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { polar } from '../overlay/graphic.ts';
import type { ShieldEl } from './panel.ts';
import { readSignal } from './values.ts';

/** Faces with signals of their own (`FACE_SLOTS`, crates/starorg-telemetry/src/shields.rs). */
export const FACE_SLOTS = 6;
export const RECHARGE_SIGNALS: readonly string[] = Array.from({ length: FACE_SLOTS }, (_, i) => [`ship.face${i + 1}.recharge`, `ship.face${i + 1}.recharge_in`]).flat();

/** Only the ship's own faces have a countdown; the file can hide it. */
export const showsRecharge = (el: Pick<ShieldEl, 'signal' | 'recharge'>): boolean => el.signal === 'ship.shield.faces' && el.recharge !== false;

export interface FaceRecharge {
  /** In the ring: `8s`, `19+` (at least), `~19` (an estimate), `...` (the time is up). Never a
   *  bare number: the `ship` diagram has per cents in the same places. */
  short: string;
  /** For a screen reader, after the face's level. */
  long: string;
}

/** What each of `n` faces waits for; `null`: nothing to say. */
export function rechargeOf(values: TelemetrySignals | null, n: number): (FaceRecharge | null)[] {
  return Array.from({ length: n }, (_, i) => {
    if (i >= FACE_SLOTS) return null;
    const state = readSignal(values, `ship.face${i + 1}.recharge`);
    if (state.t !== 'state') return null;
    if (state.key === 'waiting') return { short: '...', long: 'waiting to recharge' };
    const left = readSignal(values, `ship.face${i + 1}.recharge_in`);
    if (left.t !== 'number') return null;
    const s = Math.round(left.v);
    switch (state.key) {
      case 'counting':
        return { short: `${s}s`, long: `recharges in ${s} s` };
      case 'at_least':
        return { short: `${s}+`, long: `recharges in at least ${s} s` };
      case 'estimate':
        return { short: `~${s}`, long: `recharges in at least about ${s} s` };
      default:
        return null;
    }
  });
}

/** Smallest type a number is drawn in, CSS px: below it the ring stays plain. */
const MIN_PX = 11;

/**
 * Where the numbers of `n` faces go in the ring's 100 by 100 box, each beside its own arc and
 * inside it, and their type size there; `null` in a ring of `side` CSS px that cannot hold them.
 */
export function rechargeSpots(n: number, mids: readonly number[], side: number): { size: number; at: [number, number][] } | null {
  if (n < 1 || n > FACE_SLOTS) return null;
  const size = n === 1 ? 26 : n <= 4 ? 15 : 12;
  if ((size * side) / 100 < MIN_PX) return null;
  return { size, at: mids.map((deg) => (n === 1 ? [50, 50] : polar(50, 50, n <= 4 ? 20.5 : 24, deg))) };
}
