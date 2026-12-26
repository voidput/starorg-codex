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
import type { PanelStreamHandlers } from './panelStream.ts';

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

/** A look as the app serves it: a built-in by its id, or a document; the HUD look for anything else. */
export function readLook(v: unknown): Look {
  const lk = obj(v);
  if (lk && isBuiltinLookId(lk.builtin)) return BUILTIN_LOOKS[lk.builtin];
  const r = lk?.doc ? parseLook(lk.doc) : null;
  return r?.ok ? r.look : BUILTIN_LOOKS.hud;
}

/** A `hello`'s `source` or a `config`, read; null when it is not one. */
export function readSource(v: unknown): PanelSourcePage | null {
  const o = obj(v);
  if (!o) return null;
  const id = typeof o.id === 'string' && /^panel-[1-8]$/.test(o.id) ? o.id : null;
  if (!id) return null;
  const p = parsePanel(o.panel, { source: 'import' });
  return {
    id,
    name: typeof o.name === 'string' ? o.name.slice(0, 40) : 'Panel overlay',
    w: num(o.w, 120, 3840, 480),
    h: num(o.h, 40, 2160, 360),
    panel: p.ok ? p.panel : null,
    look: readLook(o.look),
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

/** Links that carry current values (`sample`: the overlay's made-up ones). */
export const LIVE_LINKS: readonly string[] = ['streaming', 'replay', 'sample'];
/** No event for this long (the app sends one a second): the values read STALE. */
export const QUIET_MS = 3000;

/** What the page draws. */
export interface PanelPageView {
  /** `null`: nothing at all. */
  source: PanelSourcePage | null;
  /** `null` while nothing streams: numbers never outlive the stream they came from. */
  values: TelemetrySignals | null;
  link: string;
  /** When the last event came. */
  at: number;
}

export const EMPTY_PAGE: PanelPageView = { source: null, values: null, link: 'idle', at: 0 };

export function isStale(v: PanelPageView, now: number): boolean {
  return !v.values || now - v.at > QUIET_MS;
}

/**
 * The page's state over its event stream. On a stream the overlay's viewers see, an old number is
 * a wrong one: values go when the connection breaks or the link stops, and the whole panel goes
 * when a reconnect fails (the preset overlays draw nothing then too).
 */
export function panelPage(set: (v: PanelPageView) => void, clock: () => number): PanelStreamHandlers {
  let v = EMPTY_PAGE;
  let seq = 0;
  const put = (next: Partial<PanelPageView>) => set((v = { ...v, ...next }));
  return {
    source: (raw) => {
      const source = readSource(raw);
      if (source) put({ source });
    },
    state: (link) => put(LIVE_LINKS.includes(link) ? { link } : { link, values: null }),
    values: (raw) => {
      if (LIVE_LINKS.includes(v.link)) put({ values: readValues(raw, ++seq, clock()) });
    },
    connected: (on) => {
      if (!on) put({ values: null, link: 'idle' });
    },
    gone: () => put({ source: null, values: null, link: 'idle' }),
    alive: () => put({ at: clock() }),
  };
}
