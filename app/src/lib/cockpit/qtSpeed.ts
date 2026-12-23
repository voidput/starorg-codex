/**
 * The speed of a quantum jump for the cockpit (docs/user-guide.md, Live telemetry). During a
 * jump the frame's own `speed` instrument keeps the last flight speed, so the cockpit shows the
 * travel speed instead:
 * - read: the frame's `speed` when it is plainly a jump's (over `READ_MIN_MPS`);
 * - else derived (marked "est."): the fall of `quantum_travel.remaining_distance_m` over the
 *   frames' arrival times in the last `WINDOW_MS` (a slope over the window, so a late, missing
 *   or repeated frame moves it little), never negative;
 * - else, before two samples are in, `remaining_distance_m / eta_seconds` (est.).
 * Points older than `WINDOW_MS` before the current frame go even when the frame brings no new
 * distance, so the number fades out instead of freezing. An implausible value (above light
 * speed, or more than `JUMP_FACTOR` times off the previous estimate) is not shown: the meter
 * falls back to distance over ETA, else shows nothing.
 * Starts over when the drive leaves `traveling`, the destination changes, the distance grows
 * (a new route) or no frame came for `GAP_MS`. Pure apart from its own samples; tests:
 * tests/qtspeed.test.ts. UNVERIFIED: no real frame has carried the distance or the ETA yet.
 */
import type { TelemetryQuantumState } from '../contract/telemetry.ts';

/** A frame speed above this (m/s) is a jump's own number, not the flight speed left over. */
export const READ_MIN_MPS = 5_000;
/** The slope's window. */
export const WINDOW_MS = 2_000;
/** Shortest span the slope needs. */
export const MIN_SPAN_MS = 300;
/** A pause longer than this starts the window over. */
export const GAP_MS = 3_000;
/** Light speed, m/s: nothing travels faster. */
export const C_MPS = 299_792_458;
/** Consecutive estimates further apart than this factor: the newer one is a glitch. */
export const JUMP_FACTOR = 10;

export interface QtSpeedSample {
  /** When the frame arrived, ms. */
  t_ms: number;
  seq: number;
  state: TelemetryQuantumState | null | undefined;
  distance_m: number | null | undefined;
  eta_s: number | null | undefined;
  destination: string | null | undefined;
  /** The frame's `speed` instrument, m/s. */
  speed: number | null | undefined;
}

export interface QtSpeed {
  mps: number;
  /** Derived from the distance, not read. */
  est: boolean;
}

const ok = (x: number | null | undefined): x is number => typeof x === 'number' && Number.isFinite(x);

/** Two estimates more than `JUMP_FACTOR` apart (0 compares with nothing). */
const jumped = (a: number, b: number): boolean => a > 0 && b > 0 && (b > a * JUMP_FACTOR || b < a / JUMP_FACTOR);

export class QtSpeedMeter {
  private pts: { t: number; d: number }[] = [];
  private seq: number | null = null;
  private dest: string | null = null;
  private last: QtSpeed | null = null;
  /** The previous frame's estimate before the plausibility check. */
  private prevRaw: QtSpeed | null = null;

  reset(): void {
    this.pts = [];
    this.seq = null;
    this.dest = null;
    this.last = null;
    this.prevRaw = null;
  }

  /** The jump's speed after this frame; null outside a jump or before anything is known. */
  push(s: QtSpeedSample): QtSpeed | null {
    if (s.state !== 'traveling') {
      this.reset();
      return null;
    }
    // The same frame again (a re-render, a duplicate event): the last answer.
    if (this.seq !== null && s.seq === this.seq) return this.last;
    this.seq = s.seq;
    const dest = s.destination ?? null;
    if (dest !== this.dest) {
      this.pts = [];
      this.dest = dest;
      this.prevRaw = null;
    }
    // The window follows the frames' clock, distance or not.
    if (ok(s.t_ms)) {
      const from = s.t_ms - WINDOW_MS;
      this.pts = this.pts.filter((p) => p.t >= from && p.t <= s.t_ms);
    }
    this.track(s);
    const read: QtSpeed | null = ok(s.speed) && s.speed > READ_MIN_MPS ? { mps: s.speed, est: false } : null;
    const primary = read ?? this.slope();
    const eta = this.byEta(s);
    const prev = this.prevRaw;
    this.prevRaw = primary ?? eta;
    const fine = (v: QtSpeed | null): v is QtSpeed => v !== null && v.mps <= C_MPS && !(prev && jumped(prev.mps, v.mps));
    this.last = fine(primary) ? primary : fine(eta) ? eta : null;
    return this.last;
  }

  private track(s: QtSpeedSample): void {
    if (!ok(s.distance_m) || s.distance_m < 0 || !ok(s.t_ms)) return;
    const prev = this.pts.at(-1);
    if (prev && (s.t_ms - prev.t > GAP_MS || s.distance_m > prev.d + 1 || s.t_ms < prev.t)) this.pts = [];
    const p = this.pts.at(-1);
    if (p && s.t_ms === p.t) return;
    this.pts.push({ t: s.t_ms, d: s.distance_m });
  }

  /** Least-squares slope of distance over time across the window. */
  private slope(): QtSpeed | null {
    const n = this.pts.length;
    if (n < 2) return null;
    const t0 = this.pts[0]!.t;
    if (this.pts[n - 1]!.t - t0 < MIN_SPAN_MS) return null;
    let st = 0;
    let sd = 0;
    for (const p of this.pts) {
      st += p.t - t0;
      sd += p.d;
    }
    const mt = st / n;
    const md = sd / n;
    let num = 0;
    let den = 0;
    for (const p of this.pts) {
      const dt = p.t - t0 - mt;
      num += dt * (p.d - md);
      den += dt * dt;
    }
    if (den <= 0) return null;
    return { mps: Math.max(0, (-num / den) * 1000), est: true };
  }

  private byEta(s: QtSpeedSample): QtSpeed | null {
    if (!ok(s.distance_m) || !ok(s.eta_s) || s.eta_s <= 0 || s.distance_m < 0) return null;
    return { mps: s.distance_m / s.eta_s, est: true };
  }
}

/**
 * A jump's speed as the cockpit shows it, value and unit apart: thousands of km/s with a K
 * ("212K", "2.4K" under 10K), km/s from 1 km/s ("640", "4.2" under 10), m/s below.
 */
export function qtSpeedText(mps: number): { value: string; unit: string } {
  const kms = Math.max(0, mps) / 1000;
  if (kms >= 999.5) {
    const k = kms / 1000;
    return { value: `${k < 9.95 ? k.toFixed(1) : Math.round(k).toLocaleString('en-US')}K`, unit: 'km/s' };
  }
  if (kms >= 1) return { value: kms < 9.95 ? kms.toFixed(1) : String(Math.round(kms)), unit: 'km/s' };
  return { value: String(Math.round(Math.max(0, mps))), unit: 'm/s' };
}
