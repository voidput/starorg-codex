/**
 * Arrange on screen (docs/plans/specs/game-overlay.md): what the main window hands the game
 * overlay's window (`arrangeKit`), what that window reads from the host (`readStart`), and the copy
 * of the design it works on, whose canvas has the monitor's shape (`screenCanvas`, `toScreen`).
 * The cases are shared with Rust: fixtures/game-overlay-arrange.json.
 *
 * Pure; node tests (tests/gameoverlayarrange.test.ts).
 */
import './wheelMenu.ts';
import type { ArrangeKit, ArrangeStart } from '../contract/gameOverlay.ts';
import { SAMPLE_TEAM, type TeamFeed } from './team.ts';
import { parseLook, type Look } from './look.ts';
import { CANVAS_H, CANVAS_W, fitRect, overlayLookRefs, overlayPanelRefs, overlayScale, parseOverlay, type OverlayDesign } from './overlayDesigns.ts';
import { readCockpit, type CockpitGuide } from './cockpitZones.ts';
import { panelOffers, type PartOffer } from './overlayEdit.ts';
import { panelNeeds, readFacts, readNeeds, type Need, type NeedFacts } from './partConditions.ts';
import type { PackItem } from './packItems.ts';
import { parsePanel, toStored, type Panel } from './panel.ts';

type Size = { w: number; h: number };

/** The canvas limits, and the most a look's type grows on a larger canvas (`overlayScale`). */
export interface CanvasLimits {
  w: readonly [number, number];
  h: readonly [number, number];
  type: number;
}
export const LIMITS: CanvasLimits = { w: CANVAS_W, h: CANVAS_H, type: overlayScale({ w: 1e6, h: 1e6 }) };

/** How large a look's type comes out on a monitor, for a canvas of the monitor's shape. */
export const typeOnScreen = (canvas: Size, monitor: Size): number => (overlayScale(canvas) * monitor.w) / canvas.w;

/**
 * The canvas of the monitor's shape on which type keeps the size it has on screen now (`k`: how
 * much larger than the design the parts are drawn), as near as the limits let it.
 */
export function screenCanvas(design: Size, monitor: Size, k: number, lim: CanvasLimits = LIMITS): Size {
  const m = Math.min(monitor.w, monitor.h);
  const type = Math.min(overlayScale(design), lim.type) * k;
  const natural = m / 1080;
  let c: number;
  if (Math.abs(type / natural - 1) <= 0.01) c = Math.max(1080, Math.min(1080 * lim.type, m / k));
  else c = type > natural ? m / type : (lim.type * m) / type;
  const w = (monitor.w * c) / m;
  const h = (monitor.h * c) / m;
  const by = Math.max(Math.min(1, lim.w[1] / w, lim.h[1] / h), lim.w[0] / w, lim.h[0] / h);
  const whole = (n: number, [lo, hi]: readonly [number, number]) => Math.max(lo, Math.min(hi, Math.round(n)));
  return { w: whole(w * by, lim.w), h: whole(h * by, lim.h) };
}

/** The design on a canvas of the monitor's shape, each part where and as large as it shows there. */
export function toScreen(d: OverlayDesign, s: Pick<ArrangeStart, 'monitor' | 'k' | 'rects'>): OverlayDesign {
  const { w: mw, h: mh } = s.monitor;
  return {
    ...d,
    ...screenCanvas(d, s.monitor, s.k),
    pages: d.pages.map((p) => ({
      ...p,
      parts: p.parts.map((x) => {
        const r = s.rects[p.id]?.[x.id];
        return r ? { ...x, ...fitRect({ x: r[0] / mw, y: r[1] / mh, w: r[2] / mw, h: r[3] / mh }) } : x;
      }),
    })),
  };
}

// ---- What the window is handed -------------------------------------------------------------------

/** A kit over 2 MiB is refused by the host; the window's own list of panels gives way first. */
const KIT_MAX = 1_900_000;

export interface KitItems {
  /** The player's own panels. */
  own: Readonly<Record<string, { panel: Panel }>>;
  /** Theirs and the packs'. */
  panels: Readonly<Record<string, { panel: Panel }>>;
  looks: Readonly<Record<string, Look>>;
  packs: readonly PackItem[];
}

/**
 * The design as saved, the panels and looks it can name, and the list Add panel shows: every part,
 * each with what it needs (partConditions.ts), and `facts`, whether each need is met now. The window
 * keeps the facts up to date itself; without them (a sample) it offers every part. `cockpit`: the
 * guides drawn under the parts there, beside the design and never in it.
 */
export function arrangeKit(d: OverlayDesign, items: KitItems, in_obs: ArrangeKit['in_obs'], facts?: NeedFacts, cockpit: CockpitGuide | null = null): ArrangeKit {
  const looks = Object.fromEntries(overlayLookRefs(d).flatMap((r) => (Object.hasOwn(items.looks, r) ? [[r, items.looks[r]]] : [])));
  const make = (all: boolean): ArrangeKit => {
    const used = overlayPanelRefs(d);
    const panels = Object.fromEntries(Object.entries(items.panels).flatMap(([r, p]) => (all || used.includes(r) ? [[r, toStored(p.panel)]] : [])));
    const offers = panelOffers(items.own, items.packs).filter((o) => all || !Object.hasOwn(items.panels, o.ref) || used.includes(o.ref));
    return {
      v: 1,
      design: d,
      panels,
      looks,
      catalogue: [
        { ref: null, name: 'Alerts in words', from: 'cards, only while an alert shows', cells: [1, 1] },
        ...offers.map((o) => {
          const needs = panelNeeds(o.panel);
          return { ref: o.ref, name: o.panel.name, from: o.from, cells: [o.panel.size.default[0], o.panel.size.default[1]] as [number, number], ...(needs.length ? { needs } : {}) };
        }),
      ],
      in_obs,
      ...(facts ? { facts: { ...facts } } : {}),
      ...(cockpit ? { cockpit: { ...cockpit } } : {}),
    };
  };
  const kit = make(true);
  // Plain JSON: a Svelte proxy or an `undefined` does not cross to the host.
  const text = JSON.stringify(kit);
  return JSON.parse(new TextEncoder().encode(text).length <= KIT_MAX ? text : JSON.stringify(make(false))) as ArrangeKit;
}

// ---- What the window reads -----------------------------------------------------------------------

export interface Arranging {
  session: number;
  monitor: { name: string | null; w: number; h: number };
  /** Keys can reach the window: Esc is worth a word. */
  keys: boolean;
  /** The page shown first. */
  page: number;
  /** The design as it shows now, on the monitor's own canvas: where Undo ends. */
  start: OverlayDesign;
  /** The unsaved arrangement to go on with. */
  draft: OverlayDesign | null;
  panels: Record<string, { panel: Panel }>;
  looks: Record<string, Look>;
  catalogue: (PartOffer & { from: string; needs?: Need[] })[];
  /** Whether each need was met at the start; null: every need is met (a sample, an older kit). */
  facts: NeedFacts | null;
  /** The ship whose cockpit guides are drawn; null: none. */
  cockpit: CockpitGuide | null;
  /** What Save says about OBS first: it shows there (`on`), it changes its shape there should it be a source (`off`), or nothing. */
  inObs: ArrangeKit['in_obs'];
  /** Type comes out larger than it showed: the canvas has a limit. */
  largerType: boolean;
}

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : {});
const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const REF = /^[A-Za-z0-9_-]{1,64}$/;

/** The `arrange` message, or null when it is not one. */
export function readStart(v: unknown): Arranging | null {
  const o = obj(v);
  const m = obj(o.monitor);
  const kit = obj(o.kit);
  const saved = parseOverlay(kit.design, typeof o.slot === 'string' ? o.slot : undefined)?.design;
  if (!Number.isInteger(o.session) || !finite(m.w) || !finite(m.h) || m.w < 1 || m.h < 1 || !finite(o.k) || o.k <= 0 || kit.v !== 1 || !saved) return null;
  const monitor = { name: typeof m.name === 'string' ? m.name : null, w: m.w, h: m.h };
  const rects: ArrangeStart['rects'] = {};
  for (const [page, parts] of Object.entries(obj(o.rects))) {
    rects[page] = Object.fromEntries(Object.entries(obj(parts)).filter((e): e is [string, [number, number, number, number]] => Array.isArray(e[1]) && e[1].length === 4 && e[1].every(finite)));
  }
  const start = toScreen(saved, { monitor, k: o.k, rects });
  const kept = o.draft ? parseOverlay(o.draft, start.id) : null;
  const panels: Arranging['panels'] = {};
  for (const [ref, raw] of Object.entries(obj(kit.panels))) {
    const r = REF.test(ref) ? parsePanel(raw, { source: 'stored' }) : null;
    if (r?.ok) panels[ref] = { panel: r.panel };
  }
  const looks: Arranging['looks'] = {};
  for (const [ref, raw] of Object.entries(obj(kit.looks))) {
    const r = REF.test(ref) ? parseLook(raw) : null;
    if (r?.ok) looks[ref] = r.look;
  }
  const catalogue = (Array.isArray(kit.catalogue) ? kit.catalogue : []).flatMap((c) => {
    const { ref, name, from, cells } = obj(c);
    if ((ref !== null && (typeof ref !== 'string' || !REF.test(ref))) || typeof name !== 'string' || !Array.isArray(cells) || cells.length !== 2 || !cells.every((n) => finite(n) && n > 0)) return [];
    const needs = readNeeds(obj(c).needs);
    return [{ ref: ref as string | null, name, from: typeof from === 'string' ? from : '', cells: [cells[0], cells[1]] as [number, number], ...(needs.length ? { needs } : {}) }];
  });
  return {
    session: o.session as number,
    monitor,
    keys: o.keys === true,
    page: Math.max(0, start.pages.findIndex((p) => p.id === o.page)),
    start,
    draft: kept && !kept.issues.length && kept.design.w === start.w && kept.design.h === start.h ? kept.design : null,
    panels,
    looks,
    catalogue,
    facts: readFacts(kit.facts),
    cockpit: readCockpit(kit.cockpit),
    inObs: kit.in_obs === 'on' || (kit.in_obs === 'off' && (start.w !== saved.w || start.h !== saved.h)) ? kit.in_obs : null,
    largerType: typeOnScreen(start, monitor) > overlayScale(saved) * o.k * 1.01,
  };
}

/** Made-up teammates for the team parts. */
export const ARRANGE_TEAM: TeamFeed = { state: 'ok', team: SAMPLE_TEAM, at: 0 };
