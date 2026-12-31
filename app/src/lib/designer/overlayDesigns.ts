/**
 * Overlay designs (docs/plans/specs/overlay-designer.md): a whole stream overlay as one document,
 * shown by one Browser Source or over the game. A canvas the size of the stream or the monitor, up
 * to 8 pages of up to 12 parts; a part is a panel (built-in or the user's) or the alerts in words,
 * placed freely as fractions of the canvas, drawn in list order, shown by a rule, coming and going with no effect, a fade or a
 * slide. Page logic is the cockpit's (pageLogic.ts), without page keys.
 *
 * Kept in the layouts document's `overlay_designs` map by slot (`overlay-1`..`overlay-8`, the
 * addresses the overlay server answers: `/d/<slot>`); the slot is the design's id. `parseOverlay`
 * rebuilds one by allowlist; the server (Rust, designer/overlay_design.rs) reads the same map and
 * checks it again (shared cases: fixtures/overlay-design.json). Rust alone decides which values,
 * parts and pages reach the page.
 *
 * Pure; node tests (tests/overlaydesigns.test.ts).
 */
import { parseInstrument, type Instrument } from './instrumentStyle.ts';
import { MAX_NAME, type Panel } from './panel.ts';
import { dropPageRefs, parseLogic, type PageLogic } from './pageLogic.ts';
import { validateRule, type Rule } from './rules.ts';
import { cleanText } from './text.ts';
import type { OverlaySource } from './overlaySources.ts';

export const OVERLAY_KIND = 'overlay';
export const OVERLAY_SLOTS = ['overlay-1', 'overlay-2', 'overlay-3', 'overlay-4', 'overlay-5', 'overlay-6', 'overlay-7', 'overlay-8'] as const;
export type OverlaySlot = (typeof OVERLAY_SLOTS)[number];
export const MAX_OVERLAYS = OVERLAY_SLOTS.length;
export const MAX_OVERLAY_PAGES = 8;
export const MAX_PARTS = 12;
export const CANVAS_W = [320, 7680] as const;
export const CANVAS_H = [180, 7680] as const;
/** The smallest part, as a fraction of the canvas either way. */
export const MIN_PART = 0.01;
/** A part's own size, times the canvas's type size (`overlayScale`): its panel drawn smaller or larger with its box. */
export const PART_SCALE = [0.4, 3] as const;
/** One press of a Size stepper. */
export const PART_SCALE_STEP = 0.05;
/** How long a part or page takes to come and go (none with reduced motion). */
export const EFFECT_MS = 200;
export const EFFECTS = ['none', 'fade', 'slide'] as const;
export type Effect = (typeof EFFECTS)[number];
export const EFFECT_LABEL: Readonly<Record<Effect, string>> = { none: 'No effect', fade: 'Fade', slide: 'Slide' };

export const CANVAS_SIZES: readonly { w: number; h: number; label: string }[] = [
  { w: 1920, h: 1080, label: '1920 x 1080' },
  { w: 2560, h: 1440, label: '2560 x 1440' },
  { w: 3840, h: 2160, label: '3840 x 2160' },
  { w: 1080, h: 1920, label: '1080 x 1920 (upright)' },
];

/** The canvas of a screen's shape: its own pixels, or the same shape within the limits. */
export function canvasOf(w: number, h: number): { w: number; h: number } {
  const down = Math.min(1, CANVAS_W[1] / w, CANVAS_H[1] / h);
  const k = Math.max(down, CANVAS_W[0] / w, CANVAS_H[0] / h);
  return { w: clamp(Math.round(w * k), ...CANVAS_W), h: clamp(Math.round(h * k), ...CANVAS_H) };
}

export interface PartRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface OverlayPart extends PartRect {
  id: string;
  /** A built-in panel id (`builtin-...`) or a user panel id; absent on the alerts part. */
  panel?: string;
  /** The alerts in words, as cards. One a page. */
  alerts?: true;
  /** Shown only while it holds; absent: always. */
  show?: Rule;
  effect: Effect;
  /**
   * Its own size, between `PART_SCALE`: the type, bars, icons and gaps of its panel drawn this much
   * larger, on top of the canvas's type size. Absent: 1. A corner drag changes it with the box.
   */
  scale?: number;
  /** The party list's options for this part only, on every party element of its panel; absent: as the panel says. */
  party?: PartyOpts;
}

/** A part's own party list options (docs/plans/specs/game-overlay.md, Build on screen); all four when present. */
export interface PartyOpts {
  hide_me: boolean;
  squads: boolean;
  my_squad_first: boolean;
  my_squad_only: boolean;
}
export const PARTY_KEYS = ['hide_me', 'squads', 'my_squad_first', 'my_squad_only'] as const;

export interface OverlayPage {
  id: string;
  name: string;
  /** A look id for this page only. */
  look?: string;
  /** Drawn in this order: a later one lies over an earlier one. */
  parts: OverlayPart[];
}

export interface OverlayDesign {
  kind: typeof OVERLAY_KIND;
  /** Its slot once saved (`overlay-1`...); any other id on a ready-made or shared one. */
  id: string;
  name: string;
  /** The canvas in pixels: the size of its Browser Source. */
  w: number;
  h: number;
  look: string;
  /** Pages without a look of their own are drawn in the look of the flown ship's maker, when it has one. */
  follow_maker?: boolean;
  /** Its own instruments, whatever the theme; absent: the theme's. */
  instrument?: Instrument;
  /** CrimeStat values on this overlay (off unless turned on). */
  crime_stat: boolean;
  /** The overlay plays the sounds of the alerts it shows (off unless turned on). */
  sound: boolean;
  pages: OverlayPage[];
  logic?: PageLogic;
}

export interface OverlayIssue {
  path: string;
  what: string;
}

type Raw = Record<string, unknown>;
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const own = (o: Raw, k: string): unknown => (Object.hasOwn(o, k) ? o[k] : undefined);
const isId = (v: unknown): v is string => typeof v === 'string' && ID.test(v);

/** Party options read by allowlist: an object; a key that is not a boolean takes the panel's default. Null: none. */
export function partyOf(v: unknown): PartyOpts | null {
  const o = obj(v);
  if (!o) return null;
  const b = (k: (typeof PARTY_KEYS)[number], d: boolean) => (typeof own(o, k) === 'boolean' ? (own(o, k) as boolean) : d);
  return { hide_me: b('hide_me', false), squads: b('squads', true), my_squad_first: b('my_squad_first', true), my_squad_only: b('my_squad_only', false) };
}
export const isOverlaySlot = (v: unknown): v is OverlaySlot => typeof v === 'string' && (OVERLAY_SLOTS as readonly string[]).includes(v);

/** Five decimals: under a pixel's twentieth on the widest canvas. */
const r5 = (n: number) => Math.round(n * 1e5) / 1e5 + 0;
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
const r3 = (n: number) => Math.round(n * 1e3) / 1e3 + 0;

/** A part's size read: a number, kept within `PART_SCALE`, three decimals; anything else 1. */
export const partScaleOf = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? r3(clamp(v, ...PART_SCALE)) : 1);

/** A rectangle inside the canvas: its size first, then its place. */
export function fitRect(r: PartRect): PartRect {
  const w = r5(clamp(r.w, MIN_PART, 1));
  const h = r5(clamp(r.h, MIN_PART, 1));
  return { x: r5(clamp(r.x, 0, 1 - w)), y: r5(clamp(r.y, 0, 1 - h)), w, h };
}

function rectOf(o: Raw): PartRect | null {
  const n = (k: string) => {
    const v = own(o, k);
    return typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1 ? v : null;
  };
  const x = n('x');
  const y = n('y');
  const w = n('w');
  const h = n('h');
  if (x === null || y === null || w === null || h === null || w <= 0 || h <= 0) return null;
  return fitRect({ x, y, w, h });
}

function nameOf(v: unknown, fallback: string, path: string, issues: OverlayIssue[]): string {
  const t = cleanText(v, MAX_NAME);
  if (v !== undefined && !t) issues.push({ path, what: 'not a name' });
  if (t?.cut) issues.push({ path, what: `name cut to ${MAX_NAME} characters` });
  return t?.text || fallback;
}

function part(v: unknown, path: string, taken: ReadonlySet<string>, hasAlerts: boolean, issues: OverlayIssue[]): OverlayPart | null {
  const o = obj(v);
  const id = o ? own(o, 'id') : undefined;
  const panel = o ? own(o, 'panel') : undefined;
  const alerts = !!o && own(o, 'alerts') === true;
  const r = o ? rectOf(o) : null;
  if (!o || !isId(id) || taken.has(id) || !r || alerts === isId(panel)) {
    issues.push({ path, what: 'not a part of the overlay' });
    return null;
  }
  if (alerts && hasAlerts) {
    issues.push({ path, what: 'the page already has its alerts' });
    return null;
  }
  const e = own(o, 'effect');
  const out: OverlayPart = { id, ...(alerts ? { alerts: true as const } : { panel: panel as string }), ...r, effect: (EFFECTS as readonly unknown[]).includes(e) ? (e as Effect) : 'fade' };
  const k = partScaleOf(own(o, 'scale'));
  if (k !== 1) out.scale = k;
  if (own(o, 'show') !== undefined) {
    const s = validateRule(own(o, 'show'));
    // A part whose rule cannot be read would always show: it is left out instead.
    if (!s.ok) {
      issues.push({ path: `${path}.show`, what: `the part is left out, its rule cannot be read (${s.error})` });
      return null;
    }
    out.show = s.rule;
  }
  const party = alerts ? null : partyOf(own(o, 'party'));
  if (party) out.party = party;
  return out;
}

function page(v: unknown, path: string, index: number, issues: OverlayIssue[]): OverlayPage | null {
  const o = obj(v);
  if (!o) {
    issues.push({ path, what: 'not a page' });
    return null;
  }
  const out: OverlayPage = { id: isId(own(o, 'id')) ? (own(o, 'id') as string) : `page-${index + 1}`, name: nameOf(own(o, 'name'), `Page ${index + 1}`, `${path}.name`, issues), parts: [] };
  if (isId(own(o, 'look'))) out.look = own(o, 'look') as string;
  const raw = own(o, 'parts');
  if (Array.isArray(raw)) {
    const ids = new Set<string>();
    for (let i = 0; i < raw.length && i < 1000; i++) {
      if (out.parts.length >= MAX_PARTS) {
        issues.push({ path: `${path}.parts`, what: `more than ${MAX_PARTS} parts; the rest left out` });
        break;
      }
      const p = part(raw[i], `${path}.parts.${i}`, ids, out.parts.some((x) => x.alerts), issues);
      if (!p) continue;
      ids.add(p.id);
      out.parts.push(p);
    }
  }
  return out;
}

const int = (v: unknown, [lo, hi]: readonly [number, number], d: number) => (typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : d);

/** An overlay design rebuilt from untrusted input by allowlist; null when it is not one. `id`: its slot. */
export function parseOverlay(v: unknown, id?: string): { design: OverlayDesign; issues: OverlayIssue[] } | null {
  const o = obj(v);
  if (!o || own(o, 'kind') !== OVERLAY_KIND) return null;
  const issues: OverlayIssue[] = [];
  const given = own(o, 'id');
  const instrument = parseInstrument(own(o, 'instrument'));
  const d: OverlayDesign = {
    kind: OVERLAY_KIND,
    id: id ?? (isId(given) ? given : 'overlay'),
    name: nameOf(own(o, 'name'), 'Overlay', 'name', issues),
    w: int(own(o, 'w'), CANVAS_W, 1920),
    h: int(own(o, 'h'), CANVAS_H, 1080),
    look: isId(own(o, 'look')) ? (own(o, 'look') as string) : 'hud',
    ...(own(o, 'follow_maker') === true ? { follow_maker: true } : {}),
    ...(instrument ? { instrument } : {}),
    crime_stat: own(o, 'crime_stat') === true,
    sound: own(o, 'sound') === true,
    pages: [],
  };
  const raw = own(o, 'pages');
  if (Array.isArray(raw)) {
    const ids = new Set<string>();
    for (let i = 0; i < raw.length && i < 1000; i++) {
      if (d.pages.length >= MAX_OVERLAY_PAGES) {
        issues.push({ path: 'pages', what: `more than ${MAX_OVERLAY_PAGES} pages; the rest left out` });
        break;
      }
      const p = page(raw[i], `pages.${i}`, d.pages.length, issues);
      if (!p) continue;
      if (ids.has(p.id)) p.id = freeId(`page-${d.pages.length + 1}`, ids);
      ids.add(p.id);
      d.pages.push(p);
    }
  }
  if (!d.pages.length) d.pages.push({ id: 'page-1', name: 'Page 1', parts: [] });
  if (own(o, 'logic') !== undefined) {
    const l = parseLogic(own(o, 'logic'), d.pages.map((p) => p.id));
    if (!l) issues.push({ path: 'logic', what: 'not page logic; left out' });
    else {
      d.logic = l.logic;
      if (l.dropped) issues.push({ path: 'logic.rules', what: `${l.dropped} rules left out (not valid, a page that is not there, or over 16)` });
    }
  }
  return { design: d, issues };
}

/** The document's `overlay_designs` map: the designs by slot, and what this build cannot read, as it came. */
export function parseOverlays(v: unknown): { designs: Partial<Record<OverlaySlot, OverlayDesign>>; unread: Record<string, Raw> } {
  const designs: Partial<Record<OverlaySlot, OverlayDesign>> = {};
  const unread: Record<string, Raw> = {};
  for (const [k, raw] of Object.entries(obj(v) ?? {})) {
    if (!isOverlaySlot(k)) continue;
    const r = parseOverlay(raw, k);
    if (r) designs[k] = r.design;
    else if (obj(raw)) unread[k] = raw as Raw;
  }
  return { designs, unread };
}

/** `base`, else `base-2`...: the first id none of `taken` has. */
export function freeId(base: string, taken: ReadonlySet<string>): string {
  if (!taken.has(base)) return base;
  for (let n = 2; ; n++) if (!taken.has(`${base}-${n}`)) return `${base}-${n}`;
}

/** The first slot nothing is in (not even something this build cannot read), or null. */
export function freeOverlaySlot(designs: Partial<Record<OverlaySlot, OverlayDesign>>, unread: Readonly<Record<string, unknown>> = {}): OverlaySlot | null {
  return OVERLAY_SLOTS.find((s) => !designs[s] && !Object.hasOwn(unread, s)) ?? null;
}

export const overlayList = (designs: Partial<Record<OverlaySlot, OverlayDesign>>): OverlayDesign[] => OVERLAY_SLOTS.flatMap((s) => (designs[s] ? [designs[s]!] : []));

/** The address OBS opens (the overlay server on this PC). */
export const overlayDesignUrl = (port: number, slot: string): string => `http://127.0.0.1:${port}/d/${slot}`;

// ---- What a design names ------------------------------------------------------------------------

export const overlayPanelRefs = (d: OverlayDesign): string[] => [...new Set(d.pages.flatMap((p) => p.parts.flatMap((x) => (x.panel ? [x.panel] : []))))];
export const overlayLookRefs = (d: OverlayDesign): string[] => [...new Set([d.look, ...d.pages.flatMap((p) => (p.look ? [p.look] : []))])];

/** The design with its panel and look references renamed (an import, a pack's item copied into yours). */
export function renameRefs(d: OverlayDesign, panels: ReadonlyMap<string, string>, looks: ReadonlyMap<string, string>): OverlayDesign {
  return {
    ...d,
    look: looks.get(d.look) ?? d.look,
    pages: d.pages.map((p) => ({
      ...p,
      ...(p.look ? { look: looks.get(p.look) ?? p.look } : {}),
      parts: p.parts.map((x) => (x.panel ? { ...x, panel: panels.get(x.panel) ?? x.panel } : x)),
    })),
  };
}

export const hasAlerts = (d: OverlayDesign): boolean => d.pages.some((p) => p.parts.some((x) => x.alerts));
/** It plays sounds: its switch is on and it shows alerts. */
export const playsSound = (d: OverlayDesign): boolean => d.sound && hasAlerts(d);

// ---- Editing ------------------------------------------------------------------------------------

export function blankOverlay(id: string, name = 'New overlay'): OverlayDesign {
  return { kind: OVERLAY_KIND, id, name, w: 1920, h: 1080, look: 'hud', crime_stat: false, sound: false, pages: [{ id: 'page-1', name: 'Page 1', parts: [] }] };
}

/**
 * New overlay on screen (game-overlay.md, Build on screen): an empty overlay with the monitor's
 * pixels as its canvas, brought within the limits by one factor so its shape stays; none: 1920 x 1080.
 */
export function newOnScreen(id: string, name: string, monitor: { w: number; h: number } | null): OverlayDesign {
  const d = blankOverlay(id, name);
  if (!monitor || !(monitor.w > 0 && monitor.h > 0)) return d;
  const by = Math.max(Math.min(1, CANVAS_W[1] / monitor.w, CANVAS_H[1] / monitor.h), CANVAS_W[0] / monitor.w, CANVAS_H[0] / monitor.h);
  return { ...d, w: clamp(Math.round(monitor.w * by), ...CANVAS_W), h: clamp(Math.round(monitor.h * by), ...CANVAS_H) };
}

const onPage = (d: OverlayDesign, pi: number, f: (p: OverlayPage) => OverlayPage): OverlayDesign => ({ ...d, pages: d.pages.map((p, k) => (k === pi ? f(p) : p)) });

/** The safe margin: 3 % of the canvas's shorter side, in pixels. */
export const safePx = (d: Pick<OverlayDesign, 'w' | 'h'>): number => Math.round(Math.min(d.w, d.h) * 0.03);

/** How much larger a look's type is drawn: 1 on a canvas 1080 px on its shorter side, 2 at 4K, 4 at 8K. */
export const overlayScale = (d: Pick<OverlayDesign, 'w' | 'h'>): number => Math.round(clamp(Math.min(d.w, d.h) / 1080, 1, 4) * 100) / 100;

/** How much larger a part's panel is drawn: the canvas's type size times the part's own size. */
export const partScale = (d: Pick<OverlayDesign, 'w' | 'h'>, p: { scale?: number }): number => overlayScale(d) * (p.scale ?? 1);

/** A panel's size on an overlay at first: 50 px a page cell on a 1080-high canvas. */
export function partSize(d: Pick<OverlayDesign, 'w' | 'h'>, cells: readonly [number, number]): { w: number; h: number } {
  const k = (Math.min(d.w, d.h) / 1080) * 50;
  return { w: r5(clamp((cells[0] * k) / d.w, MIN_PART, 1)), h: r5(clamp((cells[1] * k) / d.h, MIN_PART, 1)) };
}

/** The middle of the screen a part added over the game keeps clear of, when there is room: 30 % wide, 40 % high. */
export const CENTRE_CLEAR: PartRect = { x: 0.35, y: 0.3, w: 0.3, h: 0.4 };

const overlaps = (a: PartRect, b: PartRect) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/**
 * The first place in rows from the upper left, inside the safe margin, where the part lies over no
 * other (and, with `keepCentre`, not over `CENTRE_CLEAR` nor the boxes of `avoid`: Build on screen's
 * bar and drawer); else free of parts and those boxes; else free of parts; else the centre.
 */
function placeFor(d: OverlayDesign, parts: readonly PartRect[], size: { w: number; h: number }, keepCentre = false, avoid: readonly PartRect[] = []): PartRect {
  const mx = safePx(d) / d.w;
  const my = safePx(d) / d.h;
  const tries = keepCentre ? [[...parts, CENTRE_CLEAR, ...avoid], [...parts, ...avoid], parts] : [parts];
  for (const busy of tries) {
    for (let y = my; y + size.h <= 1 - my + 1e-9; y += 0.02) {
      for (let x = mx; x + size.w <= 1 - mx + 1e-9; x += 0.02) {
        const r = { x, y, ...size };
        if (!busy.some((p) => overlaps(r, p))) return fitRect(r);
      }
    }
  }
  return fitRect({ x: (1 - size.w) / 2, y: (1 - size.h) / 2, ...size });
}

/**
 * A part put on a page: at `at` (its centre, as fractions) or in the first free place, away from the
 * screen's middle and the boxes of `avoid` with `keepCentre` (Build on screen). Null: no room for another.
 */
export function addPart(d: OverlayDesign, pi: number, what: { panel: string; cells: readonly [number, number] } | 'alerts', at?: { x: number; y: number }, keepCentre = false, avoid: readonly PartRect[] = []): { design: OverlayDesign; id: string } | null {
  const pg = d.pages[pi];
  if (!pg || pg.parts.length >= MAX_PARTS) return null;
  if (what === 'alerts' && pg.parts.some((p) => p.alerts)) return null;
  const size = partSize(d, what === 'alerts' ? [10, 6] : what.cells);
  const r = at ? fitRect({ x: at.x - size.w / 2, y: at.y - size.h / 2, ...size }) : placeFor(d, pg.parts, size, keepCentre, avoid);
  const id = freeId(what === 'alerts' ? 'alerts' : 'part', new Set(pg.parts.map((p) => p.id)));
  const p: OverlayPart = { id, ...(what === 'alerts' ? { alerts: true as const } : { panel: what.panel }), ...r, effect: 'fade' };
  return { design: onPage(d, pi, (x) => ({ ...x, parts: [...x.parts, p] })), id };
}

/**
 * A copy of a part just after it in the drawing order, a safe margin down and to the right (its own
 * size, rule, effect and options), or in the first free place when that step leaves the canvas.
 * Null: the page is full, the part is not there, or it is the alerts (one a page).
 */
export function duplicatePart(d: OverlayDesign, pi: number, id: string): { design: OverlayDesign; id: string } | null {
  const pg = d.pages[pi];
  const from = pg?.parts.find((p) => p.id === id);
  if (!pg || !from || from.alerts || pg.parts.length >= MAX_PARTS) return null;
  const moved = { x: from.x + safePx(d) / d.w, y: from.y + safePx(d) / d.h, w: from.w, h: from.h };
  const r = moved.x + moved.w <= 1 + 1e-9 && moved.y + moved.h <= 1 + 1e-9 ? fitRect(moved) : placeFor(d, pg.parts, { w: from.w, h: from.h });
  const nid = freeId(id.replace(/-\d+$/, '') || 'part', new Set(pg.parts.map((p) => p.id)));
  const copy: OverlayPart = { ...structuredClone(from), id: nid, ...r };
  const i = pg.parts.indexOf(from);
  return { design: onPage(d, pi, (x) => ({ ...x, parts: [...x.parts.slice(0, i + 1), copy, ...x.parts.slice(i + 1)] })), id: nid };
}

export function removePart(d: OverlayDesign, pi: number, id: string): OverlayDesign {
  return onPage(d, pi, (p) => ({ ...p, parts: p.parts.filter((x) => x.id !== id) }));
}

/** A part changed; `show: undefined` takes its rule off. */
export function patchPart(d: OverlayDesign, pi: number, id: string, patch: Partial<Omit<OverlayPart, 'id' | 'panel' | 'alerts'>>): OverlayDesign {
  return onPage(d, pi, (p) => ({
    ...p,
    parts: p.parts.map((x) => {
      if (x.id !== id) return x;
      const n = { ...x, ...patch };
      const out: OverlayPart = { ...n, ...fitRect(n) };
      if (!out.show) delete out.show;
      if (!out.party || out.alerts) delete out.party;
      const k = partScaleOf(out.scale);
      if (k === 1) delete out.scale;
      else out.scale = k;
      return out;
    }),
  }));
}

/** A part one step up or down in the drawing order (`1`: over the next one). */
export function orderPart(d: OverlayDesign, pi: number, id: string, by: 1 | -1): OverlayDesign {
  return onPage(d, pi, (p) => {
    const i = p.parts.findIndex((x) => x.id === id);
    const j = i + by;
    if (i < 0 || j < 0 || j >= p.parts.length) return p;
    const parts = [...p.parts];
    [parts[i], parts[j]] = [parts[j]!, parts[i]!];
    return { ...p, parts };
  });
}

export function addOverlayPage(d: OverlayDesign): OverlayDesign {
  if (d.pages.length >= MAX_OVERLAY_PAGES) return d;
  const id = freeId(`page-${d.pages.length + 1}`, new Set(d.pages.map((p) => p.id)));
  return { ...d, pages: [...d.pages, { id, name: `Page ${d.pages.length + 1}`, parts: [] }] };
}

/** A page's copy right after it. */
export function duplicateOverlayPage(d: OverlayDesign, pi: number): OverlayDesign {
  const from = d.pages[pi];
  if (!from || d.pages.length >= MAX_OVERLAY_PAGES) return d;
  const id = freeId(`page-${d.pages.length + 1}`, new Set(d.pages.map((p) => p.id)));
  const pages = [...d.pages];
  pages.splice(pi + 1, 0, { ...structuredClone(from), id, name: `${from.name.slice(0, MAX_NAME - 5)} copy` });
  return { ...d, pages };
}

export function removeOverlayPage(d: OverlayDesign, pi: number): OverlayDesign {
  if (d.pages.length <= 1) return d;
  const pages = d.pages.filter((_, k) => k !== pi);
  return { ...d, pages, ...(d.logic ? { logic: dropPageRefs(d.logic, pages.map((p) => p.id)) } : {}) };
}

export function moveOverlayPage(d: OverlayDesign, pi: number, by: 1 | -1): OverlayDesign {
  const j = pi + by;
  if (!d.pages[pi] || j < 0 || j >= d.pages.length) return d;
  const pages = [...d.pages];
  [pages[pi], pages[j]] = [pages[j]!, pages[pi]!];
  return { ...d, pages };
}

/**
 * The design laid out for another canvas size ("Copy for another size"). Of the same proportions
 * nothing moves. Otherwise a part keeps its own proportions, scaled with the canvas's area, and its
 * place between the edges: what sat in a corner or in the middle still does.
 */
export function forSize(d: OverlayDesign, w: number, h: number): OverlayDesign {
  const cw = clamp(Math.round(w), ...CANVAS_W);
  const ch = clamp(Math.round(h), ...CANVAS_H);
  if (Math.abs(cw / ch - d.w / d.h) < 0.005) return { ...d, w: cw, h: ch };
  const k = Math.sqrt((cw * ch) / (d.w * d.h));
  const place = (at: number, size: number, next: number) => (size >= 1 - 1e-6 ? 0 : (at / (1 - size)) * (1 - next));
  return {
    ...d,
    w: cw,
    h: ch,
    pages: d.pages.map((p) => ({
      ...p,
      parts: p.parts.map((x) => {
        const pw = x.w * d.w;
        const ph = x.h * d.h;
        const s = Math.min(k, cw / pw, ch / ph);
        const nw = (pw * s) / cw;
        const nh = (ph * s) / ch;
        return { ...x, ...fitRect({ x: place(x.x, x.w, nw), y: place(x.y, x.h, nh), w: nw, h: nh }) };
      }),
    })),
  };
}

/** "Make a design from this": a panel overlay source as the one part of a new design, at its size. */
export function fromSource(id: string, src: OverlaySource): OverlayDesign {
  const d = { ...blankOverlay(id, src.name), look: src.look, crime_stat: src.crime_stat };
  const m = safePx(d);
  const r = fitRect({ x: m / d.w, y: m / d.h, w: src.w / d.w, h: src.h / d.h });
  d.pages = [{ id: 'page-1', name: 'Page 1', parts: [{ id: 'part', panel: src.panel, ...r, effect: 'fade' }] }];
  return d;
}

// ---- Snapping -----------------------------------------------------------------------------------

export interface Guides {
  /** Where the part met a line, as fractions of the canvas; null: it did not. */
  x: number | null;
  y: number | null;
}

/** The lines a part snaps to on one axis: the edges, the safe margin, the centre, and the other parts' edges and centres. */
function lines(margin: number, others: readonly { at: number; size: number }[]): number[] {
  return [0, 1, 0.5, margin, 1 - margin, ...others.flatMap((o) => [o.at, o.at + o.size, o.at + o.size / 2])];
}

function nearest(points: readonly number[], to: readonly number[], within: number): { by: number; line: number } | null {
  let best: { by: number; line: number } | null = null;
  for (const l of to) for (const p of points) if (Math.abs(l - p) <= within && (!best || Math.abs(l - p) < Math.abs(best.by) - 1e-9)) best = { by: l - p, line: l };
  return best;
}

const axes = (d: Pick<OverlayDesign, 'w' | 'h'>, others: readonly PartRect[]) => ({
  x: lines(safePx(d) / d.w, others.map((o) => ({ at: o.x, size: o.w }))),
  y: lines(safePx(d) / d.h, others.map((o) => ({ at: o.y, size: o.h }))),
});

/** A moved part drawn to the nearest lines within `px` canvas pixels (0: no snapping). */
export function snapMove(d: Pick<OverlayDesign, 'w' | 'h'>, r: PartRect, others: readonly PartRect[], px: number): { rect: PartRect; guides: Guides } {
  const at = axes(d, others);
  const sx = px > 0 ? nearest([r.x, r.x + r.w / 2, r.x + r.w], at.x, px / d.w) : null;
  const sy = px > 0 ? nearest([r.y, r.y + r.h / 2, r.y + r.h], at.y, px / d.h) : null;
  return { rect: fitRect({ ...r, x: r.x + (sx?.by ?? 0), y: r.y + (sy?.by ?? 0) }), guides: { x: sx?.line ?? null, y: sy?.line ?? null } };
}

/** Which sides a resize moves. */
export interface Sides {
  x: 'left' | 'right' | null;
  y: 'top' | 'bottom' | null;
}

/** A part sized by dragging `sides` by (`dx`, `dy`) fractions, the dragged sides drawn to the lines; the other sides stay. */
export function snapResize(d: Pick<OverlayDesign, 'w' | 'h'>, r: PartRect, sides: Sides, dx: number, dy: number, others: readonly PartRect[], px: number): { rect: PartRect; guides: Guides } {
  const at = axes(d, others);
  const side = (from: number, size: number, which: 'low' | 'high' | null, by: number, to: number[], within: number): { at: number; size: number; line: number | null } => {
    if (!which) return { at: from, size, line: null };
    const moved = which === 'low' ? from + by : from + size + by;
    const s = px > 0 ? nearest([moved], to, within) : null;
    const end = clamp(moved + (s?.by ?? 0), which === 'low' ? 0 : from + MIN_PART, which === 'low' ? from + size - MIN_PART : 1);
    return which === 'low' ? { at: end, size: from + size - end, line: s?.line ?? null } : { at: from, size: end - from, line: s?.line ?? null };
  };
  const x = side(r.x, r.w, sides.x === 'left' ? 'low' : sides.x === 'right' ? 'high' : null, dx, at.x, px / d.w);
  const y = side(r.y, r.h, sides.y === 'top' ? 'low' : sides.y === 'bottom' ? 'high' : null, dy, at.y, px / d.h);
  return { rect: fitRect({ x: x.at, y: y.at, w: x.size, h: y.size }), guides: { x: x.line, y: y.line } };
}

/** The corners a drag holds, or null on a side. */
export const isCorner = (s: Sides): boolean => s.x !== null && s.y !== null;

/**
 * A part scaled by dragging a corner by (`dx`, `dy`) fractions: the box keeps its shape and the
 * opposite corner, and its size (`scale`) changes by the same factor, so the panel is drawn the same,
 * larger or smaller. The factor is the drag along the box's diagonal, in canvas pixels; it stops at
 * `PART_SCALE`, at the smallest part and at the canvas's edges. The dragged corner snaps to the
 * nearest line within `px` canvas pixels, on the axis that comes nearer (0: no snapping).
 */
export function snapScale(d: Pick<OverlayDesign, 'w' | 'h'>, r: PartRect, scale: number, sides: Sides, dx: number, dy: number, others: readonly PartRect[], px: number): { rect: PartRect; scale: number; guides: Guides } {
  const left = sides.x === 'left';
  const top = sides.y === 'top';
  const ax = left ? r.x + r.w : r.x;
  const ay = top ? r.y + r.h : r.y;
  // In canvas pixels, so a wide canvas does not favour one axis.
  const bw = r.w * d.w;
  const bh = r.h * d.h;
  const nw = bw + (left ? -dx : dx) * d.w;
  const nh = bh + (top ? -dy : dy) * d.h;
  const want = (nw * bw + nh * bh) / (bw * bw + bh * bh);
  const lo = Math.max(PART_SCALE[0] / scale, MIN_PART / Math.min(r.w, r.h));
  const hi = Math.min(PART_SCALE[1] / scale, (left ? ax : 1 - ax) / r.w, (top ? ay : 1 - ay) / r.h);
  let f = clamp(want, lo, Math.max(lo, hi));
  let guides: Guides = { x: null, y: null };
  if (px > 0) {
    const at = axes(d, others);
    const ex = left ? ax - r.w * f : ax + r.w * f;
    const ey = top ? ay - r.h * f : ay + r.h * f;
    const sx = nearest([ex], at.x, px / d.w);
    const sy = nearest([ey], at.y, px / d.h);
    const byX = sx ? Math.abs(sx.by) * d.w : Infinity;
    const byY = sy ? Math.abs(sy.by) * d.h : Infinity;
    if (sx && byX <= byY) {
      const g = clamp(Math.abs(sx.line - ax) / r.w, lo, Math.max(lo, hi));
      if (Math.abs(g - Math.abs(sx.line - ax) / r.w) < 1e-9) ((f = g), (guides = { x: sx.line, y: null }));
    } else if (sy) {
      const g = clamp(Math.abs(sy.line - ay) / r.h, lo, Math.max(lo, hi));
      if (Math.abs(g - Math.abs(sy.line - ay) / r.h) < 1e-9) ((f = g), (guides = { x: null, y: sy.line }));
    }
  }
  const w = r.w * f;
  const h = r.h * f;
  return { rect: fitRect({ x: left ? ax - w : ax, y: top ? ay - h : ay, w, h }), scale: partScaleOf(scale * f), guides };
}

/**
 * A part's size set to `to` (a Size stepper or field): the box grows or shrinks with it around its
 * centre, kept on the canvas. Where the canvas has no room for the box, the size stops there too.
 */
export function stepScale(r: PartRect, scale: number, to: number): { rect: PartRect; scale: number } {
  const want = partScaleOf(to) / scale;
  const f = Math.max(MIN_PART / Math.min(r.w, r.h), Math.min(want, 1 / r.w, 1 / r.h));
  const w = r.w * f;
  const h = r.h * f;
  return { rect: fitRect({ x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w, h }), scale: partScaleOf(scale * f) };
}

/** Where a sliding part comes from and goes to: its nearest edge of the canvas. */
export function slideFrom(r: PartRect): 'left' | 'right' | 'top' | 'bottom' {
  const d = { left: r.x, right: 1 - r.x - r.w, top: r.y, bottom: 1 - r.y - r.h } as const;
  return (Object.keys(d) as (keyof typeof d)[]).reduce((a, b) => (d[b] < d[a] - 1e-9 ? b : a));
}

/** What a part is called: its panel's name, or the alerts. */
export function partName(p: OverlayPart, panelOf: (ref: string) => Panel | null): string {
  return p.alerts ? 'Alerts in words' : (panelOf(p.panel!)?.name ?? 'Missing panel');
}
