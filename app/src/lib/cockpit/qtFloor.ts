/**
 * The cockpit's "lowest altitude for quantum travel" readout (docs/telemetry-qt-floor.md, and
 * the "Quantum floor and jump speed" section of the live telemetry port spec). Pure: the frame's altitude, the
 * body's floor (`frame.qt_floor`, from the streamed build's game data), the master mode and the
 * quantum drive in, what the Altitude cell and the Quantum card show out. Tests:
 * tests/qtfloor.test.ts.
 *
 * The floor is an estimate (modelled from game files, never checked in flight; weather and the
 * terrain offset move the real limit), so every text carries "est." and a title says why.
 * - SCM: a quiet grey "QT min 3.2 km est." under the altitude, nothing else.
 * - NAV (or the quantum operator mode): below the floor an amber "↑ 1.4 km to QT est." and the
 *   Quantum card's "Too low" phase with a bar filling as you climb (only with a quantum drive
 *   in the frame); spooling below the floor reads "Blocked by atmosphere (est.)" where the
 *   body's air sets the floor, else "Too low for quantum (est.)"; above it a green
 *   "QT clear est.".
 * - Hidden: no ship (on foot), not a spaceship, no body or no data (`floor` null), no altitude
 *   (deep space), a seat without the pilot's instruments, and while a jump aligns or travels.
 * - No data read for the build (`noData`) near a body: no line, only `hint`, one sentence for the
 *   Altitude cell's tooltip and screen readers pointing to "Read game data".
 */
import type { TelemetryQtFloor, TelemetryQuantum } from '../contract/telemetry.ts';

export type QtTone = 'muted' | 'warning' | 'success';

export interface QtFloorView {
  /** The Altitude cell's second line; null: none. */
  cell: { text: string; tone: QtTone; title: string } | null;
  /** The Quantum card's phase before Idle/Spooling (NAV, below the floor); null: none. */
  low: { text: string; climb: string; fill: number; blocked: boolean; title: string } | null;
  /** No line, only this tooltip and screen-reader sentence: the build's data is not read. */
  hint?: string | null;
}

export interface QtFloorInput {
  /** Metres (`ship.altitude`); null with no reference body. */
  altitude: number | null | undefined;
  floor: TelemetryQtFloor | null | undefined;
  /** `ship.master_mode`: NAVIGATION, SCM, ... */
  master: string | null | undefined;
  /** `actor.operator_mode`: flight, quantum, ... */
  operator?: string | null;
  /** `ship.vehicle_type`: ship, ground, ... (null: unknown, taken as a ship). */
  vehicleType?: string | null;
  quantum?: Pick<TelemetryQuantum, 'state' | 'spool'> | null;
  /** This seat does not get the pilot's instruments. */
  blind?: boolean;
  /** The streamed build's `game-bodies` is not read (`frame.qt_no_data`). */
  noData?: boolean;
}

const NONE: QtFloorView = { cell: null, low: null };

/** The Altitude cell's tooltip while the build's data is not read. */
export const NO_DATA_HINT = 'Quantum floor not known yet: press Read game data (Ships or Commodities) for this build.';

/** A height as the cockpit shows it: whole metres below 1 km, km with one decimal from 1 km. */
export function heightText(m: number): string {
  const a = Math.max(0, m);
  // 999.6 m rounds to 1000: that is "1.0 km", never "1000 m".
  if (Math.round(a) < 1000) return `${Math.round(a)} m`;
  return `${(a / 1000).toFixed(1)} km`;
}

/** The tooltip and screen-reader text: what the number is and why it is an estimate. */
export function floorTitle(f: TelemetryQtFloor): string {
  const parts: string[] = [];
  if (f.min_m !== null) parts.push(`the game's minimum of ${heightText(f.min_m)}`);
  if (f.air_m !== null && f.air_m > 0) parts.push(`where its air thins out (${heightText(f.air_m)}, modelled)`);
  const why = parts.length ? ` (the higher of ${parts.join(' and ')})` : '';
  return `Estimated lowest altitude for quantum travel at ${f.body}: ${heightText(f.floor_m)}${why}. From this game build's data, never checked in flight; weather and terrain can move the real limit by a few km.`;
}

export function qtFloorView(i: QtFloorInput): QtFloorView {
  const f = i.floor;
  const alt = i.altitude;
  if (alt === null || alt === undefined || !Number.isFinite(alt)) return NONE;
  if (i.blind || (i.vehicleType != null && i.vehicleType !== 'ship')) return NONE;
  if (!f && i.noData) return { cell: null, low: null, hint: NO_DATA_HINT };
  if (!f || !Number.isFinite(f.floor_m) || f.floor_m <= 0) return NONE;
  const state = i.quantum?.state ?? null;
  if (state === 'aligning' || state === 'traveling') return NONE;
  const title = floorTitle(f);
  const master = (i.master ?? '').toUpperCase();
  const nav = master === 'NAVIGATION' || master === 'NAV' || i.operator === 'quantum';
  if (!nav) {
    if (master !== 'SCM') return NONE;
    return { cell: { text: `QT min ${heightText(f.floor_m)} est.`, tone: 'muted', title }, low: null };
  }
  const gap = f.floor_m - alt;
  if (gap <= 0) return { cell: { text: 'QT clear est.', tone: 'success', title }, low: null };
  const climb = heightText(gap);
  const blocked = (i.quantum?.spool ?? 0) > 0;
  const cell = { text: `↑ ${climb} to QT est.`, tone: 'warning' as const, title };
  // No quantum drive in the frame: nothing to be too low for.
  if (!i.quantum) return { cell, low: null };
  // The air sets this floor only where its figure is above the build's minimum.
  const byAir = f.air_m !== null && f.air_m > (f.min_m ?? 0);
  const blockedText = byAir ? 'Blocked by atmosphere (est.)' : 'Too low for quantum (est.)';
  return {
    cell,
    low: {
      text: blocked ? blockedText : `Too low: climb ${climb}`,
      climb,
      fill: Math.min(1, Math.max(0, alt / f.floor_m)),
      blocked,
      title,
    },
  };
}
