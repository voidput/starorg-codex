/**
 * How a part of an overlay design comes and goes (docs/plans/specs/overlay-designer.md): not at
 * all, a fade, or a slide from its nearest edge of the canvas, 0.2 s; with reduced motion, at once.
 * A Svelte transition (opacity and transform only).
 */
import type { Effect } from './overlayDesigns.ts';
import { EFFECT_MS, slideFrom, type PartRect } from './overlayCanvas.ts';

export function partMotion(_node: Element, o: { part: PartRect & { effect: Effect }; w: number; h: number; still: boolean }): { duration: number; css?: (t: number, u: number) => string } {
  const { part, w, h } = o;
  if (o.still || part.effect === 'none') return { duration: 0 };
  if (part.effect === 'fade') return { duration: EFFECT_MS, css: (t) => `opacity: ${t}` };
  const side = slideFrom(part);
  const x = side === 'left' ? -(part.x + part.w) * w : side === 'right' ? (1 - part.x) * w : 0;
  const y = side === 'top' ? -(part.y + part.h) * h : side === 'bottom' ? (1 - part.y) * h : 0;
  return { duration: EFFECT_MS, css: (t, u) => `opacity: ${t}; transform: translate(${(x * u * u).toFixed(1)}px, ${(y * u * u).toFixed(1)}px)` };
}
