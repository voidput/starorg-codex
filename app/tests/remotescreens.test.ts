// Screens on a paired device: the list's order and parsing (lib/remote/screens.ts), the signals an
// open design asks for (lib/designer/deviceSignals.ts), the transport's two routes, and source
// checks that the drawing part stays out of the page's first load. Synthetic values only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { FILL_MIN_WIDTH, FILL_SCREEN, REMOTE_SCREEN_KEY, ScreenChoice, fitsShape, isScreenId, offersFill, parsePcScreen, parseScreens, sortScreens, type ScreenItem } from '../src/lib/remote/screens.ts';
import { windowStore } from '../src/lib/remote/windowStore.ts';
import { signalsForDesign } from '../src/lib/designer/deviceSignals.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { parseDesign } from '../src/lib/designer/designs.ts';
import { FIRST_SCREEN } from '../src/lib/displaySets.ts';
import { heldFromDevices } from '../src/lib/designer/surfaces.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { createRemoteTransport } from '../src/lib/remote/transport.ts';

const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
const item = (id: string, o: Partial<ScreenItem> = {}): ScreenItem => ({ id, name: id, about: '', shape: 'wide', shapes: ['wide'], made_for: null, pages: 1, own: true, ...o });

test('the list is read as untrusted input', () => {
  assert.deepEqual(parseScreens(null), []);
  assert.deepEqual(parseScreens({ screens: 'x' }), []);
  const r = parseScreens({ screens: [{ id: '../x', name: 'a' }, null, { id: 'a', name: 5, shape: 'round', shapes: ['tall', 'x'], made_for: 'pen', pages: 99 }, { id: 'a', name: 'twice' }, ...Array.from({ length: 40 }, (_, i) => ({ id: `s${i}` }))] });
  assert.deepEqual(r[0], { id: 'a', name: 'Screen', about: '', shape: null, shapes: ['tall'], made_for: null, pages: 8, own: true });
  assert.ok(r.length <= 16);
  assert.ok(!isScreenId('a/b') && !isScreenId('') && !isScreenId(null) && isScreenId('builtin-design-on-foot'));
});

test('best for this shape first, touch before others, else as given', () => {
  const l = [item('wide'), item('any', { shapes: ['wide', 'tall'] }), item('tall', { shape: 'tall', shapes: ['tall'] }), item('tall-touch', { shape: 'tall', shapes: ['tall'], made_for: 'touch' })];
  assert.deepEqual(sortScreens(l, 'tall').map((s) => s.id), ['tall-touch', 'tall', 'any', 'wide']);
  assert.deepEqual(sortScreens(l, 'wide').map((s) => s.id), ['wide', 'any', 'tall-touch', 'tall']);
  assert.deepEqual(sortScreens(l, null).map((s) => s.id), ['tall-touch', 'wide', 'any', 'tall']);
  assert.equal(fitsShape(l[1]!, 'tall'), true);
  assert.equal(fitsShape(l[0]!, null), false);
});

test('a large screen is offered the screen that fills it, until one was opened or it was put away', () => {
  const o = { on: true, last: null, hidden: false, width: 1920, height: 945 };
  assert.equal(offersFill(o), true);
  assert.equal(offersFill({ ...o, width: FILL_MIN_WIDTH - 1, height: 800 }), false, 'a small tablet');
  assert.equal(offersFill({ ...o, width: 1440, height: 2560 }), false, 'upright');
  assert.equal(offersFill({ ...o, on: false }), false, 'screens off on the PC');
  assert.equal(offersFill({ ...o, on: null }), false, 'before the PC answered');
  assert.equal(offersFill({ ...o, last: 'builtin-design-flight' }), false);
  assert.equal(offersFill({ ...o, hidden: true }), false);
  // It opens a ready-made screen that is there, arranged for a monitor.
  assert.deepEqual(FILL_SCREEN, FIRST_SCREEN);
  const d = BUILTIN_DESIGNS.find((b) => b.design.id === FILL_SCREEN.id)!.design;
  assert.equal(d.name, FILL_SCREEN.name);
  assert.ok(d.pages.every((p) => p.forms.wide));
});

test('an open design asks for the signals it reads, its page logic included', () => {
  const d = parseDesign({ kind: 'design', id: 'd', name: 'D', hints: { shape: 'tall', look: 'hud', follow_maker: true }, pages: [{ id: 'p', name: 'P', panels: [{ id: 'a', panel: 'mine' }, { id: 'b', panel: 'gone' }], forms: {} }], logic: { on: true, rules: [{ page: 'p', when: { signal: 'game.on_foot', is: true } }] } })!.design;
  const mine = { panel: { format: 'starorg-codex-panel', version: 1, name: 'M', size: { default: [4, 4], min: [4, 4], max: [4, 4] }, elements: [{ kind: 'button', at: [0, 0, 24, 24], action: 'v_lights', state: 'control.lights' }] } } as never;
  assert.deepEqual(signalsForDesign(d, { mine }).sort(), ['control.lights', 'game.link', 'game.on_foot', 'ship.class']);
  // The ship maker's colours, picked on the device, need the ship's class too.
  const plain = { ...d, hints: { shape: d.hints.shape, look: d.hints.look } };
  assert.ok(!signalsForDesign(plain, { mine }).includes('ship.class'));
  assert.ok(!signalsForDesign(plain, { mine }, 'reef').includes('ship.class'));
  assert.ok(signalsForDesign(plain, { mine }, 'maker').includes('ship.class'));
  // Ids that are none of this build's are not asked for, however many a design names.
  const odd = { panel: { ...(mine as { panel: object }).panel, elements: Array.from({ length: 48 }, (_, i) => ({ kind: 'readout', at: [0, 0, 1, 1], signal: `later.signal_${i}` })) } } as never;
  assert.deepEqual(signalsForDesign(d, { mine: odd }).sort(), ['game.link', 'game.on_foot', 'ship.class']);
  for (const b of BUILTIN_DESIGNS) {
    const ids = signalsForDesign(b.design, {});
    assert.ok(ids.length <= 400, `${b.design.id}: the PC takes 400 ids at most`);
    // A ready-made screen made for a phone would show holes where a device gets no value.
    // Navigation is about where the player is: hidden, and it says so, until they allow it.
    for (const id of ids) assert.ok(id.startsWith('nav.') || !signalDef(id)?.identity, `${b.design.id} reads ${id}`);
    if (b.design.made_for === 'touch' && ids.some(heldFromDevices)) console.log(`${b.design.id}: NO DATA on a device for ${ids.filter(heldFromDevices).join(', ')}`);
  }
});

function pc(answers: Record<string, [number, unknown]>) {
  const sent: [string, string][] = [];
  const json = (status: number, v: unknown) => new Response(JSON.stringify(v), { status });
  const fetch = async (url: string, init: RequestInit = {}) => {
    const path = new URL(url).pathname;
    if (path === '/api/session/challenge') return json(200, { challenge: 'c'.repeat(43) });
    if (path === '/api/session') return json(200, { sid: 'a'.repeat(32), server_nonce: 'n'.repeat(22) });
    sent.push([path, String(init.body)]);
    const [status, v] = answers[path] ?? [404, { error: 'not_found' }];
    return json(status, v);
  };
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: { device: '0011223344556677', key: '00'.repeat(32) }, onUnpaired: () => assert.fail('still paired'), fetch: fetch as unknown as typeof globalThis.fetch });
  return { t, sent };
}

test('signals are read only while a screen is open, and only its own', async () => {
  const { t, sent } = pc({ '/api/c/cockpit_signals': [200, { version: 1, seq: 1, at_ms: 1, values: {} }] });
  await assert.rejects(t.call('telemetry_signals', {} as never), (e: { code: string }) => e.code === 'not-implemented');
  assert.equal(sent.length, 0);
  t.screens.want(['ship.speed']);
  await t.call('telemetry_signals', {} as never);
  assert.deepEqual(sent, [['/api/c/cockpit_signals', '{"ids":["ship.speed"]}']]);
  t.screens.want(null);
  await assert.rejects(t.call('telemetry_signals', {} as never), (e: { code: string }) => e.code === 'not-implemented');
  // The layouts file itself and any save stay refused before sending.
  for (const c of ['cockpit_layouts_get', 'cockpit_layouts_save', 'packs_documents']) await assert.rejects(t.call(c as never, {} as never), (e: { code: string }) => e.code === 'not-implemented');
  assert.equal(sent.length, 1);
});

test('the PC refusing screens is an error with its reason, not an unpairing', async () => {
  const { t } = pc({ '/api/c/cockpit_screens': [403, { error: 'screens_off' }], '/api/me': [200, { name: 'x', actions: 'device_off' }] });
  await assert.rejects(t.screens.list(), /Screens are off for this device/);
  assert.equal((await t.actions.me()).screens, undefined);
  const on = pc({ '/api/me': [200, { name: 'x', actions: 'ready', screens: true }], '/api/c/cockpit_screens': [200, { screens: [{ id: 'mine', name: 'Mine' }] }] });
  assert.equal((await on.t.actions.me()).screens, true);
  assert.deepEqual((await on.t.screens.list()).map((s) => s.id), ['mine']);
  await on.t.screens.one('mine');
  assert.equal(on.sent.at(-1)![1], '{"id":"mine"}');
});

/** This device's localStorage, kept over a refresh. */
function store() {
  const m = new Map<string, string>();
  return { m, getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
}
const PHONE = '0011223344556677';

test('a screen set on the PC opens once; after that Back or a pick here stands until it is set again', () => {
  const s = store();
  const c = new ScreenChoice(s);
  assert.equal(c.heard(null, PHONE), false, 'the device chooses');
  assert.equal(c.heard({ id: 'flight', rev: 1 }, PHONE), true);
  assert.equal(c.open, 'flight');
  // Asked every 4 s: the same setting is no news, open or not.
  assert.equal(c.heard({ id: 'flight', rev: 1 }, PHONE), false);
  c.pick(null);
  assert.equal(c.heard({ id: 'flight', rev: 1 }, PHONE), false);
  assert.deepEqual([c.open, c.last], [null, 'flight'], 'Back stands; the list marks it');
  c.pick('mine');
  assert.equal(c.heard({ id: 'flight', rev: 1 }, PHONE), false);
  assert.equal(c.open, 'mine', 'so does another pick');
  // The same screen set again is a new one to open.
  assert.equal(c.heard({ id: 'flight', rev: 2 }, PHONE), true);
  assert.equal(c.open, 'flight');
  // "The device chooses", then the PC sets one again.
  assert.equal(c.heard(null, PHONE), false);
  assert.equal(c.open, 'flight', 'nothing closes');
  assert.equal(c.heard({ id: 'mine', rev: 4 }, PHONE), true);
});

test('a refresh keeps the open screen, and a closed one closed', () => {
  const s = store();
  new ScreenChoice(s).heard({ id: 'flight', rev: 3 }, PHONE);
  let c = new ScreenChoice(s);
  assert.equal(c.open, 'flight');
  assert.equal(c.heard({ id: 'flight', rev: 3 }, PHONE), false, 'followed before the refresh');
  c.pick('mine');
  c = new ScreenChoice(s);
  assert.equal(c.heard({ id: 'flight', rev: 3 }, PHONE), false);
  assert.equal(c.open, 'mine');
  c.pick(null);
  c = new ScreenChoice(s);
  assert.equal(c.heard({ id: 'flight', rev: 3 }, PHONE), false);
  assert.deepEqual([c.open, c.last], [null, 'mine']);
  // Set while this page was away: opened when it is back.
  assert.equal(new ScreenChoice(s).heard({ id: 'flight', rev: 5 }, PHONE), true);
  // Paired again: the PC counts from the start.
  assert.equal(new ScreenChoice(s).heard({ id: 'mine', rev: 5 }, PHONE), true, 'a restored list counts up to the same number again');
  assert.equal(new ScreenChoice(s).heard({ id: 'flight', rev: 5 }, '8899aabbccddeeff'), true);
  // Junk in the storage, or none at all.
  s.m.set(REMOTE_SCREEN_KEY, '../x');
  assert.equal(new ScreenChoice(s).open, null);
  const none = new ScreenChoice(null);
  assert.equal(none.heard({ id: 'flight', rev: 1 }, PHONE), true);
  assert.equal(none.heard({ id: 'flight', rev: 1 }, PHONE), false);
  const blocked = () => {
    throw new Error('blocked');
  };
  const b = new ScreenChoice({ getItem: blocked, setItem: blocked, removeItem: blocked });
  assert.equal(b.heard({ id: 'flight', rev: 1 }, PHONE), true);
  b.pick(null);
  assert.equal(b.heard({ id: 'flight', rev: 1 }, PHONE), false);
});

test('two windows of one device each keep their own screen over a refresh', () => {
  const device = store();
  const [left, right] = [store(), store()];
  const open = (tab: ReturnType<typeof store>) => new ScreenChoice(windowStore(tab, device));
  open(left).pick('flight');
  const r = open(right);
  assert.equal(r.open, 'flight', 'a new window starts with the last pick');
  r.pick('mine');
  assert.deepEqual([open(left).open, open(right).open], ['flight', 'mine']);
  // Closed in one: still closed there, still open in the other.
  open(left).pick(null);
  assert.deepEqual([open(left).open, open(right).open], [null, 'mine']);
  // The first window never picked: what the other does later is not its own after a refresh.
  const quiet = store();
  open(right).pick('mine');
  assert.equal(open(quiet).open, 'mine');
  open(right).pick('flight');
  assert.equal(open(quiet).open, 'mine');
});

test('a screen set on the PC opens in both windows, one that was refreshed meanwhile too', () => {
  const device = store();
  const [left, right] = [store(), store()];
  const open = (tab: ReturnType<typeof store>) => new ScreenChoice(windowStore(tab, device));
  const l = open(left);
  open(right);
  assert.equal(l.heard({ id: 'flight', rev: 1 }, PHONE), true);
  assert.equal(open(right).heard({ id: 'flight', rev: 1 }, PHONE), true, 'followed by the other window only');
  assert.equal(open(right).heard({ id: 'flight', rev: 1 }, PHONE), false);
  assert.equal(open(store()).heard({ id: 'flight', rev: 1 }, PHONE), false, 'no news to a window opened later');
});

test('a window without storage of its own, or none at all, still works', () => {
  const device = store();
  windowStore(null, device).setItem('k', 'v');
  assert.equal(windowStore(null, device).getItem('k'), 'v');
  assert.equal(windowStore(null, null).getItem('k'), null);
  const blocked = () => {
    throw new Error('blocked');
  };
  const no = { getItem: blocked, setItem: blocked, removeItem: blocked };
  assert.equal(windowStore(no, device).getItem('k'), 'v');
  windowStore(no, no).setItem('k', 'v');
  windowStore(no, no).removeItem('k');
});

test('the PC names the screen in its answer about this device, only with screens on, and calls for it on the stream', async () => {
  assert.deepEqual(parsePcScreen({ id: 'mine', rev: 2, more: 1 }), { id: 'mine', rev: 2 });
  for (const v of [null, 'mine', {}, { id: '../x', rev: 1 }, { id: 'mine' }, { id: 'mine', rev: '1' }, { id: 'mine', rev: 1.5 }]) assert.equal(parsePcScreen(v), null, JSON.stringify(v));
  const me = async (o: object) => (await pc({ '/api/me': [200, { name: 'x', actions: 'device_off', ...o }] }).t.actions.me()).screen;
  assert.deepEqual(await me({ screens: true, screen: { id: 'mine', rev: 2 } }), { id: 'mine', rev: 2 });
  assert.equal(await me({ screen: { id: 'mine', rev: 2 } }), undefined);
  assert.equal(await me({ screens: true }), undefined);

  let asked = 0;
  let seen = 0;
  const json = (v: unknown) => new Response(JSON.stringify(v), { status: 200 });
  const fetch = async (url: string) => {
    const path = new URL(url).pathname;
    if (path === '/api/session/challenge') return json({ challenge: 'c'.repeat(43) });
    if (path === '/api/session') return json({ sid: 'a'.repeat(32), server_nonce: 'n'.repeat(22) });
    return new Response('event: me\ndata: {}\n\nevent: telemetry\ndata: {"session":1}\n\n', { status: 200 });
  };
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: { device: PHONE, key: '00'.repeat(32) }, onUnpaired: () => assert.fail('still paired'), onMe: () => asked++, fetch: fetch as unknown as typeof globalThis.fetch });
  const stop = await t.onTelemetry(() => seen++);
  await new Promise((r) => setTimeout(r, 50));
  stop();
  assert.deepEqual([asked, seen], [1, 1], 'the call is no telemetry event');
});

test('a screen that is not there any more: the list, and a line that says so', async () => {
  const { t } = pc({ '/api/c/cockpit_screens': [404, { error: 'no_screen' }] });
  await assert.rejects(t.screens.one('mine'), (e: { code: string }) => e.code === 'not-found');
  assert.match(src('components/remote/RemoteScreens.svelte'), /=== 'not-found'\) ongone\(\)/);
  assert.match(src('RemoteApp.svelte'), /function goneScreen\(\) \{\s*openScreen\(null\);\s*screenGone = true;/);
});

test('the PC picks a screen in the device row, only while its screens are on, and never a pack one', () => {
  const l = src('components/settings/LanDeviceList.svelte');
  const row = l.slice(l.indexOf('{#if d.screens}'), l.indexOf('Remove all</Button>'));
  assert.match(row, /<option value="">The device chooses<\/option>/);
  assert.match(row, /Open it now/);
  assert.doesNotMatch(l, /packItems|packGroups|designer\.shown/);
});

test('the designer is loaded with the tab only, and the tab presses and saves through nothing of its own', () => {
  const app = src('RemoteApp.svelte');
  assert.match(app, /import\('@\/components\/remote\/RemoteScreens\.svelte'\)/);
  assert.doesNotMatch(app, /import .* from '@\/(components|lib)\/designer/);
  assert.doesNotMatch(src('lib/remote/transport.ts') + src('lib/remote/screens.ts'), /import (?!type)[^;]*designer/);
  const s = src('components/remote/RemoteScreens.svelte');
  assert.doesNotMatch(s, /telemetry_trigger|\.press\(|\.save\(|\.change\(|\.ensure\(/);
  // The page grid's styles are its own import: without them every panel is a flat strip.
  assert.match(s, /import '@\/components\/designer\/designer\.css'/);
  // The route the PC serves the chunk by.
  assert.match(readFileSync(new URL('../src-tauri/src/lan/assets.rs', import.meta.url), 'utf8'), /"src\/components\/remote\/RemoteScreens\.svelte"/);
});

test('told to slow down, the page keeps what it shows and asks less; a screen is asked for again', async () => {
  const answers: Record<string, [number, unknown]> = { '/api/c/cockpit_signals': [200, { version: 1, at_ms: 1, values: { 'ship.speed': 5 } }], '/api/c/cockpit_screens': [429, { error: 'rate_limited' }] };
  const { t, sent } = pc(answers);
  t.screens.want(['ship.speed']);
  const read = async () => (await t.call('telemetry_signals', {} as never)) as unknown as { seq: number; values: Record<string, unknown> };
  // The PC sends no number of its own: an unchanged answer keeps this page's, a changed one counts up.
  const a = await read();
  assert.equal((await read()).seq, a.seq);
  answers['/api/c/cockpit_signals'] = [200, { version: 1, at_ms: 2, values: { 'ship.speed': 6 } }];
  const b = await read();
  assert.equal(b.seq, a.seq + 1);
  answers['/api/c/cockpit_signals'] = [429, { error: 'rate_limited' }];
  assert.deepEqual(await read(), b);
  const n = sent.length;
  for (let i = 0; i < 5; i++) assert.deepEqual(await read(), b);
  assert.equal(sent.length, n, 'nothing is asked for a second');
  // Another screen has no values to go on with: that is an error.
  t.screens.want(['ship.hull']);
  await assert.rejects(read(), (e: { code: string }) => e.code === 'busy');
  const list = t.screens.list();
  await new Promise((r) => setTimeout(r, 50));
  answers['/api/c/cockpit_screens'] = [200, { screens: [{ id: 'mine', name: 'Mine' }] }];
  assert.deepEqual((await list).map((s) => s.id), ['mine']);
});

test('the pairing question offers screens, on, and the device list has the switch', () => {
  const p = src('components/settings/PairingPanel.svelte');
  // On for each new request: the last answer is kept by request, not as a switch.
  assert.match(p, /const screens = \$derived\(request !== null && without !== request\.request\)/);
  assert.match(p, /It can then read these screens and their live values/);
  assert.match(p, /lan\.decide\(r\.request, true, screens\)/);
  assert.match(p, /lan\.decide\(r\.request, false\)/);
  assert.match(src('components/settings/LanDeviceList.svelte'), /lan\.screens\(d\.id, !d\.screens\)/);
});
