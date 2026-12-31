/**
 * A screen's shape by its size, and its input kind: what drawing a panel needs of shapes.ts, which
 * says how the shapes are chosen. Pure; node tests (tests/designershapes.test.ts).
 */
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

export function distance(ratio: number, s: Shape): number {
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

export const INPUT_KINDS = ['touch', 'pointer', 'view'] as const;
export type InputKind = (typeof INPUT_KINDS)[number];

/** Whether a button may be pressed on a screen of this kind (`view`: drawn as its state lamp). */
export function pressable(kind: InputKind): boolean {
  return kind !== 'view';
}
