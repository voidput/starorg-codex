/**
 * The panel overlay page's model (docs/plans/specs/v2-panel-designer.md 7): what its event stream
 * says, read without trust. The app (Rust, overlay/panels.rs) projects the panel by allowlist and
 * serves only the signals it reads; the page checks again here: the panel through `parsePanel`
 * (an import: a dangerous button would be removed, though none is ever sent), the look through
 * `parseLook` (or a built-in by id), the size within the source's ranges, values only for ids
 * of the catalogue's grammar and never identity class. Pure; node tests
 * (tests/designerpaneloverlay.test.ts).
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import type { Look } from './look.ts';
import { parsePanel, type Panel } from './panel.ts';
import type { PanelStreamHandlers } from './panelStream.ts';
import { obj, readLook, readValues, LIVE_LINKS, QUIET_MS } from './streamValues.ts';
export { readLook, readValues, LIVE_LINKS, QUIET_MS } from './streamValues.ts';

export interface PanelSourcePage {
  id: string;
  name: string;
  w: number;
  h: number;
  panel: Panel | null;
  look: Look;
}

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
  return {
    id,
    name: typeof o.name === 'string' ? o.name.slice(0, 40) : 'Panel overlay',
    w: num(o.w, 120, 3840, 480),
    h: num(o.h, 40, 2160, 360),
    panel: p.ok ? p.panel : null,
    look: readLook(o.look),
  };
}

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
    state: (link) => put({ link, ...(LIVE_LINKS.includes(link) ? {} : { values: null }) }),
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
