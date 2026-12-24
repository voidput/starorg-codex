/**
 * The panel overlay page's model (docs/plans/specs/v2-panel-designer.md 7): what its event stream
 * says, read without trust. The app (Rust, overlay/panels.rs) projects the panel by allowlist and
 * serves only the signals it reads; the page checks again here: the panel through `parsePanel`
 * (an import: a dangerous button would be removed, though none is ever sent), the look through
 * `parseLook` (or a built-in by id), the size within the source's ranges, values only for ids
 * of the catalogue's grammar and never identity class. Pure; node tests
 * (tests/designerpaneloverlay.test.ts).
 */
import type { SignalWire, TelemetrySignals } from '../contract/telemetry.ts';
import { BUILTIN_LOOKS, isBuiltinLookId, parseLook, type Look } from './look.ts';
import { parsePanel, type Panel } from './panel.ts';
import { validSignalId } from './rules.ts';
import { isIdentitySignal } from './signals.ts';

export interface PanelSourcePage {
  id: string;
  name: string;
  w: number;
  h: number;
  panel: Panel | null;
  look: Look;
}

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const num = (v: unknown, lo: number, hi: number, d: number) => (typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : d);

/** The slot a page's path names (`/p/panel-3` gives `panel-3`), or null. */
export function slotOf(path: string): string | null {
  const m = /^\/p\/(panel-[1-8])\/?$/.exec(path);
  return m ? m[1]! : null;
}

/** A `hello`'s `source` or a `config`, read; null when it is not one. */
export function readSource(v: unknown): PanelSourcePage | null {
  const o = obj(v);
  if (!o) return null;
  const id = typeof o.id === 'string' && /^panel-[1-8]$/.test(o.id) ? o.id : null;
  if (!id) return null;
  const p = parsePanel(o.panel, { source: 'import' });
  const lk = obj(o.look);
  let look: Look = BUILTIN_LOOKS.hud;
  if (lk && isBuiltinLookId(lk.builtin)) look = BUILTIN_LOOKS[lk.builtin];
  else if (lk && lk.doc) {
    const r = parseLook(lk.doc);
    if (r.ok) look = r.look;
  }
  return {
    id,
    name: typeof o.name === 'string' ? o.name.slice(0, 40) : 'Panel overlay',
    w: num(o.w, 120, 3840, 480),
    h: num(o.h, 40, 2160, 360),
    panel: p.ok ? p.panel : null,
    look,
  };
}

/** A `values` event as the signals answer the renderer reads: catalogue-shaped ids only, never identity. */
export function readValues(v: unknown, seq: number, atMs: number): TelemetrySignals {
  const o = obj(obj(v)?.values) ?? {};
  const values: Record<string, SignalWire> = {};
  for (const [k, x] of Object.entries(o).slice(0, 512)) {
    if (!validSignalId(k) || isIdentitySignal(k)) continue;
    values[k] = x as SignalWire;
  }
  return { version: 1, seq, at_ms: atMs, values };
}
