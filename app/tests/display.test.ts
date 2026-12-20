// The telemetry display window (src/lib/display.ts; docs/plans/specs/telemetry-display-window.md):
// the window query, pages, remembered geometry, orientation and zoom, plus source checks of the
// touch rules. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DISPLAY_LABEL, DISPLAY_PAGES, isDisplayWindow, orientationOf, pageAt, parseGeometry, parsePage, stepPage, windowLabel, zoomFor } from '../src/lib/display.ts';

test('the display window is picked by ?window=display only', () => {
  assert.equal(isDisplayWindow('?window=display'), true);
  assert.equal(isDisplayWindow('?backend=mock&window=display&theme=dark'), true);
  assert.equal(isDisplayWindow(''), false);
  assert.equal(isDisplayWindow('?window=main'), false);
  assert.equal(isDisplayWindow('?screen=telemetry'), false);
  assert.equal(windowLabel('?window=display'), DISPLAY_LABEL);
  assert.equal(windowLabel('?screen=telemetry'), 'main');
});

test('pages: a remembered one, else the cockpit; steps stop at the ends', () => {
  assert.deepEqual([...DISPLAY_PAGES], ['cockpit', 'missions', 'session']);
  assert.equal(parsePage('session'), 'session');
  assert.equal(parsePage(null), 'cockpit');
  assert.equal(parsePage('__proto__'), 'cockpit');
  assert.equal(stepPage('cockpit', 1), 'missions');
  assert.equal(stepPage('session', 1), 'session');
  assert.equal(stepPage('cockpit', -1), 'cockpit');
  assert.equal(stepPage('missions', -9), 'cockpit');
  assert.equal(stepPage('cockpit', 99), 'session');
  assert.equal(pageAt(0, 1707), 'cockpit');
  assert.equal(pageAt(1707, 1707), 'missions');
  assert.equal(pageAt(1707 * 2 - 10, 1707), 'session');
  assert.equal(pageAt(99999, 1707), 'session');
  assert.equal(pageAt(500, 0), 'cockpit');
  assert.equal(pageAt(Number.NaN, 1707), 'cockpit');
});

test('remembered geometry: finite numbers in range, else nothing', () => {
  assert.deepEqual(parseGeometry('{"width":2560,"height":720,"x":1920,"y":1080,"fullscreen":true,"monitor":"MOCK-EDGE"}'), {
    width: 2560,
    height: 720,
    x: 1920,
    y: 1080,
    fullscreen: true,
    monitor: 'MOCK-EDGE',
  });
  // Wayland: no position known.
  assert.deepEqual(parseGeometry('{"width":1280,"height":360,"x":null,"y":null,"fullscreen":false,"monitor":null}'), { width: 1280, height: 360, x: null, y: null, fullscreen: false, monitor: null });
  assert.equal(parseGeometry(null), null);
  assert.equal(parseGeometry(''), null);
  assert.equal(parseGeometry('not json'), null);
  assert.equal(parseGeometry('[]'), null);
  assert.equal(parseGeometry('{"width":100,"height":720}'), null, 'too narrow');
  assert.equal(parseGeometry('{"width":2560,"height":99999}'), null, 'too tall');
  assert.equal(parseGeometry('{"width":"2560","height":720}'), null, 'not a number');
  assert.equal(parseGeometry('{"width":1e999,"height":720}'), null, 'not finite');
  const odd = parseGeometry('{"width":1280.4,"height":360.6,"x":5,"fullscreen":"yes","monitor":""}');
  assert.deepEqual(odd, { width: 1280, height: 361, x: null, y: null, fullscreen: false, monitor: null }, 'half a position is none');
});

test('orientation and the webview zoom from the short side', () => {
  assert.equal(orientationOf(2560, 720), 'landscape');
  assert.equal(orientationOf(720, 2560), 'portrait');
  assert.equal(orientationOf(800, 800), 'landscape');
  assert.equal(zoomFor(2560, 720), 1.5);
  assert.equal(zoomFor(720, 2560), 1.5);
  assert.equal(zoomFor(1920, 540), 1.15);
  assert.equal(zoomFor(1280, 360), 1);
  assert.equal(zoomFor(640, 240), 1, 'never below 1');
  assert.equal(zoomFor(7680, 4320), 3, 'never above 3');
  assert.equal(zoomFor(0, 0), 1);
});
