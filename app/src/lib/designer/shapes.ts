/**
 * Screen shapes and input kinds of the panel designer (docs/plans/specs/v2-panel-designer.md
 * 5.4). Pure; node tests only (tests/designershapes.test.ts).
 *
 * A screen's shape comes from its size as it is now, never from what kind of device it is:
 *
 * | Shape    | Roughly            | Ratio used here |
 * |----------|--------------------|-----------------|
 * | `strip`  | 32:9 and wider     | 32:9            |
 * | `wide`   | 16:9, 16:10        | between the two |
 * | `desk`   | 4:3, 3:2           | between the two |
 * | `tall`   | 9:16, 10:16        | between the two |
 * | `column` | 9:32 and narrower  | 9:32            |
 *
 * `shapeOf` picks the shape whose ratio is nearest on a log scale, so the borders sit halfway
 * between neighbours (21:9 is `wide`, 1:1 is `desk`, 3:4 is `tall`). `nearestShape` picks, of the
 * arrangements a design has, the one nearest to the screen's; `arrangementFor` does both and
 * reflows when the shape has none of its own ("automatic"), saving nothing.
 *
 * Input kind: `touch`, `pointer` or `view`, found by itself (a coarse pointer means touch; an
 * overlay is always view) or set by hand per screen. Stored with the screen, never in a design.
 */
import { aboutAction, gridFor, sliceName } from './keys.ts';
import { humanName } from '../telemetry.ts';
import type { WheelMenuEl } from './panel.ts';
import { wheelHook } from './wheelHook.ts';
import { wheelForm, wheelTouch, type WheelName } from './wheel.ts';
import { reflow, type GridItem, type GridOpts } from '../cockpit/grid.ts';

export const SHAPES = ['strip', 'wide', 'desk', 'tall', 'column'] as const;
export type Shape = (typeof SHAPES)[number];

/** Width over height that stands for each shape. */
export const SHAPE_RATIO: Readonly<Record<Shape, number>> = {
  strip: 32 / 9,
  wide: Math.sqrt((16 / 9) * (16 / 10)),
  desk: Math.sqrt((4 / 3) * (3 / 2)),
  tall: Math.sqrt((9 / 16) * (10 / 16)),
  column: 9 / 32,
};

export function isShape(v: unknown): v is Shape {
  return typeof v === 'string' && (SHAPES as readonly string[]).includes(v);
}

function distance(ratio: number, s: Shape): number {
  return Math.abs(Math.log(ratio) - Math.log(SHAPE_RATIO[s]));
}

/** The shape of a screen `width` by `height` (any unit); null for a size that is not one. */
export function shapeOf(width: number, height: number): Shape | null {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return null;
  const r = width / height;
  let best: Shape = SHAPES[0];
  for (const s of SHAPES) if (distance(r, s) < distance(r, best)) best = s;
  return best;
}

/** Of the shapes a design has, the one nearest to `want` (itself when there); null when none. Ties go to the wider. */
export function nearestShape(have: readonly Shape[], want: Shape): Shape | null {
  let best: Shape | null = null;
  for (const s of SHAPES) {
    if (!have.includes(s)) continue;
    if (best === null || distance(SHAPE_RATIO[want], s) < distance(SHAPE_RATIO[want], best)) best = s;
  }
  return best;
}

/** Width factor for reflowing an arrangement made for `from` onto a `to` screen (narrower: more columns each). */
export function reflowScale(from: Shape, to: Shape): number {
  return SHAPE_RATIO[from] / SHAPE_RATIO[to];
}

export interface Arrangement {
  shape: Shape;
  items: GridItem[];
  /** No arrangement of its own: derived from `from` by `reflow`. */
  automatic: boolean;
  from: Shape | null;
  /** Panels the reflow had no room for. */
  dropped: string[];
}

/**
 * The arrangement a screen `width` by `height` shows: its shape's own, else the nearest one
 * reflowed. Pure: the arrangements given are not changed and nothing is saved, so turning a
 * device back gives the same result. A panel left out of a shape's own arrangement stays out.
 */
export function arrangementFor(
  arrangements: Readonly<Partial<Record<Shape, readonly GridItem[]>>>,
  width: number,
  height: number,
  opts: GridOpts,
): Arrangement | null {
  const shape = shapeOf(width, height);
  if (!shape) return null;
  const own = arrangements[shape];
  if (own) return { shape, items: own.map((i) => ({ ...i })), automatic: false, from: shape, dropped: [] };
  const have = SHAPES.filter((s) => !!arrangements[s]);
  const from = nearestShape(have, shape);
  if (!from) return { shape, items: [], automatic: true, from: null, dropped: [] };
  const out = reflow(arrangements[from]!, { ...opts, scale: reflowScale(from, shape) });
  return { shape, items: out.items, automatic: true, from, dropped: out.dropped };
}

// ---- Input kinds ------------------------------------------------------------------------------

export const INPUT_KINDS = ['touch', 'pointer', 'view'] as const;
export type InputKind = (typeof INPUT_KINDS)[number];

/** Smallest touch target, CSS px, and the gap between targets. */
export const TOUCH_MIN_PX = 44;
export const TOUCH_GAP_PX = 8;

/**
 * A screen's input kind: an overlay is always `view`; else the kind set by hand for the screen;
 * else a coarse pointer means `touch`, anything else `pointer`.
 */
export function inputKindOf(o: { coarsePointer: boolean; overlay: boolean; chosen?: unknown }): InputKind {
  if (o.overlay) return 'view';
  if (typeof o.chosen === 'string' && (INPUT_KINDS as readonly string[]).includes(o.chosen)) return o.chosen as InputKind;
  return o.coarsePointer ? 'touch' : 'pointer';
}

/** Whether a button may be pressed on a screen of this kind (`view`: drawn as its state lamp). */
export function pressable(kind: InputKind): boolean {
  return kind !== 'view';
}

/** The panel's own inner grid, cells each way (panel.ts `PANEL_GRID`). */
const INNER = 24;

/** The parts of a panel document the touch check reads (lib/designer/panel.ts `Panel` fits it). */
/** The kinds with keys to press. An indicator with a press of its own (panel.ts `press`), or a lamp of a grid with one, is measured as well. */
const PRESSED = ['button', 'toggle', 'selector', 'stepper', 'page', 'pages', 'sounds', 'map', 'wheel', 'wheel_menu', 'emotes', 'help'];

export interface TouchElement {
  kind: string;
  at: readonly number[];
  cases?: readonly { elements: readonly TouchElement[] }[];
  else?: readonly TouchElement[];
  /** A selector's choices, a grid's lamps. */
  items?: readonly unknown[];
  press?: unknown;
  /** A grid of lamps: how many across. */
  columns?: number;
}
export interface TouchPanel {
  elements: readonly TouchElement[];
  shapes?: Readonly<Partial<Record<Shape, { elements: readonly TouchElement[] }>>>;
}

export interface TouchIssue {
  /** Where in the panel: `elements.3`, `elements.1.cases.0.elements.2`, `shapes.tall.elements.0`. */
  path: string;
  kind: 'small_button';
  /** The button's size on this tile, CSS px, rounded down. */
  w: number;
  h: number;
  fix: string;
}

/**
 * Buttons smaller than 44 px either way on a tile of `tile` CSS px (a number: a square tile),
 * in the arrangement the tile's own shape uses. For a touch frame; a pointer frame need not call it.
 */
export function touchIssues(panel: TouchPanel, tile: number | { w: number; h: number }): TouchIssue[] {
  const out: TouchIssue[] = [];
  for (const k of keyCells(panel, tile)) {
    // Sub-pixel sizes are floored: 43.9 px is under 44.
    const w = Math.floor(k.w + 1e-9);
    const h = Math.floor(k.h + 1e-9);
    if (w < TOUCH_MIN_PX || h < TOUCH_MIN_PX) out.push({ path: k.path, kind: 'small_button', w, h, fix: `${k.el.kind === 'wheel_menu' ? 'It shows fewer, larger slices with "More" there. ' : ''}Make it at least ${TOUCH_MIN_PX} px each way: more cells, or a bigger tile` });
  }
  return out;
}

/** One key of a panel on a tile: where it is in the panel, its element, and its size in CSS px. */
export interface KeyCell<E extends TouchElement = TouchElement> {
  path: string;
  el: E;
  w: number;
  h: number;
}

/**
 * Every key a panel draws on a tile of `tile` CSS px (a number: a square tile), in the arrangement
 * the tile's own shape uses, each the size it gets: a selector's choices, a wheel's keys and a
 * stepper's ends as drawn. What `touchIssues` and the key-label fit check measure.
 */
export function keyCells<E extends TouchElement>(panel: { elements: readonly E[]; shapes?: Readonly<Partial<Record<Shape, { elements: readonly E[] }>>> }, tile: number | { w: number; h: number }): KeyCell<E>[] {
  const tw = typeof tile === 'number' ? tile : tile.w;
  const th = typeof tile === 'number' ? tile : tile.h;
  if (!(tw > 0 && th > 0)) return [];
  const shape = shapeOf(tw, th);
  const inner = shape ? panel.shapes?.[shape] : undefined;
  const root = inner ? `shapes.${shape}.elements` : 'elements';
  const out: KeyCell<E>[] = [];
  const walk = (list: readonly E[], path: string) => {
    list.forEach((e, i) => {
      const p = `${path}.${i}`;
      const lamps = e.kind === 'lamps' ? (e.items ?? []).map((x) => !!x && typeof x === 'object' && 'press' in x && !!x.press) : [];
      if (lamps.includes(true) && e.at.length === 4) {
        // The columns it asks for; it takes fewer (wider ones) where the names need the room.
        const cols = Math.min(e.columns ?? 4, lamps.length);
        const [cw, ch] = [((e.at[2] ?? 0) * tw) / INNER / cols, ((e.at[3] ?? 0) * th) / INNER / Math.ceil(lamps.length / cols)];
        lamps.forEach((on, j) => on && out.push({ path: `${p}.items.${j}`, el: e, w: cw, h: ch }));
      }
      if ((PRESSED.includes(e.kind) || e.press) && e.at.length === 4) {
        let cw = ((e.at[2] ?? 0) * tw) / INNER;
        let ch = ((e.at[3] ?? 0) * th) / INNER;
        if (e.kind === 'selector') {
          const g = gridFor(Math.max(1, e.items?.length ?? 1), cw, ch);
          cw /= g.cols;
          ch /= g.rows;
        } else if (e.kind === 'wheel') {
          // Each key a sector of the ring, or a segment of the unrolled grid where the ring has no
          // room (wheel.ts wheelForm): what it measures is the touch circle at the key's centroid,
          // as drawn. At the usual face width: a wider face may unroll where this keeps the ring.
          const items = (e.items ?? [{}]).map((c) => (c && typeof c === 'object' ? (c as WheelName & { action?: unknown }) : {}));
          const named = items.map((c) => ({ ...(typeof c.label === 'string' && typeof c.action === 'string' ? sliceName(c.label, humanName(c.action)) : { label: c.label }), when: c.when, icon: c.icon ?? (typeof c.action === 'string' ? aboutAction(c.action).icon : undefined) }));
          const label = (e as { label?: unknown }).label;
          const f = wheelForm(named, cw, ch, 1, typeof label === 'string' && label !== '');
          cw = ch = wheelTouch(f);
        } else if (e.kind === 'wheel_menu' && wheelHook.code) {
          // The smallest slice of any ring, before "More" makes them larger (wheelMenu.ts).
          cw = ch = wheelHook.code.touch(e as unknown as WheelMenuEl, cw, ch);
        } else if (e.kind === 'stepper') {
          // Its two keys: a side of it each, or its ends when it stands upright (controls.css).
          if (ch > cw * 1.1) ch = Math.min(ch * 0.32, cw * 0.8);
          else cw = Math.min(cw * 0.3, ch * 1.2);
        }
        out.push({ path: p, el: e, w: cw, h: ch });
      }
      e.cases?.forEach((c, j) => walk(c.elements as readonly E[], `${p}.cases.${j}.elements`));
      if (e.else) walk(e.else as readonly E[], `${p}.else`);
    });
  };
  walk(inner ? inner.elements : panel.elements, root);
  return out;
}
