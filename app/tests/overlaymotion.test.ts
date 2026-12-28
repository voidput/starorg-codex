// The stream overlay's motion (lib/overlay/motion.ts, docs/plans/specs/obs-overlay.md "Motion"):
// a part fades in only once the overlay has settled, nothing moves with anim=off, a leaving alert
// card leaves from where it was, and the stack re-flows by translate.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ALERT_IN_MS, ALERT_OUT_MS, HIT_GAP_MS, MOVE_MS, PART_MS, alertCard, alertMove, gateHits, part, settledAt, stillAt } from '../src/lib/overlay/motion.ts';
import { MOTION } from '../src/lib/motion.ts';

/** A stand-in element: which ancestors match, and its computed transform. */
const node = (match: string[], transform = 'none') => {
  const el = { closest: (sel: string) => (match.includes(sel) ? {} : null) } as unknown as Element;
  (globalThis as { getComputedStyle?: unknown }).getComputedStyle = () => ({ transform });
  return el;
};
const SETTLED = '[data-settled]';
const OFF = "[data-anim='off']";

test('durations stay short (120-250 ms), from the one vocabulary (ui-ux-redesign.md 3.4)', () => {
  for (const ms of [PART_MS, ALERT_IN_MS, ALERT_OUT_MS, MOVE_MS]) assert.ok(ms >= 120 && ms <= 250, String(ms));
  assert.equal(ALERT_IN_MS, MOTION.slow, 'a card coming in: a message cross-fade');
  assert.equal(ALERT_OUT_MS, MOTION.leave);
  assert.equal(MOVE_MS, MOTION.base);
  const css = readFileSync(new URL('../src/overlay.css', import.meta.url), 'utf8');
  for (const [k, v] of [['--ov-fast', '120ms'], ['--ov-ease', 'cubic-bezier\\(0\\.2, 0, 0, 1\\)'], ['--ov-move', '200ms'], ['--ov-follow', 'linear'], ['--ov-tick', '160ms'], ['--ov-step', 'steps\\(3, end\\)'], ['--ov-leave', '180ms'], ['--ov-flash', '700ms'], ['--ov-pulse', '1\\.4s']]) assert.match(css, new RegExp(`${k}: ${v};`), k);
  // A level on transform slides evenly; a dash steps; pulses run three beats and stop.
  assert.doesNotMatch(css, /transition: transform var\(--ov-move\) var\(--ov-ease\)/);
  assert.match(css, /stroke-dasharray var\(--ov-tick\) var\(--ov-step\)/);
  for (const m of css.matchAll(/animation: (ov-crit|ovg-pulse)[^;]*;/g)) assert.match(m[0], /var\(--ov-pulse\) ease-in-out 3;/);
  assert.match(readFileSync(new URL('../src/components/designer/ArrangeLayer.svelte', import.meta.url), 'utf8'), /--arr-ease: cubic-bezier\(0\.2, 0, 0, 1\);/);
});

test('a shield face flashes for a hit at most once in 2 s', () => {
  let last: number[] = [];
  const at = (hit: boolean[], now: number) => {
    const g = gateHits(hit, last, now);
    last = g.last;
    return g.flash;
  };
  assert.equal(HIT_GAP_MS, 2000);
  assert.deepEqual(at([true, false, false, false], 0), [true, false, false, false]);
  // The same face again 0.5 s later: no second flash; another face does flash.
  assert.deepEqual(at([true, true, false, false], 500), [false, true, false, false]);
  assert.deepEqual(at([true, false, false, false], 1999), [false, false, false, false]);
  assert.deepEqual(at([true, false, false, false], 2000), [true, false, false, false]);
  // A face that did not drop never flashes, however long ago its last one was.
  assert.deepEqual(at([false, false, false, false], 9000), [false, false, false, false]);
});

test('a part: no entrance before the overlay settled, none with anim=off, a fade once settled', () => {
  assert.equal(settledAt(node([])), false);
  assert.equal(part(node([])).duration, 0, 'page opening: at once');
  assert.equal(stillAt(node([SETTLED, OFF])), true);
  assert.equal(part(node([SETTLED, OFF])).duration, 0, 'anim=off: at once');
  const c = part(node([SETTLED]));
  assert.equal(c.duration, PART_MS);
  assert.match(c.css!(0.5, 0.5), /^opacity: 0\.5; transform: translateY\(2\.00px\)$/);
  assert.match(part(node([SETTLED]), { y: 0 }).css!(1, 0), /translateY\(0\.00px\)/);
});

test('an alert card: still with anim=off, no entrance before the overlay settled, a leaving card drifts on top of where it was', () => {
  assert.equal(alertCard(node([SETTLED, OFF]), { x: -24 }).duration, 0);
  assert.equal(alertCard(node([]), { x: -24 }).duration, 0, 'page opening: at once');
  const inn = alertCard(node([SETTLED]), { x: -24 });
  assert.equal(inn.duration, ALERT_IN_MS);
  // Coming in it is drawn over the cards it pushes aside (z-index 1), never under them.
  assert.equal(inn.css!(0, 1), 'opacity: 0; transform: translate(-24.00px, 0.00px); z-index: 1');
  // A card dropped while it was still coming in leaves from there, not from its place.
  const out = alertCard(node([], 'matrix(1, 0, 0, 1, -12, 0)'), { x: -8, duration: ALERT_OUT_MS, leave: true });
  assert.equal(out.duration, ALERT_OUT_MS, 'leaving moves even before the overlay settled');
  assert.equal(out.css!(0.5, 0.5), 'opacity: 0.500; transform: matrix(1, 0, 0, 1, -12, 0) translate(-4.00px, 0.00px)');
  assert.equal(alertCard(node([OFF], 'none'), { x: -8, leave: true }).duration, 0);
});

test("the stack's re-flow moves by translate (it adds to a card's entrance), and not at all with anim=off", () => {
  const r = (left: number, top: number) => ({ left, top }) as DOMRect;
  const m = alertMove(node([]), { from: r(76, 10), to: r(76, 70) });
  assert.equal(m.duration, MOVE_MS);
  assert.equal(m.css!(0, 1), 'translate: 0.00px -60.00px');
  assert.equal(m.css!(1, 0), 'translate: 0.00px 0.00px');
  assert.doesNotMatch(m.css!(0.5, 0.5), /transform/);
  assert.equal(alertMove(node([OFF]), { from: r(0, 0), to: r(0, 60) }).duration, 0);
  assert.equal(alertMove(node([]), { from: r(0, 60), to: r(0, 60) }).duration, 0);
});
