// Panel overlay sources (lib/designer/overlaySources.ts), the panel overlay page's model
// (lib/designer/panelOverlay.ts) and its stream (lib/designer/panelStream.ts); the TypeScript
// lists kept equal to the Rust projection's (app/src-tauri/src/designer/panel_overlay.rs).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { PANEL_SLOTS, defaultOverlaySize, freeSlot, panelOverlayUrl, parseOverlaySources } from '../src/lib/designer/overlaySources.ts';
import { EMPTY_PAGE, QUIET_MS, isStale, panelPage, readSource, readTeam, readValues, slotOf, type PanelPageView } from '../src/lib/designer/panelOverlay.ts';
import { openPanelStream } from '../src/lib/designer/panelStream.ts';
import { docForSave, dropOverlay, loadLayouts, putOverlay } from '../src/lib/designer/layouts.ts';
import { CRIME_STAT_SIGNALS } from '../src/lib/designer/surfaces.ts';
import { MAX_TEAM_ROWS, TEAM_KINDS, TEAM_SIZES } from '../src/lib/designer/panel.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';

const rust = readFileSync(new URL('../src-tauri/src/designer/panel_overlay.rs', import.meta.url), 'utf8');

test('slots and the CrimeStat list are the Rust ones', () => {
  const slots = /PANEL_SLOTS: \[&str; 8\] = \[([^\]]+)\]/.exec(rust)![1]!.match(/"([^"]+)"/g)!.map((s) => s.slice(1, -1));
  assert.deepEqual(slots, [...PANEL_SLOTS]);
  const crime = /CRIME_STAT_SIGNALS: \[&str; 4\] = \[([^\]]+)\]/.exec(rust)![1]!.match(/"([^"]+)"/g)!.map((s) => s.slice(1, -1));
  assert.deepEqual(crime, [...CRIME_STAT_SIGNALS]);
});

test('sources: slots only, fields by allowlist, saved and dropped through the document', () => {
  const s = parseOverlaySources({ 'panel-1': { name: 'Speed‮', panel: 'p-1', look: 'ops', w: 99999, h: 200, crime_stat: 'yes', evil: 1 }, 'custom-1': { panel: 'p' }, 'panel-2': { panel: '../x' } });
  assert.deepEqual(s, { 'panel-1': { name: 'Speed', panel: 'p-1', look: 'ops', w: 480, h: 200, crime_stat: false } });
  assert.equal(freeSlot(s), 'panel-2');
  assert.equal(panelOverlayUrl(8768, 'panel-1'), 'http://127.0.0.1:8768/p/panel-1');
  assert.deepEqual(defaultOverlaySize([8, 6]), { w: 480, h: 360 });
  let l = loadLayouts({ state: 'ok', doc: { v: 1, rev: 1, panels: {}, looks: {}, layouts: [], overlays: { 'panel-3': { panel: 'p-9', name: 'X' } } } });
  assert.equal(l.overlays['panel-3']!.panel, 'p-9');
  l = { ...l, ...putOverlay(l, 'panel-1', { name: 'A', panel: 'p-1', look: 'hud', w: 400, h: 300, crime_stat: false }) };
  const doc = docForSave(l);
  assert.deepEqual(Object.keys(doc.overlays!).sort(), ['panel-1', 'panel-3']);
  assert.deepEqual(Object.keys(docForSave({ ...l, ...dropOverlay(l, 'panel-3') }).overlays!), ['panel-1']);
});

test('the page reads its slot, its source and its values without trust', () => {
  assert.equal(slotOf('/p/panel-4'), 'panel-4');
  assert.equal(slotOf('/p/panel-9'), null);
  assert.equal(slotOf('/o/ship-bar'), null);
  const src = readSource({ id: 'panel-1', name: 'S', w: 640, h: 360, look: { builtin: 'ops' }, panel: { format: 'starorg-codex-panel', version: 1, name: 'P', size: { default: [8, 6] }, elements: [{ kind: 'button', at: [0, 0, 8, 8], action: 'v_self_destruct' }, { kind: 'readout', at: [8, 0, 8, 8], signal: 'ship.speed' }] } })!;
  assert.equal(src.look, BUILTIN_LOOKS.ops);
  assert.deepEqual(src.panel!.elements.map((e) => e.kind), ['readout'], 'a dangerous button would be removed here too');
  assert.equal(readSource({ id: 'x' }), null);
  const user = readSource({ id: 'panel-2', look: { doc: { ...BUILTIN_LOOKS.conduit, name: 'Mine' } }, panel: null })!;
  assert.equal(user.look.name, 'Mine');
  assert.equal(user.panel, null);
  const v = readValues({ values: { 'ship.speed': 212, 'identity.balance': 1, '<x>': 3 } }, 1, 5);
  assert.deepEqual(v.values, { 'ship.speed': 212 });
});

test('the stream turns events into the page model and reconnects after a closed source', () => {
  const opened: { url: string; listeners: Map<string, (e: { data: string }) => void>; s: { readyState: number; onerror: ((e: unknown) => void) | null; close(): void } }[] = [];
  const timers: (() => void)[] = [];
  const got: string[] = [];
  const st = openPanelStream('/p/panel-1/events', { source: (s) => got.push(`source:${(s as { id: string }).id}`), state: (l) => got.push(`state:${l}`), values: () => got.push('values'), connected: (on) => got.push(`on:${on}`), gone: () => got.push('gone'), alive: () => {}, team: () => got.push('team') }, {
    open: (url) => {
      const listeners = new Map<string, (e: { data: string }) => void>();
      const s = { readyState: 1, onerror: null as ((e: unknown) => void) | null, addEventListener: (n: string, f: (e: { data: string }) => void) => listeners.set(n, f), close() {} };
      opened.push({ url, listeners, s });
      return s;
    },
    setTimeout: (f) => (timers.push(f), timers.length),
    clearTimeout: () => {},
  });
  opened[0]!.listeners.get('hello')!({ data: JSON.stringify({ v: 1, source: { id: 'panel-1' } }) });
  opened[0]!.listeners.get('state')!({ data: JSON.stringify({ link: 'streaming' }) });
  opened[0]!.listeners.get('values')!({ data: '{"values":{}}' });
  assert.deepEqual(got, ['on:true', 'source:panel-1', 'state:streaming', 'values']);
  opened[0]!.s.readyState = 2;
  opened[0]!.s.onerror!(null);
  assert.equal(got.at(-1), 'on:false');
  timers.at(-1)!();
  assert.equal(opened.length, 2);
  opened[1]!.s.onerror!(null);
  assert.equal(got.at(-1), 'gone', 'a failed reconnect');
  st.stop();
});

test('no number outlives its stream: values go with the link or the connection, the panel after a failed reconnect', () => {
  let v: PanelPageView = EMPTY_PAGE;
  let now = 1000;
  const page = panelPage((x) => (v = x), () => now);
  const values = { values: { 'ship.speed': 212 } };
  const start = (link: string) => {
    page.alive();
    page.source({ id: 'panel-1', name: 'S', w: 640, h: 360, look: { builtin: 'ops' }, panel: null });
    page.state(link);
    page.values(values);
  };
  for (const link of ['streaming', 'replay', 'sample']) {
    start(link);
    assert.equal(v.values?.values['ship.speed'], 212, link);
    assert.ok(!isStale(v, now), link);
  }
  page.state('idle');
  assert.equal(v.values, null, 'the game stopped');
  page.values(values);
  assert.equal(v.values, null, 'nothing is drawn while idle');
  start('streaming');
  now += QUIET_MS;
  assert.ok(!isStale(v, now), 'a steady value is not stale while the app beats');
  assert.ok(isStale(v, now + 1));
  page.connected(false);
  assert.equal(v.values, null, 'the connection broke');
  assert.ok(v.source, 'the panel waits for one reconnect');
  page.gone();
  assert.equal(v.source, null);
  page.source('garbage');
  assert.equal(v.source, null);
});

const rs = (name: string) => new RegExp(`const ${name}: \\[&str; \\d+\\] = \\[([^\\]]+)\\]`).exec(rust)![1]!.match(/"([^"]+)"/g)!.map((x) => x.slice(1, -1));

test('Teammates on a source: off unless saved as true; the Rust lists are the same', () => {
  assert.deepEqual(rs('TEAM_KINDS'), [...TEAM_KINDS]);
  assert.deepEqual(rs('TEAM_SIZES'), [...TEAM_SIZES]);
  assert.match(rust, new RegExp(`MAX_TEAM_ROWS: f64 = ${MAX_TEAM_ROWS}\\.0`));
  const at = (teammates: unknown) => parseOverlaySources({ 'panel-1': { panel: 'p-1', teammates } })['panel-1']!;
  assert.equal(at(true).teammates, true);
  for (const v of [false, 'true', 1, null, undefined]) assert.ok(!at(v).teammates);
});

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

test('a team event is read field by field, never a place', () => {
  const t = readTeam({ ...samples.relay_team, evil: 'x' })!;
  assert.equal(t.members.length, samples.relay_team.members.length);
  for (const m of t.members) assert.deepEqual([m.place, m.system, m.ship_class, m.armistice], [null, null, null, null]);
  assert.ok(t.members.every((m) => !m.help || m.help.place === 'Place not shown'));
  assert.deepEqual(t.help, { ready: false, left_s: null, place: null, system: null });
  assert.ok(!('evil' in t));
  // A missing value stays unknown, a real 0 stays 0, nonsense is unknown.
  const odd = readTeam({ members: [{ name: 'A\u202e', hull: 0, shield: 7, health: '1', row: 'x', life: 'ok' }, null], fleet: [0, 5, -1, 'a'], count: 'x', target: { id: 3 } })!;
  assert.deepEqual([odd.members[0]!.name, odd.members[0]!.hull, odd.members[0]!.shield, odd.members[0]!.health, odd.members[0]!.row, odd.members[0]!.life], ['A', 0, null, null, 'waiting', null]);
  assert.deepEqual([odd.fleet, odd.count, odd.target, odd.link], [[0], 2, null, 'off']);
  for (const bad of [null, [], {}, { members: 'x' }]) assert.equal(readTeam(bad), null);
});

test('teammates show only in a panel with a team part, and go with the stream', () => {
  let v: PanelPageView = EMPTY_PAGE;
  const page = panelPage((x) => (v = x), () => 1000);
  const source = (elements: unknown[]) => ({ id: 'panel-1', name: 'S', w: 400, h: 300, panel: { format: 'starorg-codex-panel', version: 1, name: 'P', size: { default: [8, 6] }, elements }, look: { builtin: 'hud' } });
  page.source(source([{ kind: 'text', at: [0, 0, 24, 24], text: 'x' }]));
  page.state('streaming');
  page.team(samples.relay_team);
  assert.equal(v.team.team, null);
  page.source(source([{ kind: 'party', at: [0, 0, 24, 24] }]));
  page.team(samples.relay_team);
  assert.equal(v.team.state, 'ok');
  assert.ok(v.team.team!.members.length);
  page.state('idle');
  assert.equal(v.team.team, null);
  page.state('streaming');
  page.team(samples.relay_team);
  page.connected(false);
  assert.equal(v.team.team, null);
  // Sample data: the made-up team, and no real one beside it.
  page.state('sample');
  const made = v.team.team;
  assert.ok(made?.members.length);
  page.team(samples.relay_team);
  assert.equal(v.team.team, made);
});
