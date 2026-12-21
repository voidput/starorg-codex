// The telemetry display window (src/lib/display.ts; docs/plans/specs/telemetry-display-window.md):
// the window query, pages, remembered geometry, orientation and zoom, plus source checks of the
// touch rules. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DISPLAY_LABEL, DISPLAY_PAGES, isDisplayWindow, joinStep, orientationOf, pageAt, parseGeometry, parsePage, stepPage, windowLabel, zoomFor } from '../src/lib/display.ts';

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

test('the zoom rule is the same in Rust', () => {
  const rs = readFileSync(new URL('../src-tauri/src/display.rs', import.meta.url), 'utf8');
  assert.match(rs, /\/ 480\.0\)\.clamp\(1\.0, 3\.0\)/);
  assert.match(rs, /\* 20\.0\)\.round\(\) \/ 20\.0/);
});

test('the display joins the main window\'s stream once per channel and never starts one itself', () => {
  const ptu = { install: 'inst-mock', channel: 'PTU' };
  const live = { install: 'inst-mock', channel: 'LIVE' };
  // Opened while the main window streams PTU: join it.
  let s = joinStep('', ptu);
  assert.deepEqual(s, { joined: 'inst-mock/PTU', join: ptu });
  // The same channel again (a status re-read): no second start.
  s = joinStep(s.joined, { ...ptu });
  assert.deepEqual(s, { joined: 'inst-mock/PTU', join: null });
  // The main window switches channel: follow it.
  s = joinStep(s.joined, live);
  assert.deepEqual(s, { joined: 'inst-mock/LIVE', join: live });
  // A Stop or a replay (no stream): nothing started, and the channel is forgotten...
  s = joinStep(s.joined, null);
  assert.deepEqual(s, { joined: '', join: null });
  assert.deepEqual(joinStep('', undefined), { joined: '', join: null });
  // ...so a later start of the same channel is joined again.
  assert.deepEqual(joinStep(s.joined, live), { joined: 'inst-mock/LIVE', join: live });
});

test('the display root: touch rules, keys, no context menu, quiet alerts', () => {
  // The root and the pages it shares with LAN view's paired page (DisplayShell.svelte).
  const src = readFileSync(new URL('../src/DisplayApp.svelte', import.meta.url), 'utf8') + readFileSync(new URL('../src/components/telemetry/display/DisplayShell.svelte', import.meta.url), 'utf8');
  assert.match(src, /oncontextmenu=\{noMenu\}/);
  assert.match(src, /document\.addEventListener\('contextmenu', noMenu\)/);
  assert.match(src, /min-height: 44px;\s*min-width: 44px;/);
  assert.match(src, /gap: max\(8px/);
  assert.match(src, /user-select: none;/);
  assert.match(src, /-webkit-touch-callout: none;/);
  assert.match(src, /e\.key === 'F11'/);
  assert.match(src, /e\.key === 'Escape' && fullscreen/);
  assert.match(src, /telemetry\.quietAlerts = true/);
  assert.match(src, /autoStart: false/);
  assert.match(src, /onDestroy\([\s\S]*void telemetry\.release\(\)/);
  // No Stop of its own: the cockpit's Start (startFresh, shown while the stream does not read)
  // is the one control that restarts the stream, as in the main window.
  assert.doesNotMatch(src, /telemetry\.stop\(/);
  assert.match(src, /onstart=\{\(\) => void v\.startFresh\(\)\}/);
  // It takes the stream's events from the start (a replay the main window plays), and joins by joinStep.
  assert.match(src, /onMount\([\s\S]*telemetry\.follow\(\);/);
  assert.match(src, /joinStep\(joined, st\?\.streaming\)/);
  const store = readFileSync(new URL('../src/lib/stores/telemetry.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /follow\(\): void \{\s*this\.followOthers\(\);\s*this\.listen\(\);/);
});

test('main.ts picks the root by the query; the display has no relay, sidebar or other screen', () => {
  const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8');
  assert.match(main, /isDisplayWindow\(window\.location\.search\) \? import\('\.\/DisplayApp\.svelte'\) : import\('\.\/App\.svelte'\)/);
  const files = ['../src/DisplayApp.svelte', '../src/components/telemetry/display/DisplayBar.svelte', '../src/components/telemetry/display/DisplayPages.svelte', '../src/components/telemetry/display/DisplayShell.svelte'];
  for (const f of files) {
    const src = readFileSync(new URL(f, import.meta.url), 'utf8');
    assert.doesNotMatch(src, /Relay|relay\.svelte|lib\/relay/, `${f} imports no relay code`);
    assert.doesNotMatch(src, /Sidebar|CommandPalette|screens\//, `${f} mounts no main-window shell`);
  }
});

test('the bar and pages: labelled controls, tabs pattern, swipe strip', () => {
  const bar = readFileSync(new URL('../src/components/telemetry/display/DisplayBar.svelte', import.meta.url), 'utf8');
  assert.match(bar, /role="tablist"/);
  assert.match(bar, /aria-selected=\{page === p\}/);
  assert.match(bar, /'ArrowRight'[\s\S]*'ArrowLeft'[\s\S]*'Home'[\s\S]*'End'/);
  assert.match(bar, /Exit fullscreen/);
  assert.match(bar, /<X class="size-5" aria-hidden="true" \/> Close/);
  assert.match(bar, /onpointerdown=\{onDown\}/);
  assert.match(bar, /data-tauri-drag-region/);
  const pages = readFileSync(new URL('../src/components/telemetry/display/DisplayPages.svelte', import.meta.url), 'utf8');
  assert.match(pages, /scroll-snap-type: x mandatory/);
  assert.match(pages, /inert=\{p !== page\}/);
  assert.match(pages, /prefers-reduced-motion: reduce/);
  // A page keeps only its vertical overscroll: \`overscroll-behavior: contain\` on it stopped
  // every sideways swipe (render-display.cjs swipes with touch events to check it).
  assert.match(pages, /overscroll-behavior-x: auto;\s*overscroll-behavior-y: contain;/);
  assert.doesNotMatch(pages, /\.td-page \{[^}]*overscroll-behavior: contain/);
  // The shown page is in the Tab order (keys scroll it; WebKitGTK focuses no scroller itself).
  assert.match(pages, /tabindex=\{p === page \? 0 : -1\}/);
  assert.match(pages, /focus-visible:ring-\[3px\]/);
});

test('only the display capability can drag, go fullscreen and close; the main window keeps core:default', () => {
  const main = JSON.parse(readFileSync(new URL('../src-tauri/capabilities/default.json', import.meta.url), 'utf8'));
  assert.deepEqual(main.windows, ['main']);
  assert.deepEqual(main.permissions, ['core:default']);
  const d = JSON.parse(readFileSync(new URL('../src-tauri/capabilities/telemetry-display.json', import.meta.url), 'utf8'));
  assert.deepEqual(d.windows, [DISPLAY_LABEL]);
  assert.deepEqual(d.permissions, ['core:default', 'core:window:allow-start-dragging', 'core:window:allow-set-fullscreen', 'core:window:allow-close']);
});

test('the display lays Missions and Session out wide; the main window keeps its layout', () => {
  // The root and the pages it shares with LAN view's paired page (DisplayShell.svelte).
  const src = readFileSync(new URL('../src/DisplayApp.svelte', import.meta.url), 'utf8') + readFileSync(new URL('../src/components/telemetry/display/DisplayShell.svelte', import.meta.url), 'utf8');
  assert.match(src, /<MissionsPanel wide /);
  assert.match(src, /<SessionPanel wide /);
  const screen = readFileSync(new URL('../src/components/screens/TelemetryScreen.svelte', import.meta.url), 'utf8');
  assert.doesNotMatch(screen, /<(MissionsPanel|SessionPanel)[^>]*\bwide\b/);
  const missions = readFileSync(new URL('../src/components/telemetry/MissionsPanel.svelte', import.meta.url), 'utf8');
  assert.match(missions, /const w3 = \(c: string\) => \(wide \? c : ''\)/);
});
