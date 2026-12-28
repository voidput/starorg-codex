/**
 * Whether a panel placed on a page reads at the size a screen gives it, and what to widen it to
 * where it does not: the editor's "too narrow for an upright phone" warning
 * (docs/plans/specs/v2-panel-designer.md, "An upright phone").
 *
 * A rule from the panel's own data, not a measure of its parts. A panel is known to read in two
 * boxes, the ones the render check keeps clean on a phone: its smallest size on a phone lying on
 * its side (844 by 390, touch; every built-in panel was made to read there at its smallest) and
 * the whole width of an upright phone at half its usual height. A box at least as wide and as high
 * as one of them reads, where it draws the same arrangement of the panel (its `shapes`); where it
 * draws another, its keys must keep 44 px (`keysHold`). Anything smaller is not known to read and
 * is flagged, with the least size that is (`widen`). A look with more type than the ones it was
 * checked in (`typeFactor`) needs that much more.
 *
 * Checked against the browser (scripts/render-builtins.cjs `--cells every`, and `--at` for the
 * sizes it suggests): never "reads" where the browser finds a cut name, type under the phone's
 * floor or a key under 44 px. It flags many a panel that would read (one whose parts stay clear far
 * under its smallest size): a warning, not a fault. Pure: no DOM, no Svelte; node tests
 * (tests/designerphonefit.test.ts).
 */
import { compact, type GridItem } from '../cockpit/grid.ts';
import { FACE_WIDTH, pageHeight, surfaceScale } from './fit.ts';
import { PAGE_GRID } from './designs.ts';
import type { PanelSize } from './panel.ts';
import { TOUCH_MIN_PX, keyCells, shapeOf, type InputKind, type Shape, type TouchElement } from './shapes.ts';

/** A screen a page is drawn on: its size in CSS px and how it is used (touch: 8 px between cells). */
export interface FitScreen {
  w: number;
  h: number;
  input: InputKind;
}

/** A phone held upright: a design's tall arrangement in 390 px, a column about 8 px. */
export const UPRIGHT_PHONE: FitScreen = { w: 390, h: 844, input: 'touch' };
/** The screen a panel's smallest size is measured on: a phone lying on its side (its page 640 px high). */
export const REFERENCE_SCREEN: FitScreen = { w: 844, h: 390, input: 'touch' };

const COLS = 24;
const ROWS = 12;
/** Around the page (DesignViewer, DesignPage's frame). */
const EDGE = 6;

/**
 * The box `cols` by `rows` page cells take on `screen`, as DesignPage draws them: 6 px around the
 * page, 24 columns and 12 rows of the page's height (a phone lying down keeps 640 px and scrolls),
 * 8 px between cells on a touch screen, 6 with a pointer; `scale`, how much larger the look's type
 * is drawn there. One page, so no tabs above it.
 */
export function cellBox(screen: FitScreen, cols: number, rows: number): { w: number; h: number; scale: number } {
  const gap = screen.input === 'touch' ? 8 : 6;
  const tall = pageHeight(screen.w, screen.h);
  const span = (room: number, n: number, k: number) => Math.round(((room - (n - 1) * gap) / n) * k + (k - 1) * gap);
  return { w: span(screen.w - 2 * EDGE, COLS, cols), h: span(tall - 2 * EDGE, ROWS, rows), scale: surfaceScale(screen.w - 2 * EDGE, tall - 2 * EDGE) };
}

/** What of a look's type the rule reads (Look['type']). */
export interface FitType {
  face: string;
  value_face?: string;
  label_size: number;
  value_size: number;
}

/**
 * The largest type the rule was checked with, in the looks that reach it: names 14 px wide (Hud's
 * 14 px Inter; StarOrg's 11 px Orbitron is 13.4), figures 24 px wide and high (Clean, StarOrg).
 */
const CHECKED = { nameW: 14, valueW: 24, nameH: 14, valueH: 24 };

/**
 * How much more room than the checked looks a look's type takes, `[across, up]`: 1 for those and
 * any with smaller or narrower type. A face's width (`FACE_WIDTH`) counts across only.
 */
export function typeFactor(type?: FitType): [number, number] {
  if (!type) return [1, 1];
  const w = (f: string | undefined) => FACE_WIDTH[f ?? ''] ?? 1;
  const across = Math.max(1, (type.label_size * w(type.face)) / CHECKED.nameW, (type.value_size * w(type.value_face ?? type.face)) / CHECKED.valueW);
  return [across, Math.max(1, type.label_size / CHECKED.nameH, type.value_size / CHECKED.valueH)];
}

/**
 * Around a panel's body, CSS px, across and up: from the least to the most over the looks (its
 * padding and edge, and the title above it, none on a bare panel), every 4 px. The body's shape
 * picks the panel's own arrangement for it (PanelBody: `shapeOf` of the body).
 */
const INSETS: readonly (readonly [number, number])[] = Array.from({ length: 7 }, (_, i) => 4 + 4 * i).flatMap((x) => Array.from({ length: 12 }, (_, j) => [x, 4 + 4 * j] as const));

/**
 * The panel's own arrangement a box draws, for each inset a look may have (`INSETS`): a shape it
 * has one for (`shapes`), else `default`. Two boxes draw the same where these are equal.
 */
export function formsIn(panel: FitPanel, box: { w: number; h: number }): string {
  if (!panel.shapes) return 'default';
  return INSETS.map(([x, y]) => {
    const s = shapeOf(box.w - x, box.h - y);
    return s && panel.shapes?.[s] ? s : 'default';
  }).join(' ');
}

/** The most a look takes around a panel's body (its padding and edge, and a title), CSS px. */
const MOST_INSET = { w: 24, h: 44 };
/** What comes off a key for the gap between a panel's elements (the look's, 8 px at most). */
const KEY_GAP = 8;

/**
 * Whether every key the panel draws in `box` (`keyCells`, in the arrangement the box picks) keeps
 * 44 px each way after the gap around it, with the most any look takes around the body. Always
 * on a screen that is not touched.
 */
export function keysHold(panel: FitPanel, box: { w: number; h: number }, input: InputKind): boolean {
  if (input !== 'touch') return true;
  return keyCells(panel, { w: box.w - MOST_INSET.w, h: box.h - MOST_INSET.h }).every((k) => k.w - KEY_GAP >= TOUCH_MIN_PX && k.h - KEY_GAP >= TOUCH_MIN_PX);
}

/** A box a panel is known to read in: CSS px at the look's own size, and the arrangements it was drawn in (`formsIn`). */
export interface Known {
  w: number;
  h: number;
  forms: string;
}

/**
 * The boxes a panel is known to read in: its smallest size on the reference screen, and the whole
 * width of an upright phone at half its usual height (never under its smallest), the two the render
 * check keeps clean on a phone (render/plan.ts `panelCells`), each in the arrangement it was drawn
 * in. A look with more type (`typeFactor`) needs them that much larger.
 */
export function readsIn(panel: FitPanel, type?: FitType): Known[] {
  const size = panel.size;
  const [minC, minR] = [clamp(size.min[0], COLS), clamp(size.min[1], ROWS)];
  const [maxC, maxR] = [Math.max(minC, clamp(size.max[0], COLS)), Math.max(minR, clamp(size.max[1], ROWS))];
  const [kw, kh] = typeFactor(type);
  const lying = cellBox(REFERENCE_SCREEN, minC, minR);
  const upright = cellBox(UPRIGHT_PHONE, maxC, Math.min(maxR, Math.max(2, minR, Math.ceil(clamp(size.default[1], ROWS) / 2))));
  return [lying, upright].map((r) => ({ w: Math.ceil(r.w * kw), h: Math.ceil(r.h * kh), forms: formsIn(panel, r) }));
}

/** Why a panel does not read: `too-narrow`, `too-low`, `both`, or `none-fits` (no size it may have is known to read on this screen). */
export type FitReason = 'too-narrow' | 'too-low' | 'both' | 'none-fits';

export interface PanelFit {
  fits: boolean;
  /** Its box on this screen, CSS px. */
  box: { w: number; h: number };
  /**
   * The least box it is known to read in on this screen, CSS px (more where the screen draws type
   * larger): the one it fills, or else the one `widen` reaches, or else the smaller.
   */
  need: { w: number; h: number };
  reason: FitReason | null;
  /**
   * The size to widen it to, `[cols, rows]`: the narrowest that reads, at the least height that
   * does, never narrower than it is and no lower where a box that high reads; inside its own size
   * range and the 24 by 12 page. Null when it reads, or none does.
   */
  widen: [number, number] | null;
}

/** The parts of a panel the rule reads (a built-in's or a player's own `Panel` fits): its size range, its elements and its arrangements by shape. */
export interface FitPanel {
  size: PanelSize;
  elements: readonly TouchElement[];
  shapes?: Readonly<Partial<Record<Shape, { elements: readonly TouchElement[] }>>>;
}

/**
 * Whether `panel`, `cells` = [cols, rows] page cells on `screen`, reads there in a look with
 * `type` (omit: any look it was checked in), and if not what to widen it to.
 */
export function panelFit(panel: FitPanel, cells: readonly [number, number], screen: FitScreen = UPRIGHT_PHONE, type?: FitType): PanelFit {
  const s = panel.size;
  const [minC, minR] = [clamp(s.min[0], COLS), clamp(s.min[1], ROWS)];
  const [maxC, maxR] = [Math.max(minC, clamp(s.max[0], COLS)), Math.max(minR, clamp(s.max[1], ROWS))];
  const [cols, rows] = [clamp(cells[0], COLS), clamp(cells[1], ROWS)];
  const at = cellBox(screen, cols, rows);
  const box = { w: at.w, h: at.h };
  // A screen that draws type larger (over 1: a monitor, a strip) needs the box that much larger.
  const known = readsIn(panel, type).map((r) => ({ ...r, w: Math.ceil(r.w * at.scale), h: Math.ceil(r.h * at.scale) }));
  // In a box as large either way: in the same arrangement it reads. Another arrangement may put
  // more in a row or a column, so on a touch screen its keys must still have 44 px each way.
  const holds = (b: { w: number; h: number }) => known.find((n) => b.w >= n.w && b.h >= n.h && (formsIn(panel, b) === n.forms || keysHold(panel, b, screen.input)));
  const need = (n: Known) => ({ w: n.w, h: n.h });
  const held = holds(box);
  if (held) return { fits: true, box, need: need(held), reason: null, widen: null };
  // The least box that reads, no narrower and no lower than it is; else no narrower, at any height
  // its range allows (a known box may be lower: the whole width at half its usual height).
  let best: { need: Known; widen: [number, number] } | null = null;
  for (const lowest of [Math.max(rows, minR), minR]) {
    for (let c = Math.max(cols, minC); c <= maxC && !best; c++) {
      for (let r = lowest; r <= maxR; r++) {
        const n = holds(cellBox(screen, c, r));
        if (n && (!best || c * r < best.widen[0] * best.widen[1])) best = { need: n, widen: [c, r] };
      }
    }
    if (best) break;
  }
  if (!best) {
    const least = known.reduce((a, b) => (b.w * b.h < a.w * a.h ? b : a));
    return { fits: false, box, need: need(least), reason: 'none-fits', widen: null };
  }
  const [wider, higher] = [best.widen[0] > cols, best.widen[1] > rows];
  return { fits: false, box, need: need(best.need), reason: wider && higher ? 'both' : wider ? 'too-narrow' : 'too-low', widen: best.widen };
}

/** A panel's place on a page: column, row, columns, rows (a design's arrangement for a shape). */
export type Place = readonly [col: number, row: number, cols: number, rows: number];

export interface PageFit {
  /** The panels that do not read where they are, in reading order, with what to widen each to. */
  misfits: { id: string; at: Place; fit: PanelFit }[];
  /**
   * The page with every widening done and the panels in their way pushed down, each in its own
   * column, in reading order (top row first, then left; cockpit/grid.ts `compact`): no two overlap,
   * none changes size but the widened ones. Null with `why`: `nothing` to widen, or `no-room`
   * (it would run past the page's 12 rows; the editor can say which to move to another page).
   */
  reflow: Record<string, Place> | null;
  why?: 'nothing' | 'no-room';
}

/**
 * Every panel of an arrangement on `screen`: those that do not read, and the page with them widened.
 * `panelOf` gives the panel a place's id stands for (null: not known here, left as it is).
 */
export function pageFit(items: Readonly<Record<string, Place>>, panelOf: (id: string) => FitPanel | null, screen: FitScreen = UPRIGHT_PHONE, type?: FitType): PageFit {
  const ids = Object.keys(items);
  const grid: GridItem[] = ids.map((p) => ({ p, x: items[p]![0], y: items[p]![1], w: items[p]![2], h: items[p]![3] }));
  const order = [...grid].sort((a, b) => a.y - b.y || a.x - b.x);
  const misfits: PageFit['misfits'] = [];
  for (const it of order) {
    const panel = panelOf(it.p);
    if (!panel) continue;
    const fit = panelFit(panel, [it.w, it.h], screen, type);
    if (!fit.fits) misfits.push({ id: it.p, at: items[it.p]!, fit });
  }
  const grow = new Map(misfits.filter((m) => m.fit.widen).map((m) => [m.id, m.fit.widen!]));
  if (!grow.size) return { misfits, reflow: null, why: 'nothing' };
  // Pushed down, never across: `compact` on a page that scrolls keeps each panel's column and
  // takes the first free row at or below its own. Ranges are not given: every size here is one
  // the page already had or a widening inside the panel's range.
  const widened = grid.map((it) => (grow.has(it.p) ? { ...it, w: grow.get(it.p)![0], h: grow.get(it.p)![1], x: Math.min(it.x, COLS - grow.get(it.p)![0]) } : it));
  const out = compact(widened, { ...PAGE_GRID, fit: 'scroll' });
  if (out.dropped.length || out.items.some((it) => it.y + it.h > ROWS)) return { misfits, reflow: null, why: 'no-room' };
  return { misfits, reflow: Object.fromEntries(out.items.map((it) => [it.p, [it.x, it.y, it.w, it.h] as const])) };
}

function clamp(v: number, hi: number): number {
  return Math.max(1, Math.min(hi, Math.round(v)));
}
