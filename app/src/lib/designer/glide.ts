/**
 * How a live value moves on a panel (docs/plans/specs/ui-ux-redesign.md 3.4): a ring or a bar slides
 * to its new level, a heading turns the short way round, a tape's scale slides under its mark, and a
 * lamp that turns worse is marked once. Levels come five times a second and mostly move by a pixel
 * or less; every frame of a slide paints the instrument again, all day, beside a running game. So
 * only a change that is seen as a jump slides (customPanel.css, `data-glide`); the rest is simply
 * set. How long a slide takes is the panel's (`--panel-*` in customPanel.css), none at all under
 * reduced motion or in a look without motion. Pure; tests/designervalues.test.ts.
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

/** `next` as the angle nearest `before`: 359 then 1 is 361, so a ring turns 2 degrees, not 358 back. */
export function unwrap(before: number, next: number, period = 360): number {
  const d = ((((next - before) % period) + period * 1.5) % period) - period / 2;
  return before + d;
}

/** A heading that turns: its angle the short way round from the last one, and whether it slides there. */
export class Turn {
  #last: number | null = null;
  /** `deg` as drawn (unbounded, so a CSS turn goes the short way); null while there is none. */
  of(deg: number | null): { deg: number; glide: true | undefined } | null {
    if (deg === null || !Number.isFinite(deg)) {
      this.#last = null;
      return null;
    }
    const before = this.#last;
    const at = before === null ? deg : unwrap(before, deg);
    this.#last = at;
    return { deg: at, glide: before !== null && Math.abs(at - before) >= 0.5 ? true : undefined };
  }
}

/**
 * A tape's scale (TapeElement): its ticks are drawn about an anchor that holds still while the value
 * moves near it, and the strip slides by `shift` (a share of the span), so a new value moves the
 * scale rather than drawing it anew. A jump of more than half the span, or a value a whole span from
 * the anchor, is drawn anew round it at once (no slide). With `period` (degrees) the value is taken
 * the short way round.
 */
export class Scroll {
  #last: number | null = null;
  #anchor = 0;
  of(v: number | null, span: number, period?: number): { anchor: number; at: number; shift: number; glide: true | undefined } | null {
    if (v === null || !Number.isFinite(v) || !(span > 0)) {
      this.#last = null;
      return null;
    }
    const before = this.#last;
    const at = before !== null && period ? unwrap(before, v, period) : v;
    const near = before !== null && Math.abs(at - before) <= span / 2;
    const anew = !near || Math.abs(at - this.#anchor) > span;
    if (anew) this.#anchor = at;
    this.#last = at;
    const glide = !anew && before !== null && Math.abs(at - before) >= span * GLIDE_FROM;
    return { anchor: this.#anchor, at, shift: (at - this.#anchor) / span, glide: glide || undefined };
  }
}

/** How bad a tone is: a lamp that rises on this is marked once. */
const RANK: Record<string, number> = { warn: 1, danger: 2 };

/** A lamp that was this bad this recently is not washed again when it returns: a reading hovering on a limit does not blink it. */
export const RISE_HOLD_MS = 3000;

/**
 * Counts the times a lamp turned worse (to caution, or from caution to warning) after it was first
 * drawn: a key for a one-off mark (LampFace). The first tone is only noted, so a page that opens on
 * a warning does not flash, nor does a stack that turns over to one. A tone it already had within
 * the last `RISE_HOLD_MS` does not count again, so a reading jittering across a limit washes it
 * once. No reading (null) is not a tone: the lamp keeps the one before, and its return to it is
 * no rise.
 */
export class Rise {
  #last: number | null = null;
  /** When the lamp was last at least as bad as each rank (index 1 caution, 2 warning). */
  #seen: (number | null)[] = [null, null, null];
  #n = 0;
  of(tone: string | null | undefined, now = Date.now()): number {
    // The tone before held until now.
    if (this.#last !== null) for (let k = 1; k <= this.#last; k++) this.#seen[k] = now;
    if (tone === null || tone === undefined) return this.#n;
    const rank = RANK[tone] ?? 0;
    if (this.#last !== null && rank > this.#last) {
      const was = this.#seen[rank] ?? null;
      if (was === null || now - was >= RISE_HOLD_MS) this.#n++;
    }
    this.#last = rank;
    for (let k = 1; k <= rank; k++) this.#seen[k] = now;
    return this.#n;
  }
}

/**
 * A message that changes (BannerElement): how many times it changed after it was first drawn, a key
 * that starts the new one's fade in, and what was shown before, which fades out under it. The first
 * message is only noted: a page does not open with a fade.
 */
export class Swap<T> {
  #key: string | null = null;
  #last: T | null = null;
  #now: { n: number; was: T | null } = { n: 0, was: null };
  of(key: string, value: T): { n: number; was: T | null } {
    if (this.#key !== null && key !== this.#key) this.#now = { n: this.#now.n + 1, was: this.#last };
    this.#key = key;
    this.#last = value;
    return this.#now;
  }
}
