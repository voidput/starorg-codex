// The radial wheel element's geometry (docs/plans/specs/radial-wheel.md): `n` keys round a hub,
// the first at the top and then clockwise, so tab order goes round the wheel. Each key is a
// sector of a ring (a wedge between an inner and an outer circle, an even gap to its neighbours),
// so the keys tile the ring and never overlap. Where the ring has no room for a 44 px touch and
// the names, the same keys are "unrolled": a grid of flat ring segments in ring order.
//
// The one place for the shapes (paths for every corner treatment), where a key's face goes, how
// large a touch it takes and which form a box gets: the renderer (ControlsElement.svelte) only
// draws what this says, and the touch check (shapes.ts) measures it. Pure; node tests
// (tests/designerwheel.test.ts).

/** Slices a wheel holds. */
export const WHEEL_MIN = 2;
export const WHEEL_MAX = 12;
/** The smallest touch target: a circle this wide inside each key (its touch centre, along its middle). */
export const KEY_TOUCH = 44;
/** The gap between two keys of the unrolled form (controls.css `.cp-wheel-unrolled`). */
export const WHEEL_GRID_GAP = 6;
/** The unrolled form's header (the wheel's name and what the hub would say), px. */
export const WHEEL_HEAD = 22;
/** A key's edge, px: its fill is the same shape this far in (controls.css `.cp-wheel-slot`). */
export const WHEEL_EDGE = 1.5;

/** A key's corners, as the look has them (`.cp[data-corner]`): soft, cut (a chamfer) or square. */
export const WHEEL_CORNERS = ['round', 'cut', 'square'] as const;
export type WheelCorner = (typeof WHEEL_CORNERS)[number];

export interface WheelRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** One key: a sector of a circle, placed in the element. */
export interface WheelSector {
  /** Its bounding box, px from the element's top left. */
  box: WheelRect;
  /** Its outline per corner treatment, an SVG path in px from the box's top left. */
  shape: Record<WheelCorner, string>;
  /** The same outline `WHEEL_EDGE` px in: the fill inside the key's edge. */
  fill: Record<WheelCorner, string>;
  /** The circle it is cut from: centre (px from the box's top left) and radii. */
  ox: number;
  oy: number;
  ri: number;
  ro: number;
  /** Where its face (icon, name, state) goes, px from the box's top left; upright, never turned. */
  room: WheelRect;
  /** Its touch centre (along its middle, where the widest circle fits), px from the element's top left. */
  cx: number;
  cy: number;
  /** The widest circle inside the key, round its touch centre, px across (the touch check's size). */
  touch: number;
}

export interface WheelRing {
  form: 'ring';
  /** The wheel's centre, outer radius, the hub's radius and the gap between two keys. */
  cx: number;
  cy: number;
  r: number;
  hub: number;
  gap: number;
  sectors: WheelSector[];
  /** Whether the keys show their names (a 9 to 12 key ring of icons may leave them to the hub). */
  names: boolean;
}
export interface WheelUnrolled {
  form: 'unrolled';
  /** The header's height above the keys (0: none), the grid and its keys in ring order. */
  head: number;
  cols: number;
  rows: number;
  sectors: WheelSector[];
  names: true;
}
export type WheelForm = WheelRing | WheelUnrolled;

/** A slice as the geometry needs it: its name, whether it can light (then it says ACTIVE) and whether it has an icon. */
export interface WheelName {
  label?: string;
  when?: unknown;
  icon?: unknown;
  /** Its label says something else than its action (keys.ts `sliceName`): it is never an icon alone. */
  must?: boolean;
}

/** The angle of key `i` of `n`, radians, 0 at the top, clockwise. */
export const wheelAngle = (i: number, n: number): number => (2 * Math.PI * i) / n;

// ---- Paths.

const f = (v: number) => (Math.round(v * 100) / 100).toString();
/** A point at radius `r`, angle `a` (0 at the top, clockwise) round (ox, oy). */
const at = (ox: number, oy: number, r: number, a: number): [number, number] => [ox + r * Math.sin(a), oy - r * Math.cos(a)];

interface Cut {
  /** Centre, radii, the angles of its two sides' middles, and how far each side is moved in. */
  ox: number;
  oy: number;
  ri: number;
  ro: number;
  a0: number;
  a1: number;
  d: number;
}

/**
 * The outline of a sector whose two sides are parallel to the radii at `a0` and `a1`, each moved
 * `d` px in (so two neighbours have an even 2d gap), with its corners `c` px cut (chamfered),
 * rounded or square.
 */
function sectorPath(s: Cut, corner: WheelCorner, c: number): string {
  const { ox, oy, ri, ro, a0, a1, d } = s;
  // A side: points `t` px out along it, `d` px in from the radius.
  const side = (a: number, sign: 1 | -1, t: number): [number, number] => [ox + t * Math.sin(a) + sign * d * Math.cos(a), oy - t * Math.cos(a) + sign * d * Math.sin(a)];
  const to = Math.sqrt(Math.max(0, ro * ro - d * d));
  const ti = Math.sqrt(Math.max(0, ri * ri - d * d));
  // Each corner's angle on its circle.
  const oA = a0 + Math.asin(Math.min(1, d / ro));
  const oB = a1 - Math.asin(Math.min(1, d / ro));
  const iA = a0 + Math.asin(Math.min(1, d / Math.max(ri, 1e-6)));
  const iB = a1 - Math.asin(Math.min(1, d / Math.max(ri, 1e-6)));
  // No corner larger than a quarter of the shortest side.
  const k = corner === 'square' ? 0 : Math.max(0, Math.min(c, (to - ti) / 4, (ro * (oB - oA)) / 4, ri > 0 ? (ri * (iB - iA)) / 4 : c));
  const large = (a: number, b: number) => (b - a > Math.PI ? 1 : 0);
  const p = (q: [number, number]) => `${f(q[0])} ${f(q[1])}`;
  const turn = (corner_: [number, number], end: [number, number]) => (k > 0 && corner === 'round' ? `Q ${p(corner_)} ${p(end)}` : `L ${p(end)}`);
  const parts: string[] = [];
  // Up the first side to the outer corner, round the outer arc, down the second side, back round the inner one.
  parts.push(`M ${p(side(a0, 1, to - k))}`);
  if (k > 0) parts.push(turn(at(ox, oy, ro, oA), at(ox, oy, ro, oA + k / ro)));
  parts.push(`A ${f(ro)} ${f(ro)} 0 ${large(oA + k / ro, oB - k / ro)} 1 ${p(at(ox, oy, ro, oB - k / ro))}`);
  if (k > 0) parts.push(turn(at(ox, oy, ro, oB), side(a1, -1, to - k)));
  parts.push(`L ${p(side(a1, -1, ti + k))}`);
  if (ri > 0) {
    if (k > 0) parts.push(turn(at(ox, oy, ri, iB), at(ox, oy, ri, iB - k / ri)));
    parts.push(`A ${f(ri)} ${f(ri)} 0 ${large(iA + k / ri, iB - k / ri)} 0 ${p(at(ox, oy, ri, iA + k / ri))}`);
    if (k > 0) parts.push(turn(at(ox, oy, ri, iA), side(a0, 1, ti + k)));
  }
  parts.push('Z');
  return parts.join(' ');
}

/** A corner's size on a key `band` px deep: small, so it follows the look without fighting the geometry. */
const cornerOf = (band: number) => Math.max(2, Math.min(7, band * 0.09));

// ---- Inside a sector.

/** Whether the upright rectangle (px round the circle's centre) is inside the sector, `pad` px clear of its outline. */
function holds(s: Cut, x0: number, y0: number, x1: number, y1: number, pad: number): boolean {
  const corners: [number, number][] = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
  const ro = s.ro - pad;
  for (const [x, y] of corners) if (x * x + y * y > ro * ro) return false;
  // Clear of the hub: its nearest point.
  const nx = Math.max(x0, Math.min(0, x1));
  const ny = Math.max(y0, Math.min(0, y1));
  if (s.ri > 0 && Math.hypot(nx, ny) < s.ri + pad) return false;
  // Inside both sides (each a half plane, `d` px in from its radius); y grows downwards here.
  const n0: [number, number] = [Math.cos(s.a0), Math.sin(s.a0)];
  const n1: [number, number] = [-Math.cos(s.a1), -Math.sin(s.a1)];
  for (const [x, y] of corners) {
    if (x * n0[0] + y * n0[1] < s.d + pad) return false;
    if (x * n1[0] + y * n1[1] < s.d + pad) return false;
  }
  return true;
}

/** The middle of the sector's angle. */
const midOf = (s: Cut) => (s.a0 + s.a1) / 2;

/** How far out along the sector's middle (from `lo` to `hi`) a `w` by `h` rectangle centred there fits; null when nowhere. */
function fitsAlong(s: Cut, w: number, h: number, pad: number): [number, number] | null {
  const m = midOf(s);
  const steps = 32;
  let lo = Infinity;
  let hi = -Infinity;
  for (let k = 0; k <= steps; k++) {
    const rc = s.ri + ((s.ro - s.ri) * k) / steps;
    const x = rc * Math.sin(m);
    const y = -rc * Math.cos(m);
    if (holds(s, x - w / 2, y - h / 2, x + w / 2, y + h / 2, pad)) {
      lo = Math.min(lo, rc);
      hi = Math.max(hi, rc);
    }
  }
  return lo <= hi ? [lo, hi] : null;
}

/** The largest `scale` (by halving) for which `ok(scale)` holds, from 0 to `top`. */
function largest(ok: (v: number) => boolean, top: number): number {
  let [lo, hi] = [0, top];
  for (let i = 0; i < 18; i++) {
    const mid = (lo + hi) / 2;
    if (ok(mid)) lo = mid;
    else hi = mid;
  }
  return lo;
}

/**
 * The word a lit key says: ACTIVE, as a selector's; ON on a ring that leaves the names to the hub,
 * whose thin keys hold no longer word (the hub says ACTIVE for the pointed one).
 */
export const wheelWord = (names: boolean): string => (names ? 'ACTIVE' : 'ON');

/** The room a key's face needs: its longest word (or its state word) across, its lines down. */
interface Need {
  w: number;
  h: number;
}

/** The smallest a name and state word are drawn (keys.ts `keyFit`: 11 px where it fits). */
const NAME_PX = 11;
/** A character's width, em: a little over keys.ts's estimate, so a wide word is not cut by it. */
const NAME_EM = 0.78;
const CAPS_EM = 0.86;
const LINE = NAME_PX * 1.2;
/** The smallest icon a face keeps (keys.ts keyFit drops one under 15). */
const ICON_PX = 18;
/** Room between a face and the key's outline. */
const ROOM_PAD = 3;

function needOf(items: readonly WheelName[], wide: number, names: boolean): Need {
  let w = 0;
  let tall = 0;
  for (const c of items) {
    const label = names ? (c.label ?? '') : '';
    const words = label.split(/\s+/).filter(Boolean);
    const longest = Math.max(0, ...words.map((x) => x.length));
    const whole = label.length * NAME_EM * NAME_PX * wide;
    const word = c.when ? wheelWord(names).length * CAPS_EM * NAME_PX * wide : 0;
    w = Math.max(w, longest * NAME_EM * NAME_PX * wide, word);
    // A name of several words goes on two lines where it is wider than its longest word.
    const lines = (label ? 1 : 0) + (c.when ? 1 : 0) + (words.length > 1 && whole > w ? 1 : 0);
    // A face of its name alone underlines it (controls.css `.cp-kf[data-text]`: 0.35 em and 2 px).
    tall = Math.max(tall, lines * LINE + (label && !c.icon && !c.when ? NAME_PX * 0.35 + 2 : 0));
  }
  if (names) return { w: w + 2, h: tall + 2 };
  // Its icon alone names it: the icon always, its state word under it.
  return { w: Math.max(w, ICON_PX) + 2, h: ICON_PX + 4 + tall + 2 };
}

/** The room a face would like: its words and, where the keys have icons, an icon above them. */
function wantOf(items: readonly WheelName[], wide: number, names: boolean): Need {
  const n = needOf(items, wide, names);
  return names && items.some((c) => c.icon) ? { w: n.w, h: n.h + ICON_PX + 4 } : n;
}

/**
 * One face size for every key (so the names of a wheel are one size) and where each goes: the
 * rectangle of the best shape for `need` that fits in every sector, each centred along its
 * sector's middle in the room it has there.
 */
function faces(cuts: readonly Cut[], need: Need, want: Need = need): { w: number; h: number; at: [number, number][] } {
  if (!cuts.length) return { w: 0, h: 0, at: [] };
  const top = cuts[0]!.ro * 2;
  let best = { w: 0, h: 0, score: -1 };
  for (const k of [0.55, 0.7, 0.85, 1, 1.2, 1.45, 1.75, 2.1, 2.6, 3.2]) {
    const ok = (hh: number) => cuts.every((s) => fitsAlong(s, hh * k, hh, ROOM_PAD) !== null);
    const hh = largest(ok, top);
    const w = hh * k;
    // The words first, then room for an icon too, then the larger.
    const score = 10 * Math.min(w / need.w, hh / need.h, 1) + Math.min(w / want.w, hh / want.h, 1.6) + (w * hh) / (top * top * 100);
    if (score > best.score) best = { w, h: hh, score };
  }
  const at = cuts.map((s): [number, number] => {
    const r = fitsAlong(s, best.w, best.h, ROOM_PAD) ?? [s.ri, s.ri];
    const rc = (r[0] + r[1]) / 2;
    const m = midOf(s);
    return [s.ox + rc * Math.sin(m), s.oy - rc * Math.cos(m)];
  });
  return { w: best.w, h: best.h, at };
}

/** The widest circle round (x, y) inside the sector, px across. */
function touchAt(s: Cut, x: number, y: number): number {
  const [dx, dy] = [x - s.ox, y - s.oy];
  const d = Math.hypot(dx, dy);
  const n0: [number, number] = [Math.cos(s.a0), Math.sin(s.a0)];
  const n1: [number, number] = [-Math.cos(s.a1), -Math.sin(s.a1)];
  const r = Math.min(d - s.ri, s.ro - d, dx * n0[0] + dy * n0[1] - s.d, dx * n1[0] + dy * n1[1] - s.d);
  return Math.max(0, 2 * r);
}

/**
 * The key's touch centre: the point along its middle where the widest circle fits. On a sector of
 * many keys that is out toward the rim; on a half ring (2 keys) mid-band, where its centroid would
 * sit by the hub.
 */
function touchCentre(s: Cut): [number, number] {
  const m = midOf(s);
  let best: [number, number] = at(s.ox, s.oy, (s.ri + s.ro) / 2, m);
  let size = -1;
  for (let k = 0; k <= 32; k++) {
    const p = at(s.ox, s.oy, s.ri + ((s.ro - s.ri) * k) / 32, m);
    const t = touchAt(s, p[0], p[1]);
    if (t > size + 1e-9) [best, size] = [p, t];
  }
  return best;
}

/** A sector (in the element) from its cut: its box, paths relative to the box, face and touch. */
function sectorOf(s: Cut, room: { w: number; h: number; at: [number, number] }): WheelSector {
  // The box: the outer arc's extent between its corners, and the inner corners.
  const pts: [number, number][] = [];
  const oA = s.a0 + Math.asin(Math.min(1, s.d / s.ro));
  const oB = s.a1 - Math.asin(Math.min(1, s.d / s.ro));
  for (let k = 0; k <= 24; k++) pts.push(at(s.ox, s.oy, s.ro, oA + ((oB - oA) * k) / 24));
  const ti = Math.sqrt(Math.max(0, s.ri * s.ri - s.d * s.d));
  pts.push([s.ox + ti * Math.sin(s.a0) + s.d * Math.cos(s.a0), s.oy - ti * Math.cos(s.a0) + s.d * Math.sin(s.a0)]);
  pts.push([s.ox + ti * Math.sin(s.a1) - s.d * Math.cos(s.a1), s.oy - ti * Math.cos(s.a1) - s.d * Math.sin(s.a1)]);
  if (s.ri > 0) for (let k = 0; k <= 8; k++) pts.push(at(s.ox, s.oy, s.ri, s.a0 + ((s.a1 - s.a0) * k) / 8));
  const x0 = Math.floor(Math.min(...pts.map((q) => q[0])));
  const y0 = Math.floor(Math.min(...pts.map((q) => q[1])));
  const x1 = Math.ceil(Math.max(...pts.map((q) => q[0])));
  const y1 = Math.ceil(Math.max(...pts.map((q) => q[1])));
  const local: Cut = { ...s, ox: s.ox - x0, oy: s.oy - y0 };
  const inset: Cut = { ...local, ri: s.ri > 0 ? s.ri + WHEEL_EDGE : 0, ro: s.ro - WHEEL_EDGE, d: s.d + WHEEL_EDGE };
  const c = cornerOf(s.ro - s.ri);
  const shape = { round: sectorPath(local, 'round', c), cut: sectorPath(local, 'cut', c), square: sectorPath(local, 'square', c) };
  const fill = { round: sectorPath(inset, 'round', c - WHEEL_EDGE / 2), cut: sectorPath(inset, 'cut', c - WHEEL_EDGE / 2), square: sectorPath(inset, 'square', 0) };
  const [cx, cy] = touchCentre(s);
  const r2 = (v: number) => Math.round(v * 100) / 100;
  return {
    box: { x: x0, y: y0, w: x1 - x0, h: y1 - y0 },
    shape,
    fill,
    ox: r2(local.ox),
    oy: r2(local.oy),
    ri: r2(s.ri),
    ro: r2(s.ro),
    room: { x: r2(room.at[0] - room.w / 2 - x0), y: r2(room.at[1] - room.h / 2 - y0), w: r2(room.w), h: r2(room.h) },
    cx: r2(cx),
    cy: r2(cy),
    touch: r2(touchAt(s, cx, cy)),
  };
}

// ---- The two forms.

/** The ring's proportions for `n` keys and an outer radius `r`: hub, gap and the band between. */
export function ringProportions(n: number, r: number): { hub: number; gap: number; ri: number } {
  const gap = Math.max(3, Math.min(7, r * 0.03));
  // A larger hub on a wheel of many keys widens their inner ends; few keys leave a deep band.
  const hub = r * (n <= 3 ? 0.33 : n <= 8 ? 0.36 : 0.4);
  return { hub, gap, ri: hub + gap };
}

function ringCuts(n: number, w: number, h: number): { cuts: Cut[]; cx: number; cy: number; r: number; hub: number; gap: number } {
  const count = Math.max(WHEEL_MIN, Math.floor(n));
  const r = Math.max(0, Math.min(w, h) / 2 - 1);
  const { hub, gap, ri } = ringProportions(count, r);
  const [cx, cy] = [w / 2, h / 2];
  const step = (2 * Math.PI) / count;
  const cuts = Array.from({ length: count }, (_, i): Cut => ({ ox: cx, oy: cy, ri: Math.min(ri, r - 2), ro: r, a0: i * step - step / 2, a1: i * step + step / 2, d: gap / 2 }));
  return { cuts, cx, cy, r, hub, gap };
}

/** The ring form of `items` in a `w` by `h` box, names shown or left to the hub. */
export function wheelRing(items: readonly WheelName[], w: number, h: number, wide = 1, names = true): WheelRing {
  const g = ringCuts(items.length, w, h);
  const room = faces(g.cuts, needOf(items, wide, names), wantOf(items, wide, names));
  const sectors = g.cuts.slice(0, Math.max(1, items.length)).map((s, i) => sectorOf(s, { w: room.w, h: room.h, at: room.at[i]! }));
  return { form: 'ring', cx: g.cx, cy: g.cy, r: g.r, hub: g.hub, gap: g.gap, sectors, names };
}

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

/** The grid of the unrolled form and the cut of a key at (x, y). */
function flatCuts(n: number, w: number, h: number, label: boolean): { head: number; cols: number; rows: number; cw: number; ch: number; cut: (x: number, y: number) => Cut } {
  const head = label && h >= 90 ? WHEEL_HEAD : 0;
  const g = wheelGrid(n, w, h - head, WHEEL_GRID_GAP);
  const cw = Math.max(1, g.w);
  const ch = Math.max(1, g.h);
  // A band of a large ring with upright sides: its top a shallow outer arc standing `sag` px above
  // its corners, its foot the inner arc of the same circle, so it is as deep all along.
  const sag = Math.max(1.5, Math.min(5, ch * 0.08, cw * 0.05));
  const ro = Math.max((cw * cw) / 4 / (2 * sag) + sag / 2, ch * 1.2);
  const ri = Math.sqrt((ro - ch) ** 2 + (cw * cw) / 4);
  // Both sides `cw / 2` px from the middle radius (a negative inset: out, not in).
  return { head, cols: g.cols, rows: g.rows, cw, ch, cut: (x, y) => ({ ox: x + cw / 2, oy: y + ro, ri, ro, a0: 0, a1: 0, d: -cw / 2 }) };
}
const touchOf = (s: Cut): number => Math.round(touchAt(s, ...touchCentre(s)) * 100) / 100;
/** The touch a key of the ring of `n` gets, and of the unrolled form, without laying either out: cheap at any `n`. */
export const ringTouch = (n: number, w: number, h: number): number => touchOf(ringCuts(n, w, h).cuts[0]!);
export const flatTouch = (n: number, w: number, h: number, label = false): number => touchOf(flatCuts(Math.max(1, n), w, h, label).cut(0, 0));
/** The hub's width across in a ring of `n`. */
export const ringHub = (n: number, w: number, h: number): number => ringCuts(n, w, h).hub * 2;

/**
 * The unrolled form: the keys in a grid, in ring order, each a flat segment of a large ring (its
 * top a shallow outer arc, its sides fanned a little) so it still reads as a piece of the wheel;
 * the header above says what the hub would.
 */
export function wheelUnrolled(items: readonly WheelName[], w: number, h: number, wide = 1, label = false): WheelUnrolled {
  const n = Math.max(1, items.length);
  const { head, cols, rows, cw, ch, cut } = flatCuts(n, w, h, label);
  const proto = cut(0, 0);
  const one = faces([proto], needOf(items, wide, true), wantOf(items, wide, true));
  const sectors = Array.from({ length: n }, (_, i) => {
    const [col, row] = [i % cols, Math.floor(i / cols)];
    const s = cut(col * (cw + WHEEL_GRID_GAP), head + row * (ch + WHEEL_GRID_GAP));
    const [ax, ay] = one.at[0]!;
    return sectorOf(s, { w: one.w, h: one.h, at: [ax + s.ox - proto.ox, ay + s.oy - proto.oy] });
  });
  return { form: 'unrolled', head, cols, rows, sectors, names: true };
}

/** Whether a face of `room` holds every name (its longest word, two lines where it needs them) and state word at 11 px. */
function roomHolds(items: readonly WheelName[], room: WheelRect, wide: number, names: boolean): boolean {
  const need = needOf(items, wide, names);
  return room.w + 0.5 >= need.w && room.h + 0.5 >= need.h;
}

/**
 * The form a wheel takes in `w` by `h` px: its ring while every key there has a 44 px touch and
 * room for its name and state; a ring of 9 to 12 keys that all have icons may leave the names to
 * the hub, unless one must say what it sends (`must`). Else (a small, low or narrow box) the unrolled form, whenever its keys are larger than
 * the ring's. The same keys and actions either way: only the arrangement changes.
 */
export function wheelForm(items: readonly WheelName[], w: number, h: number, wide = 1, label = false): WheelForm {
  const ring = wheelRing(items, w, h, wide, true);
  const touch = wheelTouch(ring);
  if (touch >= KEY_TOUCH && roomHolds(items, ring.sectors[0]!.room, wide, true)) return ring;
  if (items.length >= 9 && items.every((c) => c.icon && !c.must)) {
    const quiet = wheelRing(items, w, h, wide, false);
    if (touch >= KEY_TOUCH && roomHolds(items, quiet.sectors[0]!.room, wide, false)) return quiet;
  }
  const flat = wheelUnrolled(items, w, h, wide, label);
  const flatTouch = wheelTouch(flat);
  if (flatTouch >= KEY_TOUCH && roomHolds(items, flat.sectors[0]!.room, wide, true)) return flat;
  // Neither has room: the larger keys.
  return flatTouch > touch ? flat : ring;
}

/** keys.ts keyFit's estimate of a character's width, em (its `run` and `CAPS`). */
const KEY_EM = 0.7;
const KEY_CAPS_EM = 0.82;

/**
 * The face width a wheel's keys are set in: the look's own (`wide`, FACE_WIDTH) while its form's
 * face room holds every name and state word at 11 px as keys.ts keyFit sets them (0.7 em a
 * character, 0.82 in capitals), else the plain face (1): a wide face (starorg's) would take them
 * under 11 px where the plain one keeps them readable, as PanelBody does for a panel's names.
 */
export function wheelFace(items: readonly WheelName[], w: number, h: number, wide = 1, label = false): number {
  if (wide <= 1 || !items.length) return wide;
  const form = wheelForm(items, w, h, wide, label);
  const names = form.form === 'unrolled' || form.names;
  const across = Math.max(
    ...items.map((c) => {
      const words = names ? (c.label ?? '').split(/\s+/).filter(Boolean) : [];
      const name = words.length > 1 && form.sectors[0]!.room.h >= 3 * LINE ? Math.max(...words.map((x) => x.length)) : (c.label ?? '').length;
      return Math.max(names ? name * KEY_EM : 0, c.when ? wheelWord(names).length * KEY_CAPS_EM : 0);
    }),
  );
  return form.sectors[0]!.room.w + 0.5 >= across * NAME_PX * wide ? wide : 1;
}

/** The touch a key of the form gets: its smallest key's circle, px. */
export const wheelTouch = (f: WheelForm): number => Math.min(...f.sectors.map((s) => s.touch));

/**
 * The key a point (px in the element) is on in the ring of `n` keys: the sector it is inside,
 * else null (the hub, a gap, outside the wheel). What a press there reaches (the browser clips
 * each key to its sector, controls.css).
 */
export function wheelHit(n: number, w: number, h: number, x: number, y: number): number | null {
  const g = ringCuts(n, w, h);
  for (let i = 0; i < g.cuts.length; i++) {
    const s = g.cuts[i]!;
    if (holds(s, x - s.ox, y - s.oy, x - s.ox, y - s.oy, 0)) return i;
  }
  return null;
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
