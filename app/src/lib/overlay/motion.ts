// Motion of the stream overlay (docs/plans/specs/ui-ux-redesign.md 3.4, the same vocabulary as
// the cockpit's `--panel-*` and the shell's lib/motion.ts): short, meaningful, cheap. A part or a
// card coming in takes a message's 240 ms on the one curve (quick out, soft landing); anything
// leaving 180 ms ease-out; the stack's re-flow a state's 200 ms. Opacity and transform only, never
// when the page opens (nothing moves until the overlay has settled) and never with anim=off or the
// system's reduced motion. Svelte's transitions run as Web Animations, which the overlay CSS's
// `animation: none` does not reach: each is asked here when it starts.
import type { AnimationConfig } from 'svelte/animate';
import type { TransitionConfig } from 'svelte/transition';
import { MOTION, bezier } from '../motion.ts';

/** A part coming or going (one transition both ways: the shorter, leaving time). */
export const PART_MS = MOTION.leave;
/** A card coming in: a message's cross-fade time. */
export const ALERT_IN_MS = MOTION.slow;
/** A card leaving. */
export const ALERT_OUT_MS = MOTION.leave;
/** The stack's re-flow: a state changing. */
export const MOVE_MS = MOTION.base;
/** The one curve (cubic-bezier(0.2, 0, 0, 1): quick out, soft landing), and CSS ease-out for what leaves. */
export const easeState = bezier(0.2, 0, 0, 1);
export const easeLeave = bezier(0, 0, 0.58, 1);

/** A shield face flashes for a hit at most once in this time: a face that keeps dropping does not keep flashing. */
export const HIT_GAP_MS = 2000;

/**
 * Which faces flash for this reading: a face that dropped (`hit`) and has not flashed in the last
 * `gap` ms. `last` is when each face last flashed (ms); the new list comes back with the flashes.
 */
export function gateHits(hit: readonly boolean[], last: readonly number[], now: number, gap = HIT_GAP_MS): { flash: boolean[]; last: number[] } {
  const flash = hit.map((h, i) => h && !(now - (last[i] ?? Number.NEGATIVE_INFINITY) < gap));
  return { flash, last: hit.map((_, i) => (flash[i] ? now : (last[i] ?? Number.NEGATIVE_INFINITY))) };
}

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
  return { duration, easing: easeLeave, css: (t, u) => `opacity: ${t}; transform: translateY(${(u * y).toFixed(2)}px)` };
}

/**
 * Where each alert card sits in its stack (its layout box, no transform), noted by `noteSlots`
 * just before the cards change, so a card that leaves is held exactly there.
 */
type Slot = { top: number; left: number; bottom: number; fromBottom: boolean; width: string; height: string };
const slots = new WeakMap<Element, Slot>();

/**
 * Notes every card's place in `box` (the stack). Called before the cards change: Svelte's own
 * hold of a leaving card measures it after the new card went in, one slot too far, and skips a
 * card that is still moving. A card already leaving (inert) keeps the place it was held at.
 */
export function noteSlots(box: HTMLElement): void {
  const fromBottom = box.dataset.from === 'bottom';
  for (const el of box.children) {
    if (!(el instanceof HTMLElement) || el.inert) continue;
    const cs = getComputedStyle(el);
    slots.set(el, { top: el.offsetTop, left: el.offsetLeft, bottom: box.clientHeight - el.offsetTop - el.offsetHeight, fromBottom, width: cs.width, height: cs.height });
  }
}

/** Holds a leaving card at its noted place, out of the flow (the others close up under it). */
function hold(node: Element): void {
  const st = (node as HTMLElement).style;
  const s = slots.get(node);
  if (!st || !s) return;
  // Replaces Svelte's hold (absolute plus a translate measured one slot off).
  st.transform = '';
  st.position = 'absolute';
  st.margin = '0';
  st.left = `${s.left}px`;
  st.width = s.width;
  st.height = s.height;
  // A stack from the bottom is anchored by its bottom: it shrinks from the top.
  if (s.fromBottom) st.bottom = `${s.bottom}px`;
  else st.top = `${s.top}px`;
}

/** A card that comes back while leaving goes back into the flow. */
function release(node: Element): void {
  const st = (node as HTMLElement).style;
  if (!st || st.position !== 'absolute') return;
  for (const p of ['position', 'margin', 'left', 'top', 'bottom', 'width', 'height']) st.removeProperty(p);
}

/**
 * An alert card: in from inside the box towards its corner (`x`, `y` px, never from outside it,
 * which would be clipped); out (`leave`) held at its place with a shorter fade and a small drift
 * the same way, from wherever its entrance had got to; no entrance before the overlay settled.
 * Transform and opacity only; the stack's
 * re-flow (`alertMove`) moves by `translate`, so the two add up instead of one cancelling the
 * other. Instant with motion off.
 */
export function alertCard(node: Element, { x = 0, y = 0, duration = ALERT_IN_MS, leave = false }: { x?: number; y?: number; duration?: number; leave?: boolean }): TransitionConfig {
  if (leave) hold(node);
  else release(node);
  // No entrance before the overlay settled (a card there when the source opens just shows).
  if (stillAt(node) || (!leave && !settledAt(node))) return { duration: 0 };
  const dx = (u: number) => `translate(${(u * x).toFixed(2)}px, ${(u * y).toFixed(2)}px)`;
  // Coming in it is drawn over the cards it pushes aside, never under them.
  if (!leave) return { duration, easing: easeState, css: (t, u) => `opacity: ${t}; transform: ${dx(u)}; z-index: 1` };
  // A card dropped while still coming in leaves from where its entrance had got to.
  const cs = getComputedStyle(node);
  const held = cs.transform && cs.transform !== 'none' ? `${cs.transform} ` : '';
  const o = Number.parseFloat(cs.opacity);
  const from = Number.isFinite(o) ? o : 1;
  return { duration, easing: easeLeave, css: (t, u) => `opacity: ${(t * from).toFixed(3)}; transform: ${held}${dx(u)}` };
}

/**
 * The stack's re-flow (Svelte `animate:`): a card that stays eases from where it was to its new
 * place. By the `translate` property, not `transform`, so it adds to a card's entrance instead of
 * freezing it. Instant with motion off.
 */
export function alertMove(node: Element, { from, to }: { from: DOMRect; to: DOMRect }, { duration = MOVE_MS }: { duration?: number } = {}): AnimationConfig {
  const x = from.left - to.left;
  const y = from.top - to.top;
  if (stillAt(node) || (!x && !y)) return { duration: 0 };
  return { duration, easing: easeState, css: (_t, u) => `translate: ${(u * x).toFixed(2)}px ${(u * y).toFixed(2)}px` };
}
