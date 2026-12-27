// Shell motion (src/lib/motion.ts; docs/plans/specs/ui-ux-redesign.md 3.4): the timings match the
// panels' `--panel-*` and app.css's `--motion-*`, every move is 250 ms or less and none under
// reduce motion, the ease-out curve starts at 0, ends at 1 and never overshoots (no bounce), and
// the transitions write opacity and transform only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { EASE_OUT, MOTION, bezier, easeOut, leave, motionMs, rise, slide, swapFrames, swapIn } from '../src/lib/motion.ts';

const css = readFileSync(new URL('../src/app.css', import.meta.url), 'utf8');

test('motion: the timings are the panels\' and app.css\'s, 250 ms at most', () => {
  assert.deepEqual(MOTION, { fast: 120, base: 200, slow: 240, leave: 180 });
  for (const [k, v] of Object.entries(MOTION)) {
    assert.ok(v >= 120 && v <= 250, k);
    assert.match(css, new RegExp(`--motion-${k}: ${v}ms;`), `app.css --motion-${k}`);
  }
  assert.equal(EASE_OUT, 'cubic-bezier(0.2, 0, 0, 1)');
  assert.match(css, /--motion-ease: cubic-bezier\(0\.2, 0, 0, 1\);/);
});

test('motion: reduce motion zeroes every timing in app.css', () => {
  const block = css.slice(css.indexOf('@media (prefers-reduced-motion: reduce) {\n  :root {'));
  assert.ok(block.length > 0, 'a reduced-motion :root block');
  for (const k of Object.keys(MOTION)) assert.match(block.slice(0, 200), new RegExp(`--motion-${k}: 0ms;`));
});

test('motion: motionMs is 0 when still, clamps to 250 ms, never negative', () => {
  assert.equal(motionMs(200, true), 0);
  assert.equal(motionMs(200, false), 200);
  assert.equal(motionMs(900, false), 250);
  assert.equal(motionMs(-5, false), 0);
  assert.equal(motionMs(Number.NaN, false), 0);
});

test('motion: the ease-out curve runs 0 to 1, rises monotonically and never overshoots', () => {
  assert.equal(easeOut(0), 0);
  assert.equal(easeOut(1), 1);
  let last = 0;
  for (let i = 1; i <= 100; i++) {
    const v = easeOut(i / 100);
    assert.ok(v >= last - 1e-9, `monotonic at ${i}`);
    assert.ok(v <= 1 + 1e-9, `no overshoot at ${i}`);
    last = v;
  }
  // Fast out: well past half way at a quarter of the time.
  assert.ok(easeOut(0.25) > 0.5);
  // A linear curve stays linear.
  const lin = bezier(0.25, 0.25, 0.75, 0.75);
  for (const t of [0.1, 0.5, 0.9]) assert.ok(Math.abs(lin(t) - t) < 1e-3);
});

test('motion: a swap fades up and slides from its side, opacity and transform only, never from empty', () => {
  const f = swapFrames(12);
  assert.equal(f.length, 2);
  for (const k of f) assert.deepEqual(Object.keys(k).sort(), ['opacity', 'transform']);
  assert.ok((f[0]!.opacity as number) > 0, 'the old frame never blinks to nothing');
  assert.equal(f[1]!.opacity, 1);
  assert.equal(f[1]!.transform, 'translateX(0px)');
  assert.equal(swapFrames(-12)[0]!.transform, 'translateX(-12px)');
  // Still or no element: nothing runs (no throw).
  swapIn(null, 1);
  let ran = 0;
  const el = { animate: () => ((ran += 1), { id: '' }), getAnimations: () => [] } as unknown as Element;
  swapIn(el, 1, true);
  assert.equal(ran, 0);
  swapIn(el, 1, false);
  assert.equal(ran, 1);
  // A second swap cancels the first, so nothing queues.
  let cancelled = 0;
  const busy = { animate: () => ({ id: '' }), getAnimations: () => [{ id: 'shell-swap', cancel: () => (cancelled += 1) }] } as unknown as Element;
  swapIn(busy, 0, false);
  assert.equal(cancelled, 1);
});

test('motion: rise and slide write opacity and transform only, and nothing when still', () => {
  const node = {} as Element;
  for (const cfg of [rise(node, {}), rise(node, { y: -6 }), slide(node, { x: 24 }), slide(node, { y: -12 }), leave(node, { y: -8 })]) {
    assert.ok(cfg.duration && cfg.duration > 0 && cfg.duration <= 250);
    const mid = cfg.css!(0.5, 0.5);
    const props = mid
      .split(';')
      .map((s) => s.split(':')[0]!.trim())
      .filter(Boolean);
    assert.deepEqual([...new Set(props)].sort(), ['opacity', 'transform']);
    assert.match(cfg.css!(1, 0), /opacity: 1;.*translate\(0px, 0px\)/);
  }
  assert.equal(rise(node, { still: true }).duration, 0);
  assert.equal(slide(node, { x: 10, still: true }).duration, 0);
  assert.equal(leave(node, {}).duration, 180);
});
