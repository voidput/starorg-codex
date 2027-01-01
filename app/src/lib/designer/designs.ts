/**
 * Screen designs (docs/plans/specs/v2-panel-designer.md 5.4; cockpit spec 5): a design is a named
 * set of pages for one screen, each page a set of panels (built-in or the user's) placed on the
 * 24-column page grid, with one arrangement per screen shape (`forms`, widened from the cockpit
 * spec's wide / desk / narrow to strip, wide, desk, tall, column). A shape with no arrangement
 * of its own is reflowed from the nearest one (shapes.ts `arrangementFor`) and marked automatic.
 *
 * Stored in the `layouts` array of the cockpit layouts document as objects with
 * `kind: 'design'`; any other object there (a later cockpit layout) is kept as it came.
 * `parseDesign` rebuilds a design by allowlist with caps (cockpit 8.2: 24 pages, 24 places a page,
 * names 40 characters, grid numbers whole and in range, then `compact`); ids of the document's
 * own grammar, panel and look references kept as written (a missing one draws as "missing").
 *
 * What a design does **not** hold: the input kind of a screen (touch, pointer, view), window
 * geometry, monitors: those stay with the screen. `made_for` is a hint only (a note on import).
 *
 * The page grid is `fit: 'height'`, 12 rows that fill the screen (cockpit 4.2, display pages).
 * Pure; node tests (tests/designerdesigns.test.ts).
 */
import { parseInstrument, type Instrument } from './instrumentStyle.ts';
import { GRID_COLS, compact, firstFree, move, resize, type GridItem, type GridOpts, type SizeRange, stretch, type Sides } from '../cockpit/grid.ts';
import { MAX_NAME, type PanelSize } from './panel.ts';
import { isRetiredPanel } from './retired.ts';
import { INPUT_KINDS, SHAPES, arrangementFor, isShape, type Arrangement, type InputKind, type Shape } from './shapes.ts';
import { cleanText } from './text.ts';
import { builtinLogic, dropPageRefs, parseLogic, type PageLogic } from './pageLogic.ts';

export const DESIGN_KIND = 'design';
export const PAGE_ROWS = 12;
/** Pages of a design, those under another page included (pageGroups.ts). Rust: lan/screens.rs, starorg-mcp comments.rs and pictures.rs. */
export const MAX_PAGES = 24;
export const MAX_PAGE_PANELS = 24;
/** Panels one place on a page holds as tabs, its first included. */
export const MAX_TABS = 6;
/** Layouts the document keeps (Rust's cap). */
export const MAX_DESIGNS = 16;
const ID = /^[A-Za-z0-9_-]{1,64}$/;

export const PAGE_GRID: GridOpts = { fit: 'height', cols: GRID_COLS, rows: PAGE_ROWS };

export interface DesignPanel {
  /** The panel's id on this page (`forms` items name it in `p`). */
  id: string;
  /** A built-in panel id (`builtin-...`) or a user panel id. */
  panel: string;
  /** More panels in the same place, each a tab beside the first (placeTabs.ts). An older build shows the first alone. */
  tabs?: string[];
}

export interface DesignPage {
  id: string;
  name: string;
  /** A look id for this page only. */
  look?: string;
  /** The page it belongs under (pageGroups.ts): a page of the top level, one level deep. */
  parent?: string;
  /** Always one press away, whatever the situation: last in the row of tabs. Only on the top level. */
  shared?: true;
  panels: DesignPanel[];
  forms: Partial<Record<Shape, GridItem[]>>;
}

export interface Design {
  kind: typeof DESIGN_KIND;
  id: string;
  name: string;
  /** A hint only: the input kind it was made for (a note on import; changes nothing). */
  made_for?: InputKind;
  /** `follow_maker`: draw in the look of the ship being flown, `look` without one (viewer.ts `makerLook`). */
  hints: { shape: Shape; look: string; follow_maker?: boolean; /** Its own instruments, whatever the theme (instrumentStyle.ts); absent: the theme's. */ instrument?: Instrument };
  pages: DesignPage[];
  /** Page logic (section 8): which page shows from what the player is doing. Absent: the page stays where it is picked. */
  logic?: PageLogic;
  /**
   * Names of the content pack items it uses, by id (lib/designer/packItems.ts): what a missing
   * one is called once its pack is gone. For display only; never in a shared file.
   */
  pack_items?: Record<string, { pack: string; name: string }>;
}

export interface DesignIssue {
  path: string;
  what: string;
}

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const own = (o: Raw, k: string): unknown => (Object.hasOwn(o, k) ? o[k] : undefined);
const isId = (v: unknown): v is string => typeof v === 'string' && ID.test(v);

/** Representative sizes of each shape (CSS px), for previews and the editor's canvas. */
export const SHAPE_SIZE: Readonly<Record<Shape, [number, number]>> = {
  strip: [2560, 720],
  wide: [1920, 1080],
  desk: [1024, 768],
  tall: [1080, 1920],
  column: [720, 2560],
};

export const SHAPE_LABEL: Readonly<Record<Shape, string>> = {
  strip: 'Strip (32:9)',
  wide: 'Wide (16:9)',
  desk: 'Desk (4:3)',
  tall: 'Tall (9:16)',
  column: 'Column (9:32)',
};

/** Named screen frames of 5.4 (a second monitor may stand either way). */
export const SCREEN_FRAMES: readonly { id: string; label: string; w: number; h: number }[] = [
  { id: 'monitor', label: 'Second monitor 1920x1080', w: 1920, h: 1080 },
  { id: 'monitor-up', label: 'Second monitor upright 1080x1920', w: 1080, h: 1920 },
  { id: 'strip', label: 'Wide strip 2560x720', w: 2560, h: 720 },
  { id: 'strip-up', label: 'Wide strip upright 720x2560', w: 720, h: 2560 },
  { id: 'tablet', label: 'Tablet 1024x768', w: 1024, h: 768 },
  { id: 'tablet-up', label: 'Tablet upright 768x1024', w: 768, h: 1024 },
  { id: 'phone', label: 'Phone 844x390', w: 844, h: 390 },
  { id: 'phone-up', label: 'Phone upright 390x844', w: 390, h: 844 },
];

/** `base`, else `base-2`, `base-3`... : the first id none of `taken` has (within the id grammar's 64). */
export function unusedId(base: string, taken: ReadonlySet<string>): string {
  if (!taken.has(base)) return base;
  for (let n = 2; ; n++) {
    const id = `${base.slice(0, 64 - String(n).length - 1)}-${n}`;
    if (!taken.has(id)) return id;
  }
}

function name(v: unknown, fallback: string, path: string, issues: DesignIssue[]): string {
  const t = cleanText(v, MAX_NAME);
  if (v !== undefined && !t) issues.push({ path, what: 'not a name' });
  if (t?.cut) issues.push({ path, what: 'name cut to 40 characters' });
  return t?.text || fallback;
}

function gridItem(v: unknown, ids: ReadonlySet<string>): GridItem | null {
  const o = obj(v);
  if (!o) return null;
  const p = own(o, 'p');
  if (typeof p !== 'string' || !ids.has(p)) return null;
  const n = (k: string, lo: number, hi: number) => {
    const x = own(o, k);
    return typeof x === 'number' && Number.isInteger(x) && x >= lo && x <= hi ? x + 0 : null;
  };
  const w = n('w', 1, GRID_COLS);
  const h = n('h', 1, PAGE_ROWS);
  const x = n('x', 0, GRID_COLS - 1);
  const y = n('y', 0, PAGE_ROWS - 1);
  if (w === null || h === null || x === null || y === null || x + w > GRID_COLS || y + h > PAGE_ROWS) return null;
  return { p, x, y, w, h };
}

function page(v: unknown, path: string, issues: DesignIssue[], index: number): DesignPage | null {
  const o = obj(v);
  if (!o) {
    issues.push({ path, what: 'not a page' });
    return null;
  }
  const id = isId(own(o, 'id')) ? (own(o, 'id') as string) : `page-${index + 1}`;
  const out: DesignPage = { id, name: name(own(o, 'name'), `Page ${index + 1}`, `${path}.name`, issues), panels: [], forms: {} };
  if (isId(own(o, 'look'))) out.look = own(o, 'look') as string;
  // Whether that page is there and on the top level: once every page is read (`checkParents`).
  if (isId(own(o, 'parent'))) out.parent = own(o, 'parent') as string;
  else if (own(o, 'parent') !== undefined) issues.push({ path: `${path}.parent`, what: 'not a page; this page stays on the top level' });
  if (own(o, 'shared') === true) out.shared = true;
  const raw = own(o, 'panels');
  const ids = new Set<string>();
  const gone = new Set<string>();
  if (Array.isArray(raw)) {
    for (let i = 0; i < raw.length && i < 1000; i++) {
      if (out.panels.length >= MAX_PAGE_PANELS) {
        issues.push({ path: `${path}.panels`, what: `more than ${MAX_PAGE_PANELS} panels; the rest left out` });
        break;
      }
      const po = obj(raw[i]);
      const pid = po ? own(po, 'id') : undefined;
      const ref = po ? own(po, 'panel') : undefined;
      if (!isId(pid) || !isId(ref) || ids.has(pid)) {
        issues.push({ path: `${path}.panels.${i}`, what: 'not a panel on the page' });
        continue;
      }
      // Panels that left the app: the place keeps its others, and goes with its last one.
      const refs = [ref, ...tabsOf(own(po!, 'tabs'), ref, `${path}.panels.${i}.tabs`, issues)].filter((r) => !isRetiredPanel(r));
      ids.add(pid);
      if (refs.length) out.panels.push(placeOf(pid, refs));
      else gone.add(pid);
    }
  }
  const forms = obj(own(o, 'forms'));
  if (forms) {
    for (const s of SHAPES) {
      const list = own(forms, s);
      if (!Array.isArray(list)) continue;
      const items: GridItem[] = [];
      const seen = new Set<string>();
      for (const it of list.slice(0, MAX_PAGE_PANELS * 2)) {
        const g = gridItem(it, ids);
        if (g && !seen.has(g.p)) {
          seen.add(g.p);
          items.push(g);
        } else issues.push({ path: `${path}.forms.${s}`, what: 'a place that is not on the grid was left out' });
      }
      const packed = compact(items, PAGE_GRID);
      if (packed.dropped.length) issues.push({ path: `${path}.forms.${s}`, what: `${packed.dropped.length} overlapping panels left out` });
      out.forms[s] = gone.size ? packed.items.filter((g) => !gone.has(g.p)) : packed.items;
    }
  }
  return out;
}

/** The further panels of a place: each once, five at most beside the first. */
function tabsOf(v: unknown, first: string, path: string, issues: DesignIssue[]): string[] {
  if (v === undefined) return [];
  const out: string[] = [];
  for (const t of Array.isArray(v) ? v.slice(0, 1000) : []) if (isId(t) && t !== first && !out.includes(t)) out.push(t);
  if (out.length > MAX_TABS - 1) issues.push({ path, what: `more than ${MAX_TABS} panels in one place; the rest left out` });
  else if (!Array.isArray(v) || out.length < v.length) issues.push({ path, what: 'a tab that is not a panel, or is there twice, was left out' });
  return out.slice(0, MAX_TABS - 1);
}

/** One level deep: a page under one that is not there, itself, or a page that is under another stays, on the top level. */
function checkParents(pages: DesignPage[], issues: DesignIssue[]): void {
  const drop = (bad: (p: DesignPage, all: ReadonlyMap<string, string | undefined>) => boolean) => {
    const all = new Map(pages.map((p) => [p.id, p.parent]));
    pages.forEach((p, i) => {
      if (p.parent === undefined || !bad(p, all)) return;
      delete p.parent;
      issues.push({ path: `pages.${i}.parent`, what: 'not a page of the top level; this page stays there itself' });
    });
  };
  drop((p, all) => p.parent === p.id || !all.has(p.parent!));
  drop((p, all) => all.get(p.parent!) !== undefined);
  pages.forEach((p, i) => {
    if (p.parent === undefined || !p.shared) return;
    delete p.shared;
    issues.push({ path: `pages.${i}.shared`, what: 'only a page of the top level can always be one press away' });
  });
}

/** A design rebuilt from untrusted input by allowlist; null when it is not a design. */
export function parseDesign(v: unknown): { design: Design; issues: DesignIssue[] } | null {
  const o = obj(v);
  if (!o || own(o, 'kind') !== DESIGN_KIND) return null;
  const issues: DesignIssue[] = [];
  const id = isId(own(o, 'id')) ? (own(o, 'id') as string) : 'design';
  const hints = obj(own(o, 'hints')) ?? {};
  const shape = isShape(own(hints, 'shape')) ? (own(hints, 'shape') as Shape) : 'wide';
  const look = isId(own(hints, 'look')) ? (own(hints, 'look') as string) : 'hud';
  const instrument = parseInstrument(own(hints, 'instrument'));
  const d: Design = { kind: DESIGN_KIND, id, name: name(own(o, 'name'), 'Design', 'name', issues), hints: { shape, look, ...(own(hints, 'follow_maker') === true ? { follow_maker: true } : {}), ...(instrument ? { instrument } : {}) }, pages: [] };
  const mf = own(o, 'made_for');
  if ((INPUT_KINDS as readonly unknown[]).includes(mf)) d.made_for = mf as InputKind;
  const raw = own(o, 'pages');
  const pageIds = new Set<string>();
  if (Array.isArray(raw)) {
    for (let i = 0; i < raw.length && i < 1000; i++) {
      if (d.pages.length >= MAX_PAGES) {
        issues.push({ path: 'pages', what: `more than ${MAX_PAGES} pages; the rest left out` });
        break;
      }
      const p = page(raw[i], `pages.${i}`, issues, d.pages.length);
      if (!p) continue;
      if (pageIds.has(p.id)) p.id = unusedId(`page-${d.pages.length + 1}`, pageIds);
      pageIds.add(p.id);
      d.pages.push(p);
    }
  }
  if (!d.pages.length) d.pages.push({ id: 'page-1', name: 'Page 1', panels: [], forms: {} });
  checkParents(d.pages, issues);
  if (own(o, 'logic') !== undefined) {
    const l = parseLogic(own(o, 'logic'), d.pages.map((p) => p.id));
    if (!l) issues.push({ path: 'logic', what: 'not page logic; left out' });
    else {
      d.logic = l.logic;
      if (l.dropped) issues.push({ path: 'logic.rules', what: `${l.dropped} rules left out (not valid, a page that is not there, or over ${16})` });
    }
  }
  const names = obj(own(o, 'pack_items'));
  if (names) {
    const used = new Set([...designPanelRefs(d), ...designLookRefs(d)]);
    const kept: NonNullable<Design['pack_items']> = {};
    for (const ref of used) {
      const n = obj(own(names, ref));
      const pack = n ? cleanText(own(n, 'pack'), 60)?.text : null;
      const item = n ? cleanText(own(n, 'name'), MAX_NAME)?.text : null;
      if (pack && item) kept[ref] = { pack, name: item };
    }
    if (Object.keys(kept).length) d.pack_items = kept;
  }
  return { design: d, issues };
}

/**
 * The `layouts` array read: designs parsed (duplicate ids renamed), every other object kept as it
 * came (a later cockpit layout this build does not edit), 16 at most.
 */
export function parseDesigns(layouts: readonly unknown[]): { designs: Design[]; /** Each design as the file has it. */ raws: Raw[]; others: Raw[]; issues: DesignIssue[] } {
  const designs: Design[] = [];
  const raws: Raw[] = [];
  const others: Raw[] = [];
  const issues: DesignIssue[] = [];
  const ids = new Set<string>();
  for (const [i, l] of layouts.slice(0, MAX_DESIGNS).entries()) {
    const r = parseDesign(l);
    if (!r) {
      const o = obj(l);
      if (o) others.push(o);
      continue;
    }
    let raw = l as Raw;
    if (ids.has(r.design.id)) {
      r.design.id = unusedId(r.design.id.slice(0, 56), ids);
      raw = { ...raw, id: r.design.id };
    }
    raws.push(raw);
    ids.add(r.design.id);
    designs.push(r.design);
    issues.push(...r.issues.map((x) => ({ ...x, path: `layouts.${i}.${x.path}` })));
  }
  return { designs, raws, others, issues };
}

/** The `layouts` array to save: designs then the other objects, 16 at most. */
export function layoutsFor(designs: readonly (Design | Raw)[], others: readonly Raw[]): Raw[] {
  return [...designs.map((d) => JSON.parse(JSON.stringify(d)) as Raw), ...others].slice(0, MAX_DESIGNS);
}

// ---- Building and editing ------------------------------------------------------------------------

export function newDesign(id: string, name: string, shape: Shape, look: string, made_for?: InputKind): Design {
  const d: Design = { kind: DESIGN_KIND, id, name, hints: { shape, look }, pages: [{ id: 'page-1', name: 'Main', panels: [], forms: { [shape]: [] } }], logic: builtinLogic('page-1') };
  if (made_for) d.made_for = made_for;
  return d;
}

/** The panels of a place, its tabs in order; one for most places. */
export const panelsIn = (x: DesignPanel): string[] => (x.tabs ? [x.panel, ...x.tabs] : [x.panel]);

/** A place holding `refs` (one at least). */
export function placeOf(id: string, refs: readonly string[]): DesignPanel {
  const [panel, ...tabs] = refs;
  return { id, panel: panel!, ...(tabs.length ? { tabs } : {}) };
}

/** Every panel ref of a place given its new id, in place (a copy the caller made). */
export function renamePlace(x: Omit<DesignPanel, 'id'>, to: (ref: string) => string): void {
  x.panel = to(x.panel);
  if (x.tabs) x.tabs = x.tabs.map(to);
}

/** Page panel sizes as grid ranges (rows capped to the page's 12). A place with tabs: what all of them can take. */
export function rangesFor(p: DesignPage, sizeOf: (ref: string) => PanelSize | null): Record<string, SizeRange> {
  const out: Record<string, SizeRange> = {};
  const c = (v: number, hi: number) => Math.max(1, Math.min(hi, v));
  for (const dp of p.panels) {
    const sizes = panelsIn(dp).flatMap((r) => sizeOf(r) ?? []);
    if (!sizes.length) continue;
    const least = (k: 0 | 1, hi: number) => c(Math.max(...sizes.map((s) => s.min[k])), hi);
    const most = (k: 0 | 1, hi: number) => Math.max(least(k, hi), c(Math.min(...sizes.map((s) => s.max[k])), hi));
    out[dp.id] = { min: [least(0, GRID_COLS), least(1, PAGE_ROWS)], max: [most(0, GRID_COLS), most(1, PAGE_ROWS)] };
  }
  return out;
}

type Cells = Pick<GridItem, 'x' | 'y' | 'w' | 'h'>;
/** Two places that make one larger one, side by side or one on the other. */
function joined(a: Cells, b: Cells): Cells | null {
  if (a.y === b.y && a.h === b.h && (a.x + a.w === b.x || b.x + b.w === a.x)) return { x: Math.min(a.x, b.x), y: a.y, w: a.w + b.w, h: a.h };
  if (a.x === b.x && a.w === b.w && (a.y + a.h === b.y || b.y + b.h === a.y)) return { x: a.x, y: Math.min(a.y, b.y), w: a.w, h: a.h + b.h };
  return null;
}

/** An arrangement without the panels `gone`: their room goes to the neighbours that fill a whole side of it, beside it first; over and under it, the lower one grows first. */
export function closeUp(items: readonly GridItem[], gone: ReadonlySet<string>): GridItem[] {
  const kept = items.filter((i) => !gone.has(i.p)).map((i) => ({ ...i }));
  const holes: Cells[] = items.filter((i) => gone.has(i.p)).map(({ x, y, w, h }) => ({ x, y, w, h }));
  for (let i = 0; i < holes.length; i++) {
    for (let j = i + 1; j < holes.length; j++) {
      const one = joined(holes[i]!, holes[j]!);
      if (!one) continue;
      holes[i] = one;
      holes.splice(j, 1);
      // The larger one may join one passed before.
      i = -1;
      break;
    }
  }
  for (const o of holes) {
    const beside = (i: Cells) => i.y >= o.y && i.y + i.h <= o.y + o.h;
    const stacked = (i: Cells) => i.x >= o.x && i.x + i.w <= o.x + o.w;
    const sides: [GridItem[], number, 'w' | 'h', (i: GridItem) => void][] = [
      [kept.filter((i) => i.x + i.w === o.x && beside(i)), o.h, 'h', (i) => (i.w += o.w)],
      [kept.filter((i) => i.x === o.x + o.w && beside(i)), o.h, 'h', (i) => ((i.x = o.x), (i.w += o.w))],
      [kept.filter((i) => i.y + i.h === o.y && stacked(i)), o.w, 'w', (i) => (i.h += o.h)],
      [kept.filter((i) => i.y === o.y + o.h && stacked(i)), o.w, 'w', (i) => ((i.y = o.y), (i.h += o.h))],
    ];
    // One panel over the other, both as wide as the hole: each row goes to the lower of the two.
    const [above, below] = [sides[2]![0], sides[3]![0]].map((near) => (near.length === 1 && near[0]!.w === o.w ? near[0]! : null));
    if (above && below && !kept.some((i) => beside(i) && (i.x + i.w === o.x || i.x === o.x + o.w))) {
      for (let r = 0; r < o.h; r++) {
        if (above.h <= below.h) above.h++;
        else (below.y--, below.h++);
      }
      continue;
    }
    const side = sides.find(([near, room, along]) => near.length > 0 && near.reduce((n, i) => n + i[along], 0) === room);
    side?.[0].forEach(side[3]);
  }
  return kept;
}

/**
 * The page for a screen that is never sent this PC's own values (a paired phone or tablet): without
 * the panels that show nothing else (`own`, panel.ts `isPcOnly`), whatever the shape. A page of
 * nothing but those stays, and they say "Not shown here".
 */
export function pageWithout(p: DesignPage, own: (ref: string) => boolean): DesignPage {
  const gone = new Set(p.panels.filter((x) => panelsIn(x).every(own)).map((x) => x.id));
  // A place with tabs keeps the others.
  if (p.panels.some((x) => x.tabs && !gone.has(x.id) && panelsIn(x).some(own))) p = { ...p, panels: p.panels.map((x) => (gone.has(x.id) ? x : placeOf(x.id, panelsIn(x).filter((r) => !own(r))))) };
  if (!gone.size || gone.size === p.panels.length) return p;
  const forms: DesignPage['forms'] = {};
  for (const s of SHAPES) {
    const items = p.forms[s];
    if (items) forms[s] = items.every((i) => gone.has(i.p)) ? items : closeUp(items, gone);
  }
  return { ...p, forms };
}

/** `pageWithout`, its list of panels too: for counting what is there, never for drawing (a panel's turn in a look's palette is its place in the list). */
export function pageLeft(p: DesignPage, own: (ref: string) => boolean): DesignPage {
  const q = pageWithout(p, own);
  return q.forms === p.forms ? q : { ...q, panels: q.panels.filter((x) => !panelsIn(x).every(own)) };
}

/** The arrangement a page shows on a screen `w` by `h` (its shape's own, or reflowed and marked automatic). */
export function pageArrangement(p: DesignPage, w: number, h: number, ranges: Record<string, SizeRange> = {}): Arrangement | null {
  return arrangementFor(p.forms, w, h, { ...PAGE_GRID, ranges });
}

/** The arrangement for a shape at its representative size. */
export function shapeArrangement(p: DesignPage, shape: Shape, ranges: Record<string, SizeRange> = {}): Arrangement {
  const [w, h] = SHAPE_SIZE[shape];
  return pageArrangement(p, w, h, ranges) ?? { shape, items: [], automatic: true, from: null, dropped: [] };
}

function withPage(d: Design, i: number, fn: (p: DesignPage) => DesignPage): Design {
  return { ...d, pages: d.pages.map((p, k) => (k === i ? fn(p) : p)) };
}

/** The page's `shape` arrangement made its own from what it shows now ("customise"). */
export function customiseShape(d: Design, pi: number, shape: Shape, ranges: Record<string, SizeRange> = {}): Design {
  const p = d.pages[pi];
  if (!p || p.forms[shape]) return d;
  const items = shapeArrangement(p, shape, ranges).items;
  return withPage(d, pi, (x) => ({ ...x, forms: { ...x.forms, [shape]: items } }));
}

/** The page's own arrangement for `shape` removed: it is reflowed again ("automatic"). */
export function resetShape(d: Design, pi: number, shape: Shape): Design {
  const p = d.pages[pi];
  if (!p || !p.forms[shape]) return d;
  return withPage(d, pi, (x) => {
    const forms = { ...x.forms };
    delete forms[shape];
    return { ...x, forms };
  });
}

/**
 * A panel added to the page: placed in `shape`'s arrangement (made its own first) at the first
 * free place, and in every other arrangement of its own that has room. Null when the page is full
 * or `shape` has no room for it.
 */
export function addPanel(d: Design, pi: number, shape: Shape, ref: string, size: [number, number], ranges: Record<string, SizeRange>, newId: string): Design | null {
  const p0 = d.pages[pi];
  if (!p0 || p0.panels.length >= MAX_PAGE_PANELS) return null;
  const d1 = customiseShape(d, pi, shape, ranges);
  const p = d1.pages[pi]!;
  const w = Math.max(1, Math.min(GRID_COLS, size[0]));
  const h = Math.max(1, Math.min(PAGE_ROWS, size[1]));
  const place = (items: GridItem[]): GridItem[] | null => {
    for (let hh = h; hh >= 1; hh--) {
      const f = firstFree(items, w, hh, PAGE_GRID);
      if (f) return [...items, { p: newId, x: f.x, y: f.y, w, h: hh }];
    }
    return null;
  };
  const mine = place(p.forms[shape] ?? []);
  if (!mine) return null;
  const forms: DesignPage['forms'] = { ...p.forms, [shape]: mine };
  for (const s of SHAPES) {
    if (s === shape || !p.forms[s]) continue;
    const other = place(p.forms[s]!);
    if (other) forms[s] = other;
  }
  return withPage(d1, pi, (x) => ({ ...x, panels: [...x.panels, { id: newId, panel: ref }], forms }));
}

/** A panel taken off the page (every arrangement). */
export function removePanel(d: Design, pi: number, id: string): Design {
  return withPage(d, pi, (p) => {
    const forms: DesignPage['forms'] = {};
    for (const s of SHAPES) if (p.forms[s]) forms[s] = p.forms[s]!.filter((it) => it.p !== id);
    return { ...p, panels: p.panels.filter((x) => x.id !== id), forms };
  });
}

/** A panel left out of one shape's arrangement only (a phone need not carry everything). */
export function leaveOut(d: Design, pi: number, shape: Shape, id: string, ranges: Record<string, SizeRange> = {}): Design {
  const d1 = customiseShape(d, pi, shape, ranges);
  return withPage(d1, pi, (p) => ({ ...p, forms: { ...p.forms, [shape]: (p.forms[shape] ?? []).filter((it) => it.p !== id) } }));
}

/** A panel left out of `shape` put back at the first free place. */
export function putBack(d: Design, pi: number, shape: Shape, id: string, size: [number, number], ranges: Record<string, SizeRange> = {}): Design | null {
  const d1 = customiseShape(d, pi, shape, ranges);
  const p = d1.pages[pi];
  if (!p || (p.forms[shape] ?? []).some((it) => it.p === id)) return d1;
  const items = p.forms[shape] ?? [];
  for (let h = Math.min(PAGE_ROWS, size[1]); h >= 1; h--) {
    const f = firstFree(items, Math.min(GRID_COLS, size[0]), h, PAGE_GRID);
    if (f) return withPage(d1, pi, (x) => ({ ...x, forms: { ...x.forms, [shape]: [...items, { p: id, x: f.x, y: f.y, w: Math.min(GRID_COLS, size[0]), h }] } }));
  }
  return null;
}

/** A panel moved in one shape's arrangement (made its own first); null when the drop does not fit. */
export function movePanel(d: Design, pi: number, shape: Shape, id: string, x: number, y: number, ranges: Record<string, SizeRange> = {}): Design | null {
  const d1 = customiseShape(d, pi, shape, ranges);
  const r = move(d1.pages[pi]?.forms[shape] ?? [], id, x, y, { ...PAGE_GRID, ranges });
  if (!r.ok) return null;
  return withPage(d1, pi, (p) => ({ ...p, forms: { ...p.forms, [shape]: r.items } }));
}

/** A panel resized in one shape's arrangement (its range kept); null when it does not fit. */
export function resizePanel(d: Design, pi: number, shape: Shape, id: string, w: number, h: number, ranges: Record<string, SizeRange> = {}): Design | null {
  const d1 = customiseShape(d, pi, shape, ranges);
  const r = resize(d1.pages[pi]?.forms[shape] ?? [], id, w, h, { ...PAGE_GRID, ranges });
  if (!r.ok) return null;
  return withPage(d1, pi, (p) => ({ ...p, forms: { ...p.forms, [shape]: r.items } }));
}

/** A panel sized by its sides in one shape's arrangement, its neighbours making room (cockpit/grid.ts `stretch`); null when nothing changes. */
export function stretchPanel(d: Design, pi: number, shape: Shape, id: string, sides: Sides, dx: number, dy: number, ranges: Record<string, SizeRange> = {}): Design | null {
  const d1 = customiseShape(d, pi, shape, ranges);
  const before = d1.pages[pi]?.forms[shape] ?? [];
  const { items } = stretch(before, id, sides, dx, dy, { ...PAGE_GRID, ranges });
  if (items.every((it, i) => it.x === before[i]!.x && it.y === before[i]!.y && it.w === before[i]!.w && it.h === before[i]!.h)) return null;
  return withPage(d1, pi, (p) => ({ ...p, forms: { ...p.forms, [shape]: items } }));
}

export function addPage(d: Design, name: string): Design | null {
  if (d.pages.length >= MAX_PAGES) return null;
  const ids = new Set(d.pages.map((p) => p.id));
  let n = d.pages.length + 1;
  while (ids.has(`page-${n}`)) n++;
  return { ...d, pages: [...d.pages, { id: `page-${n}`, name, panels: [], forms: { [d.hints.shape]: [] } }] };
}

export function removePage(d: Design, pi: number): Design {
  if (d.pages.length <= 1) return d;
  // The pages under it go to the top level.
  const gone = d.pages[pi]?.id;
  const pages = d.pages.filter((_, k) => k !== pi).map((p) => (p.parent !== undefined && p.parent === gone ? (({ parent: _p, ...rest }) => rest)(p) : p));
  return { ...d, pages, ...(d.logic ? { logic: dropPageRefs(d.logic, pages.map((p) => p.id)) } : {}) };
}

export function renamePage(d: Design, pi: number, name: string): Design {
  return withPage(d, pi, (p) => ({ ...p, name }));
}

/** A copy for another screen: new id and name, same pages (a variant: "Flight deck, phone"). */
export function duplicateDesign(d: Design, id: string, name: string, shape?: Shape): Design {
  const c = structuredClone(d) as Design;
  c.id = id;
  c.name = name;
  if (shape) c.hints = { ...c.hints, shape };
  return c;
}

/** Panel refs a design uses, those behind tabs too, once each. */
export function designPanelRefs(d: Pick<Design, 'pages'>): string[] {
  return [...new Set(d.pages.flatMap((p) => p.panels.flatMap(panelsIn)))];
}

/** Look ids a design uses (its own and its pages'), once each. */
export function designLookRefs(d: Design): string[] {
  return [...new Set([d.hints.look, ...d.pages.flatMap((p) => (p.look ? [p.look] : []))])];
}

/** The next page id on the page for a new panel (`p1`, `p2`...). */
export function nextPanelId(p: DesignPage): string {
  const ids = new Set(p.panels.map((x) => x.id));
  let n = p.panels.length + 1;
  while (ids.has(`p${n}`)) n++;
  return `p${n}`;
}
