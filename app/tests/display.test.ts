// The telemetry display window (src/lib/display.ts; docs/plans/specs/telemetry-display-window.md):
// the window query, pages, remembered geometry, orientation and zoom, plus source checks of the
// touch rules. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DISPLAY_ACTIONS_KEY, DISPLAY_COCKPIT_BUTTONS_KEY, DISPLAY_AUDIO_KEY, DISPLAY_FRAME_KEY, DISPLAY_GEOMETRY_KEY, DISPLAY_LABEL, DISPLAY_MODES, DISPLAY_PAGE_KEY, DISPLAY_SLOTS, displayKeys, displaySlot, labelOf, lowestSlot, slotOf, type DisplaySlot, DISPLAY_PAGES, DISPLAY_SHOWN_KEY, pageShownOf, writePage, RESIZE_CORNER_PX, RESIZE_EDGES, RESIZE_EDGE_PX, barFor, cockpitButtonsOn, edgeAt, openFrame, frameFor, frameOf, isDisplayWindow, joinStep, displayStartStep, modeOf, orientationOf, pageAt, parseCockpitButtons, parseFrame, parseGeometry, parsePage, resizeStarts, stepPage, windowLabel, zoomFor } from '../src/lib/display.ts';

test('the display window is picked by ?window=display only', () => {
  assert.equal(isDisplayWindow('?window=display'), true);
  assert.equal(isDisplayWindow('?backend=mock&window=display&theme=dark'), true);
  assert.equal(isDisplayWindow(''), false);
  assert.equal(isDisplayWindow('?window=main'), false);
  assert.equal(isDisplayWindow('?screen=telemetry'), false);
  assert.equal(windowLabel('?window=display'), DISPLAY_LABEL);
  assert.equal(windowLabel('?screen=telemetry'), 'main');
  assert.equal(windowLabel('?window=display&slot=3'), 'telemetry-display-3');
  assert.equal(windowLabel('?slot=2'), 'main');
});

test('six displays: strict labels, the slot from the URL, their own keys, the first with the old names', () => {
  assert.deepEqual(DISPLAY_SLOTS.map(labelOf), ['telemetry-display', 'telemetry-display-2', 'telemetry-display-3', 'telemetry-display-4', 'telemetry-display-5', 'telemetry-display-6']);
  for (const s of DISPLAY_SLOTS) assert.equal(slotOf(labelOf(s)), s);
  // The same list as display.rs `slots_are_one_to_six_and_labels_are_read_strictly`.
  for (const bad of ['', 'main', 'telemetry-display-', 'telemetry-display-0', 'telemetry-display-1', 'telemetry-display-7', 'telemetry-display-02', 'telemetry-display-2 ', ' telemetry-display', 'telemetry-display-22', 'Telemetry-display-2', 'telemetry-pop-1']) assert.equal(slotOf(bad), null, bad);
  assert.equal(displaySlot('?window=display'), 1);
  assert.equal(displaySlot('?window=display&slot=2'), 2);
  for (const bad of ['0', '1x', '7', '02', '', '-1', '2.0']) assert.equal(displaySlot(`?slot=${bad}`), 1, bad);
  assert.deepEqual(displayKeys(1), { window: DISPLAY_GEOMETRY_KEY, frame: DISPLAY_FRAME_KEY, page: DISPLAY_PAGE_KEY, shown: DISPLAY_SHOWN_KEY, audio: DISPLAY_AUDIO_KEY });
  assert.equal(displayKeys(1).window, 'starorg.telemetry.display.window', 'the name from when there was one display');
  const all = DISPLAY_SLOTS.flatMap((s) => Object.values(displayKeys(s)));
  assert.equal(new Set(all).size, 5 * DISPLAY_SLOTS.length, 'no key is shared');
  // Slots 2 and 3 keep the names they had when there were three.
  assert.deepEqual([displayKeys(2).window, displayKeys(3).frame], ['starorg.telemetry.display.2.window', 'starorg.telemetry.display.3.frame']);
  for (const shared of [DISPLAY_ACTIONS_KEY, DISPLAY_COCKPIT_BUTTONS_KEY]) assert.ok(!all.includes(shared));
  assert.equal(lowestSlot([3, 2]), 2);
  assert.equal(lowestSlot([]), null);
  // The frame and page of one never touch another's.
  const m = new Map<string, string>([[DISPLAY_GEOMETRY_KEY, '{"width":2560,"height":720,"x":0,"y":1440,"fullscreen":false,"monitor":null}']]);
  const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
  assert.equal(openFrame(store, 2), 'windowed', 'the second one was never opened');
  assert.equal(openFrame(store), 'borderless', 'the first one was used before modes existed');
  writePage(store, 'session', 3 satisfies DisplaySlot);
  assert.equal(m.get('starorg.telemetry.display.3.page'), 'session');
  assert.equal(m.has(DISPLAY_PAGE_KEY), false);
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

test('a tap on a display never takes the focus from the game on Windows', () => {
  const rs = readFileSync(new URL('../src-tauri/src/display.rs', import.meta.url), 'utf8');
  assert.match(rs, /const TAP_TAKES_FOCUS: bool = !cfg!\(windows\);/);
  // Every window display.rs builds (opened by hand, and with the game), not its tests' windows.
  const code = rs.slice(0, rs.indexOf('\nmod tests'));
  const built = code.match(/WebviewWindowBuilder::new\(/g)?.length ?? 0;
  assert.equal(built, 2);
  assert.equal(code.match(/\.focusable\(TAP_TAKES_FOCUS\)/g)?.length, built);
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
  // F11 into fullscreen and back to the frame it had; Esc back to that frame.
  assert.match(src, /pickMode\(fullscreen \? frame : 'fullscreen'\)/);
  assert.match(src, /telemetry\.quietAlerts = true/);
  assert.match(src, /autoStart: false/);
  assert.match(src, /onDestroy\([\s\S]*void telemetry\.release\(\)/);
  // The bar's Start / Stop telemetry (owner ask 2026-12-21): Stop only through the toggle (for
  // both windows), Start is the cockpit's own (startFresh); only where the cockpit may start.
  assert.equal(src.match(/telemetry\.stop\(/g)?.length, 1);
  assert.match(src, /if \(toggle\.kind === 'stop'\) void telemetry\.stop\(\);\s*else void v\.startFresh\(\);/);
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
  // The mode: one button naming it, opening a radio group of three labelled buttons, Left and Right pick.
  // A disclosure, not a menu (no aria-haspopup for a radio group); opening focuses the checked
  // choice; focus leaving it for another control closes it.
  assert.doesNotMatch(bar, /aria-haspopup/);
  assert.match(bar, /id="td-mode"\s+type="button"\s+aria-expanded=\{menu\}/);
  assert.match(bar, /querySelector<HTMLButtonElement>\('\[aria-checked="true"\]'\)\?\.focus\(\)/);
  assert.match(bar, /onfocusout=\{leave\}/);
  assert.match(bar, /role="radiogroup"\s+aria-label="Window mode"/);
  assert.match(bar, /role="radio"\s+aria-checked=\{mode === m\}/);
  assert.match(bar, /\{DISPLAY_MODE_LABELS\[m\]\}/);
  assert.match(bar, /onkeydown=\{onModeKey\}/);
  // Close and the drag handle only where the OS gives none (barFor).
  assert.match(bar, /\{#if shows\.close\}[\s\S]*aria-label="Close"[\s\S]*<X class="size-5" aria-hidden="true" \/>/);
  // One slim row that never wraps.
  assert.match(bar, /<header class="td-bar[^"]*\bflex-nowrap\b/);
  assert.match(bar, /onpointerdown=\{onDown\}/);
  assert.match(bar, /data-tauri-drag-region=\{shows\.drag \? '' : undefined\}/);
  assert.match(bar, /if \(!shows\.drag \|\|/);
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
  assert.deepEqual(d.windows, DISPLAY_SLOTS.map(labelOf), 'each display by name, no glob');
  assert.match(readFileSync(new URL('../src-tauri/src/display.rs', import.meta.url), 'utf8'), new RegExp(`pub const COUNT: usize = ${DISPLAY_SLOTS.length};`), 'as many as display.rs has');
  assert.deepEqual(d.permissions, ['core:default', 'core:window:allow-start-dragging', 'core:window:allow-start-resize-dragging', 'core:window:allow-set-fullscreen', 'core:window:allow-close']);
  // The frame is changed from Rust (telemetry_display_mode), never by the webview.
  assert.ok(!d.permissions.some((p: string) => /decorations/.test(p)));
});

test('modes: a first open is windowed, an old display stays borderless, fullscreen keeps the frame', () => {
  assert.deepEqual([...DISPLAY_MODES], ['windowed', 'borderless', 'fullscreen']);
  const g = parseGeometry('{"width":2560,"height":720,"x":0,"y":1440,"fullscreen":false,"monitor":"MOCK-EDGE"}');
  assert.equal(frameFor(null, null), 'windowed', 'never opened');
  assert.equal(frameFor(null, g), 'borderless', 'used before modes existed');
  assert.equal(frameFor('windowed', g), 'windowed', 'the saved frame wins');
  assert.equal(frameFor('borderless', null), 'borderless');
  assert.equal(parseFrame('windowed'), 'windowed');
  assert.equal(parseFrame('fullscreen'), null, 'fullscreen is no frame');
  assert.equal(parseFrame(null), null);
  assert.equal(parseFrame('Borderless'), null);
  assert.equal(modeOf('windowed', false), 'windowed');
  assert.equal(modeOf('borderless', true), 'fullscreen');
  assert.equal(frameOf('fullscreen', 'windowed'), 'windowed', 'fullscreen keeps the frame');
  assert.equal(frameOf('borderless', 'windowed'), 'borderless');
});

test('the bar per mode: handle, Close and resize edges only where the OS gives none', () => {
  assert.deepEqual(barFor('windowed'), { drag: false, close: false, edges: false });
  assert.deepEqual(barFor('borderless'), { drag: true, close: true, edges: true });
  assert.deepEqual(barFor('fullscreen'), { drag: false, close: true, edges: false });
});

test('resize edges: eight, a cursor each, never by touch', () => {
  assert.equal(RESIZE_EDGES.length, 8);
  assert.equal(new Set(RESIZE_EDGES.map((e) => e.dir)).size, 8);
  const cursor = Object.fromEntries(RESIZE_EDGES.map((e) => [e.dir, e.cursor]));
  assert.equal(cursor.North, 'ns-resize');
  assert.equal(cursor.West, 'ew-resize');
  assert.equal(cursor.NorthEast, 'nesw-resize');
  assert.equal(cursor.SouthEast, 'nwse-resize');
  assert.equal(resizeStarts('mouse', 0), true);
  assert.equal(resizeStarts('mouse', 2), false, 'a right click');
  assert.equal(resizeStarts('pen', 0), true);
  assert.equal(resizeStarts('touch', 0), false, 'a touch screen is unaffected');
  const edges = readFileSync(new URL('../src/components/telemetry/display/ResizeEdges.svelte', import.meta.url), 'utf8');
  assert.match(edges, /if \(!resizeStarts\(e\.pointerType, e\.button\)\) return;/);
  assert.match(edges, /aria-hidden="true"/);
  // Touch never hits a strip: they take no pointer until a mouse or pen hovers an edge.
  assert.match(edges, /\.td-resize \{[^}]*pointer-events: none;/);
  assert.match(edges, /\.td-resize\.armed \{\s*pointer-events: auto;/);
  assert.match(edges, /armed = e\.pointerType !== 'touch' && edgeAt\(/);
  const root = readFileSync(new URL('../src/DisplayApp.svelte', import.meta.url), 'utf8');
  assert.match(root, /\{#if shows\.edges\}<ResizeEdges onresize=\{\(d\) => void startResizing\(d\)\} \/>\{\/if\}/);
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

test('resize edges: where each is, and the corners clear of the bar\'s Close', () => {
  const W = 2560, H = 720;
  assert.equal(edgeAt(0, 0, W, H), 'NorthWest');
  assert.equal(edgeAt(W - 1, 0, W, H), 'NorthEast');
  assert.equal(edgeAt(0, H - 1, W, H), 'SouthWest');
  assert.equal(edgeAt(W - 1, H - 1, W, H), 'SouthEast');
  assert.equal(edgeAt(400, 0, W, H), 'North');
  assert.equal(edgeAt(400, H - 1, W, H), 'South');
  assert.equal(edgeAt(0, 300, W, H), 'West');
  assert.equal(edgeAt(W - 1, 300, W, H), 'East');
  assert.equal(edgeAt(400, 300, W, H), null);
  assert.equal(edgeAt(RESIZE_EDGE_PX, 300, W, H), null, 'just inside the left edge');
  // The bar is px-2 py-0.5 (48 px in all): Close ends 8 px from the right, so the top-right
  // corner never covers it; the top edge covers the controls' top 4 px only, and only for a
  // mouse or pen at the very edge (the strips take no touch; ResizeEdges `armed`).
  assert.ok(RESIZE_CORNER_PX <= 8);
  assert.ok(RESIZE_EDGE_PX <= 6);
  assert.equal(edgeAt(W - 9, 6, W, H), null, 'Close under the top edge is not an edge');
  assert.equal(edgeAt(W - 9, 2, W, H), 'North', 'the top 6 px is the top edge, not the corner');
  const bar = readFileSync(new URL('../src/components/telemetry/display/DisplayBar.svelte', import.meta.url), 'utf8');
  assert.match(bar, /<header class="td-bar[^"]*\bh-12\b[^"]*\bpx-2 py-0\.5\b/);
});

test('frame: a first-ever open stays windowed on the next open, an old display stays borderless', () => {
  const store = () => {
    const m = new Map<string, string>();
    return { m, getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  };
  const geometry = JSON.stringify({ width: 1600, height: 500, x: 10, y: 10, fullscreen: false, monitor: null });
  // New user: nothing saved, the first open is windowed and that is written down...
  const fresh = store();
  assert.equal(openFrame(fresh), 'windowed');
  assert.equal(fresh.m.get('starorg.telemetry.display.frame'), 'windowed');
  // ...so after that open saves its size, the next open is still windowed.
  fresh.setItem('starorg.telemetry.display.window', geometry);
  assert.equal(openFrame(fresh), 'windowed');
  // A display used before modes existed (a size, no frame): borderless, and kept so.
  const old = store();
  old.setItem('starorg.telemetry.display.window', geometry);
  assert.equal(openFrame(old), 'borderless');
  assert.equal(old.m.get('starorg.telemetry.display.frame'), 'borderless');
  // A picked frame wins and is not rewritten.
  const picked = store();
  picked.setItem('starorg.telemetry.display.frame', 'borderless');
  assert.equal(openFrame(picked), 'borderless');
  const src = readFileSync(new URL('../src/lib/displayWindow.ts', import.meta.url), 'utf8');
  assert.match(src, /frame = openFrame\(localStorage, slot\);/);
});

test('"Page it shows" on Cockpits > Display settings: what the open display shows, and a pick always reaches it', () => {
  // Open: what it shows now (following included); closed or not said yet: the saved page.
  assert.equal(pageShownOf(true, 'cockpit', 'missions'), 'cockpit');
  assert.equal(pageShownOf(false, 'cockpit', 'missions'), 'missions');
  assert.equal(pageShownOf(true, null, 'session'), 'session');
  // A fake storage that records the `storage` events another window would get (none for an unchanged value).
  const data = new Map<string, string>();
  const events: (string | null)[] = [];
  const store = {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => {
      if (k === DISPLAY_PAGE_KEY && data.get(k) !== v) events.push(v);
      data.set(k, v);
    },
    removeItem: (k: string) => {
      if (k === DISPLAY_PAGE_KEY && data.has(k)) events.push(null);
      data.delete(k);
    },
  };
  writePage(store, 'session');
  assert.deepEqual(events, ['session']);
  // Following moved the display to Cockpit without saving; picking the saved page still tells it.
  writePage(store, 'session');
  assert.deepEqual(events, ['session', null, 'session']);
  assert.equal(data.get(DISPLAY_PAGE_KEY), 'session');
  const app = readFileSync(new URL('../src/DisplayApp.svelte', import.meta.url), 'utf8');
  assert.match(app, /\$effect\(\(\) => publishShown\(page\)\);/, 'the display says what it shows');
  assert.match(app, /if \(e\.key === keys\.page\) \{\s*if \(e\.newValue\)/, 'the cleared value is skipped');
  const screen = readFileSync(new URL('../src/components/telemetry/displays/DisplaySettings.svelte', import.meta.url), 'utf8');
  assert.match(screen, /addEventListener\('storage', onStorage\)/, 'the page follows the display');
  assert.match(screen, /displayKeys\(slot\)/, 'of the display picked there');
  assert.match(screen, /k\.shown/);
  assert.match(screen, /const page = \$derived\(parsePage\(pageShownOf\(isOpen, shown, savedP\), pagesFor\(actionsOn\)\)\);/);
  assert.ok(DISPLAY_SHOWN_KEY !== DISPLAY_PAGE_KEY);
});

test('"Cockpit buttons": on unless turned off, one key for both PC windows, the switch beside "Actions page"', () => {
  const store = (o: Record<string, string> = {}) => {
    const m = new Map(Object.entries(o));
    return { m, getItem: (k: string) => m.get(k) ?? null };
  };
  const fresh = store();
  assert.equal(cockpitButtonsOn(fresh), true, 'nothing saved: on');
  assert.equal(fresh.m.has(DISPLAY_COCKPIT_BUTTONS_KEY), false, 'reading never writes the choice');
  assert.equal(cockpitButtonsOn(store({ [DISPLAY_COCKPIT_BUTTONS_KEY]: '1' })), true);
  assert.equal(cockpitButtonsOn(store({ [DISPLAY_COCKPIT_BUTTONS_KEY]: '0' })), false);
  // Its own key: "Actions page" off leaves the cockpit's buttons on.
  assert.equal(DISPLAY_COCKPIT_BUTTONS_KEY, 'starorg.telemetry.display.cockpitButtons');
  assert.notEqual(DISPLAY_COCKPIT_BUTTONS_KEY, DISPLAY_ACTIONS_KEY);
  assert.equal(cockpitButtonsOn(store({ [DISPLAY_ACTIONS_KEY]: '0' })), true);
  assert.equal(parseCockpitButtons('1'), true);
  assert.equal(parseCockpitButtons('0'), false);
  assert.equal(parseCockpitButtons(null), null);
  assert.equal(parseCockpitButtons('yes'), null);
  // The switch: on Cockpits > Display settings, right after "Actions page", writes '1' or '0', reads
  // a blocked storage as on, and follows the other window's change.
  const screen = readFileSync(new URL('../src/components/telemetry/displays/DisplaySettings.svelte', import.meta.url), 'utf8');
  assert.match(screen, /localStorage\.setItem\(DISPLAY_COCKPIT_BUTTONS_KEY, on \? '1' : '0'\)/);
  assert.match(screen, /cockpitButtonsOn\(localStorage\);\n\s*\} catch \{\n\s*\/\/[^\n]*\n\s*return true;/);
  assert.match(screen, /e\.key === DISPLAY_COCKPIT_BUTTONS_KEY\) buttonsOn = parseCockpitButtons\(e\.newValue\) \?\? buttonsOn;/);
  const actions = screen.indexOf('id="display-actions"');
  const buttons = screen.indexOf('id="display-cockpit-buttons"');
  const follow = screen.indexOf('id="display-follow"');
  assert.ok(actions > 0 && buttons > actions && follow > buttons, 'beside "Actions page", before "Follow what I\'m doing"');
  assert.match(screen.slice(buttons, follow), /label="Cockpit buttons"[\s\S]*checked=\{buttonsOn\}[\s\S]*onchange=\{pickButtons\}/);
});

test('displayStartStep: the display opened alone starts its channel once; joins, Stop, replay and a device do not start', () => {
  const base = { canStart: true, enabled: true, target: 'LIVE/LIVE', streaming: '', replay: false, started: '' };
  // Opens with no stream: starts.
  let s = displayStartStep(base);
  assert.deepEqual(s, { started: 'LIVE/LIVE', start: true });
  // The stream runs now; the next run of the rule (any change) does not start again.
  assert.deepEqual(displayStartStep({ ...base, streaming: 'LIVE/LIVE', started: s.started }), { started: 'LIVE/LIVE', start: false });
  // Stop pressed in either window: no stream, same channel: stays stopped.
  s = displayStartStep({ ...base, started: s.started });
  assert.equal(s.start, false);
  // Opened while the main window streams: joins (joinStep), never restarts; a Stop later keeps it stopped.
  s = displayStartStep({ ...base, streaming: 'LIVE/LIVE' });
  assert.deepEqual(s, { started: 'LIVE/LIVE', start: false });
  assert.equal(displayStartStep({ ...base, started: s.started }).start, false);
  // A replay plays: no start (the replay is never interrupted); once it ends, a display opened during it starts.
  s = displayStartStep({ ...base, replay: true });
  assert.deepEqual(s, { started: '', start: false });
  assert.equal(displayStartStep({ ...base, started: s.started }).start, true);
  // A paired device (no Start) never starts; telemetry off or no channel offered: nothing.
  assert.equal(displayStartStep({ ...base, canStart: false }).start, false);
  assert.equal(displayStartStep({ ...base, enabled: false }).start, false);
  assert.equal(displayStartStep({ ...base, target: '' }).start, false);
  // A channel that turns up later (the game installed or started after the display opened) starts then.
  s = displayStartStep({ ...base, target: '' });
  assert.equal(displayStartStep({ ...base, started: s.started }).start, true);
  // Another channel chosen while stopped: that one starts once.
  assert.deepEqual(displayStartStep({ ...base, target: 'LIVE/PTU', started: 'LIVE/LIVE' }), { started: 'LIVE/PTU', start: true });
});
