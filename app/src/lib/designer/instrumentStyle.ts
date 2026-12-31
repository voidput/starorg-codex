/**
 * Instrument styles: the form a look gives its scales (the look's `variants.instrument`). A scale
 * is drawn by one function, `scalePart`: the part of it from `from` to `to` (0..1). The whole track
 * is the part 0..1, a level the part 0..level, a caution zone the part it covers; so a gauge, a dial,
 * a ring of levels and a shield face of one look share one form.
 *
 * `classic` is the drawing looks had before they could name a style; a saved look without one keeps it.
 *
 * Pure; node tests only (tests/designerinstrumentstyle.test.ts).
 */
import { arcPath, polar } from '../overlay/graphic.ts';

export const INSTRUMENTS = ['classic', 'needle', 'blade', 'hairline', 'tick', 'scope', 'petal', 'slab', 'orbit', 'claw', 'wire'] as const;
export type Instrument = (typeof INSTRUMENTS)[number];

/** Each style by name and by what it looks like, for a picker. `classic` is no choice: it is what older looks have. */
export const INSTRUMENT_WORDS: Readonly<Record<Exclude<Instrument, 'classic'>, readonly [string, string]>> = {
  needle: ['Needle', 'a pointer over a fine rim'],
  blade: ['Blade', 'slanted cuts, stacked shield plates'],
  hairline: ['Hairline', 'one thin line and a bead'],
  tick: ['Tick', 'fine marks, close together'],
  scope: ['Scope', 'rows of dots'],
  petal: ['Petal', 'rounded seeds'],
  slab: ['Slab', 'a few big blocks'],
  orbit: ['Orbit', 'two rails and a bead between them'],
  claw: ['Claw', 'a wedge that grows'],
  wire: ['Wire', 'outlines only'],
};
/** A design's own instruments, over any theme (`hints.instrument`, an overlay's `instrument`); null: the theme's. */
export const parseInstrument = (v: unknown): Instrument | null => (typeof v === 'string' && Object.hasOwn(INSTRUMENT_WORDS, v) ? (v as Instrument) : null);

const styled = new WeakMap<object, Map<Instrument, object>>();
/** The look with the instruments of `style`: colours, type and frame stay the look's. The same pair gives the same object, so nothing is drawn anew. */
export function inInstrument<L extends { variants: { instrument?: Instrument } }>(look: L, style: Instrument | null | undefined): L {
  if (!style || look.variants.instrument === style) return look;
  let of = styled.get(look);
  if (!of) styled.set(look, (of = new Map()));
  let out = of.get(style) as L | undefined;
  if (!out) of.set(style, (out = { ...look, variants: { ...look.variants, instrument: style } }));
  return out;
}

/** A round scale: its middle, outer radius and depth, where it starts (degrees clockwise from the top) and how far it runs. */
export interface Round {
  cx: number;
  cy: number;
  r: number;
  t: number;
  start: number;
  sweep: number;
}
/** A path to stroke `w` wide, or to fill where `w` is 0. */
export interface Part {
  d: string;
  w: number;
  round?: boolean;
}

const NONE: Part = { d: '', w: 0 };
const n = (x: number) => Math.round(x * 100) / 100;
const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
const poly = (pts: readonly (readonly [number, number])[]) => `M${pts.map((p) => `${p[0]} ${p[1]}`).join('L')}Z`;
const dot = (x: number, y: number, r: number) => `M${n(x - r)} ${n(y)}a${n(r)} ${n(r)} 0 1 0 ${n(2 * r)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-2 * r)} 0`;

/** The arc's length along the middle of its depth. */
const lengthOf = (g: Round) => ((g.sweep * Math.PI) / 180) * (g.r - g.t / 2);

/** How many marks a style cuts the scale into; 0: it runs unbroken. */
export function marksOf(style: Instrument, g: Round): number {
  const len = lengthOf(g);
  const by = (pitch: number, least: number, most: number) => Math.max(least, Math.min(most, Math.round(len / pitch)));
  if (style === 'blade') return by(g.t * 1.25, 5, 24);
  if (style === 'tick') return by(Math.max(3.2, g.t * 0.42), 9, 72);
  if (style === 'scope') return by(Math.max(3.6, g.t * 0.42), 8, 60);
  if (style === 'petal') return by(g.t * 1.35, 4, 15);
  if (style === 'slab') return by(g.t * 2.6, 3, 8);
  return 0;
}

/**
 * The marks the part covers: those whose middle lies in it. A part with any length lights at least
 * the mark nearest its middle, so 4 % never reads as empty.
 */
export function marksIn(count: number, from: number, to: number): number[] {
  if (!(to > from) || count < 1) return [];
  const out: number[] = [];
  for (let i = 0; i < count; i++) {
    const m = (i + 0.5) / count;
    if (m >= from && m <= to) out.push(i);
  }
  return out.length ? out : [Math.min(count - 1, Math.max(0, Math.floor(((from + to) / 2) * count)))];
}

/** A band whose depth changes along the scale, `depth(u)` a share of `t`; both sides sampled. */
function band(g: Round, from: number, to: number, depth: (u: number) => number, middle = false): string {
  const steps = Math.max(2, Math.ceil(((to - from) * g.sweep) / 6));
  const outer: [number, number][] = [];
  const inner: [number, number][] = [];
  for (let i = 0; i <= steps; i++) {
    const u = from + ((to - from) * i) / steps;
    const a = g.start + u * g.sweep;
    const d = depth(u) * g.t;
    const top = middle ? g.r - (g.t - d) / 2 : g.r;
    outer.push(polar(g.cx, g.cy, top, a));
    inner.push(polar(g.cx, g.cy, top - d, a));
  }
  return poly([...outer, ...inner.reverse()]);
}

/** The part `from`..`to` of a round scale in a style. */
export function scalePart(style: Instrument, g: Round, fromRaw: number, toRaw: number): Part {
  const from = clamp01(fromRaw);
  const to = clamp01(toRaw);
  if (!(to > from) || g.r <= 0) return NONE;
  const at = (u: number) => g.start + u * g.sweep;
  const arc = (r: number, a = from, b = to) => {
    // A whole circle starts at the top in `arcPath`; a part of one starts where the scale does.
    return (b - a) * g.sweep >= 359.99 ? arcPath(g.cx, g.cy, r, 0, 360) : arcPath(g.cx, g.cy, r, at(a), at(b));
  };
  const mid = g.r - g.t / 2;
  const p = (r: number, a: number) => polar(g.cx, g.cy, r, a);
  const count = marksOf(style, g);
  if (count) {
    const each = g.sweep / count;
    const ds = marksIn(count, from, to).map((i) => {
      const a = g.start + (i + 0.5) * each;
      if (style === 'tick') {
        const [x, y] = p(g.r, a);
        const [u, v] = p(g.r - g.t, a);
        return `M${x} ${y}L${u} ${v}`;
      }
      if (style === 'scope') return [0, 1, 2].map((k) => dot(...p(g.r - g.t * (0.16 + k * 0.34), a), g.t * (0.15 - k * 0.015))).join('');
      if (style === 'petal') {
        const [top, foot] = [p(g.r, a), p(g.r - g.t, a)];
        const [l, r] = [p(mid, a - each * 0.46), p(mid, a + each * 0.46)];
        return `M${top[0]} ${top[1]}Q${r[0]} ${r[1]} ${foot[0]} ${foot[1]}Q${l[0]} ${l[1]} ${top[0]} ${top[1]}Z`;
      }
      const half = each * (style === 'slab' ? 0.46 : 0.38);
      const lean = style === 'blade' ? each * 0.24 : 0;
      return poly([p(g.r, a - half + lean), p(g.r, a + half + lean), p(g.r - g.t, a + half - lean), p(g.r - g.t, a - half - lean)]);
    });
    return { d: ds.join(''), w: style === 'tick' ? n(Math.min(g.t * 0.2, (lengthOf(g) / count) * 0.55)) : 0 };
  }
  switch (style) {
    case 'needle':
      return { d: arc(mid), w: n(g.t * 0.5) };
    case 'hairline':
      return { d: arc(mid), w: n(Math.max(1.4, g.t * 0.24)), round: true };
    case 'orbit':
      return { d: arc(g.r - g.t * 0.08) + arc(g.r - g.t * 0.92), w: n(Math.max(1.1, g.t * 0.16)), round: true };
    case 'claw':
      return { d: band(g, from, to, (u) => 0.12 + 0.88 * u), w: 0 };
    case 'wire': {
      const w = Math.max(1, g.t * 0.14);
      return { d: band({ ...g, r: g.r - w / 2, t: g.t - w }, from, to, () => 1), w: n(w) };
    }
    default:
      return { d: arc(mid), w: n(g.t) };
  }
}

/** What marks the end of a level: a bead, a long tick, or nothing (the marks themselves say it). Filled where `w` is 0. */
export function tipPart(style: Instrument, g: Round, level: number): Part {
  const a = g.start + clamp01(level) * g.sweep;
  const mid = polar(g.cx, g.cy, g.r - g.t / 2, a);
  if (style === 'hairline') return { d: dot(mid[0], mid[1], g.t * 0.42), w: 0 };
  if (style === 'orbit') return { d: dot(mid[0], mid[1], g.t * 0.34), w: 0 };
  if (style === 'tick' || style === 'needle') {
    const [x, y] = polar(g.cx, g.cy, g.r, a);
    const [u, v] = polar(g.cx, g.cy, g.r - g.t * (style === 'tick' ? 1.5 : 1), a);
    return { d: `M${x} ${y}L${u} ${v}`, w: n(g.t * (style === 'tick' ? 0.32 : 0.22)) };
  }
  return NONE;
}

/**
 * A shield face on its own side of the ship, `v` filled from its middle outwards, as `faceArcs`
 * places it. Two styles have a form of their own here: `blade` stacks plates outwards from the
 * ship, `petal` is one crescent.
 */
export function facePart(style: Instrument, g: Round, v: number): Part {
  const f = clamp01(v);
  if (!(f > 0)) return NONE;
  if (style === 'blade' && g.sweep <= 120) {
    const plates = 4;
    const a = ((g.start + g.sweep / 2) * Math.PI) / 180;
    const turn = (x: number, y: number): [number, number] => [n(g.cx + x * Math.cos(a) - y * Math.sin(a)), n(g.cy + x * Math.sin(a) + y * Math.cos(a))];
    const half = g.r * Math.sin(Math.min(80, g.sweep * 0.46) * (Math.PI / 180)) * 0.9;
    const step = (g.t * 1.5) / plates;
    // The plate next to the ship is the last to go.
    const lit = Math.max(1, Math.round(f * plates));
    return {
      d: Array.from({ length: lit }, (_, i) => {
        const y = g.r - g.t * 1.5 + i * step;
        const [w0, w1] = [half * (0.42 + 0.16 * i), half * (0.42 + 0.16 * (i + 0.72))];
        return poly([turn(-w0, -y), turn(w0, -y), turn(w1, -(y + step * 0.72)), turn(-w1, -(y + step * 0.72))]);
      }).join(''),
      w: 0,
    };
  }
  if (style === 'petal') return { d: band(g, 0.5 - f / 2, 0.5 + f / 2, (u) => Math.max(0.04, Math.sin(Math.PI * u) * 0.8)), w: 0 };
  if (style === 'claw') return { d: band(g, 0.5 - f / 2, 0.5 + f / 2, (u) => 0.15 + 0.85 * Math.abs(2 * u - 1), false), w: 0 };
  return scalePart(style, g, 0.5 - f / 2, 0.5 + f / 2);
}

/**
 * One mark of a scale that slides past a fixed pointer (a tape, and the speed and altitude walls at
 * the sides of a view), in CSS px: it reaches `len` from the outer edge towards the pointer, `s` its
 * weight. Drawn about 0,0 for an upright scale whose outer edge is on the right; the element turns or
 * mirrors it.
 */
export function wallMark(style: Instrument, major: boolean, len: number, s: number): Part {
  const l = major ? len : len * 0.5;
  switch (style) {
    case 'blade':
      return { d: poly([[0, n(-s * 1.6)], [0, n(s * 0.6)], [n(-l), n(s * 1.6)], [n(-l * 0.86), n(-s * 0.6)]]), w: 0 };
    case 'hairline':
      return major ? { d: dot(-len * 0.3, 0, s * 1.5), w: 0 } : { d: `M0 0H${n(-len * 0.3)}`, w: 1 };
    case 'scope':
      return { d: Array.from({ length: major ? 4 : 1 }, (_, i) => dot(-(2 + i * s * 3), 0, s)).join(''), w: 0 };
    case 'petal':
      return { d: `M0 0Q${n(-l / 2)} ${n(-s * 3)} ${n(-l)} 0Q${n(-l / 2)} ${n(s * 3)} 0 0Z`, w: 0 };
    case 'slab':
      return { d: poly([[0, n(-s * (major ? 2.4 : 1))], [n(-l), n(-s * (major ? 2.4 : 1))], [n(-l), n(s * (major ? 2.4 : 1))], [0, n(s * (major ? 2.4 : 1))]]), w: 0 };
    case 'orbit':
      return major ? { d: dot(-len * 0.4, 0, s * 2.6), w: n(s * 0.9) } : { d: dot(-len * 0.4, 0, s * 0.8), w: 0 };
    case 'claw':
      return { d: poly([[0, n(-s * 2)], [n(-l), n(s * 1.4)], [0, n(s * 0.8)]]), w: 0 };
    case 'wire':
      return major ? { d: poly([[0, n(-s * 2.2)], [n(-l), n(-s * 2.2)], [n(-l), n(s * 2.2)], [0, n(s * 2.2)]]), w: 1.2 } : { d: `M0 0H${n(-l)}`, w: 1.2 };
    default:
      return { d: `M0 0H${n(-l)}`, w: n(major ? s * 1.6 : s) };
  }
}
