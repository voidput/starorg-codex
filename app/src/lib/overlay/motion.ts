// Motion of the stream overlay (docs/plans/specs/ui-ux-redesign.md 3.4): short, meaningful,
// cheap. A part that comes or goes fades with a small slide (opacity and transform only, about
// 160 ms), never when the page opens (nothing moves until the overlay has settled) and never
// with anim=off or the system's reduced motion. Svelte's transitions run as Web Animations, which
// the overlay CSS's `animation: none` does not reach: each is asked here when it starts.
import { cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';

/** How long a part takes to come or go, and the stack's re-flow (flip). */
export const PART_MS = 160;
export const ALERT_IN_MS = 200;
export const ALERT_OUT_MS = 180;

/** Motion is off: the system asks for reduced motion, or the overlay's anim=off. */
export function stillAt(node: Element): boolean {
  if (typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return true;
  return !!node.closest?.("[data-anim='off']");
}

/** The overlay has drawn its first values: from then on a part that comes or goes moves. */
export function settledAt(node: Element): boolean {
  return !!node.closest?.('[data-settled]');
}

/**
 * A part coming or going (a widget hidden while empty, the quantum ring, a LOW tag): a fade with
 * a slide of `y` px (0: fade only). Instant before the overlay settled, or with motion off.
 */
export function part(node: Element, { y = 4, duration = PART_MS }: { y?: number; duration?: number } = {}): TransitionConfig {
  if (stillAt(node) || !settledAt(node)) return { duration: 0 };
  return { duration, easing: cubicOut, css: (t, u) => `opacity: ${t}; transform: translateY(${(u * y).toFixed(2)}px)` };
}

/**
 * An alert card: in from inside the box towards its corner (`x`, `y` px, never from outside it,
 * which would be clipped), out with a shorter fade and a small drift the same way. Instant with
 * motion off.
 */
export function alertCard(node: Element, { x = 0, y = 0, duration = ALERT_IN_MS }: { x?: number; y?: number; duration?: number }): TransitionConfig {
  if (stillAt(node)) return { duration: 0 };
  // A leaving card already holds its place by a transform (the stack's flip took it out of the
  // flow): the drift goes on top of it, else the card would jump to the stack's start.
  const held = getComputedStyle(node).transform;
  const base = held && held !== 'none' ? `${held} ` : '';
  return { duration, easing: cubicOut, css: (t, u) => `opacity: ${t}; transform: ${base}translate(${(u * x).toFixed(2)}px, ${(u * y).toFixed(2)}px)` };
}
