// Setup's suggestions: which ready-made cockpit for the page and for each screen.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ACTIVITIES, cockpitsFor, mainCockpit, screenSuggestions } from '../src/components/wizard/suggest.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { DESK, LEFT, MAIN, RIGHT, STRIP, mon } from './_desk.ts';

const by = (list: ReturnType<typeof screenSuggestions>) => Object.fromEntries(list.map((s) => [s.monitor.name, s.screen.replace('builtin-design-', '')]));

test('every suggested cockpit is a ready-made one', () => {
  const ids = new Set<string>(BUILTIN_DESIGNS.map((b) => b.design.id));
  for (const a of ACTIVITIES) {
    assert.equal(mainCockpit(a.id), cockpitsFor(a.id)[0]);
    for (const id of [...cockpitsFor(a.id), ...screenSuggestions([...DESK, mon('DESK', 9000, 0, 1024, 768)], a.id).map((s) => s.screen)]) assert.ok(ids.has(id), id);
  }
});

test('the desk: the strip, and an upright screen on each side', () => {
  const all = screenSuggestions(DESK, 'all');
  assert.deepEqual(all.map((s) => s.monitor), [LEFT, STRIP, RIGHT], 'left to right, without the main one');
  assert.deepEqual(by(all), { STRIP: 'dashboard', LEFT: 'dashboard-phone', RIGHT: 'systems' });
  assert.deepEqual(by(screenSuggestions(DESK, 'combat')), { STRIP: 'combat', LEFT: 'dashboard-phone', RIGHT: 'pilot-essentials' });
  assert.equal(all.find((s) => s.monitor === STRIP)!.why, 'made for a wide strip');
  assert.equal(all.find((s) => s.monitor === LEFT)!.why, 'fits an upright screen');
  assert.equal(all.find((s) => s.monitor === RIGHT)!.why, 'for a bit of everything');
  assert.ok(all.every((s) => s.use && s.mode === 'fullscreen'));
});

test('a plain second screen gets the activity, a small 4:3 one the MFD, and a fourth stays unticked', () => {
  const wide = (n: number) => mon(`W${n}`, 5248 + n * 1920, 0, 1920, 1080);
  assert.deepEqual(by(screenSuggestions([MAIN, wide(0)], 'mining')), { W0: 'mining' });
  assert.deepEqual(by(screenSuggestions([MAIN, mon('MFD', 0, 0, 1024, 768)], 'foot')), { MFD: 'tactical-mfd' });
  const four = screenSuggestions([MAIN, wide(0), wide(1), wide(2), wide(3)], 'flying');
  assert.deepEqual(four.map((s) => s.use), [true, true, true, false]);
  assert.equal(new Set(four.map((s) => s.screen)).size, 4);
  assert.deepEqual(screenSuggestions([MAIN], 'all'), []);
  assert.deepEqual(screenSuggestions([], 'all'), []);
});
