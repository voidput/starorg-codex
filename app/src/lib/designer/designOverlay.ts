/**
 * The overlay design page's model (docs/plans/specs/overlay-designer.md): what its event stream
 * says, read without trust. The app (Rust, overlay/designs.rs) projects the design by allowlist and
 * works out which page and which parts show; the page only draws them. It checks again here: panels
 * through `parsePanel`, looks through `parseLook`, places within the canvas, values only for ids of
 * the catalogue's grammar and never identity class. Pure; node tests
 * (tests/designoverlaypage.test.ts).
 */
import { inInstrument, parseInstrument, type Instrument } from './instrumentStyle.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';
import type { StreamDeps } from '../overlay/stream.ts';
import type { AlertData } from '../overlay/types.ts';
import { BUILTIN_LOOKS, isBuiltinLookId, type Look } from './look.ts';
import { lookMakerOf, type LookMakerId } from './makers.ts';
import { CANVAS_H, CANVAS_W, EFFECTS, MAX_OVERLAY_PAGES, MAX_PARTS, OVERLAY_SLOTS, fitRect, partScaleOf, partyOf, type Effect, type PartRect } from './overlayDesigns.ts';
import { withParty } from './partOptions.ts';
import { LIVE_LINKS, readLook, readValues } from './panelOverlay.ts';
import { openEventStream, type StreamLife } from './panelStream.ts';
import { parsePanel, type Panel } from './panel.ts';

export interface PagePart extends PartRect {
  id: string;
  /** `null`: the alerts in words. */
  panel: Panel | null;
  effect: Effect;
  /** Its own size (overlayDesigns.ts `scale`); absent: 1. */
  scale?: number;
}

export interface DesignPageDoc {
  id: string;
  name: string;
  w: number;
  h: number;
  look: Look;
  followMaker: boolean;
  /** The overlay's own instruments over any look; null: the look's. */
  instrument: Instrument | null;
  /** It plays the sounds of the alerts it shows. */
  sound: boolean;
  pages: { id: string; look: Look | null; parts: PagePart[] }[];
}

export interface DesignPageView {
  /** `null`: nothing at all. */
  design: DesignPageDoc | null;
  page: string;
  /** The ids of the parts that show. */
  parts: readonly string[];
  values: TelemetrySignals | null;
  link: string;
  /** The maker whose colours a design that follows them is drawn in. */
  maker: LookMakerId | 'other' | null;
  /** When the last event came. */
  at: number;
}

export const EMPTY_DESIGN: DesignPageView = { design: null, page: '', parts: [], values: null, link: 'idle', maker: null, at: 0 };

type Raw = Record<string, unknown>;
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const arr = (v: unknown, max: number): unknown[] => (Array.isArray(v) ? v.slice(0, max) : []);
const int = (v: unknown, [lo, hi]: readonly [number, number], d: number) => (typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : d);

/** The slot a page's path names (`/d/overlay-3` gives `overlay-3`), or null. */
export function designSlotOf(path: string): string | null {
  const m = /^\/d\/([a-z0-9-]+)\/?$/.exec(path);
  return m && (OVERLAY_SLOTS as readonly string[]).includes(m[1]!) ? m[1]! : null;
}

/** A `hello`'s `design` or a `config`, read; null when it is not one. */
export function readDesignPage(v: unknown): DesignPageDoc | null {
  const o = obj(v);
  if (!o || typeof o.id !== 'string' || !(OVERLAY_SLOTS as readonly string[]).includes(o.id)) return null;
  const panels = arr(o.panels, MAX_PARTS * MAX_OVERLAY_PAGES).map((p) => {
    const r = parsePanel(p, { source: 'import' });
    return r.ok ? r.panel : null;
  });
  const part = (x: unknown): PagePart[] => {
    const p = obj(x);
    if (!p || typeof p.id !== 'string' || !ID.test(p.id)) return [];
    const rect = [p.x, p.y, p.w, p.h];
    if (!rect.every((n): n is number => typeof n === 'number' && Number.isFinite(n))) return [];
    const panel = p.alerts === true ? null : panels[typeof p.panel === 'number' ? p.panel : -1];
    if (panel === undefined || (panel === null && p.alerts !== true)) return [];
    const effect = (EFFECTS as readonly unknown[]).includes(p.effect) ? (p.effect as Effect) : 'fade';
    const scale = partScaleOf(p.scale);
    // A part's own party options are put on its panel here: the panel is shared by number.
    const party = panel ? partyOf(p.party) : null;
    return [{ id: p.id, panel: panel && party ? withParty(panel, party) : panel, effect, ...(scale !== 1 ? { scale } : {}), ...fitRect({ x: rect[0]!, y: rect[1]!, w: rect[2]!, h: rect[3]! }) }];
  };
  return {
    id: o.id,
    name: typeof o.name === 'string' ? o.name.slice(0, 40) : 'Overlay',
    w: int(o.w, CANVAS_W, 1920),
    h: int(o.h, CANVAS_H, 1080),
    look: readLook(o.look),
    followMaker: o.follow_maker === true,
    instrument: parseInstrument(o.instrument),
    sound: o.sound === true,
    pages: arr(o.pages, MAX_OVERLAY_PAGES).flatMap((x) => {
      const p = obj(x);
      return p && typeof p.id === 'string' && ID.test(p.id) ? [{ id: p.id, look: p.look === undefined ? null : readLook(p.look), parts: arr(p.parts, MAX_PARTS).flatMap(part) }] : [];
    }),
  };
}

/** An `alert` event as a card, or null. Its words come from the app's fixed table. */
export function readCard(v: unknown): AlertData | null {
  const o = obj(v);
  if (!o || typeof o.seq !== 'number' || typeof o.rule !== 'string' || typeof o.title !== 'string') return null;
  const severity = o.severity === 'critical' || o.severity === 'warn' ? o.severity : 'info';
  const ttl = typeof o.ttl_ms === 'number' && o.ttl_ms > 0 ? Math.min(o.ttl_ms, 30_000) : 6000;
  return { seq: o.seq, rule: o.rule.slice(0, 64), severity, title: o.title.slice(0, 80), ...(typeof o.text === 'string' ? { text: o.text.slice(0, 160) } : {}), ttl_ms: ttl, ...(obj(o.sound) ? { sound: o.sound as unknown as NonNullable<AlertData['sound']> } : {}) };
}

export interface DesignStreamHandlers extends StreamLife {
  hello(raw: unknown): void;
  config(raw: unknown): void;
  view(raw: unknown): void;
  values(raw: unknown): void;
  alert(raw: unknown): void;
}

export function openDesignStream(url: string, h: DesignStreamHandlers, deps: StreamDeps): { stop(): void } {
  return openEventStream(url, h, deps, { hello: (v) => h.hello(v), config: (v) => h.config(v), view: (v) => h.view(v), values: (v) => h.values(v), alert: (v) => h.alert(v) });
}

/**
 * The page's state over its event stream. As on the panel overlay page, nothing old stays on
 * stream: no part shows once the connection breaks, and a failed reconnect clears the page.
 * `on.position`: only the game overlay (gameOverlayPage.ts) keeps `nav.*`; the OBS page never.
 */
export function designPage(set: (v: DesignPageView) => void, clock: () => number, on: { build?: (b: string) => void; alert?: (a: AlertData) => void; position?: boolean } = {}): DesignStreamHandlers {
  let v = EMPTY_DESIGN;
  let seq = 0;
  const put = (next: Partial<DesignPageView>) => set((v = { ...v, ...next }));
  const read = (raw: unknown) => {
    const values = readValues(raw, ++seq, clock(), on.position === true);
    const cls = values.values['ship.class'];
    // Between seats the last maker stays, as in the cockpit (viewer.ts `nextMaker`).
    return { values, maker: (typeof cls === 'string' ? lookMakerOf(cls) : null) ?? v.maker };
  };
  const config = (raw: unknown) => {
    const design = readDesignPage(raw);
    if (design) put({ design });
  };
  return {
    hello(raw) {
      const o = obj(raw);
      if (typeof o?.build === 'string') on.build?.(o.build);
      config(o?.design);
    },
    config,
    view(raw) {
      const o = obj(raw);
      if (!o || typeof o.page !== 'string') return;
      const link = typeof o.link === 'string' ? o.link : 'idle';
      const live = LIVE_LINKS.includes(link);
      put({ link, page: o.page, parts: arr(o.parts, MAX_PARTS).filter((p): p is string => typeof p === 'string'), ...read(raw), ...(live ? {} : { maker: null }) });
    },
    values: (raw) => put(read(raw)),
    alert(raw) {
      const a = readCard(raw);
      if (a) on.alert?.(a);
    },
    connected: (up) => {
      if (!up) put({ parts: [], link: 'idle', maker: null });
    },
    gone: () => put({ design: null, parts: [], values: null, link: 'idle', maker: null }),
    alive: () => put({ at: clock() }),
  };
}

/** The look a page is drawn in: its own, the flown ship's maker's on a design that follows it, the design's. */
export function designLook(d: DesignPageDoc, page: string, maker: DesignPageView['maker']): Look {
  const own = d.pages.find((p) => p.id === page)?.look;
  if (own) return inInstrument(own, d.instrument);
  const id = `maker-${maker}`;
  return inInstrument(d.followMaker && maker && isBuiltinLookId(id) ? BUILTIN_LOOKS[id]! : d.look, d.instrument);
}
