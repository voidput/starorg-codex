/**
 * The cockpit page grid's pure engine (docs/plans/specs/telemetry-interactive-cockpit.md 4.2):
 * 24 columns; a page is `fit: 'height'` (12 rows that fill the window: display pages, pop-outs)
 * or `fit: 'scroll'` (40 px rows that grow down: main window, phone).
 *
 * - `collides`: two rectangles share a cell.
 * - `clampToRange`: whole numbers, the panel's size range, inside the grid.
 * - `firstFree`: the first free place of a size, reading order (top row first, then left).
 * - `compact`: resolve overlaps. Scroll pages push the later panel down; fit pages move it to
 *   the first free place, or leave it out (`dropped`) when the page is full. Nothing floats up.
 * - `move`, `resize`: one panel. A scroll page pushes the others down; on a fit page a drop
 *   that does not fit snaps back (`ok: false`, the items unchanged).
 * - `reflow`: a missing arrangement, derived in reading order, widths scaled and clamped to
 *   each panel's range; on a fit page what does not fit is left out.
 *
 * Positions are `{ p, x, y, w, h }` as in the cockpit document's `forms`. Inputs are never
 * changed; every function returns new objects. Node tests only (tests/cockpitgrid.test.ts).
 */

export const GRID_COLS = 24;
/** Rows of a `fit: 'height'` page. */
export const FIT_ROWS = 12;
/** Row height of a `fit: 'scroll'` page, CSS px. */
export const SCROLL_ROW_PX = 40;
/** Rows a scroll page may grow to; keeps hostile input from making work without end. */
export const SCROLL_MAX_ROWS = 400;
/** Panels `compact` and `reflow` place at most; the rest are left out (a page holds 24). */
export const GRID_MAX_ITEMS = 64;

export type Fit = 'height' | 'scroll';

export interface GridItem {
  /** The panel's id on the page. */
  p: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A panel type's size range in grid cells, `[w, h]`. */
export interface SizeRange {
  min: readonly [number, number];
  max: readonly [number, number];
}

export interface GridOpts {
  fit: Fit;
  /** Default 24. */
  cols?: number;
  /** Rows of a height page; default 12. Ignored on scroll pages. */
  rows?: number;
  /** Size range per panel id; a panel without one may take 1 to the whole grid. */
  ranges?: Readonly<Record<string, SizeRange>>;
}

export interface GridResult {
  items: GridItem[];
  /** False when a drop on a fit page did not fit (the items are the ones given). */
  ok: boolean;
}

export interface PackResult {
  items: GridItem[];
  /** Panels left out: a fit page had no room for them. */
  dropped: string[];
}

function colsOf(o: GridOpts): number {
  return o.cols && Number.isInteger(o.cols) && o.cols > 0 ? o.cols : GRID_COLS;
}

function rowsOf(o: GridOpts): number {
  if (o.fit === 'scroll') return SCROLL_MAX_ROWS;
  return o.rows && Number.isInteger(o.rows) && o.rows > 0 ? o.rows : FIT_ROWS;
}

function whole(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? Math.round(v) : fallback;
}

function clampN(v: number, lo: number, hi: number): number {
  return Math.min(Math.max(v, lo), hi);
}

/** Whether two rectangles share at least one cell (touching edges do not). */
export function collides(a: Pick<GridItem, 'x' | 'y' | 'w' | 'h'>, b: Pick<GridItem, 'x' | 'y' | 'w' | 'h'>): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

const pairOk = (v: unknown): v is readonly [number, number] => Array.isArray(v) && v.length === 2;

/** The panel's own size range, if the options hold one of the right shape (never an inherited member). */
function rangeOf(opts: GridOpts, p: string): SizeRange | undefined {
  const rs = opts.ranges;
  if (!rs || typeof rs !== 'object' || !Object.hasOwn(rs, p)) return undefined;
  const r = (rs as Record<string, unknown>)[p];
  if (!r || typeof r !== 'object') return undefined;
  const o = r as { min?: unknown; max?: unknown };
  return pairOk(o.min) && pairOk(o.max) ? (r as SizeRange) : undefined;
}

/** The item as whole numbers, its size inside its range and the grid, its place inside the grid. */
export function clampToRange(item: GridItem, opts: GridOpts): GridItem {
  const cols = colsOf(opts);
  const rows = rowsOf(opts);
  const r = rangeOf(opts, item.p);
  const minW = clampN(whole(r?.min[0], 1), 1, cols);
  const minH = clampN(whole(r?.min[1], 1), 1, rows);
  const maxW = clampN(whole(r?.max[0], cols), minW, cols);
  const maxH = clampN(whole(r?.max[1], rows), minH, rows);
  const w = clampN(whole(item.w, minW), minW, maxW);
  const h = clampN(whole(item.h, minH), minH, maxH);
  const x = clampN(whole(item.x, 0), 0, cols - w);
  const y = clampN(whole(item.y, 0), 0, rows - h);
  return { p: item.p, x, y, w, h };
}

function freeAt(placed: readonly GridItem[], r: Pick<GridItem, 'x' | 'y' | 'w' | 'h'>): boolean {
  for (const o of placed) if (collides(o, r)) return false;
  return true;
}

/** The first free place for a `w` by `h` panel, top row first then left; null when none. */
export function firstFree(items: readonly GridItem[], w: number, h: number, opts: GridOpts): { x: number; y: number } | null {
  const cols = colsOf(opts);
  const rows = rowsOf(opts);
  if (!Number.isInteger(w) || !Number.isInteger(h) || w < 1 || h < 1 || w > cols || h > rows) return null;
  for (let y = 0; y + h <= rows; y++) {
    for (let x = 0; x + w <= cols; x++) if (freeAt(items, { x, y, w, h })) return { x, y };
  }
  return null;
}

/** The lowest free place at or below the item's own row, same column; null past the grid. */
function pushDown(placed: readonly GridItem[], it: GridItem, rows: number): GridItem | null {
  for (let y = it.y; y + it.h <= rows; y++) {
    const r = { ...it, y };
    if (freeAt(placed, r)) return r;
  }
  return null;
}

/**
 * Overlaps resolved; `pinned` (a panel just moved or resized) keeps its place and the others
 * make room. Order of the result: the order given; ids seen twice keep the first.
 */
export function compact(items: readonly GridItem[], opts: GridOpts, pinned?: string): PackResult {
  const rows = rowsOf(opts);
  const seen = new Set<string>();
  const uniq: { it: GridItem; i: number }[] = [];
  items.forEach((it, i) => {
    if (seen.has(it.p)) return;
    seen.add(it.p);
    uniq.push({ it, i });
  });
  // The cap keeps the first items, and always the pinned one (the panel the user is moving).
  const pin = pinned === undefined ? -1 : uniq.findIndex((u) => u.it.p === pinned);
  const keep = new Set<number>();
  if (pin >= GRID_MAX_ITEMS) keep.add(pin);
  for (let k = 0; k < uniq.length && keep.size < GRID_MAX_ITEMS; k++) keep.add(k);
  const list: { it: GridItem; i: number }[] = [];
  const over: string[] = [];
  uniq.forEach((u, k) => {
    if (keep.has(k)) list.push({ it: clampToRange(u.it, opts), i: u.i });
    else over.push(u.it.p);
  });
  const order = [...list].sort((a, b) => {
    if (a.it.p === pinned) return -1;
    if (b.it.p === pinned) return 1;
    return a.it.y - b.it.y || a.it.x - b.it.x || a.i - b.i;
  });
  const placed: GridItem[] = [];
  const at = new Map<string, GridItem>();
  const dropped: string[] = [];
  for (const { it } of order) {
    let r: GridItem | null = freeAt(placed, it) ? it : null;
    if (!r && opts.fit === 'scroll') r = pushDown(placed, it, rows);
    if (!r) {
      const f = firstFree(placed, it.w, it.h, opts);
      r = f ? { ...it, ...f } : null;
    }
    if (r) {
      placed.push(r);
      at.set(r.p, r);
    } else dropped.push(it.p);
  }
  return { items: list.map(({ it }) => at.get(it.p)).filter((v): v is GridItem => !!v), dropped: [...dropped, ...over] };
}

function place(items: readonly GridItem[], p: string, change: (it: GridItem) => GridItem, opts: GridOpts): GridResult {
  const idx = items.findIndex((it) => it.p === p);
  if (idx < 0) return { items: [...items], ok: false };
  const next = clampToRange(change(items[idx]!), opts);
  const others = items.filter((_, i) => i !== idx);
  if (opts.fit === 'height') {
    if (others.some((o) => collides(o, next))) return { items: [...items], ok: false };
    return { items: items.map((it, i) => (i === idx ? next : it)), ok: true };
  }
  const out = compact(
    items.map((it, i) => (i === idx ? next : it)),
    opts,
    p,
  );
  // A move that would leave any panel out changes nothing.
  return out.dropped.length === 0 ? { items: out.items, ok: true } : { items: [...items], ok: false };
}

/** One panel to `x`, `y` (clamped into the grid). */
export function move(items: readonly GridItem[], p: string, x: number, y: number, opts: GridOpts): GridResult {
  return place(items, p, (it) => ({ ...it, x, y }), opts);
}

/** One panel to `w` by `h` (clamped to its range and the grid), its corner kept. */
export function resize(items: readonly GridItem[], p: string, w: number, h: number, opts: GridOpts): GridResult {
  return place(items, p, (it) => ({ ...it, w, h }), opts);
}

/** Which sides of a rectangle a drag moves: -1 left or top, 1 right or bottom, 0 neither. */
export interface Sides {
  x: -1 | 0 | 1;
  y: -1 | 0 | 1;
}
export interface StretchResult {
  items: GridItem[];
  /** It stopped short of the wish: its own size range, the grid's edge, or neighbours with no more to give. */
  limited: boolean;
}

/**
 * One panel sized by its sides, `dx` and `dy` cells, the opposite sides kept. The panels in its way
 * make room: each gives up size first, down to its least, then moves on, pushing the next one. Where
 * the wish does not fit, the nearest size that does. Panels that overlapped it before are left alone.
 */
export function stretch(items: readonly GridItem[], p: string, sides: Sides, dx: number, dy: number, opts: GridOpts): StretchResult {
  const from = items.find((it) => it.p === p);
  if (!from) return { items: [...items], limited: true };
  const wx = sides.x ? whole(dx, 0) : 0;
  const wy = sides.y ? whole(dy, 0) : 0;
  const most = Math.abs(wx) + Math.abs(wy);
  // Nearest first: one cell less in all, shared between the two ways, until it fits.
  for (let less = 0; less <= most; less++) {
    for (let lx = Math.max(0, less - Math.abs(wy)); lx <= Math.min(less, Math.abs(wx)); lx++) {
      const tx = Math.sign(wx) * (Math.abs(wx) - lx);
      const ty = Math.sign(wy) * (Math.abs(wy) - (less - lx));
      const out = tryStretch(items, from, sides, tx, ty, opts);
      if (out) return { items: out, limited: less > 0 };
    }
  }
  return { items: [...items], limited: most > 0 };
}

function tryStretch(items: readonly GridItem[], from: GridItem, sides: Sides, dx: number, dy: number, opts: GridOpts): GridItem[] | null {
  const cols = colsOf(opts);
  const rows = rowsOf(opts);
  const to = { ...from, x: sides.x < 0 ? from.x + dx : from.x, y: sides.y < 0 ? from.y + dy : from.y, w: from.w + sides.x * dx, h: from.h + sides.y * dy };
  const r = rangeOf(opts, from.p);
  // Only the ways it is dragged are held to its range: a panel saved outside it can still be sized the other way.
  if (to.x < 0 || to.y < 0 || to.x + to.w > cols || to.y + to.h > rows || to.w < 1 || to.h < 1) return null;
  if (dx && (to.w < whole(r?.min[0], 1) || to.w > whole(r?.max[0], cols)) && Math.abs(to.w - from.w) > 0) return null;
  if (dy && (to.h < whole(r?.min[1], 1) || to.h > whole(r?.max[1], rows)) && Math.abs(to.h - from.h) > 0) return null;
  const at = new Map(items.map((it) => [it.p, { ...it }]));
  at.set(from.p, to);
  const settled = new Set(items.filter((it) => it.p === from.p || collides(it, from)).map((it) => it.p));
  /** `it` out of the way of `edge`, along one axis; false when there is no room. */
  const yieldTo = (it: GridItem, axis: 'x' | 'y', dir: 1 | -1, edge: number): boolean => {
    const size = axis === 'x' ? 'w' : 'h';
    const least = clampN(whole(rangeOf(opts, it.p)?.min[axis === 'x' ? 0 : 1], 1), 1, it[size]);
    const far = dir > 0 ? it[axis] + it[size] : it[axis];
    const len = Math.max(least, dir > 0 ? far - edge : edge - far);
    const start = dir > 0 ? edge : edge - len;
    if (start < 0 || start + len > (axis === 'x' ? cols : rows)) return false;
    it[axis] = start;
    it[size] = len;
    return clear(it, axis, dir);
  };
  const clear = (mover: GridItem, axis: 'x' | 'y', dir: 1 | -1): boolean => {
    for (const o of at.values()) {
      if (o.p === mover.p || !collides(o, mover)) continue;
      if (settled.has(o.p)) {
        if (mover.p === from.p) continue;
        return false;
      }
      if (!yieldTo(o, axis, dir, dir > 0 ? mover[axis] + (axis === 'x' ? mover.w : mover.h) : mover[axis])) return false;
    }
    return true;
  };
  for (const it of items) {
    const o = at.get(it.p)!;
    if (settled.has(o.p) || !collides(o, to)) continue;
    const beside = it.x >= from.x + from.w ? 1 : it.x + it.w <= from.x ? -1 : 0;
    const above = it.y >= from.y + from.h ? 1 : it.y + it.h <= from.y ? -1 : 0;
    const ok = beside && beside === sides.x ? yieldTo(o, 'x', beside, beside > 0 ? to.x + to.w : to.x) : above ? yieldTo(o, 'y', above as 1 | -1, above > 0 ? to.y + to.h : to.y) : false;
    if (!ok) return null;
  }
  return items.map((it) => at.get(it.p)!);
}

/**
 * An arrangement derived from another: reading order (top row first, then left), each width
 * times `scale` (a narrower screen gives a panel more of its columns), then clamped to the
 * panel's range; placed left to right in rows. On a fit page what does not fit is left out.
 */
export function reflow(items: readonly GridItem[], opts: GridOpts & { scale?: number }): PackResult {
  const cols = colsOf(opts);
  const rows = rowsOf(opts);
  const scale = typeof opts.scale === 'number' && Number.isFinite(opts.scale) && opts.scale > 0 ? opts.scale : 1;
  const seen = new Set<string>();
  const order = items
    .map((it, i) => ({ it, i }))
    .filter(({ it }) => (seen.has(it.p) ? false : (seen.add(it.p), true)))
    .sort((a, b) => whole(a.it.y, 0) - whole(b.it.y, 0) || whole(a.it.x, 0) - whole(b.it.x, 0) || a.i - b.i);
  const out: GridItem[] = [];
  const dropped: string[] = [];
  let x = 0;
  let y = 0;
  let rowH = 0;
  for (const { it } of order) {
    if (out.length >= GRID_MAX_ITEMS) {
      dropped.push(it.p);
      continue;
    }
    const sized = clampToRange({ ...it, x: 0, y: 0, w: whole(it.w, 1) * scale, h: it.h }, opts);
    if (x + sized.w > cols) {
      y += rowH;
      x = 0;
      rowH = 0;
    }
    if (y + sized.h > rows) {
      dropped.push(it.p);
      continue;
    }
    out.push({ ...sized, x, y });
    x += sized.w;
    rowH = Math.max(rowH, sized.h);
  }
  return { items: out, dropped };
}
