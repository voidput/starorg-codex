// The stream overlay's motion (lib/overlay/motion.ts, docs/plans/specs/obs-overlay.md "Motion"):
// a part fades in only once the overlay has settled, nothing moves with anim=off, and a leaving
// alert card keeps the transform that holds it in place.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ALERT_IN_MS, ALERT_OUT_MS, PART_MS, alertCard, part, settledAt, stillAt } from '../src/lib/overlay/motion.ts';

/** A stand-in element: which ancestors match, and its computed transform. */
const node = (match: string[], transform = 'none') => {
  const el = { closest: (sel: string) => (match.includes(sel) ? {} : null) } as unknown as Element;
  (globalThis as { getComputedStyle?: unknown }).getComputedStyle = () => ({ transform });
  return el;
};
const SETTLED = '[data-settled]';
const OFF = "[data-anim='off']";

test('durations stay short (120-250 ms)', () => {
  for (const ms of [PART_MS, ALERT_IN_MS, ALERT_OUT_MS]) assert.ok(ms >= 120 && ms <= 250, String(ms));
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

test('an alert card: still with anim=off, and a leaving card drifts on top of the transform that holds it', () => {
  assert.equal(alertCard(node([OFF]), { x: -24 }).duration, 0);
  const inn = alertCard(node([]), { x: -24 });
  assert.equal(inn.duration, ALERT_IN_MS);
  assert.equal(inn.css!(0, 1), 'opacity: 0; transform: translate(-24.00px, 0.00px)');
  const out = alertCard(node([], 'matrix(1, 0, 0, 1, 0, 54)'), { x: -8, duration: ALERT_OUT_MS });
  assert.equal(out.css!(0.5, 0.5), 'opacity: 0.5; transform: matrix(1, 0, 0, 1, 0, 54) translate(-4.00px, 0.00px)');
});
