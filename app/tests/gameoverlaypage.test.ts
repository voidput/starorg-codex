// The game overlay's page (lib/designer/gameOverlayPage.ts) over the messages the Rust host writes
// (fixtures/game-overlay-page.json), its size and that it has no sound, and its settings in words.
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { test } from 'node:test';
import type { GameOverlayMessage, GameOverlayPatch, GameOverlayPlace, GameOverlayPrefs, GameOverlayStatus } from '../src/lib/contract/gameOverlay.ts';
import { EMPTY_GAME_OVERLAY, gameOverlayPage, holdsTeam, nextLook, placedParts, readPlace, readsTeam, showsLive, type GameOverlayView } from '../src/lib/designer/gameOverlayPage.ts';
import { EMPTY_DESIGN, designPage } from '../src/lib/designer/designOverlay.ts';
import { chosenMonitor, desktopLine, gameOverlayLine, gameScreen, monitorOptions, pickMonitor, sameShape, screenPicture } from '../src/lib/gameOverlayCard.ts';
import type { Card } from '../src/lib/overlay/cards.ts';
import { showInGameWith } from '../src/lib/showInGame.ts';

const json = (p: string) => JSON.parse(readFileSync(new URL(p, import.meta.url), 'utf8'));
const LIST = json('../../fixtures/game-overlay-page.json') as GameOverlayMessage[];
const of = (k: string) => LIST.find((m) => m.kind === k)!;

function open() {
  let v: GameOverlayView = EMPTY_GAME_OVERLAY;
  let t = 1000;
  const alerts: string[] = [];
  const take = gameOverlayPage((x) => (v = x), () => t, (a) => alerts.push(a.rule));
  return { take, view: () => v, alerts, at: (n: number) => (t = n), ids: () => placedParts(v).map((x) => x.p.id) };
}

test('the host’s messages draw its parts, each at its place, until gone', () => {
  const o = open();
  o.take(of('hello'));
  assert.deepEqual(o.ids(), [], 'no place and no view yet');
  o.take(of('place'));
  o.take(of('view'));
  const place = of('place').data as GameOverlayPlace;
  assert.deepEqual(placedParts(o.view()).map((x) => [x.p.id, x.at]), [['speed', place.parts.speed], ['team', place.parts.team]]);
  assert.equal(o.view().values?.values['ship.speed'], 120);
  o.at(1250);
  o.take(of('values'));
  assert.deepEqual([o.view().values?.values['ship.speed'], o.view().at], [130, 1250]);
  o.take(of('alert'));
  assert.deepEqual(o.alerts, ['hull_critical']);
  assert.ok(readsTeam(o.view().design));
  o.at(2000);
  o.take(of('beat'));
  assert.equal(o.view().at, 2000);
  o.take(of('gone'));
  assert.deepEqual([o.ids(), o.view().design, o.view().place], [[], null, null]);
  for (const k of ['place', 'view', 'values', 'alert', 'beat']) o.take(of(k));
  assert.deepEqual([o.ids(), o.alerts.length], [[], 1], 'nothing before the next hello');
  o.take(of('hello'));
  assert.deepEqual(o.ids(), ['speed', 'team'], 'it shows again');
});

test('while arranging nothing of the live overlay is drawn or fed, and it comes back after', () => {
  const o = open();
  for (const k of ['hello', 'place', 'view']) o.take(of(k));
  assert.deepEqual(o.ids(), ['speed', 'team']);
  assert.ok(holdsTeam(o.view()) && showsLive(o.view()));
  // As the host's begin: gone, then arrange; also arrange alone, with the live view still in it.
  const start = { kind: 'arrange', data: { session: 3 } };
  const during = (what: string) => {
    assert.ok(!showsLive(o.view()), `${what}: not drawn`);
    assert.deepEqual(o.ids(), [], `${what}: no live part`);
    assert.ok(!holdsTeam(o.view()), `${what}: no team feed held`);
  };
  o.take(start);
  during('arrange without gone');
  const kept: GameOverlayView = { ...o.view(), design: (of('hello').data as { design: GameOverlayView['design'] }).design, page: 'fly', parts: ['speed', 'team'], link: 'streaming', place: of('place').data as GameOverlayPlace };
  assert.deepEqual(placedParts(kept), [], 'a view that still has its design and place draws nothing while arranging');
  assert.ok(!holdsTeam(kept));
  for (const k of ['place', 'view', 'values', 'alert']) o.take(of(k));
  during('the host’s live messages meanwhile');
  assert.deepEqual(o.alerts, [], 'no card while arranging');
  // Every end: arrange-end, then a round as ever.
  o.take({ kind: 'arrange-end', data: { why: 'esc' } });
  assert.ok(showsLive(o.view()));
  for (const k of ['hello', 'place', 'view']) o.take(of(k));
  assert.deepEqual(o.ids(), ['speed', 'team'], 'back at its kept place');
  assert.ok(holdsTeam(o.view()));
  // A lost arrange-end: hello alone ends it too.
  o.take(of('gone'));
  o.take(start);
  for (const k of ['hello', 'place', 'view']) o.take(of(k));
  assert.deepEqual(o.ids(), ['speed', 'team']);
});

test('a part without a place, and a page at another page’s place, draw nothing', () => {
  const o = open();
  for (const k of ['hello', 'view']) o.take(of(k));
  const place = of('place').data as GameOverlayPlace;
  o.take({ kind: 'place', data: { ...place, page: 'other' } });
  assert.deepEqual(o.ids(), []);
  o.take({ kind: 'place', data: { ...place, parts: { team: [1, 2] } } });
  assert.deepEqual(o.ids(), ['team']);
  for (const bad of [null, 'x', {}, { kind: 'place', data: null }, { kind: 'place', data: { ...place, k: 0 } }, { kind: 'nope', data: {} }]) o.take(bad);
  assert.deepEqual(o.ids(), ['team'], 'junk changes nothing');
  assert.equal(readPlace({ ...place, opacity: 7 })?.opacity, 1);
  assert.deepEqual(readPlace({ ...place, parts: { a: [1, 'x'], b: [3, 4] } })?.parts, { b: [3, 4] });
});

// The bug of the 2.1 test build: the app sent `nav.*` (Show my position over the game on), but the page read its
// values as a stream page does and dropped them, so every Navigation part said "Position is hidden".
test('over the game the page keeps the position the app sends; a stream page never does', () => {
  const view = of('view').data as { values: Record<string, unknown> };
  const nav = { 'nav.step': { key: 'fly' }, 'nav.quality': { key: 'fix' }, 'nav.distance': 3_900, 'nav.dest': 'Synthetic Outpost' };
  const msg = (kind: string) => ({ kind, data: { ...view, values: { ...view.values, ...nav, 'identity.handle': 'CANARY' } } });
  const o = open();
  for (const k of ['hello', 'place']) o.take(of(k));
  for (const kind of ['view', 'values']) {
    o.take(msg(kind));
    const got = o.view().values?.values ?? {};
    assert.deepEqual([got['nav.distance'], got['nav.quality'], got['nav.dest']], [3_900, { key: 'fix' }, 'Synthetic Outpost'], kind);
    assert.ok(!('identity.handle' in got), `${kind}: no other identity value`);
  }
  let stream = EMPTY_DESIGN;
  const page = designPage((x) => (stream = x), () => 5);
  page.view(msg('view').data);
  assert.ok(!Object.keys(stream.values?.values ?? {}).some((k) => k.startsWith('nav.') || k.startsWith('identity.')), 'the OBS design page drops them');
});

test('the position switch off while the overlay is open: the next values replace the old ones, so no position lingers', () => {
  const view = of('view').data as { values: Record<string, unknown> };
  const nav = { 'nav.step': { key: 'fly' }, 'nav.distance': 3_900, 'nav.dest': 'Synthetic Outpost' };
  const o = open();
  for (const k of ['hello', 'place']) o.take(of(k));
  o.take({ kind: 'view', data: { ...view, values: { ...view.values, ...nav } } });
  assert.equal(o.view().values?.values['nav.distance'], 3_900);
  // The host sends the whole set every time it changes (game_overlay/host_tests.rs): without nav.*.
  o.take({ kind: 'values', data: { values: { ...view.values } } });
  const got = o.view().values?.values ?? {};
  assert.ok(!Object.keys(got).some((k) => k.startsWith('nav.')), JSON.stringify(got));
  for (const [k, v] of Object.entries(view.values)) if (!k.startsWith('nav.') && !k.startsWith('identity.')) assert.deepEqual(got[k], v, k);
});

test('the page looks again only when a card runs out or the app goes quiet', () => {
  const card = (until: number) => ({ until }) as Card;
  assert.equal(nextLook(1000, [], 1000), 3001);
  assert.equal(nextLook(1000, [card(9000), card(1500)], 1000), 500);
  assert.equal(nextLook(1000, [card(9000)], 5000), 4000);
  assert.equal(nextLook(1000, [], 9000), null, 'quiet already: nothing runs');
  assert.equal(nextLook(0, [], 9000), null);
});

test('the page has no sound, no key and no repeating clock of its own', () => {
  const src = readFileSync(new URL('../src/GameOverlayApp.svelte', import.meta.url), 'utf8') + readFileSync(new URL('../src/gameOverlay.ts', import.meta.url), 'utf8') + readFileSync(new URL('../src/components/designer/DesignOverlayView.svelte', import.meta.url), 'utf8');
  for (const no of ['alertSound', 'overlay/sound', 'voiceAssets', 'setInterval', 'requestAnimationFrame', 'help=', 'button=']) assert.ok(!src.includes(no), no);
});

test('nothing of a panel moves without end over the game', () => {
  const at = new URL('../src/components/designer/', import.meta.url);
  const files = (readdirSync(at, { recursive: true }) as string[]).filter((f) => /\.(css|svelte)$/.test(f));
  /** The element that moves: the last word of a selector, without its states. */
  const what = (sel: string) => sel.replace(/\[[^\]]*\]/g, '').trim().split(/\s+/).at(-1)!;
  const rules = (css: string) => [...css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({ on: m[1]!.split(/,(?![^(]*\))/).map(what), body: m[2]! }));
  const moving = files.flatMap((f) => {
    const src = readFileSync(new URL(f, at), 'utf8');
    assert.ok(!/\banimate-(spin|pulse|ping|bounce)\b/.test(src), `${f}: a class that moves without end`);
    return rules(f.endsWith('.css') ? src : (src.split('<style>')[1] ?? '')).filter((r) => /animation[^;]*\binfinite\b/.test(r.body)).flatMap((r) => r.on);
  });
  assert.ok(moving.length >= 2, moving.join());
  const page = readFileSync(new URL('../src/GameOverlayApp.svelte', import.meta.url), 'utf8').split('<style>')[1]!.replace(/:global\(([^)]*)\)/g, '$1');
  const still = rules(page).filter((r) => /animation: none !important/.test(r.body)).flatMap((r) => r.on);
  for (const m of moving) assert.ok(still.includes(m), `${m} moves without end; stop it in GameOverlayApp.svelte`);
});

const samples = json('../src/lib/contract/samples.gen.json') as { game_overlay_scenes: Record<string, GameOverlayStatus> };
const names = { design: 'Combat', monitor: 'DELL' };

test('every state says what is happening, and what to do about it', () => {
  const line = (k: string) => gameOverlayLine(samples.game_overlay_scenes[k]!, names);
  const seen = new Set<string>();
  for (const k of Object.keys(samples.game_overlay_scenes)) {
    const l = line(k);
    assert.ok(l.label && l.text.length > 5 && !/undefined|null/.test(l.text), k);
    seen.add(`${l.label} ${l.text}`);
  }
  assert.ok(seen.size >= 14);
  assert.equal(line('shown').text, 'Combat on DELL.');
  assert.match(line('library-missing').text, /gtk-layer-shell \(Arch, Fedora\).*libgtk-layer-shell0 \(Debian, Ubuntu\)/);
  assert.ok(!line('library-missing').text.includes('KWin'));
  assert.match(line('library-missing-kde').text, /Or let KWin/);
  assert.deepEqual(['page-failed', 'error', 'library-missing', 'hidden', 'shown', 'stopped'].map((k) => line(k).step), ['retry', 'retry', 'check', 'show', undefined, undefined]);
  // Stopped by a fault: no Try again, which could only fail; a restart brings it back.
  assert.equal(line('stopped').text, 'The game overlay stopped because of a fault. Restart the app to bring it back.');
  assert.match(line('preview').text, /made-up values, \d+ s left/);
  assert.equal(desktopLine('plain'), null);
});

test('the main monitor is named with its size, also when it is not the first of the list', () => {
  const m = (name: string | null, pixel_width: number, pixel_height: number, primary = false) => ({ name, x: 0, y: 0, width: 1, height: 1, scale: 2, primary, pixel_width, pixel_height });
  const none = { monitor_name: null, monitor_x: null, monitor_y: null } as GameOverlayPrefs;
  const label = (list: Parameters<typeof monitorOptions>[1]) => monitorOptions(none, list).options[0]!.label;
  assert.equal(label([m('TALL', 1440, 2560), m('WIDE', 5120, 2160, true), m('TALL', 1440, 2560)]), 'The main monitor (now WIDE, 5120 x 2160)');
  assert.equal(label([m('TALL', 1440, 2560), m(null, 5120, 2160, true)]), 'The main monitor (now Monitor 2, 5120 x 2160)');
  assert.equal(label([]), 'The main monitor');
});

test('the monitor list keeps one that is not connected, and finds one that moved', () => {
  const m = (name: string | null, x: number) => ({ name, x, y: 0, width: 1920, height: 1080, scale: 1, primary: x === 0 });
  const list = [m('A', 0), m('B', 1920), m('B', 3840)];
  const p = (monitor_name: string | null, monitor_x: number | null) => ({ monitor_name, monitor_x, monitor_y: monitor_x === null ? null : 0 }) as GameOverlayPrefs;
  assert.equal(monitorOptions(p(null, null), list).value, 'main');
  assert.equal(chosenMonitor(p('B', 3840), list), 2);
  assert.equal(chosenMonitor(p('B', 99), list), null, 'two of one model');
  assert.equal(chosenMonitor(p('A', 99), list), 0, 'the only one of its name');
  const px = (q: GameOverlayPrefs | null, l = list) => gameScreen(q, l.map((x, i) => ({ ...x, pixel_width: 1000 + i, pixel_height: 500 })))?.w;
  assert.deepEqual([px(p('B', 3840)), px(p('C', 0)), px(p(null, null)), px(null), px(null, [])], [1002, 1000, 1000, 1000, undefined], 'the chosen one, else the main one');
  const gone = monitorOptions(p('C', 0), list);
  assert.equal(gone.options.at(-1)?.label, 'C (not connected)');
  assert.equal(gone.value, gone.options.at(-1)?.id);
  assert.equal(pickMonitor(gone.value, list), null);
  assert.deepEqual(pickMonitor('1', list), { monitor_name: 'B', monitor_x: 1920, monitor_y: 0 });
  assert.deepEqual(pickMonitor('main', list), { monitor_name: null, monitor_x: null, monitor_y: null });
});

test('monitors are listed by model, never by the device path they are saved by', () => {
  const w = (n: number, model: string | null, x: number) => ({ name: `\\\\.\\DISPLAY${n}`, model, x, y: 0, width: 1920, height: 1080, scale: 1, primary: x === 0 });
  const list = [w(1, 'TWIN', 0), w(4, 'TWIN', 1920), w(3, null, -1920)];
  const p = { monitor_name: '\\\\.\\DISPLAY7', monitor_x: 0, monitor_y: 0 } as GameOverlayPrefs;
  const { options } = monitorOptions(p, list);
  assert.deepEqual(options.map((o) => o.label), ['The main monitor (now TWIN, 1920 x 1080)', 'TWIN, 1920 x 1080 (main)', 'TWIN, 1920 x 1080, right of the main monitor', 'Monitor 3, 1920 x 1080, left of the main monitor', 'Monitor 7 (not connected)']);
  assert.equal(pickMonitor('1', list)?.monitor_name, '\\\\.\\DISPLAY4', 'saved by the name it is matched by');
});

test('the picture of a wider screen: the block where it sits, or the panels out at the edges', () => {
  assert.ok(sameShape({ w: 1920, h: 1080 }, { w: 2560, h: 1440 }));
  assert.ok(!sameShape({ w: 1920, h: 1080 }, { w: 2560, h: 720 }));
  const wide = { w: 3840, h: 1080 };
  const hd = { w: 1920, h: 1080 };
  const corner = [{ x: 0, y: 0, w: 0.25, h: 0.25 }];
  const at = (fit: 'keep' | 'spread', anchor: GameOverlayPrefs['anchor'] = 'center') => screenPicture(wide, hd, corner, { fit, anchor, scale: 1 });
  assert.deepEqual(at('keep').block, [0.25, 0, 0.5, 1]);
  assert.deepEqual(at('keep', 'top-left').block, [0, 0, 0.5, 1]);
  assert.deepEqual(at('keep', 'right').parts[0], [0.5, 0, 0.125, 0.25]);
  // Spread: the room is the whole screen, and the part in the corner reaches its corner.
  assert.deepEqual(at('spread').block, [0, 0, 1, 1]);
  assert.deepEqual(at('spread').parts[0], [0, 0, 0.125, 0.25]);
  const far = screenPicture(wide, hd, [{ x: 0.75, y: 0.75, w: 0.25, h: 0.25 }], { fit: 'spread', anchor: 'center', scale: 1 }).parts[0]!;
  assert.ok(Math.abs(far[0] + far[2] - 1) < 1e-9 && Math.abs(far[1] + far[3] - 1) < 1e-9);
});

/** Every module of src/ that `entry` loads with the page (static imports; types are not loaded), each with the first that asks for it. */
function modulesOf(entry: string): Map<string, string> {
  const src = new URL('../src/', import.meta.url);
  const out = new Map<string, string>([[entry, '']]);
  for (const from of out.keys()) {
    if (from.endsWith('.css')) continue;
    const text = readFileSync(new URL(from, src), 'utf8');
    for (const m of text.matchAll(/^[ \t]*(?:import|export)\s+(?!type\b)(?:([^;'"`]*?)\s*from\s*)?'([^'\n]+)'/gm)) {
      const names = /^\{([^}]*)\}$/.exec(m[1] ?? '')?.[1];
      if (names !== undefined && names.split(',').every((n) => !n.trim() || n.trim().startsWith('type '))) continue;
      const at = m[2]!.startsWith('@/') ? new URL(m[2]!.slice(2), src) : m[2]!.startsWith('.') ? new URL(m[2]!, new URL(from, src)) : null;
      const file = at && ['', '.ts', '/index.ts'].map((x) => new URL(at.href + x)).find((u) => /\.(ts|svelte|css)$/.test(u.pathname) && existsSync(u));
      const name = file && file.href.slice(src.href.length);
      if (name && !out.has(name)) out.set(name, from);
    }
  }
  return out;
}

test('the game overlay page loads no module of the app\'s own pages', () => {
  // Modules of the app's own pages. Vite shakes a module once for every page that shares it, so one
  // import here of one small function brings in all the main window uses of its module: take that
  // function from the small module of its own beside it (actionNames.ts, telemetryFormat.ts,
  // overlay/arcs.ts, designer/screenShape.ts, designer/keyState.ts and the like).
  const mustNot = ['lib/telemetry.ts', 'lib/missions.ts', 'lib/timers.ts', 'lib/daylight.ts', 'lib/makerTheme.ts', 'lib/overlay/items.ts', 'lib/overlay/graphic.ts', 'lib/overlay/stream.ts', 'lib/cockpit/grid.ts', ...['catalog', 'designs', 'designStream', 'editor', 'keys', 'overlayDesigns', 'pageLogic', 'panelOverlay', 'panelStream', 'partOptions', 'share', 'shapes', 'wheel'].map((n) => `lib/designer/${n}.ts`)];
  const reached = modulesOf('gameOverlay.ts');
  assert.ok(reached.has('components/designer/PanelBody.svelte') && reached.has('lib/designer/panel.ts'), 'the walk reads the imports');
  assert.deepEqual(mustNot.filter((n) => !existsSync(new URL(`../src/${n}`, import.meta.url))), [], 'the list names real files');
  assert.deepEqual(mustNot.filter((n) => reached.has(n)).map((n) => `${n} from ${reached.get(n)}`), []);
});

test('bundle budget: the game overlay page is small, silent and loads no screen of the app', (t) => {
  const dist = new URL('../dist/', import.meta.url);
  const at = new URL('remote-manifest.json', dist);
  if (!existsSync(at)) {
    assert.ok(!process.env.OVERLAY_BUDGET, 'no build to measure');
    return t.skip('no build (npm run test:budget)');
  }
  const m = JSON.parse(readFileSync(at, 'utf8')) as Record<string, { file: string; css?: string[]; imports?: string[] }>;
  const files = new Set<string>();
  const walk = (k: string) => {
    const e = m[k];
    if (!e || files.has(e.file)) return;
    files.add(e.file);
    for (const c of e.css ?? []) files.add(c);
    for (const i of e.imports ?? []) walk(i);
  };
  walk('game-overlay.html');
  assert.ok(files.size > 0);
  // Loaded only while arranging.
  const layer = m['src/components/designer/ArrangeLayer.svelte'];
  assert.ok(layer && !files.has(layer.file), 'ArrangeLayer is a chunk of its own');
  assert.ok(!files.has(m['index.html']!.file));
  const text = [...files].filter((f) => f.endsWith('.js')).map((f) => readFileSync(new URL(f, dist), 'utf8')).join('\n');
  assert.ok(!text.includes('AudioContext') && !text.includes('speechSynthesis'), 'no sound code');
  const kb = Math.round([...files].reduce((n, f) => n + gzipSync(readFileSync(new URL(f, dist))).length, 0) / 1024);
  assert.ok(kb <= 200, `${kb} KB gzip`);
  t.diagnostic(`${kb} KB gzip in ${files.size} files`);
});

test('Show in game with Live telemetry off: the preview shows now, and it says Live telemetry must go on', async () => {
  const scene = (k: string) => samples.game_overlay_scenes[k]!;
  /** The store over made-up answers: what the switch gets, then what the preview gets. */
  const host = (afterSet: string, afterPreview: string) => {
    const asked: string[] = [];
    const h = {
      status: null as GameOverlayStatus | null,
      error: null as string | null,
      async set(p: GameOverlayPatch) {
        asked.push(`set ${p.design} ${p.enabled}`);
        h.status = scene(afterSet);
        return true;
      },
      async preview() {
        asked.push('preview');
        h.status = scene(afterPreview);
        return true;
      },
    };
    return { h, asked };
  };
  const d = { id: 'overlay-2', name: 'Combat' };
  const off = host('telemetry-off', 'preview');
  const n = await showInGameWith(d, off.h);
  assert.deepEqual(off.asked, ['set overlay-2 true', 'preview']);
  assert.equal(n?.tone, 'warning');
  assert.equal(n?.title, 'Combat shows for 20 seconds only');
  assert.match(n!.text!, /preview now.*Turn on Live telemetry/i);
  assert.ok(!/whenever the game runs/.test(n!.text!), 'never the promise it will show with the game');
  // Live telemetry on: the promise stands.
  const on = await showInGameWith(d, host('game-not-running', 'preview').h);
  assert.deepEqual([on?.tone, on?.text], ['success', 'A preview for 20 seconds now, then whenever the game runs.']);
  // No preview: why not, in the card's words.
  const no = await showInGameWith(d, host('telemetry-off', 'telemetry-off').h);
  assert.deepEqual([no?.tone, no?.text], ['warning', gameOverlayLine(scene('telemetry-off'), { design: 'Combat', monitor: null }).text]);
  // Refused: the store's words.
  const refused = { ...host('off', 'off').h, error: 'No.', set: async () => false };
  assert.deepEqual(await showInGameWith(d, refused), { tone: 'error', title: 'Not shown over the game', text: 'No.' });
});
