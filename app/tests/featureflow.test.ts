// Setup by features: which steps each choice needs, what goes with a tick, and exactly what
// "Set up" would change (components/wizard/features.ts, screens.ts, draft.svelte.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { blocker, clearDraft, emptyDraft, loadDraft, saveDraft } from '../src/components/wizard/draft.svelte.ts';
import { CHILDREN, COPY, FEATURES, changes, chainOf, cockpitChoice, newSetSaved, overlayChoice, recommend, screensChoice, setDiff, setMore, setOnly, setWant, startupChoice, stepsFor, wants, wantsMore, type Facts } from '../src/components/wizard/features.ts';
import { moreRows } from '../src/components/wizard/extras.ts';
import { freeSetName } from '../src/components/wizard/screens.ts';
import type { DisplaySet } from '../src/lib/displaySets.ts';
import { refOf } from '../src/lib/displaySets.ts';
import { DESK, STRIP } from './_desk.ts';

const RELAY = 'tools.starorg.relay';
const MCP = 'tools.starorg.mcp';
const names: Record<string, string> = { dashboard: 'Full dashboard', 'dashboard-phone': 'Pocket', systems: 'Ship systems', combat: 'Combat', flight: 'Flight' };
const off = { strings: false, telemetry: false, screens: false, gameOverlay: false, streamOverlay: false, phone: false };
const all = Object.fromEntries(FEATURES.map((f) => [f, true])) as Facts['has'];
const row = (id: string, requires: string[], on = false) => ({ id, name: id, description: '', requires, on, setup: null, experimental: true });
const channel = (state: 'missing' | 'set' | 'other') => ({ install: 'main', channel: 'LIVE', offered: true, user_cfg: '/g/LIVE/USER.cfg', line: { line: 'x = 1', state } });
const fresh = (over: Partial<Facts> = {}): Facts => ({
  firstRun: true,
  on: off,
  has: all,
  more: [row(RELAY, ['tools.starorg.telemetry']), row(MCP, [])],
  installSaved: false,
  installs: [{ id: 'main' }],
  tele: { channels: [channel('missing')], target: null, mode: 'metrics' },
  mainCockpit: null,
  nameOf: (id) => names[id.replace('builtin-design-', '')] ?? null,
  monitors: DESK,
  sets: [],
  setsLocked: false,
  auto: { open: false, close: false, trigger: 'server', what: 'last' },
  gameOverlay: { design: null, monitor: 'main', designs: [], ready: [{ id: 'builtin-overlay-a', name: 'Pilot' }], room: true, screenWords: (k) => (k === 'main' ? 'the main screen' : k) },
  window: { close_to_tray: false, minimize_to_tray: false, start_minimized: false, start_to_taskbar: false, tray_available: true },
  autostart: { available: true, reason: null, state: 'off', command: null, this: '/a' },
  ...over,
});
const set = (over: Partial<DisplaySet> = {}): DisplaySet => ({ id: 'set-1', name: 'Evening', entries: [{ kind: 'window', screen: 'builtin-design-combat', screen_name: 'Combat', monitor: refOf(STRIP), mode: 'fullscreen' }], ...over }) as DisplaySet;
/** Everything on already. */
const later = (over: Partial<Facts> = {}): Facts =>
  fresh({
    firstRun: false,
    on: all,
    installSaved: true,
    more: [row(RELAY, ['tools.starorg.telemetry'], true), row(MCP, [])],
    tele: { channels: [channel('set')], target: 'main/LIVE', mode: 'metrics' },
    mainCockpit: 'builtin-design-flight',
    sets: [set()],
    auto: { open: true, close: true, trigger: 'server', what: 'set:set-1' },
    gameOverlay: { ...fresh().gameOverlay!, design: 'overlay-1', designs: [{ id: 'overlay-1', name: 'Mine' }] },
    ...over,
  });
const want = (f: Facts, ...ids: (typeof FEATURES)[number][]) => {
  const d = emptyDraft();
  for (const id of ids) setWant(d, f, id, true);
  return d;
};
const ids = (d: ReturnType<typeof emptyDraft>, f: Facts) => changes(d, f).map((c) => c.id);

test('Live telemetry only: no channel, no enhancements, no game text written', () => {
  const f = fresh();
  const d = want(f, 'telemetry');
  assert.deepEqual(stepsFor(d, f), ['features', 'install', 'telemetry', 'cockpit', 'prefs', 'startup', 'review', 'apply']);
  assert.ok(!ids(d, f).includes('strings'));
  assert.deepEqual(ids(d, f), ['telemetry']);
  // Even with channels consented in a draft from before.
  d.channels = { LIVE: { consent: true, switch_language: null } };
  assert.ok(!ids(d, f).includes('strings'));
});

test('Live telemetry that is off starts from the channel its settings page shows, not the first listed', () => {
  const f = fresh({ tele: { channels: [channel('missing'), { ...channel('missing'), channel: 'PTU' }], target: 'main/PTU', mode: 'metrics' } });
  const d = want(f, 'telemetry');
  assert.match(changes(d, f)[0]!.text, /^Turns on Live telemetry for PTU\. Adds its line to PTU's USER\.cfg\.$/);
  d.telemetry.channel = 'main/LIVE';
  assert.match(changes(d, f)[0]!.text, /for LIVE/);
});

test('game text only: no telemetry step, and nothing else is changed', () => {
  const f = fresh();
  const d = want(f, 'strings');
  assert.deepEqual(stepsFor(d, f), ['features', 'install', 'channels', 'enhancements', 'prefs', 'startup', 'review', 'apply']);
  assert.deepEqual(ids(d, f), ['strings']);
  assert.ok(!stepsFor(d, fresh({ installSaved: true })).includes('install'));
});

test('everything: each part has its steps once, game text is written last', () => {
  const f = fresh();
  const d = want(f, ...FEATURES);
  assert.deepEqual(stepsFor(d, f), ['features', 'install', 'channels', 'enhancements', 'telemetry', 'cockpit', 'screens', 'overlays', 'prefs', 'startup', 'review', 'apply']);
  d.visited.push('prefs');
  d.startup.autostart = true;
  d.startup.minimized = true;
  assert.deepEqual(ids(d, f), ['prefs', 'telemetry', 'streamOverlay', 'phone', 'screens', 'gameOverlay', 'window', 'autostart', 'strings']);
});

test('a child ticks Live telemetry, and unticking that takes them along; both are said', () => {
  const f = fresh();
  for (const c of CHILDREN) {
    const d = emptyDraft();
    assert.match(setWant(d, f, c, true)!, /^Live telemetry is ticked too: .* needs it\.$/);
    assert.ok(wants(d, f, 'telemetry'));
    assert.equal(setWant(d, f, c, false), null, 'the parent stays');
    assert.ok(wants(d, f, 'telemetry'));
  }
  const d = want(f, 'screens', 'phone');
  assert.match(setMore(d, f, RELAY, true) ?? '', /^$/);
  assert.equal(setWant(d, f, 'telemetry', false), 'Unticked with it: Extra screens and MFDs, Phone or tablet, Share with your team.');
  assert.ok(!wants(d, f, 'screens') && !wants(d, f, 'phone') && !wantsMore(d, f, RELAY));
  assert.match(setMore(d, f, RELAY, true)!, /Live telemetry is ticked too: Share with your team/);
  assert.equal(setMore(emptyDraft(), f, MCP, true), null);
});

test('opened again: nothing touched means nothing to change', () => {
  const f = later();
  const d = emptyDraft();
  assert.deepEqual(stepsFor(d, f), ['features', 'startup', 'review', 'apply']);
  assert.deepEqual(changes(d, f), []);
  // Going over every part without changing anything is still nothing, but the game text, which is applied again.
  for (const id of FEATURES) if (id !== 'strings') d.revisit[id] = true;
  assert.deepEqual(stepsFor(d, f), ['features', 'telemetry', 'cockpit', 'screens', 'overlays', 'startup', 'review', 'apply']);
  assert.deepEqual(changes(d, f), []);
  assert.equal(screensChoice(d, f).target, 'keep');
  assert.equal(blocker('features', d, null, f), null);
});

test('unticking switches off and never deletes', () => {
  const f = later();
  const d = emptyDraft();
  setWant(d, f, 'strings', false);
  assert.deepEqual(changes(d, f), [], 'applied game text stays, and nothing is written');
  setWant(d, f, 'telemetry', false);
  const list = changes(d, f);
  assert.deepEqual(list.map((c) => [c.id, c.on]), [['more:tools.starorg.relay', false], ['streamOverlay', false], ['phone', false], ['auto', false], ['gameOverlay', false], ['telemetry', false]], 'Live telemetry last: the others need it');
  const text = list.map((c) => c.text).join(' ');
  assert.match(text, /Saved display sets stay/);
  assert.match(text, /Your overlays stay/);
  assert.match(text, /Paired devices stay paired/);
  assert.doesNotMatch(text, /delet|remov/i);
});

test('nothing touched changes nothing either while Live telemetry is off or not read', () => {
  // The switches of what needs it are still on: they wait for it, and nobody asked to turn them off.
  const none = { ...all, telemetry: false, screens: false, gameOverlay: false, streamOverlay: false, phone: false };
  for (const f of [later({ on: { ...all, telemetry: false } }), later({ tele: null, has: none, on: { ...all, telemetry: false } })]) {
    assert.deepEqual(changes(emptyDraft(), f), []);
    const s = emptyDraft();
    setOnly(s, f, 'startup');
    s.startup.autostart = true;
    assert.deepEqual(ids(s, f), ['autostart'], 'starting with the PC and nothing else');
    const t = emptyDraft();
    setWant(t, f, 'strings', true);
    t.revisit.strings = true;
    assert.deepEqual(ids(t, f), ['strings']);
  }
  // Unticked by the player, it goes off.
  const f = later({ on: { ...all, telemetry: false } });
  const d = emptyDraft();
  setWant(d, f, 'screens', false);
  assert.deepEqual(ids(d, f), ['auto']);
  const o = emptyDraft();
  o.startup.openOn = false;
  assert.deepEqual(ids(o, later()), ['auto']);
});

test('trying again after the new set was saved still opens that set with the game', () => {
  const f = fresh({ sets: [set()] });
  const d = want(f, 'screens');
  d.screens.target = 'new';
  d.startup.openOn = true;
  d.startup.what = 'new';
  const made = screensChoice(d, f).next!;
  newSetSaved(d, made.id);
  const g = { ...f, sets: [set(), made] };
  assert.equal(startupChoice(d, g).what, `set:${made.id}`);
  assert.equal(screensChoice(d, g).next!.id, made.id, 'the same set, not one more');
  // A pick of the player's own stays.
  d.startup.what = 'last';
  newSetSaved(d, made.id);
  assert.equal(startupChoice(d, g).what, 'last');
});

test('opened for one thing: only its steps, and only its changes', () => {
  const f = later();
  const d = emptyDraft();
  setOnly(d, f, 'screens');
  assert.deepEqual(stepsFor(d, f), ['screens', 'startup', 'review', 'apply']);
  assert.deepEqual(changes(d, f), []);
  const s = emptyDraft();
  setOnly(s, f, 'startup');
  assert.deepEqual(stepsFor(s, f), ['startup', 'review', 'apply']);
  s.startup.autostart = true;
  assert.deepEqual(ids(s, f), ['autostart']);
  // Its parent is not on: that comes along, and is set up first.
  const g = fresh({ installSaved: true, firstRun: false });
  const p = emptyDraft();
  setOnly(p, g, 'phone');
  assert.deepEqual(stepsFor(p, g), ['telemetry', 'cockpit', 'overlays', 'review', 'apply']);
  assert.deepEqual(ids(p, g), ['telemetry', 'phone']);
  const t = emptyDraft();
  setOnly(t, f, 'strings');
  assert.deepEqual(stepsFor(t, f), ['channels', 'enhancements', 'review', 'apply']);
  assert.deepEqual(ids(t, f), ['strings']);
});

test('the reasons a step cannot be left', () => {
  const f = fresh();
  assert.equal(blocker('features', emptyDraft(), null, f), 'Tick at least one thing, or close setup.');
  const d = want(f, 'screens');
  assert.equal(blocker('features', d, null, f), null);
  const old = fresh({ tele: { channels: [{ ...channel('missing'), offered: false }], target: null, mode: 'metrics' } });
  assert.equal(blocker('telemetry', d, null, old), 'Live telemetry needs game version 5.0 or newer. None of your channels has it.');
  assert.equal(blocker('telemetry', d, null, f), null);
  assert.equal(blocker('screens', d, null, f), null);
  d.screens.lines = screensChoice(d, f).lines.map((l) => ({ ...l, use: false }));
  assert.equal(blocker('screens', d, null, f), 'Tick at least one screen, or go back and untick Extra screens and MFDs.');
  d.screens.lines = null;
  d.screens.name = '  ';
  assert.ok(blocker('screens', d, null, f), "the set's own rule");
});

test('the recommended setup is the game text and nothing else', () => {
  const f = fresh();
  const d = want(f, 'telemetry', 'phone');
  d.preset = 'everything';
  d.extras = { [RELAY]: true };
  d.channels = { PTU: { consent: true, switch_language: null } };
  recommend(d, f);
  assert.deepEqual([d.want, d.preset, d.extras, d.channels], [{ strings: true }, 'recommended', {}, {}]);
  assert.deepEqual(ids(d, f), ['strings']);
  // With everything on it turns nothing off.
  const g = later();
  const e = emptyDraft();
  recommend(e, g);
  assert.deepEqual(ids(e, g), ['strings']);
});

test('extra screens: a new set, opened with the game by default', () => {
  const f = fresh();
  const d = want(f, 'screens');
  const c = screensChoice(d, f);
  assert.equal(c.target, 'new');
  assert.equal(c.next!.name, 'My screens');
  assert.equal(c.next!.entries.length, 3);
  assert.ok(!c.lines[0]!.use, 'the main screen is left free');
  assert.equal(startupChoice(d, f).what, 'new');
  assert.equal(startupChoice(d, f).openOn, false, 'off until the player says so');
  d.startup.openOn = true;
  assert.deepEqual(ids(d, f), ['telemetry', 'screens', 'auto']);
  assert.match(chainOf(d, f), /^Starts when you open it\. When you are in the game on a server: My screens opens \(.*Full dashboard on screen 3.*\)\.$/);
  d.startup.openOn = false;
  assert.deepEqual(ids(d, f), ['telemetry', 'screens']);
  assert.equal(freeSetName([set({ name: 'my screens' })]), 'My screens 2');
});

test('a saved set changes only when picked, line by line, and keeps what is not shown', () => {
  const tablet = { kind: 'device', device: 'd1', device_name: 'Tablet', screen: 'builtin-design-flight', screen_name: 'Flight' };
  const elsewhere = { kind: 'window', screen: 'builtin-design-flight', screen_name: 'Flight', monitor: { name: 'GONE', x: -9000, y: 0 }, mode: 'windowed' };
  const mine = set({ entries: [...set().entries, elsewhere, tablet] as DisplaySet['entries'] });
  const f = later({ sets: [mine] });
  const d = emptyDraft();
  d.revisit.screens = true;
  assert.equal(screensChoice(d, f).next, null, 'kept as it is until the player picks it');
  d.screens.target = 'set-1';
  let c = screensChoice(d, f);
  assert.deepEqual(c.next!.entries, mine.entries);
  assert.deepEqual(setDiff(c, f), []);
  d.screens.lines = c.lines.map((l) => (l.monitor.name === 'LEFT' ? { ...l, use: true } : l.monitor.name === 'STRIP' ? { ...l, screen: 'builtin-design-dashboard', screen_name: 'Full dashboard' } : l));
  c = screensChoice(d, f);
  assert.equal(c.next!.id, 'set-1');
  assert.deepEqual(c.next!.entries.map((e) => e.kind), ['window', 'window', 'window', 'device']);
  assert.deepEqual(c.next!.entries[1], elsewhere);
  assert.deepEqual(setDiff(c, f), ['Screen 3: Full dashboard in place of Combat.', `Adds ${names.dashboard && c.next!.entries[2]!.kind === 'window' ? f.nameOf((c.next!.entries[2] as { screen: string }).screen) : ''} on screen 2, fullscreen.`]);
  assert.deepEqual(ids(d, f), ['screens']);
  // Sets of a newer app are never written.
  assert.equal(screensChoice(d, { ...f, setsLocked: true }).target, 'keep');
});

test('the cockpit and the overlay: the saved choice stays until another is picked', () => {
  const f = later();
  const d = emptyDraft();
  d.revisit.telemetry = true;
  d.activity = 'combat';
  assert.equal(cockpitChoice(d, f), 'builtin-design-flight');
  assert.deepEqual(changes(d, f), []);
  d.mainCockpit = 'builtin-design-combat';
  assert.deepEqual(changes(d, f).map((c) => c.text), ['Shows Combat on the Live telemetry page.']);
  assert.equal(cockpitChoice({ ...emptyDraft(), activity: 'combat' }, fresh()), 'builtin-design-combat');
  assert.equal(overlayChoice(d, f).design, 'overlay-1');
  assert.equal(overlayChoice(emptyDraft(), fresh()).design, `${COPY}builtin-overlay-a`);
  assert.equal(overlayChoice(emptyDraft(), fresh({ gameOverlay: { ...fresh().gameOverlay!, room: false } })).design, null);
});

test('starting up: a copy that starts elsewhere is not touched unless asked', () => {
  const f = later({ autostart: { available: true, reason: null, state: 'other-copy', command: '/old', this: '/a' } });
  assert.deepEqual(changes(emptyDraft(), f), []);
  const d = emptyDraft();
  d.startup.autostart = true;
  assert.deepEqual(ids(d, f), ['autostart']);
  const n = later({ autostart: { available: false, reason: 'no', state: 'off', command: null, this: null } });
  assert.deepEqual(changes(d, n), []);
  // No tray: always the taskbar, and the saved choice of a place is left alone.
  const w = later({ window: { ...fresh().window!, start_minimized: true, tray_available: false } });
  assert.equal(startupChoice(emptyDraft(), w).where, 'taskbar');
  assert.deepEqual(changes(emptyDraft(), w), []);
});

test('More: the listed plugins in order, experimental ones too, missing ones not', () => {
  const p = (id: string, state = 'stopped') => ({ id, name: id, description: '', requires: [], enabled: false, experimental: true, state: { state } });
  const rows = moreRows([p('tools.starorg.bridge'), p(MCP), p('tools.starorg.nav'), p('tools.starorg.virpil', 'unavailable'), p(RELAY)] as never);
  assert.deepEqual(rows.map((r) => r.id), [RELAY, MCP, 'tools.starorg.bridge']);
  assert.ok(rows.every((r) => r.experimental));
});

test('a draft resumes at its step by name, and one thing keeps a draft of its own', () => {
  const store = new Map<string, string>();
  const g = globalThis as { localStorage?: unknown };
  const before = g.localStorage;
  g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) };
  try {
    const d = { ...want(fresh(), 'screens'), at: 'screens' as const, replace_ack: 'x' };
    saveDraft(d);
    const one = emptyDraft();
    setOnly(one, later(), 'phone');
    saveDraft(one);
    assert.equal(loadDraft()!.at, 'screens');
    assert.equal(loadDraft()!.replace_ack, null, 'asked again');
    assert.equal(loadDraft('phone')!.only, 'phone');
    clearDraft('phone');
    assert.equal(loadDraft('phone'), null);
    assert.ok(loadDraft());
    // Half a draft (a field from a later app is missing): the rest is filled in.
    store.set('starorg:setup-draft', JSON.stringify({ v: 2, want: { phone: true }, at: 'overlays' }));
    assert.equal(loadDraft()!.startup.autostart, null);
    assert.deepEqual(loadDraft()!.visited, ['features']);
    // Before 2.3 the Plugins step had Live telemetry, the overlay for OBS and LAN view.
    store.set('starorg:setup-draft', JSON.stringify({ reached: 5, extras: { 'tools.starorg.telemetry': true, lan: true, [MCP]: true } }));
    assert.deepEqual(loadDraft()!.want, { strings: true, telemetry: true, phone: true });
    assert.deepEqual(loadDraft()!.extras, { [MCP]: true });
    store.set('starorg:setup-draft', JSON.stringify({ reached: 5, extras: { overlay: true } }));
    assert.deepEqual(loadDraft()!.want, { strings: true, telemetry: true, streamOverlay: true }, 'with what it needs');
    store.set('starorg:setup-draft', JSON.stringify({ reached: 2 }));
    assert.deepEqual(loadDraft()!.want, { strings: true });
  } finally {
    g.localStorage = before;
  }
});

test('Live telemetry unticked and ticked again: what is on now stays on, and it says so', () => {
  const tele = ['tools.starorg.telemetry'];
  const f = later({ on: { ...all, screens: false }, more: [row('a', tele, true), row('b', tele)] });
  const d = emptyDraft();
  setWant(d, f, 'telemetry', false);
  assert.ok(!wants(d, f, 'gameOverlay') && !wantsMore(d, f, 'a'));
  assert.match(setWant(d, f, 'telemetry', true)!, /^Ticked again with it: /);
  assert.deepEqual([wants(d, f, 'telemetry'), wants(d, f, 'gameOverlay'), wants(d, f, 'screens'), wantsMore(d, f, 'a'), wantsMore(d, f, 'b')], [true, true, false, true, false]);
  assert.equal(setWant(d, f, 'telemetry', true), null);
});
