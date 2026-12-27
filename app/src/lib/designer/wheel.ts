// The radial wheel element's layout (docs/plans/specs/radial-wheel.md): `n` keys on a ring round
// a hub, the first at the top and then clockwise, so tab order goes round the wheel. One place
// for the renderer (elements/WheelElement.svelte) and the touch check (shapes.ts), so the size
// the check measures is the size drawn.

/** Slices a wheel holds. */
export const WHEEL_MIN = 2;
export const WHEEL_MAX = 12;

export interface WheelKey {
  /** The key's centre, px from the element's top left. */
  x: number;
  y: number;
}
export interface WheelLayout {
  /** The wheel's centre and outer radius. */
  cx: number;
  cy: number;
  r: number;
  /** Radius the key centres sit on. */
  ring: number;
  /** Each key is a circle this many px across. */
  key: number;
  /** Radius of the hub (the label) inside the keys. */
  hub: number;
  keys: WheelKey[];
}

/** The angle of key `i` of `n`, radians, 0 at the top, clockwise. */
export const wheelAngle = (i: number, n: number): number => (2 * Math.PI * i) / n;

/** The layout of `n` keys in a `w` x `h` box (px). */
export function wheelLayout(n: number, w: number, h: number): WheelLayout {
  const count = Math.max(1, Math.floor(n));
  const r = Math.max(0, Math.min(w, h) / 2);
  const ring = r * 0.64;
  const cx = w / 2;
  const cy = h / 2;
  const keys = Array.from({ length: count }, (_, i) => {
    const a = wheelAngle(i, count);
    return { x: cx + ring * Math.sin(a), y: cy - ring * Math.cos(a) };
  });
  // Keys are round (controls.css .cp-wheel-slot): as wide as the chord to a neighbour allows (with a
  // gap), no wider than the band, and inside the wheel.
  const chord = count === 1 ? Infinity : 2 * ring * Math.sin(Math.PI / count);
  const key = Math.max(0, Math.min(chord * 0.92, r * 0.7, 2 * (r - ring)));
  const hub = Math.max(0, ring - key / 2 - Math.max(2, r * 0.04));
  return { cx, cy, r, ring, key, hub, keys };
}

/** A slice as the form needs it: its name, and whether it can light (then it says ACTIVE). */
export interface WheelName {
  label?: string;
  when?: unknown;
}

/** The smallest a key's name and state word are drawn (fit.ts / keys.ts `keyFit`: 11 px where it fits). */
const NAME_PX = 11;
/** A character's width, em: a little over keys.ts's estimate, so a wide word is not cut by it. */
const NAME_EM = 0.78;
const CAPS_EM = 0.86;
/** The key face's padding across (controls.css `.cp-kf-in`). */
const KEY_PAD = 16;
/** The smallest touch target. */
export const KEY_TOUCH = 44;

/**
 * How wide a round key must be for every name (its longest word) and the state word to read whole
 * at `NAME_PX` in a face `wide` times as wide as the others (fit.ts `FACE_WIDTH`), and 44 px at least.
 */
export function wheelKeyNeed(items: readonly WheelName[], wide = 1): number {
  let run = 0;
  for (const c of items) {
    const longest = Math.max(0, ...(c.label ?? '').split(/\s+/).map((x) => x.length));
    run = Math.max(run, longest * NAME_EM, c.when ? 'ACTIVE'.length * CAPS_EM : 0);
  }
  return Math.max(KEY_TOUCH, Math.ceil(run * NAME_PX * wide + KEY_PAD));
}

/**
 * The form a wheel takes in `w` by `h` px: its ring while that gives every key room for its name
 * and 44 px; else (a small or a narrow box) its keys in a grid, in ring order, whenever the grid's
 * keys are larger than the ring's. The same keys and actions either way: only the arrangement changes.
 */
export type WheelForm = { form: 'ring'; ring: WheelLayout } | { form: 'grid'; cols: number; rows: number; w: number; h: number };

/** Columns and rows for `n` keys in `w` by `h`: the split whose smaller side is largest. */
function wheelGrid(n: number, w: number, h: number, gap: number): { cols: number; rows: number; w: number; h: number } {
  let best = { cols: n, rows: 1, w: 0, h: 0 };
  let score = -1;
  for (let cols = 1; cols <= n; cols++) {
    const rows = Math.ceil(n / cols);
    const cw = (w - gap * (cols - 1)) / cols;
    const ch = (h - gap * (rows - 1)) / rows;
    // Names are wide: a key counts for its height and for half its width; a hole in the last row costs some.
    const s = Math.min(cw / 1.6, ch) * (1 - 0.1 * (cols * rows - n));
    if (s > score + 1e-6) {
      score = s;
      best = { cols, rows, w: cw, h: ch };
    }
  }
  return best;
}

/** The gap between two keys of the grid form (controls.css `.cp-wheel-grid`). */
export const WHEEL_GRID_GAP = 6;

export function wheelForm(items: readonly WheelName[], w: number, h: number, wide = 1): WheelForm {
  const n = Math.max(1, items.length);
  const ring = wheelLayout(n, w, h);
  if (ring.key >= wheelKeyNeed(items, wide)) return { form: 'ring', ring };
  const g = wheelGrid(n, w, h, WHEEL_GRID_GAP);
  return Math.min(g.w, g.h) > ring.key ? { form: 'grid', ...g } : { form: 'ring', ring };
}

/**
 * The key a point (px in the element) is on: the slice whose angle it is in, when it is outside
 * the hub and inside the wheel; else null. For a press anywhere on a slice, not only its key.
 */
export function wheelHit(n: number, w: number, h: number, x: number, y: number): number | null {
  const l = wheelLayout(n, w, h);
  const dx = x - l.cx;
  const dy = y - l.cy;
  const d = Math.hypot(dx, dy);
  if (d > l.r || d < l.hub || l.keys.length < 1) return null;
  const count = l.keys.length;
  // atan2 from the top, clockwise: 0 at 12 o'clock.
  let a = Math.atan2(dx, -dy);
  if (a < 0) a += 2 * Math.PI;
  const step = (2 * Math.PI) / count;
  return Math.round(a / step) % count;
}

/** Arrow keys on the wheel: right and down go clockwise, left and up back. */
export function wheelStep(i: number, n: number, key: string): number | null {
  if (n < 1) return null;
  if (key === 'ArrowRight' || key === 'ArrowDown') return (i + 1) % n;
  if (key === 'ArrowLeft' || key === 'ArrowUp') return (i - 1 + n) % n;
  if (key === 'Home') return 0;
  if (key === 'End') return n - 1;
  return null;
}
