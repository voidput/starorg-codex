/**
 * Shell motion (docs/plans/specs/ui-ux-redesign.md 3.4): the frame around the cockpits (the Live
 * page, the display window, the phone page, Build on screen). Motion carries meaning only: a
 * drawer, a banner or a bar coming and going, a status word changing, a press. Nothing moves when
 * a page opens (Svelte's transitions are local: they play when their own block changes, never
 * when the page around them is first drawn).
 *
 * The timings are the panels' (`--panel-*` in customPanel.css) and app.css's `--motion-*`; one
 * ease-out curve, no bounce. Only opacity and transform are written, so the compositor does the
 * work (the Linux webview has crashed on heavy repaints before) and a new state takes over from
 * where the last one is (Svelte reverses a running transition; nothing queues). Under "reduce
 * motion" every duration is 0: the new state shows at once.
 */
import type { TransitionConfig } from 'svelte/transition';

/** A press or a tone (120), a streamed level or a state (200), a drawer or a message coming
 *  (240), anything leaving (180) in ms; 250 ms at most. The panels' vocabulary (`--panel-*`). */
export const MOTION = { fast: 120, base: 200, slow: 240, leave: 180 } as const;
/** The one curve: quick out, soft landing. The same as `--motion-ease` and `--panel-ease`. */
export const EASE_OUT = 'cubic-bezier(0.2, 0, 0, 1)';
const MAX_MS = 250;

/** A duration for this page: 0 when it must stand still, else clamped to 0..250 ms. */
export function motionMs(ms: number, still: boolean): number {
  if (still || !Number.isFinite(ms)) return 0;
  return Math.max(0, Math.min(MAX_MS, ms));
}

/** Whether the system asks for less motion (false where there is no window, as in tests). */
export function reducedMotion(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** A CSS cubic-bezier as a function of time 0..1 (Newton steps, then bisection). */
export function bezier(x1: number, y1: number, x2: number, y2: number): (t: number) => number {
  const cx = 3 * x1;
  const bx = 3 * (x2 - x1) - cx;
  const ax = 1 - cx - bx;
  const cy = 3 * y1;
  const by = 3 * (y2 - y1) - cy;
  const ay = 1 - cy - by;
  const sx = (u: number) => ((ax * u + bx) * u + cx) * u;
  const sy = (u: number) => ((ay * u + by) * u + cy) * u;
  const dx = (u: number) => (3 * ax * u + 2 * bx) * u + cx;
  return (t: number) => {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    let u = t;
    for (let i = 0; i < 8; i++) {
      const e = sx(u) - t;
      if (Math.abs(e) < 1e-6) return sy(u);
      const d = dx(u);
      if (Math.abs(d) < 1e-6) break;
      u -= e / d;
    }
    let lo = 0;
    let hi = 1;
    u = t;
    for (let i = 0; i < 30; i++) {
      const v = sx(u);
      if (Math.abs(v - t) < 1e-6) break;
      if (v < t) lo = u;
      else hi = u;
      u = (lo + hi) / 2;
    }
    return sy(u);
  };
}

/** `EASE_OUT` as a function, for Svelte transitions. */
export const easeOut = bezier(0.2, 0, 0, 1);

type Move = { x?: number; y?: number; duration?: number; delay?: number; still?: boolean };

function move(o: Move, x: number, y: number, ms: number): TransitionConfig {
  return {
    delay: o.delay ?? 0,
    duration: motionMs(o.duration ?? ms, o.still ?? reducedMotion()),
    easing: easeOut,
    css: (t, u) => `opacity: ${t}; transform: translate(${u * x}px, ${u * y}px);`,
  };
}

/** A status word, a message or a card: fades in rising a few px (out: the reverse). */
export function rise(_node: Element, o: Move = {}): TransitionConfig {
  return move(o, o.x ?? 0, o.y ?? 4, MOTION.base);
}

/** Keyframes of a tab's content coming in: from a little faded and `dx` px to the side. */
export function swapFrames(dx: number): Keyframe[] {
  return [
    { opacity: 0.35, transform: `translateX(${dx}px)` },
    { opacity: 1, transform: 'translateX(0px)' },
  ];
}

/**
 * A tab's or a screen's content replaced in place (no remount): it fades up and slides a few px in
 * from the side it came from (`dir` 1: from the right, -1: from the left, 0: in place). A new swap
 * during one cancels it and starts again, so nothing queues. Web Animations on opacity and
 * transform: the compositor's, and gone when it ends (no `will-change` left behind).
 */
export function swapIn(el: Element | null, dir: -1 | 0 | 1 = 0, still = reducedMotion()): void {
  if (!el || still || typeof (el as HTMLElement).animate !== 'function') return;
  for (const a of el.getAnimations()) if (a.id === 'shell-swap') a.cancel();
  const run = (el as HTMLElement).animate(swapFrames(dir * 12), { duration: MOTION.base, easing: EASE_OUT });
  run.id = 'shell-swap';
}

/** Anything going: back to its edge by `x` / `y` px (none: in place) while it fades, 180 ms. */
export function leave(_node: Element, o: Move = {}): TransitionConfig {
  return move(o, o.x ?? 0, o.y ?? 0, MOTION.leave);
}

/** A drawer, a bar or a banner: slides in from its edge by `x` / `y` px and fades. */
export function slide(_node: Element, o: Move = {}): TransitionConfig {
  return move(o, o.x ?? 0, o.y ?? 0, MOTION.slow);
}
