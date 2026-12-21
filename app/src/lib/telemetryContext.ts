// What the player is doing, from one Live telemetry snapshot: the input for following the
// player between pages (on foot, flying, driving, travelling, mining). Pure: no store, no
// timers; the caller holds the previous context and the time it changed.
import type { TelemetrySnapshot } from './contract/telemetry.ts';

export type TelemetryContext = 'unknown' | 'foot' | 'ship' | 'ground' | 'quantum' | 'mining' | 'salvage';

/** Ground-type vehicles (`ship.vehicle_type`); every other value counts as a ship. */
const GROUND = new Set(['ground', 'gravlev', 'boat']);

/**
 * The context of one snapshot. Order matters: quantum travel wins over the operator mode, an
 * operator mode of mining or salvage wins over the vehicle kind, and no ship is on foot (EVA too).
 */
export function contextOf(snapshot: TelemetrySnapshot | null | undefined): TelemetryContext {
  if (!snapshot) return 'unknown';
  const ship = snapshot.ship;
  if (!ship) return 'foot';
  const qt = ship.quantum?.state;
  if (qt === 'aligning' || qt === 'traveling') return 'quantum';
  const mode = snapshot.actor.operator_mode?.toLowerCase() ?? null;
  if (mode === 'mining') return 'mining';
  if (mode === 'salvage') return 'salvage';
  const kind = ship.vehicle_type?.toLowerCase() ?? null;
  if (kind && GROUND.has(kind)) return 'ground';
  return 'ship';
}

export interface ContextState {
  /** The context the page follows. */
  shown: TelemetryContext;
  /** The latest context seen, and since when (ms). */
  pending: TelemetryContext;
  pendingSince: number;
}

export const CONTEXT_START: ContextState = { shown: 'unknown', pending: 'unknown', pendingSince: 0 };

/**
 * Steps the followed context with a hold, so a single odd frame (a seat change, a dropped
 * `ship` for one frame) does not switch pages: a new context is shown only after it has held
 * for `holdMs`. `unknown` is never switched to: the page stays where it was.
 */
export function stepContext(state: ContextState, next: TelemetryContext, nowMs: number, holdMs = 1500): ContextState {
  if (next === 'unknown') return { ...state, pending: state.shown, pendingSince: nowMs };
  if (next === state.shown || state.shown === 'unknown') return { shown: next, pending: next, pendingSince: nowMs };
  if (next !== state.pending) return { shown: state.shown, pending: next, pendingSince: nowMs };
  if (nowMs - state.pendingSince >= holdMs) return { shown: next, pending: next, pendingSince: nowMs };
  return state;
}
