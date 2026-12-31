// Setup's screen map: to scale, numbered, and where each screen sits in words.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { layout, mainOf, placeWord, screenLabel, screenNumber, shortScreen } from '../src/components/wizard/monitorMap.ts';
import { DESK, LEFT, MAIN, RIGHT, STRIP, mon } from './_desk.ts';

test('the main screen is 1, then left to right and top to bottom', () => {
  assert.deepEqual([MAIN, LEFT, STRIP, RIGHT].map((m) => screenNumber(DESK, m)), [1, 2, 3, 4]);
  const a = mon('A', 0, 0, 100, 100);
  const b = mon('B', 0, 100, 100, 100);
  assert.equal(mainOf([b, a]), a, 'none marked: the one at the origin');
  assert.equal(screenNumber([b, a], b), 2);
  assert.equal(mainOf([]), null);
});

test('fits the box to one scale, in the middle, in place', () => {
  const r = layout(DESK, 420, 190);
  const k = r[0]!.w / MAIN.width;
  for (const x of r) {
    assert.ok(Math.abs(x.w / x.monitor.width - k) < 1e-9 && Math.abs(x.h / x.monitor.height - k) < 1e-9);
    assert.ok(x.x >= -1e-9 && x.y >= -1e-9 && x.x + x.w <= 420 + 1e-9 && x.y + x.h <= 190 + 1e-9);
  }
  assert.deepEqual(r.map((x) => [x.n, x.main]), [[1, true], [2, false], [3, false], [4, false]]);
  const at = (m: typeof MAIN) => r.find((x) => x.monitor === m)!;
  assert.ok(at(STRIP).y + at(STRIP).h <= at(MAIN).y + 1e-9 && at(LEFT).x < at(MAIN).x && at(RIGHT).x > at(MAIN).x);
  assert.deepEqual(layout([], 420, 190), []);
  assert.deepEqual(layout([mon('Z', 0, 0, 0, 0)], 420, 190), []);
});

test('says where a screen sits', () => {
  assert.equal(placeWord(MAIN, MAIN), 'Main screen');
  assert.equal(placeWord(LEFT, MAIN), 'Left of the main screen');
  assert.equal(placeWord(RIGHT, MAIN), 'Right of the main screen');
  assert.equal(placeWord(STRIP, MAIN), 'Above the main screen');
  assert.equal(placeWord(mon('U', 1152, 2448, 1920, 1080), MAIN), 'Below the main screen');
  assert.equal(screenLabel(DESK, STRIP), 'Screen 3: above the main screen, 2560 x 720, STRIP');
  const unnamed = { ...MAIN, name: null };
  assert.equal(screenLabel([unnamed], unnamed), 'Screen 1: main screen, 4096 x 1728');
  const path = { ...STRIP, name: '\\\\.\\DISPLAY4' };
  assert.equal(screenLabel([MAIN, path], path), 'Screen 2: above the main screen, 2560 x 720', 'a Windows device path is never shown');
  assert.equal(screenLabel([MAIN, path], { ...path, model: 'XENEON EDGE' }).endsWith(', XENEON EDGE'), true);
  assert.equal(shortScreen(DESK, MAIN), 'the main screen');
  assert.equal(shortScreen(DESK, RIGHT), 'screen 4');
});
