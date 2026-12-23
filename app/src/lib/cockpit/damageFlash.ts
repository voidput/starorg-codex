/**
 * The cockpit's damage flash (BigGauge.svelte, Hull and Shields; docs/user-guide.md, Live
 * telemetry): when a gauge falls by 3 points or more from one frame to the next, a red segment
 * over the part just lost fades out in about half a second; when the hull goes under 25 % it
 * blinks 3 times (170 ms steps: under 3 flashes a second, WCAG 2.3.1), then keeps the critical
 * colour until it is back at 30 % or more (hysteresis: a hull hovering at 25 % neither blinks
 * again nor flips its colour). The blink re-arms only once critical has been off, and never comes
 * within 2 s of the last one. Pure apart from the tracker's own state; tests:
 * tests/damageflash.test.ts.
 *
 * The drop is the OBS overlay's shield hit (lib/overlay/graphic.ts `HIT_DROP`, the same 0.03),
 * so a hit reads the same on stream and in the cockpit; the overlay is unchanged.
 *
 * What already holds is the baseline, not news (as the touch-display widgets' alerts take it):
 * nothing flashes on the first frame, on another ship or seat, on the first fresh frame after a
 * stale link (no frame for 3 s, or the phone lost its PC), on another recording or a replay
 * seek (its position jumping back, or ahead of where playing would put it). A rise, a gauge
 * without a value and a value seen only once flash nothing.
 *
 * Values: the Rust side (starorg-telemetry frames.rs `num`) already sends null for a non-finite
 * or absurd figure; here anything not a finite number in 0..2 (a negative sentinel, NaN, an
 * Infinity from a hand-made frame) counts as no value, and the rest is clamped to 0..1.
 */
import { HIT_DROP } from '../overlay/graphic.ts';

/** The fraction a gauge must fall by between two frames to flash. */
export const DAMAGE_DROP = HIT_DROP;
/** Under this the hull turns critical: it blinks once on the way down, then keeps the colour. */
export const HULL_CRITICAL = 0.25;
/** Critical ends only at or above this (hysteresis), which also re-arms the blink. */
export const HULL_CRITICAL_OFF = 0.3;
/** The blink's steps (on, off...), and one step: 2 steps a flash, at most 3 flashes a second. */
export const HULL_FLICKERS = 6;
export const FLICKER_STEP_MS = 170;
/** Never two blinks closer than this (wall clock). */
export const FLICKER_GAP_MS = 2000;
/** The red segment's fade. */
export const FLASH_MS = 500;
/** A replay position further ahead than playing explains, by this much, is a seek. */
export const SEEK_SLACK_MS = 2000;
/** Float noise: 0.53 - 0.50 is 0.03 to the eye. */
const EPS = 1e-9;

/** One frame of one gauge, as the cockpit sees it. */
export interface GaugeSample {
  /** 0..1; null when the frame has none. */
  value: number | null;
  /** The ship and seat (and recording): another one is a new baseline. */
  key: string;
  /** The link is stale (no new frame, the PC lost): the figures are old. */
  stale: boolean;
  /** The frame's number (the same frame again changes nothing). */
  seq: number;
  /** When the cockpit saw it (wall clock, ms: a recording's frames carry their recorded time). */
  at: number;
  /** In a replay: its position (ms) and speed; null live. */
  replay: { pos: number; speed: number } | null;
}

/** The part just lost (0..1, `from` above `to`). */
export interface DamageLoss {
  from: number;
  to: number;
}

/** A gauge figure: finite and in 0..2 (above 1 is clamped); a negative sentinel or NaN is none. */
const ok = (v: number | null | undefined): v is number => typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 2;
const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** Whether `next` starts over from what holds (nothing in it is news). */
export function isBaseline(prev: GaugeSample | null, next: GaugeSample): boolean {
  if (!prev || !ok(prev.value)) return true;
  if (prev.key !== next.key) return true;
  if (prev.stale || next.stale) return true;
  if (!!prev.replay !== !!next.replay) return true;
  if (prev.replay && next.replay) {
    const moved = next.replay.pos - prev.replay.pos;
    const played = Math.max(0, next.at - prev.at) * Math.max(0, next.replay.speed);
    if (moved < 0 || moved > played + SEEK_SLACK_MS) return true;
  }
  return false;
}

/** What to flash between two frames of a gauge: the part lost, or null. */
export function damageLoss(prev: GaugeSample | null, next: GaugeSample): DamageLoss | null {
  if (!ok(next.value) || isBaseline(prev, next)) return null;
  const before = clamp01(prev!.value!);
  const now = clamp01(next.value);
  if (before - now < DAMAGE_DROP - EPS) return null;
  return { from: before, to: now };
}

/** The hull went under the critical mark between two frames (not at a baseline). Stateless: the
 *  tracker adds the hysteresis, the re-arm and the gap. */
export function hullTurnsCritical(prev: GaugeSample | null, next: GaugeSample): boolean {
  if (!ok(next.value) || isBaseline(prev, next)) return false;
  return clamp01(prev!.value!) >= HULL_CRITICAL && clamp01(next.value) < HULL_CRITICAL;
}

/** Critical with hysteresis: on under 25 %, off at 30 % or more, unchanged between; no value is
 *  not critical. */
export function hullCritical(v: number | null | undefined, was = false): boolean {
  if (!ok(v)) return false;
  const x = clamp01(v);
  return was ? x < HULL_CRITICAL_OFF : x < HULL_CRITICAL;
}

/** What a gauge shows for one frame: the loss to flash and whether to blink, numbered so a new
 *  one restarts its animation (`n` rises with each flash, `flicker` with each blink), and the
 *  critical colour (hull only; with hysteresis). */
export interface DamageView {
  loss: DamageLoss | null;
  n: number;
  flicker: number;
  critical: boolean;
}

/** One gauge's last sample and its counters; `push` each frame. */
export class DamageTracker {
  private prev: GaugeSample | null = null;
  private view: DamageView = { loss: null, n: 0, flicker: 0, critical: false };
  /** This gauge blinks and turns critical (the hull). */
  private hull: boolean;
  /** When the last blink started (wall clock); -Infinity before the first. */
  private lastBlink = -Infinity;
  constructor(hull = false) {
    this.hull = hull;
  }

  push(next: GaugeSample): DamageView {
    // The same frame again (a re-render): the same answer.
    if (this.prev && this.prev.seq === next.seq && this.prev.key === next.key && this.prev.value === next.value && this.prev.stale === next.stale) return this.view;
    const loss = damageLoss(this.prev, next);
    const was = this.view.critical;
    const critical = this.hull && hullCritical(next.value, was);
    // A blink: critical turns on (it was off, so it has re-armed) on a frame that is news, and
    // the last blink is 2 s back or more.
    const flick = critical && !was && ok(next.value) && !isBaseline(this.prev, next) && next.at - this.lastBlink >= FLICKER_GAP_MS;
    if (flick) this.lastBlink = next.at;
    this.view = { loss: loss ?? this.view.loss, n: this.view.n + (loss ? 1 : 0), flicker: this.view.flicker + (flick ? 1 : 0), critical };
    this.prev = next;
    return this.view;
  }

  /** No frame (standby, on foot): the next one is a baseline, and critical is off until it. */
  reset(): void {
    this.prev = null;
    if (this.view.critical) this.view = { ...this.view, critical: false };
  }
}
