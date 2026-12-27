// Sidebar width: the stored value checked, its limits in windows of different widths, and the
// separator's keys (lib/sidebarWidth.ts).
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PAGE_MIN, SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN, SIDEBAR_STEP, SIDEBAR_STEP_BIG, clampWidth, keyWidth, maxWidthFor, parseSidebar } from '../src/lib/sidebarWidth.ts';

test('the default sits inside the limits', () => {
  assert.ok(SIDEBAR_MIN <= SIDEBAR_DEFAULT && SIDEBAR_DEFAULT <= SIDEBAR_MAX);
});

test('stored value: a good one is kept, junk reads as the default width and expanded', () => {
  assert.deepEqual(parseSidebar(JSON.stringify({ w: 260, collapsed: true })), { w: 260, collapsed: true });
  assert.deepEqual(parseSidebar(JSON.stringify({ w: 250.6, collapsed: false })), { w: 251, collapsed: false });
  for (const raw of [null, '', 'not json', 'null', '[]', '42', '"x"', '{"w":"300"}', '{"w":1e9}', '{"w":20}', '{"w":null}', '{"collapsed":"yes"}']) {
    const r = parseSidebar(raw);
    assert.equal(r.w, SIDEBAR_DEFAULT, String(raw));
    assert.equal(r.collapsed, false, String(raw));
  }
  // A width from before the limits changed (an older maximum) is out of range: the default.
  assert.equal(parseSidebar('{"w":470,"collapsed":false}').w, SIDEBAR_DEFAULT);
  assert.equal(parseSidebar('{"w":168}').w, SIDEBAR_DEFAULT);
});

test('maximum: the absolute cap in a wide window, 40% or the page minimum in narrower ones, never under the minimum', () => {
  assert.equal(maxWidthFor(2560), SIDEBAR_MAX);
  assert.equal(maxWidthFor(1500), SIDEBAR_MAX);
  assert.equal(maxWidthFor(900), 340); // 900 - 560 < 900 * 0.4
  assert.equal(maxWidthFor(800), 240);
  assert.equal(maxWidthFor(768), 208);
  assert.equal(maxWidthFor(600), SIDEBAR_MIN);
  assert.equal(maxWidthFor(Number.NaN), SIDEBAR_MAX);
  for (const vw of [800, 1000, 1200, 1500]) assert.ok(vw - maxWidthFor(vw) >= PAGE_MIN, `page keeps ${PAGE_MIN} px at ${vw}`);
});

test('clamp: within the window limits, whole px; the stored value is untouched (pure)', () => {
  assert.equal(clampWidth(300, 1500), 300);
  assert.equal(clampWidth(100, 1500), SIDEBAR_MIN);
  assert.equal(clampWidth(999, 1500), SIDEBAR_MAX);
  assert.equal(clampWidth(300, 800), 240);
  assert.equal(clampWidth(200.4, 1500), 200);
  assert.equal(clampWidth(Number.NaN, 1500), SIDEBAR_DEFAULT);
});

test('keys: arrows step (Shift bigger), Home and End go to the ends, others do nothing', () => {
  assert.equal(keyWidth('ArrowRight', false, 208, 1500), 208 + SIDEBAR_STEP);
  assert.equal(keyWidth('ArrowLeft', false, 208, 1500), 208 - SIDEBAR_STEP);
  assert.equal(keyWidth('ArrowRight', true, 208, 1500), 208 + SIDEBAR_STEP_BIG);
  assert.equal(keyWidth('ArrowLeft', false, SIDEBAR_MIN, 1500), SIDEBAR_MIN);
  assert.equal(keyWidth('ArrowRight', false, SIDEBAR_MAX, 1500), SIDEBAR_MAX);
  assert.equal(keyWidth('Home', false, 300, 1500), SIDEBAR_MIN);
  assert.equal(keyWidth('End', false, 200, 1500), SIDEBAR_MAX);
  assert.equal(keyWidth('End', false, 200, 800), 240);
  assert.equal(keyWidth('ArrowRight', false, 232, 800), 240);
  assert.equal(keyWidth('ArrowUp', false, 208, 1500), null);
  assert.equal(keyWidth('a', false, 208, 1500), null);
});
