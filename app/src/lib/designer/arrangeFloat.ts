/**
 * Where Build on screen's plates lie (docs/plans/specs/game-overlay.md, Build on screen): the
 * parts drawer and the inspector, moved by their grips, always whole on the screen, and where the
 * player put them kept while the app runs (this module's memory in the overlay window's page, which
 * lives as long as the app; never written anywhere). Pure but for that memory; node tests
 * (tests/buildonscreen.test.ts).
 */

export interface At {
  x: number;
  y: number;
}

/** Kept clear around a plate: the screen's edge. */
export const EDGE = 8;

/** A plate of `w` x `h` at `at`, moved so it lies whole on a screen of `vw` x `vh` (its upper left first when it is larger). */
export function clampAt(at: At, w: number, h: number, vw: number, vh: number): At {
  return { x: Math.round(Math.max(EDGE, Math.min(vw - w - EDGE, at.x))), y: Math.round(Math.max(EDGE, Math.min(vh - h - EDGE, at.y))) };
}

const places = new Map<string, At>();
const flags = new Map<string, boolean>();

/** Where the player put plate `id` this session; null: never moved. */
export const placeOf = (id: string): At | null => places.get(id) ?? null;
export const keepPlace = (id: string, at: At): void => void places.set(id, at);

/** A remembered switch of a plate (the drawer folded); `d` when never set. */
export const flagOf = (id: string, d: boolean): boolean => flags.get(id) ?? d;
export const keepFlag = (id: string, v: boolean): void => void flags.set(id, v);

/** Forget everything (tests). */
export function forgetPlaces(): void {
  places.clear();
  flags.clear();
}

/**
 * Where the inspector starts while it was never moved: on the side of the screen away from the
 * selected part (`part`: its middle, as a fraction of the width), beside the drawer when the drawer
 * is open on that side, below `top`.
 */
export function inspectorStart(part: number, w: number, vw: number, top: number, drawer: { x: number; w: number } | null): At {
  const right = vw - w - 16;
  if (part < 0.5) return { x: right, y: top };
  const left = drawer && drawer.x < vw / 2 ? drawer.x + drawer.w + 8 : 16;
  return { x: Math.min(left, right), y: top };
}
