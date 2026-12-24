/**
 * Whether a ring or a bar slides to its new level or is simply set to it. Levels come five times a
 * second and mostly move by a pixel or less; every frame of a slide paints the instrument again, all
 * day, beside a running game. So only a change that is seen as a jump slides (customPanel.css,
 * `data-glide`). Pure; tests/designervalues.test.ts.
 */

/** A change of this share of the scale slides: about three pixels of a middling bar. */
export const GLIDE_FROM = 0.01;

/** The last level of each part of one element. */
export class Glide {
  #last = new Map<string | number, number | null>();
  /** Notes the level now; true when it is far enough from the one before (undefined: no attribute). */
  of(part: string | number, level: number | null): true | undefined {
    const before = this.#last.get(part) ?? null;
    this.#last.set(part, level);
    return before !== null && level !== null && Math.abs(level - before) >= GLIDE_FROM ? true : undefined;
  }
}
