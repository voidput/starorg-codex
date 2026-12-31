// Display sets and the "Open cockpit" button (src/lib/displaySets.ts): the defensive
// parser, the monitor a line means, how a line opens, what stays as it is, the button's rules.
// Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  DISPLAY_LAST_KEY,
  DISPLAY_SETS_KEY,
  FIRST_SCREEN,
  MAX_SETS,
  MAX_SET_DEVICES,
  MAX_SET_NAME,
  MAX_SET_WINDOWS,
  buttonDoes,
  countText,
  deviceName,
  deviceStop,
  devicesFor,
  devicesOf,
  entriesFromDevices,
  entriesFromOpen,
  findMonitor,
  firstOpen,
  freeSlot,
  freshSetId,
  lastValue,
  newEntry,
  openTargets,
  parseLast,
  parseSets,
  placeEntry,
  placeOnPick,
  putSet,
  refOf,
  screenOf,
  sendDevices,
  setProblem,
  setsJson,
  slotsShown,
  staysPut,
  targetText,
  usedBefore,
  windowsOf,
  type DeviceEntry,
  type DisplaySet,
  type ScreensNow,
  type SetEntry,
  type WindowEntry,
} from '../src/lib/displaySets.ts';
import type { LanDevice, LanStatus } from '../src/lib/contract/lan.ts';
import { VIEW_CHOSEN_KEY, VIEW_DESIGN_KEY, viewWin } from '../src/lib/designer/viewer.ts';
import { builtinDesignOf } from '../src/lib/designer/builtins/designs.ts';
import { DISPLAY_SLOTS, displayKeys, monitorLabel, monitorName, monitorPlaces, type DisplayGeometry, type DisplaySlot, type MonitorInfo } from '../src/lib/display.ts';

const mon = (name: string | null, x: number, y: number, width: number, height: number): MonitorInfo => ({ name, x, y, width, height, scale: 1, primary: x === 0 && y === 0 });
const MAIN = mon('MOCK-MAIN', 0, 0, 2560, 1440);
const EDGE = mon('MOCK-EDGE', 0, 1440, 2560, 720);
const DESK = [MAIN, EDGE];
const line = (o: Partial<WindowEntry> = {}): WindowEntry => ({ ...newEntry(), ...o });
const dev = (device: string, o: Partial<DeviceEntry> = {}): DeviceEntry => ({ kind: 'device', device, device_name: `Test ${device}`, screen: 'd1', screen_name: 'Flight', ...o });
const set = (id: string, name = id, entries: SetEntry[] = [line()]): DisplaySet => ({ id, name, entries });
const read = (sets: unknown, v: unknown = 1) => parseSets(JSON.stringify({ v, sets }));

test('sets go out and come back the same', () => {
  const s = set('set-1', 'Flight desk', [line({ screen: 'builtin:flight', screen_name: 'Flight', monitor: refOf(EDGE), mode: 'fullscreen' }), line({ mode: 'borderless' })]);
  assert.deepEqual(parseSets(setsJson([s])), { state: 'ok', sets: [s] });
});

test('hostile or damaged values never throw and never get through', () => {
  for (const bad of [null, undefined, '', 'nope', '[]', 'null', '1', '"x"', '{}', '{"v":1}', '{"v":1,"sets":{}}', '{"v":"1","sets":[]}', '{"v":0,"sets":[]}', '[[['.repeat(5000)]) assert.deepEqual(parseSets(bad), { state: 'ok', sets: [] }, String(bad).slice(0, 20));
  assert.deepEqual(parseSets(JSON.stringify({ v: 1, sets: [], x: 'y'.repeat(140_000) })).sets, [], 'over the size limit');
  const e = line();
  // A set with a bad id, no name, no lines, or an id already there is left out; the rest stays.
  const got = read([null, 5, [], set('ok'), set('ok', 'again'), set('../x'), set('A'), { ...set('b'), id: 7 }, set('c', '  '), { ...set('d'), name: { toString: 1 } }, set('e', 'e', []), { ...set('f'), entries: 'x' }, set('g', 'g', [null, { kind: 'device', id: 'p1' }] as never), set('last')]);
  assert.deepEqual(got.sets.map((s) => s.id), ['ok', 'last']);
  // Limits.
  assert.equal(read(Array.from({ length: 40 }, (_, i) => set(`s${i}`))).sets.length, MAX_SETS);
  assert.equal(read([set('a', 'a', Array.from({ length: 9 }, () => e))]).sets[0]!.entries.length, MAX_SET_WINDOWS);
  assert.equal([...read([set('a', '\u{1F680}'.repeat(300))]).sets[0]!.name].length, MAX_SET_NAME, 'whole characters');
  assert.equal(read([set('a', 'Desk\n‮knab\u0000 two')]).sets[0]!.name, 'Desk knab two', 'no control or direction characters');
  // A line's own values.
  const l = (o: object) => read([set('a', 'a', [{ ...e, ...o } as WindowEntry])]).sets[0]!.entries[0] as WindowEntry;
  assert.equal(l({ screen: 'x'.repeat(201) }).screen, null);
  assert.equal(l({ screen: ['x'] }).screen, null);
  assert.equal(l({ mode: 'kiosk' }).mode, 'windowed');
  assert.equal(l({ mode: '__proto__' }).mode, 'windowed');
  assert.equal(l({ mode: 'fullscreen' }).mode, 'windowed', 'fullscreen needs a monitor');
  for (const m of [5, [], {}, { ...EDGE, x: 'a' }, { ...EDGE, x: 1e300 }, { ...EDGE, width: 0 }, { ...EDGE, height: -5 }]) assert.equal(l({ monitor: m }).monitor, null);
  assert.equal(l({ monitor: { ...EDGE, name: 'n'.repeat(300) } }).monitor!.name, null);
  assert.deepEqual(Object.keys(l({ evil: 1 })).sort(), ['kind', 'mode', 'monitor', 'screen', 'screen_name']);
  assert.equal(({} as Record<string, unknown>).evil, undefined);
});

test('device lines: one per device, eight at most, after the windows; damaged ones are left out', () => {
  const tablet = dev('0011223344556677', { screen: 'builtin-design-flight' });
  assert.deepEqual(parseSets(setsJson([set('a', 'a', [tablet])])).sets[0]!.entries, [tablet], 'a set of devices only');
  // Windows first: line n of them is display n.
  assert.deepEqual(read([set('a', 'a', [tablet, line({ mode: 'borderless' }), dev('p2'), line()])]).sets[0]!.entries, [line({ mode: 'borderless' }), line(), tablet, dev('p2')]);
  assert.deepEqual(read([set('a', 'a', [dev('p1'), dev('p1', { screen: 'd2' })])]).sets[0]!.entries, [dev('p1')], 'the first line of a device');
  const many = read([set('a', 'a', [...Array.from({ length: 12 }, (_, i) => dev(`p${i}`)), ...Array.from({ length: 9 }, () => line())])]).sets[0]!;
  assert.deepEqual([windowsOf(many).length, devicesOf(many).length], [MAX_SET_WINDOWS, MAX_SET_DEVICES]);
  assert.equal(devicesOf(many)[0]!.device, 'p0');
  const l = (o: object) => read([set('a', 'a', [line(), { ...dev('p1'), ...o } as never])]).sets[0]!.entries[1] as DeviceEntry | undefined;
  for (const bad of [null, 5, '', '../x', 'a b', 'x'.repeat(65), ['p1'], {}, '\u202Ep1']) {
    assert.equal(l({ device: bad }), undefined, JSON.stringify(bad));
    assert.equal(l({ screen: bad }), undefined, JSON.stringify(bad));
  }
  assert.equal(l({ device_name: 'Kit\n\u202Echen' })!.device_name, 'Kit chen');
  assert.equal([...l({ device_name: 'n'.repeat(500) })!.device_name!].length, 64);
  assert.deepEqual([l({ device_name: 7 })!.device_name, l({ screen_name: {} })!.screen_name], [null, null]);
  assert.deepEqual(Object.keys(l({ evil: 1, monitor: 1 })!).sort(), ['device', 'device_name', 'kind', 'screen', 'screen_name']);
  // The most a file can hold is read back whole.
  const full = Array.from({ length: MAX_SETS }, (_, i) => set(`s${i}`, `s${i}`, [...Array.from({ length: MAX_SET_WINDOWS }, () => line({ screen: 's'.repeat(64), screen_name: 'n'.repeat(120), monitor: { ...refOf(EDGE), name: 'm'.repeat(256), model: 'o'.repeat(64) }, theme: 't'.repeat(64) })), ...Array.from({ length: 8 }, (_, k) => dev(`${k}`.repeat(64), { device_name: 'n'.repeat(64), screen: 's'.repeat(64), screen_name: 'n'.repeat(120) }))]));
  assert.deepEqual(parseSets(setsJson(full)).sets, full);
  assert.equal(setProblem(set('a', 'a', [tablet]), []), null);
  assert.deepEqual(putSet([], set('a', 'a', [tablet, line()]))[0]!.entries, [line(), tablet]);
  assert.deepEqual([[line()], [tablet], [line(), line(), tablet, dev('p2')]].map((entries) => countText({ entries })), ['1 display', '1 device', '2 displays, 2 devices']);
});

const phone = (o: Partial<LanDevice> = {}): LanDevice => ({ id: 'p1', name: 'Test phone', added_ms: 1, last_seen_ms: 2, allow_actions: false, screens: true, screen: null, paired_by: 'qr', connected: true, ...o });
const lanNow = (o: Partial<LanStatus> = {}): LanStatus => ({ available: true, settings: { enabled: true, bind: null, port: 8766 }, state: 'listening', address: null, address_source: 'automatic', url: null, error: null, telemetry_on: true, devices: [phone()], max_devices: 8, pairing: null, pair_ended: null, request: null, streams: 0, never_served: [], ...o });
const screens: ScreensNow = { read: true, has: (id) => id === 'd1', fromPack: (id) => id === 'packed' };

test('what stops a device line, each in its own words', () => {
  const why = (e: DeviceEntry, l: LanStatus, s = screens) => deviceStop(e, l, s)?.why ?? null;
  assert.equal(why(dev('p1'), lanNow()), null);
  assert.equal(why(dev('p1'), lanNow({ devices: [phone({ connected: false })] })), null, 'away is no fault');
  assert.equal(why(dev('p1'), lanNow({ state: 'waiting_for_telemetry' })), null);
  assert.equal(why(dev('p1'), lanNow({ available: false, devices: [] })), 'no-lan');
  assert.equal(why(dev('p9'), lanNow()), 'unpaired');
  assert.equal(why(dev('p1'), lanNow({ settings: { enabled: false, bind: null, port: 1 }, state: 'off' })), 'lan-off');
  assert.match(deviceStop(dev('p1'), lanNow({ state: 'port_in_use' }), screens)!.text, /Port 8766 is in use/);
  assert.equal(why(dev('p1'), lanNow({ devices: [phone({ screens: false })] })), 'screens-off');
  assert.equal(why(dev('p1', { screen: 'packed' }), lanNow()), 'pack');
  assert.match(deviceStop(dev('p1', { screen: 'packed' }), lanNow(), screens)!.text, /Duplicate it in the Designer/);
  assert.equal(why(dev('p1', { screen: 'gone' }), lanNow()), 'missing');
  assert.equal(why(dev('p1', { screen: 'gone' }), lanNow(), { ...screens, read: false }), null, 'not read yet: nothing is called missing');
  assert.equal(why(dev('p1'), lanNow({ devices: null as never })), 'unpaired');
  // Its name now, else as picked.
  assert.deepEqual([deviceName(dev('p1'), lanNow()), deviceName(dev('p9'), lanNow()), deviceName(dev('p9', { device_name: null }), null)], ['Test phone', 'Test p9', 'A phone or tablet']);
});

test('sending: every line is tried, and each says how it went', async () => {
  const now = lanNow({ devices: [phone(), phone({ id: 'p2', name: 'Test tablet', connected: false }), phone({ id: 'p3', name: 'Off', screens: false }), phone({ id: 'p4', name: 'Refused' })] });
  const sent: string[] = [];
  const go = (l: LanStatus | null, entries: DeviceEntry[]) => sendDevices(entries, l, screens, () => null, async (e) => (sent.push(e.device), e.device === 'p4' ? { refused: 'No.' } : { connected: !!l!.devices.find((d) => d.id === e.device)!.connected }));
  const r = await go(now, [dev('p9'), dev('p3'), dev('p4'), dev('p1'), dev('p2')]);
  assert.deepEqual(sent, ['p4', 'p1', 'p2'], 'a stopped line is not sent, and does not stop the next');
  assert.deepEqual(r, {
    failed: 3,
    lan: true,
    notes: ['Test p9: It is no longer paired. Pair it again, then pick it in the set.', 'Off: "Screens on this device" is off.', 'Refused: No.', 'Test phone: Flight opens now.', 'Test tablet: Flight opens when it comes back.'],
  });
  sent.length = 0;
  const none = await go(lanNow({ available: false, devices: [] }), [dev('p1')]);
  assert.deepEqual([none.failed, none.lan, sent.length], [1, false, 0], 'a build without LAN view');
  assert.match(none.notes[0]!, /^Test p1: Not available/);
  assert.equal((await go(null, [dev('p1')])).failed, 1);
  // Nothing is turned on by itself.
  const store = readFileSync(new URL('../src/lib/stores/displays.svelte.ts', import.meta.url), 'utf8');
  assert.doesNotMatch(store, /lan\.(screens|configure)\(/);
});

test('"Save what is open now as a set" takes the devices with a screen set from the PC', () => {
  const l = lanNow({ devices: [phone({ screen: 'd1' }), phone({ id: 'p2' }), phone({ id: 'p3', screen: 'd1', screens: false })] });
  assert.deepEqual(entriesFromDevices(l, () => 'Flight'), [dev('p1', { device_name: 'Test phone' })]);
  assert.deepEqual(entriesFromDevices({ ...l, available: false }, () => null), []);
  assert.deepEqual(entriesFromDevices(null, () => null), []);
});

test('a kind this version does not know is left out, not guessed at; a newer file is only said', () => {
  const s = read([set('a', 'a', [{ kind: 'wall', device: 'p1' } as never, line({ mode: 'borderless' })])]).sets[0]!;
  assert.deepEqual(s.entries, [line({ mode: 'borderless' })]);
  assert.deepEqual(read([set('a')], 2), { state: 'newer', sets: [] });
  const store = readFileSync(new URL('../src/lib/stores/displays.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /if \(this\.newer \|\|/, 'a newer file is never written over');
});

test('saving: a name of its own, at least one display, at most twelve sets', () => {
  const sets = [set('set-1', 'Desk'), set('set-2', 'Couch')];
  assert.equal(setProblem(set('set-3', 'New'), sets), null);
  assert.match(setProblem(set('set-3', '  '), sets)!, /name/);
  assert.match(setProblem(set('set-3', 'dESK'), sets)!, /Another set/);
  assert.equal(setProblem(set('set-1', 'Desk'), sets), null, 'its own name');
  assert.match(setProblem(set('set-3', 'x', []), sets)!, /at least one/);
  const many = Array.from({ length: MAX_SETS }, (_, i) => set(`set-${i + 1}`));
  assert.match(setProblem(set('new', 'x'), many)!, /At most 12/);
  assert.equal(setProblem(set('set-3', 'renamed'), many), null, 'an edit is no new one');
  assert.equal(freshSetId(sets), 'set-3');
  assert.deepEqual(putSet(sets, set('set-1', ' Renamed ')).map((s) => s.name), ['Renamed', 'Couch']);
  assert.deepEqual(putSet(sets, set('set-3', 'x')).map((s) => s.id), ['set-1', 'set-2', 'set-3']);
});

test('the monitor a line means: name and place, else the only one of its name', () => {
  assert.equal(findMonitor(refOf(EDGE), DESK), EDGE);
  const moved = mon('MOCK-EDGE', 2560, 0, 2560, 720);
  assert.equal(findMonitor(refOf(EDGE), [MAIN, moved]), moved, 'moved on the desk');
  assert.equal(findMonitor(refOf(EDGE), [MAIN]), null);
  const twin = mon('MOCK-EDGE', 2560, 1440, 2560, 720);
  assert.equal(findMonitor(refOf(twin), [EDGE, twin]), twin, 'two of one model: by place');
  assert.equal(findMonitor({ ...refOf(EDGE), x: 5 }, [EDGE, twin]), null, 'neither: not guessed');
  const nameless = [mon(null, 0, 0, 100, 100), mon(null, 100, 0, 100, 100)];
  assert.equal(findMonitor(refOf(nameless[1]!), nameless), nameless[1], 'no names: by place');
  assert.equal(findMonitor({ ...refOf(nameless[1]!), x: 7 }, nameless.slice(0, 1)), null);
});

test('how a line opens: fullscreen on its monitor, windowed when that is gone', () => {
  const full = line({ monitor: refOf(EDGE), mode: 'fullscreen' });
  const p = placeEntry(full, null, 'borderless', DESK);
  assert.equal(p.mode, 'fullscreen');
  assert.equal(p.req.fullscreen, true);
  assert.equal(p.req.frame, 'borderless', 'the frame it is left to is its own');
  assert.deepEqual(p.req.on, { name: 'MOCK-EDGE', x: 0, y: 1440 });
  assert.equal(p.gone, false);
  assert.ok(p.geometry!.y! >= EDGE.y && p.geometry!.y! < EDGE.y + EDGE.height, 'on that monitor');
  // The monitor is not there: windowed, nowhere in particular, and said (`gone`).
  const g = placeEntry(full, { width: 900, height: 500, x: 10, y: 1500, fullscreen: true, monitor: 'MOCK-EDGE' }, 'borderless', [MAIN]);
  assert.deepEqual([g.gone, g.mode, g.req.fullscreen, g.req.on, g.req.x, g.req.monitor, g.req.frame], [true, 'windowed', false, null, null, null, 'windowed']);
  assert.equal(g.req.width, 900, 'its size stays');
  // No monitor asked for: nothing is missing.
  const any = placeEntry(line({ mode: 'borderless' }), null, 'windowed', DESK);
  assert.deepEqual([any.gone, any.mode, any.geometry, any.req.width, any.req.on], [false, 'borderless', null, null, null]);
});

test('an open display that is already right is not opened again', () => {
  const p = placeEntry(line({ monitor: refOf(EDGE), mode: 'windowed' }), null, 'windowed', DESK);
  assert.equal(staysPut({ mode: 'windowed', monitor: EDGE }, p, true), true);
  assert.equal(staysPut({ mode: 'windowed', monitor: MAIN }, p, true), false);
  assert.equal(staysPut({ mode: 'windowed', monitor: null }, p, true), false);
  assert.equal(staysPut({ mode: 'borderless', monitor: EDGE }, p, true), false);
  // Wayland: the desktop decides where a window sits, but fullscreen has its monitor.
  assert.equal(staysPut({ mode: 'windowed', monitor: MAIN }, p, false), true);
  const f = placeEntry(line({ monitor: refOf(EDGE), mode: 'fullscreen' }), null, 'windowed', DESK);
  assert.equal(staysPut({ mode: 'fullscreen', monitor: MAIN }, f, false), false);
  assert.equal(staysPut({ mode: 'fullscreen', monitor: EDGE }, f, false), true);
});

test('"Save what is open now as a set": the open displays in order, with their screens', () => {
  const got = entriesFromOpen(
    [{ slot: 3, mode: 'fullscreen', monitor: null }, { slot: 1, mode: 'borderless', monitor: EDGE }],
    (s) => (s === 1 ? { id: 'd1', name: 'Flight' } : FIRST_SCREEN),
  );
  assert.deepEqual(got, [line({ screen: 'd1', screen_name: 'Flight', monitor: refOf(EDGE), mode: 'borderless' }), line()]);
  assert.deepEqual(parseSets(setsJson([set('a', 'a', got)])).sets[0]!.entries, got);
});

test('a set keeps the theme of each display; one from before themes says nothing about it', () => {
  const got = entriesFromOpen(
    [{ slot: 1, mode: 'borderless', monitor: EDGE }, { slot: 2, mode: 'windowed', monitor: null }],
    () => ({ id: 'd1', name: 'Flight' }),
    (s) => (s === 1 ? 'reef' : null),
  );
  assert.deepEqual(got.map((e) => e.theme), ['reef', null]);
  assert.deepEqual(parseSets(setsJson([set('a', 'a', got)])).sets[0]!.entries, got);
  const old = parseSets(setsJson([set('a', 'a', [line()])])).sets[0]!.entries[0]!;
  assert.ok(!('theme' in old), 'the display keeps its own');
  const bad = parseSets(JSON.stringify({ v: 1, sets: [{ id: 'a', name: 'a', entries: [{ kind: 'window', screen: null, mode: 'windowed', theme: 7 }] }] })).sets[0]!.entries[0]!;
  assert.equal((bad as { theme?: unknown }).theme, null);
});

test('the button: opens what was last, closes what is open', () => {
  const sets = [set('set-1', 'Desk')];
  assert.deepEqual(parseLast(null), { slot: 1 });
  for (const l of [{ slot: 2 }, { set: 'set-1' }] as const) assert.deepEqual(parseLast(lastValue(l)), l);
  for (const bad of ['slot:7', 'slot:', 'set:', 'set:../x', 'x']) assert.deepEqual(parseLast(bad), { slot: 1 });
  assert.deepEqual(buttonDoes({ slot: 1 }, [], sets), { kind: 'open', slot: 1, label: 'Open cockpit' });
  assert.equal(buttonDoes({ slot: 2 }, [], sets).label, 'Open cockpit');
  assert.equal(buttonDoes({ set: 'set-1' }, [], sets).label, 'Open Desk');
  assert.deepEqual(buttonDoes({ set: 'gone' }, [], sets), { kind: 'open', slot: 1, label: 'Open cockpit' });
  assert.deepEqual(buttonDoes({ slot: 1 }, [1], sets), { kind: 'close', slots: [1], label: 'Close cockpit' });
  assert.deepEqual(buttonDoes({ slot: 1 }, [1, 3], sets), { kind: 'close', slots: [1], label: 'Close cockpit on display 1' });
  assert.deepEqual(buttonDoes({ slot: 1 }, [2, 3], sets), { kind: 'close', slots: [3], label: 'Close cockpit on display 3' });
  assert.deepEqual(buttonDoes({ set: 'set-1' }, [1, 2], sets), { kind: 'close', slots: [1, 2], label: 'Close cockpits' });
  // Devices only: nothing to close, a click sends it again, also with a display open.
  const devices = [set('set-1', 'Tablets', [dev('p1')])];
  for (const open of [[], [1, 2]] as const) assert.equal(buttonDoes({ set: 'set-1' }, open, devices).kind, 'open-set');
  assert.equal(buttonDoes({ set: 'set-1' }, [1], [set('set-1', 'Both', [line(), dev('p1')])]).kind, 'close', 'a set with a display closes it');
  assert.equal(freeSlot([]), 1);
  assert.equal(freeSlot([1, 3]), 2);
  assert.equal(freeSlot([1, 2, 3]), 4);
  assert.equal(freeSlot(DISPLAY_SLOTS), null);
});

test('a display nobody picked a screen for opens with Full dashboard once; every choice after that stays', () => {
  assert.equal(builtinDesignOf(FIRST_SCREEN.id)?.name, FIRST_SCREEN.name);
  const store = (o: Record<string, string>) => ({ getItem: (k: string) => o[k] ?? null });
  // What the store asks (displays.svelte.ts `#firstScreen`), over what is stored.
  const at = (o: Record<string, string>, slot: 1 | 2 = 1) => firstOpen({ screen: o[VIEW_DESIGN_KEY(viewWin(slot))] ?? null, chosen: VIEW_CHOSEN_KEY(viewWin(slot)) in o, used: usedBefore(store(o), slot) });
  assert.equal(at({}), 'new', 'never opened, never chose');
  // The settings save these without an open: no reason to speak of the pages it had.
  assert.equal(at({ 'starorg.telemetry.display.window': 'x', 'starorg.telemetry.display.frame': 'borderless', 'starorg.telemetry.display.page': 'missions' }), 'new');
  // 1.12 and 1.13 (the only 1.x with the display) said the shown page as it opened, under this key.
  assert.equal(at({ 'starorg.telemetry.display.shown': 'cockpit' }), 'upgrade');
  assert.equal(at({ 'starorg.telemetry.display.shown': 'cockpit' }, 2), 'new', 'display 2 is its own');
  const used = { 'starorg.telemetry.display.shown': 'cockpit' };
  assert.equal(at({ ...used, [VIEW_CHOSEN_KEY('display')]: '1' }), 'upgrade', 'chose Classic pages, which are gone');
  assert.equal(at({ [VIEW_CHOSEN_KEY('display')]: '1' }), 'upgrade');
  assert.equal(at({ ...used, [VIEW_DESIGN_KEY('display')]: 'mine' }), 'keep', 'has a screen, picked before the marker was there');
  // The marker is written with every choice, a set's line included.
  const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  assert.match(read('lib/designer/screenChoice.ts'), /localStorage\.setItem\(VIEW_CHOSEN_KEY\(win\), '1'\);/);
  assert.match(read('DisplayApp.svelte'), /function defaultCockpit\(\) \{\s*designId = FIRST_SCREEN\.id;\s*writeScreen\(win, FIRST_SCREEN\.id, FIRST_SCREEN\.name\);/);
  // Nothing stored, or storage blocked: Full dashboard in memory, never the pages of before.
  assert.match(read('DisplayApp.svelte'), /let designId = \$state<string>\(readKey\(VIEW_DESIGN_KEY\(win\)\) \|\| FIRST_SCREEN\.id\);/);
  assert.match(read('DisplayApp.svelte'), /designId = e\.newValue \|\| FIRST_SCREEN\.id;/);
  const s = read('lib/stores/displays.svelte.ts');
  assert.match(s, /this\.setScreen\(slot, screenOf\(e\)\.id, screenOf\(e\)\.name\)/);
  assert.match(s, /toast\('warning', `The display opens with \$\{FIRST_SCREEN\.name\}`, NOT_KEPT\)/);
  assert.match(s, /opensWith = \(slot: DisplaySlot\): string => this\.shows\[slot\] \|\| FIRST_SCREEN\.id;/);
  // Only an open display says it was used, and only once it shows its own cockpit: one opened for an
  // assistant's draft alone is still new.
  assert.match(read('DisplayApp.svelte'), /^  \$effect\(\(\) => \{\n    if \(draftHere\.on !== null \|\| started\) return;\n    started = true;\n    \/\/[^\n]*\n    publishUsed\(\);$/m);
  assert.equal(read('DisplayApp.svelte').match(/publishUsed\(\)/g)?.length, 1);
  assert.doesNotMatch(read('components/telemetry/displays/DisplaySettings.svelte'), /publishUsed/);
  // Display settings shows what a display opens with.
  assert.match(read('components/telemetry/displays/DisplaySettings.svelte'), /<ScreenSelect [^\n]*value=\{opensWith\}[^\n]*pickScreen\(slot, id, name\)/);
  // The button, a menu pick and the open when the game starts all ask first.
  assert.match(s, /this\.#firstScreen\(slot\);\s*await displayWin\.openSlot\(slot\);/);
  assert.match(s, /this\.#firstScreen\(b\.slot\);\s*await displayWin\.openSlot\(b\.slot, false\);/);
});

test('a set line with no cockpit (saved before 2.3): Full dashboard where it is listed and opened, stored as it was', () => {
  assert.deepEqual([newEntry().screen, newEntry().screen_name], [FIRST_SCREEN.id, FIRST_SCREEN.name], 'a new line starts with it');
  const old = line({ screen: null, screen_name: null });
  assert.deepEqual(screenOf(old), FIRST_SCREEN);
  assert.deepEqual(screenOf(line({ screen: 'mine', screen_name: 'Mine' })), { id: 'mine', name: 'Mine' });
  const kept = parseSets(setsJson([set('a', 'a', [old])])).sets[0]!.entries[0] as WindowEntry;
  assert.equal(kept.screen, null, 'reading never rewrites it');
  const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  assert.match(read('components/telemetry/displays/DisplaySetsCard.svelte'), /displays\.nameOf\(screenOf\(e\)\.id\)/);
  assert.match(read('components/telemetry/displays/DisplaySetDialog.svelte'), /value=\{screenOf\(e\)\.id\}/);
  for (const f of ['ScreenSelect', 'DisplaySetsCard', 'DisplayButton', 'OpenOn', 'DisplaySettings', 'OpenNow']) assert.doesNotMatch(read(`components/telemetry/displays/${f}.svelte`), /classic pages/i, f);
});

test('a cockpit goes to a phone or tablet only where it can', () => {
  const now = lanNow({ devices: [phone(), phone({ id: 'p2', screens: false })] });
  const screens = { read: true, has: (id: string) => id === 'd1', fromPack: (id: string) => id === 'pack:a/x' };
  assert.deepEqual(devicesFor('d1', now, screens).map((d) => d.id), ['p1'], '"Screens on this device" is off on the other');
  assert.deepEqual(devicesFor('pack:a/x', now, screens), [], "a pack's screen stays on this PC");
  assert.deepEqual(devicesFor('d1', { ...now, available: false }, screens), []);
  assert.deepEqual(devicesFor('d1', { ...now, state: 'off' }, screens), []);
  assert.deepEqual(devicesFor('d1', null, screens), []);
});

test('sets are this PC\'s: their own keys, never in the layouts file that is exported', () => {
  const own = [DISPLAY_SETS_KEY, DISPLAY_LAST_KEY];
  assert.ok(!DISPLAY_SLOTS.flatMap((s) => Object.values(displayKeys(s))).some((k) => own.includes(k)));
  for (const f of ['designer/layouts.ts', 'designer/addImport.ts']) assert.doesNotMatch(readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8'), /displaySets/, f);
});

// ---- "Open on…" ----------------------------------------------------------------------------------

/** As Windows tells a desk: device paths for names, the model apart, two of one model, one unnamed. */
const win = (n: number, model: string | null, x: number, y: number, width: number, height: number): MonitorInfo => ({ ...mon(`\\\\.\\DISPLAY${n}`, x, y, width, height), model });
const WIN = [win(1, 'WIDE', 0, 0, 2560, 1440), win(2, 'TWIN', 2560, 0, 1920, 1080), win(3, 'TWIN', 4480, 0, 1920, 1080), win(4, 'MOCK EDGE', 0, 1440, 2560, 720)];
const at = (m: MonitorInfo, o: Partial<DisplayGeometry> = {}): DisplayGeometry => ({ width: 800, height: 300, x: m.x + 10, y: m.y + 20, fullscreen: false, monitor: m.name, ...o });
type Desk = { list?: readonly MonitorInfo[]; on?: Partial<Record<DisplaySlot, MonitorInfo | null>>; saved?: Partial<Record<DisplaySlot, DisplayGeometry>>; canPlace?: boolean; shows?: DisplaySlot[] };
const targets = ({ list = WIN, on = {}, saved = {}, canPlace = true, shows = [] }: Desk) => {
  const open = DISPLAY_SLOTS.filter((s) => s in on);
  const windows = open.map((slot) => ({ slot, monitor: on[slot] ? { ...on[slot]!, pixel_width: 1, pixel_height: 1 } : null }));
  return openTargets({ monitors: list, windows, open, saved: (s) => saved[s] ?? null, canPlace, shows: (s) => shows.includes(s) }).map((t) => `${t.monitor}:${t.slot}:${t.does}`);
};

test('the menu has one line per monitor, and a further window once a display is open', () => {
  assert.deepEqual(targets({ list: [WIN[0]!] }), ['0:1:opens'], 'one monitor, one line');
  assert.deepEqual(targets({}), ['0:1:opens', '1:1:opens', '2:1:opens', '3:1:opens']);
  assert.deepEqual(targets({ list: [WIN[0]!], on: { 1: WIN[0]! } }), ['0:1:replaces', 'null:2:opens']);
  // The strip has display 2 with this cockpit; the others open the free ones.
  assert.deepEqual(targets({ on: { 2: WIN[3]! }, shows: [2] }), ['0:1:opens', '1:1:opens', '2:1:opens', '3:2:shows', 'null:1:opens']);
  // Two on one monitor: a line each. One whose monitor is not told: a line of its own.
  assert.deepEqual(targets({ list: WIN.slice(0, 2), on: { 1: WIN[0]!, 2: WIN[0]!, 3: null } }), ['0:1:replaces', '0:2:replaces', '1:4:opens', 'null:3:replaces', 'null:4:opens']);
  // The main one comes first, wherever the system lists it.
  assert.equal(targets({ list: [WIN[1]!, WIN[0]!] })[0], '1:1:opens');
  // Nothing told: still a way to open one.
  assert.deepEqual(targets({ list: [] }), ['null:1:opens']);
});

test('a monitor takes the display that was there last, then one with no place; no open display is ever moved', () => {
  const saved = { 1: at(WIN[0]!), 2: at(WIN[3]!), 3: at(WIN[1]!) };
  assert.deepEqual(targets({ saved }), ['0:1:opens', '1:3:opens', '2:4:opens', '3:2:opens']);
  // Every closed display has a place elsewhere: it is said that one gives it up.
  const all = Object.fromEntries(DISPLAY_SLOTS.map((s) => [s, at(WIN[0]!)])) as Record<DisplaySlot, DisplayGeometry>;
  assert.equal(targets({ saved: all })[3], '3:1:moves');
  // All in use: the empty monitor opens nothing, and no further window is offered.
  const on = Object.fromEntries(DISPLAY_SLOTS.map((s) => [s, WIN[0]!])) as Record<DisplaySlot, MonitorInfo>;
  const full = targets({ on });
  assert.deepEqual(full.slice(-3), ['1:null:full', '2:null:full', '3:null:full']);
  assert.equal(full.length, 9);
  // Wayland tells no place: only the monitor's name counts, and a further window is always there.
  const wayland = targets({ list: [MAIN, EDGE], saved: { 2: at(MAIN, { x: 0, y: 0, monitor: 'MOCK-EDGE' }) }, canPlace: false });
  assert.deepEqual(wayland, ['0:1:opens', '1:2:opens', 'null:1:opens']);
});

test('a pick opens at the last place on that monitor, else centred there; on Wayland fullscreen', () => {
  const edge = WIN[3]!;
  const kept = placeOnPick(edge, at(edge), 'borderless', WIN, true);
  assert.deepEqual([kept.req.x, kept.req.y, kept.req.width, kept.mode], [10, 1460, 800, 'borderless']);
  assert.deepEqual(kept.geometry, at(edge));
  const other = placeOnPick(edge, at(WIN[0]!), 'windowed', WIN, true);
  assert.deepEqual([other.req.x, other.req.y, other.req.monitor, other.mode], [880, 1650, edge.name, 'windowed']);
  assert.deepEqual(other.req.on, { name: edge.name, x: 0, y: 1440 });
  assert.equal(placeOnPick(edge, at(edge, { fullscreen: true }), 'windowed', WIN, true).req.fullscreen, true, 'fullscreen as it was');
  assert.equal(placeOnPick(edge, null, 'windowed', WIN, true).mode, 'windowed', 'a first one');
  // Two of one name: the one picked, by its place.
  const twins = [MAIN, mon('SAME', 2560, 0, 1920, 1080), mon('SAME', 4480, 0, 1920, 1080)];
  const w = placeOnPick(twins[2]!, null, 'windowed', twins, false);
  assert.deepEqual([w.mode, w.req.fullscreen, w.req.on, w.frame], ['fullscreen', true, { name: 'SAME', x: 4480, y: 0 }, 'windowed']);
});

test('every line says what happens to the monitor, the display last', () => {
  const o = { shown: 'Combat', canPlace: true };
  assert.equal(targetText({ monitor: 3, slot: 4, does: 'opens' }, o), 'Opens here as Display 4');
  assert.equal(targetText({ monitor: 3, slot: 4, does: 'opens' }, { ...o, canPlace: false }), 'Opens here as Display 4, fullscreen');
  assert.equal(targetText({ monitor: 3, slot: 1, does: 'moves' }, o), 'Opens here as Display 1, which forgets its old place');
  assert.equal(targetText({ monitor: 3, slot: 2, does: 'replaces' }, o), 'Replaces Combat on Display 2');
  assert.equal(targetText({ monitor: 3, slot: 2, does: 'shows' }, o), 'Shows it now, on Display 2');
  assert.equal(targetText({ monitor: 3, slot: null, does: 'full' }, o), 'All 6 displays are open: close one first');
  assert.equal(targetText({ monitor: null, slot: 2, does: 'opens' }, o), 'Opens as Display 2, where the desktop puts it');
  assert.equal(targetText({ monitor: null, slot: 2, does: 'opens' }, { ...o, home: 'TWIN' }), 'Opens as Display 2 where that was last: TWIN');
});

test('a monitor is called by its model, never by a device path; where it sits tells twins apart', () => {
  assert.deepEqual(WIN.map((m, i) => monitorName(m, i)), ['WIDE', 'TWIN', 'TWIN', 'MOCK EDGE']);
  assert.equal(monitorName(win(4, null, 0, 0, 1, 1), 0), 'Monitor 4', "Windows' own number");
  assert.equal(monitorName({ name: '\\\\?\\odd' }, 1), 'Monitor 2');
  assert.equal(monitorName({ name: null }), 'A monitor');
  assert.equal(monitorName({ name: 'MOCK\u202E\n EDGE' }), 'MOCK EDGE');
  assert.deepEqual(monitorPlaces(WIN), ['main monitor', '1st, right of the main monitor', '2nd, right of the main monitor', 'below the main monitor']);
  assert.equal(monitorLabel(WIN[0]!, 0, WIN), 'WIDE, 2560 x 1440 (main)');
  assert.equal(monitorLabel(WIN[3]!, 3, WIN), 'MOCK EDGE, 2560 x 720, below the main monitor');
  assert.equal(new Set(WIN.map((m, i) => monitorLabel(m, i, WIN))).size, 4);
  assert.deepEqual(monitorPlaces([WIN[0]!, mon('A', -1920, 200, 1920, 1200), mon('B', -800, -600, 800, 600), mon('C', 0, 0, 1920, 1080)]), ['main monitor', 'left of the main monitor', 'above left of the main monitor', 'over the main monitor']);
  // Wayland counts each by its own scale: a main one at 2 with a plain one right of it.
  const main = { ...mon('A', 3840, 0, 5120, 2880), scale: 2, primary: true };
  const right = { ...mon('B', 4480, 0, 1920, 1080), primary: false };
  assert.equal(monitorPlaces([main, right], false)[1], 'right of the main monitor');
  assert.deepEqual(monitorPlaces([]), []);
});

test('a set remembers the model for when the monitor is gone, and still finds it by its name', () => {
  const ref = refOf(WIN[3]!);
  assert.equal(ref.model, 'MOCK EDGE');
  assert.equal('model' in refOf({ ...EDGE, model: 'MOCK-EDGE' }), false, 'the name says it already');
  const back = read([set('a', 'a', [line({ monitor: { ...ref, model: 'MOCK\u202E EDGE' } })])]).sets[0]!.entries[0] as WindowEntry;
  assert.deepEqual(back.monitor, ref);
  assert.equal(findMonitor(back.monitor!, WIN), WIN[3]);
  assert.equal(findMonitor(refOf(EDGE), [EDGE]), EDGE, 'one saved before models');
});

test('Display settings lists three displays, more with more monitors or once used', () => {
  assert.deepEqual(slotsShown(1, []), [1, 2, 3]);
  assert.deepEqual(slotsShown(4, [1]), [1, 2, 3, 4]);
  assert.deepEqual(slotsShown(2, [5]), [1, 2, 3, 4, 5]);
  assert.deepEqual(slotsShown(9, []), [...DISPLAY_SLOTS]);
});
