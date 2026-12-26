/**
 * The cockpit's "Ship model" card (docs/plans/specs/cockpit-ship-model.md): the parts without
 * three.js or Svelte. Which record the current ship's 3D view reads (from the frame's class name,
 * else the game context's ship), what the card does with that record's detail steps (show the
 * lightest one from the cache at once, or wait for "Load"), the open state's storage key, the
 * pixel-ratio cap and the auto-rotate rules. `ShipModelCard.svelte` and `ShipModelView.svelte`
 * use these; tests run them in node (`tests/shipmodel.test.ts`).
 */
import type { AssetModelInfo, AssetModelLod } from './contract/assets';
import type { JobProgress } from './contract/types';
import { sliderSteps, stepState, type StepState } from './modelview.ts';
import { shipLabel } from './telemetry.ts';

/** localStorage key of the card's open state ("1" open, "0" closed; closed when absent). */
export const SHIP_MODEL_OPEN_KEY = 'starorg.cockpit.shipModel.open';

/** Device pixels per CSS pixel at most: the cockpit view is small and the game may be running. */
export const SHIP_MODEL_MAX_PIXEL_RATIO = 1.5;

/** One turn of the auto-rotate, in milliseconds. */
export const SPIN_PERIOD_MS = 40_000;

/** A class name the asset worker can look up: `MANU_Model[_Variant…]`, letters, digits, underscores. */
const CLASS_RE = /^[A-Za-z0-9]+(?:_[A-Za-z0-9]+)+$/;

/**
 * The record the 3D view reads for the current ship: the frame's `class_name` (the ship you are
 * in now), else the game context's ship class, with the entity id the game appends dropped
 * (`AEGS_Gladius_9876543210` reads `AEGS_Gladius`). Null when there is no usable class name (no
 * ship, an empty or odd value): the card then says so and loads nothing. The asset worker finds
 * an entity by this short name, as the Explorer finds it by its GUID.
 */
export function shipModelWhat(frameClass: string | null | undefined, contextShip: string | null | undefined): string | null {
  for (const raw of [frameClass, contextShip]) {
    const s = shipLabel(raw?.trim() || null);
    if (s && s.length <= 96 && CLASS_RE.test(s)) return s;
  }
  return null;
}

export type ShipModelPlan =
  /** In the cache: shown at once, no worker. */
  | { kind: 'show'; lod: number; step: AssetModelLod }
  /** Needs an export (its own process): wait for "Load". `ask`: not much memory is free now. */
  | { kind: 'load'; lod: number; step: AssetModelLod; ask: boolean }
  /** Over the memory limit or too large for the viewer: nothing to load. */
  | { kind: 'none'; lod: number; step: AssetModelLod | null; why: StepState | 'empty' };

/**
 * What the card does with a record's detail steps. Any step the Explorer's slider offers that is
 * already in the cache (and not too large) shows at once, the lightest such one first (the
 * cockpit view is small). With nothing cached, the lightest step loads only when asked ("Load"),
 * never when refused or too large.
 */
export function shipModelPlan(info: Pick<AssetModelInfo, 'lods' | 'available' | 'max_bytes'>): ShipModelPlan {
  const steps = sliderSteps(info);
  const step = steps[0] ?? null;
  if (!step) return { kind: 'none', lod: 3, step: null, why: 'empty' };
  const hit = steps.find((s) => stepState(s, info.max_bytes) === 'cached');
  if (hit) return { kind: 'show', lod: hit.lod, step: hit };
  const st = stepState(step, info.max_bytes);
  if (st === 'cached') return { kind: 'show', lod: step.lod, step };
  if (st === 'export' || st === 'ask') return { kind: 'load', lod: step.lod, step, ask: st === 'ask' };
  return { kind: 'none', lod: step.lod, step, why: st };
}

/** Why there is no model, in a few words, from a contract error's code and message. */
export function shipModelProblem(code: string | null | undefined, message: string): string {
  if (code === 'dev-disabled') return 'Ship models come from the game files through Developer tools: turn it on under Settings > Add-ons > Plugins.';
  if (code === 'not-found') return "No model for this ship in this channel's game files.";
  if (code === 'invalid' && /not an entity|only entities/i.test(message)) return "No model for this ship in this channel's game files.";
  return message;
}

/** The renderer's pixel ratio: the device's, at most `cap`, at least 1. */
export function cappedPixelRatio(dpr: number | null | undefined, cap = SHIP_MODEL_MAX_PIXEL_RATIO): number {
  const d = typeof dpr === 'number' && Number.isFinite(dpr) && dpr > 0 ? dpr : 1;
  return Math.max(1, Math.min(d, cap));
}

export interface SpinState {
  /** A model is shown. */
  shown: boolean;
  /** `prefers-reduced-motion: reduce`. */
  reduced: boolean;
  /** The page is visible (not minimised or in a background tab). */
  pageVisible: boolean;
  /** The view is on screen (scrolled into view). */
  onScreen: boolean;
  /** The user switched rotation off, or is dragging the view. */
  paused: boolean;
}

/** Whether the view turns by itself: never with reduced motion, and only while it can be seen. */
export function shouldSpin(s: SpinState): boolean {
  return s.shown && !s.reduced && s.pageVisible && s.onScreen && !s.paused;
}

/** Radians to turn for `ms` milliseconds of auto-rotate (frames longer than 100 ms count as 100). */
export function spinAngle(ms: number): number {
  const t = Math.max(0, Math.min(ms, 100));
  return (t / SPIN_PERIOD_MS) * Math.PI * 2;
}

/**
 * Start the auto-rotate loop: `turn(radians)` once a frame. Returns the stop function (the view
 * calls it as soon as it should no longer spin: hidden, off screen, paused, closed). `raf` and
 * `caf` are `requestAnimationFrame` and `cancelAnimationFrame`, passed in so tests can drive it.
 */
export function startSpin(
  turn: (radians: number) => void,
  raf: (cb: (now: number) => void) => number,
  caf: (id: number) => void,
  now: number,
): () => void {
  let last = now;
  let stopped = false;
  let id = 0;
  const tick = (t: number) => {
    if (stopped) return;
    turn(spinAngle(t - last));
    last = t;
    id = raf(tick);
  };
  id = raf(tick);
  return () => {
    stopped = true;
    caf(id);
  };
}

/** The key the card mounts the view under: a new channel or ship remounts it (and frees the old one). */
export function shipModelViewKey(channel: string, what: string): string {
  return `${channel}|${what}`;
}

/**
 * A lazy loader that keeps its promise while it is pending or resolved, and forgets it when it
 * rejects, so the next call tries again (a chunk that failed to load once, after a dev-server
 * reload or a fetch error, is not a dead end for the rest of the session).
 */
export function retryingOnce<T>(load: () => Promise<T>): () => Promise<T> {
  let p: Promise<T> | null = null;
  return () =>
    (p ??= load().catch((e) => {
      p = null;
      throw e;
    }));
}

/** The progress of a model export (the job the view started; the Explorer's worker labels it so). */
export function isModelExport(p: Pick<JobProgress, 'kind' | 'phase' | 'label'>): boolean {
  return p.kind === 'dev' && p.phase === 'running' && p.label.startsWith('Loading model ');
}

/**
 * Tracks the export job one "Load" starts, so closing the card or changing ship cancels it, even
 * when the job is only reported after the view is gone. `seen` takes every job progress event;
 * `close` is the view going away (cancels the job if known, and any job seen from then on);
 * `done` is the load having finished (nothing to cancel any more).
 */
export function exportGuard(cancel: (job: string) => void) {
  let job: string | null = null;
  let closed = false;
  let finished = false;
  return {
    seen(p: Pick<JobProgress, 'job' | 'kind' | 'phase' | 'label'>) {
      if (job || finished || !isModelExport(p)) return;
      job = p.job;
      if (closed) cancel(job);
    },
    close() {
      if (closed) return;
      closed = true;
      if (job && !finished) cancel(job);
    },
    done() {
      finished = true;
      job = null;
    },
    get closed() {
      return closed;
    },
  };
}

export type ShipModelFailure = { kind: 'ask'; text: string } | { kind: 'problem'; text: string } | { kind: 'quiet' };

/** What a failed load shows: the memory question ("Load anyway"), a problem, or nothing (cancelled). */
export function shipModelFailure(code: string | null | undefined, message: string): ShipModelFailure {
  if (code === 'needs-decision') return { kind: 'ask', text: message };
  if (code === 'cancelled') return { kind: 'quiet' };
  return { kind: 'problem', text: shipModelProblem(code, message) };
}
