// Settings → Appearance → Interface size (src/lib/uiscale.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_UI_SCALE, isUiScale, normalizeUiScale, stepUiScale, UI_SCALES, uiScaleLabel, zoomKey, zoomTarget } from '../src/lib/uiscale.ts';

test('the steps match Rust (UI_SCALES in contract/types.rs) and 100 is the default', () => {
  assert.deepEqual([...UI_SCALES], [80, 90, 100, 110, 125, 150, 175, 200]);
  assert.equal(DEFAULT_UI_SCALE, 100);
  assert.equal(uiScaleLabel(125), '125%');
});

test('only the steps are valid; anything else reads as 100', () => {
  for (const p of UI_SCALES) {
    assert.ok(isUiScale(p));
    assert.equal(normalizeUiScale(p), p);
  }
  for (const v of [undefined, null, '125', 0, 79, 120, 130, 201, 1.25, Number.NaN, Infinity]) {
    assert.ok(!isUiScale(v), String(v));
    assert.equal(normalizeUiScale(v), 100, String(v));
  }
});

test('stepping walks the list and stops at both ends', () => {
  assert.equal(stepUiScale(100, 1), 110);
  assert.equal(stepUiScale(110, 1), 125);
  assert.equal(stepUiScale(175, 1), 200);
  assert.equal(stepUiScale(200, 1), 200);
  assert.equal(stepUiScale(100, -1), 90);
  assert.equal(stepUiScale(90, -1), 80);
  assert.equal(stepUiScale(80, -1), 80);
  // Off the list (an older or hand-edited value): to the next step in that direction.
  assert.equal(stepUiScale(130, 1), 150);
  assert.equal(stepUiScale(130, -1), 125);
  assert.equal(stepUiScale(500, -1), 200);
  assert.equal(stepUiScale(10, 1), 80);
  assert.equal(stepUiScale(undefined, 1), 110);
  assert.equal(stepUiScale(Number.NaN, -1), 90);
});

test('a full walk up and down visits every step once', () => {
  const up = [80];
  while (up[up.length - 1] !== 200) up.push(stepUiScale(up[up.length - 1], 1));
  assert.deepEqual(up, [...UI_SCALES]);
  const down = [200];
  while (down[down.length - 1] !== 80) down.push(stepUiScale(down[down.length - 1], -1));
  assert.deepEqual(down, [...UI_SCALES].reverse());
});

const k = (key: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; code: string }> = {}) => ({
  key,
  code: mods.code ?? '',
  ctrlKey: mods.ctrlKey ?? true,
  metaKey: mods.metaKey ?? false,
  altKey: mods.altKey ?? false,
});

test('Ctrl/Cmd with = + - _ 0 are the zoom keys; Alt+0 and plain keys are not', () => {
  assert.equal(zoomKey(k('=')), 'in');
  assert.equal(zoomKey(k('+')), 'in');
  assert.equal(zoomKey(k('+', { code: 'NumpadAdd' })), 'in');
  assert.equal(zoomKey(k('-')), 'out');
  assert.equal(zoomKey(k('_')), 'out');
  assert.equal(zoomKey(k('-', { code: 'NumpadSubtract' })), 'out');
  assert.equal(zoomKey(k('0')), 'reset');
  assert.equal(zoomKey(k('=', { ctrlKey: false, metaKey: true })), 'in');
  assert.equal(zoomKey(k('0', { ctrlKey: false })), null);
  assert.equal(zoomKey(k('0', { altKey: true, ctrlKey: false })), null);
  assert.equal(zoomKey(k('0', { altKey: true })), null);
  assert.equal(zoomKey(k('k')), null);
  assert.equal(zoomKey(k('1')), null);
});

test('zoom targets: in and out step, reset is 100', () => {
  assert.equal(zoomTarget(100, 'in'), 110);
  assert.equal(zoomTarget(100, 'out'), 90);
  assert.equal(zoomTarget(175, 'reset'), 100);
  assert.equal(zoomTarget(200, 'in'), 200);
});
