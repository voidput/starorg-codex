/**
 * What every overlay page reads of a message, without trust: a look, the values, whether the link
 * carries current ones. Pure; node tests (tests/paneloverlay.test.ts).
 */
import type { SignalWire, TelemetrySignals } from '../contract/telemetry.ts';
import { BUILTIN_LOOKS, isBuiltinLookId, parseLook, type Look } from './look.ts';
import { validSignalId } from './rules.ts';
import { isServerId } from './serverValues.ts';
import { isIdentitySignal } from './signals.ts';
import { isPositionSignal } from './values.ts';

type Raw = Record<string, unknown>;
export const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);

/** A look as the app serves it: a built-in by its id, or a document; the HUD look for anything else. */
export function readLook(v: unknown): Look {
  const lk = obj(v);
  if (lk && isBuiltinLookId(lk.builtin)) return BUILTIN_LOOKS[lk.builtin];
  const r = lk?.doc ? parseLook(lk.doc) : null;
  return r?.ok ? r.look : BUILTIN_LOOKS.hud;
}

/**
 * A `values` event as the signals answer the renderer reads: catalogue-shaped ids only, never
 * identity. `position`: the game overlay's window, the player's own screen, keeps `nav.*` (where the
 * player is); the app sends it there only with Navigation's "Show my position over the game" on
 * (game_overlay/desk.rs `AppSource::values`). That window alone also gets the block for the server
 * the player is on; anywhere else its ids are left out like any that is not served. A stream page
 * never passes it.
 */
export function readValues(v: unknown, seq: number, atMs: number, position = false): TelemetrySignals {
  const o = obj(obj(v)?.values) ?? {};
  const values: Record<string, SignalWire> = {};
  const server: Record<string, SignalWire> = {};
  for (const [k, x] of Object.entries(o).slice(0, 512)) {
    if (!validSignalId(k) || (isIdentitySignal(k) && !(position && isPositionSignal(k)))) continue;
    if (!isServerId(k)) values[k] = x as SignalWire;
    else if (position) server[k] = x as SignalWire;
  }
  return { version: 1, seq, at_ms: atMs, values, ...(position ? { server_values: server } : {}) };
}

/** Links that carry current values (`sample`: the overlay's made-up ones). */
export const LIVE_LINKS: readonly string[] = ['streaming', 'replay', 'sample'];
/** No event for this long (the app sends one a second): the values read STALE. */
export const QUIET_MS = 3000;
