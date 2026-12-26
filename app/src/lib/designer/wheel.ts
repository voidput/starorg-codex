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
