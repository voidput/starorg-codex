// The guns by name (lib/designer/guns.ts, the `guns` element): what a gun may be called and what is
// never claimed of it, the "+3 more", and that a file cannot change the source. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GUN_SIGNALS, GUN_WORD, gunGroups, gunWord, gunsFit, gunsOf } from '../src/lib/designer/guns.ts';
import { PANEL_FORMAT, parsePanel, signalsOf } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { heldFromDevices } from '../src/lib/designer/surfaces.ts';
import { mockSignals } from '../src/lib/contract/mock-signals.ts';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const ship = (step: 'ship' | 'foot') => mockSignals({ streaming: true, replay: false, t: 3, step, lights: true, gear: false, shields: true, now: 1, seq: 1 });
const of = (values: Record<string, unknown>) => gunsOf({ version: 4, seq: 1, at_ms: 1, values } as unknown as TelemetrySignals);
const st = (key: string) => ({ key, on: null, pending: false, caution: false });

test('each gun by name with its state; a gun without a name is numbered', () => {
  assert.deepEqual(of({ 'ship.guns.total': 11, 'ship.gun1.name': 'Mock Badger', 'ship.gun1.state': st('ready'), 'ship.gun2.name': { special: 'na' }, 'ship.gun2.state': st('off'), 'ship.gun3.state': st('unknown'), 'ship.gun4.state': { special: 'na' } }), {
    t: 'list',
    total: 11,
    rows: [{ name: 'Mock Badger', n: 1, word: 'Ready' }, { name: 'Gun 2', n: 1, word: 'Off', tone: 'warn' }, { name: 'Gun 3', n: 1, word: 'Not known', tone: 'dim' }],
  });
  const g = gunsOf(ship('ship'));
  assert.ok(g.t === 'list' && g.rows.length === 3 && g.rows[0]!.n === 2 && g.total === 4);
  assert.equal(gunsOf(ship('foot')).t, 'missing', 'no ship is said as such');
  assert.deepEqual(of({ 'ship.guns.total': { special: 'na' } }), { t: 'none' }, 'a seat without a list is not a ship without guns');
  assert.equal(gunsOf(null).t, 'missing');
});

test('nothing the game does not send is claimed: no heat, no ammunition', () => {
  const def = signalDef('ship.gun1.state')!;
  assert.ok(def.kind.t === 'state');
  assert.deepEqual([...def.kind.keys], [...Object.keys(GUN_WORD), 'unknown']);
  for (const k of def.kind.keys) assert.doesNotMatch(gunWord(k).word, /heat|ammo|empty/i);
  assert.equal(gunWord('overheated').word, 'Not known');
});

test('as many as fit, the rest counted', () => {
  const row = (name: string, n = 1) => ({ name, n, word: 'Ready' });
  const rows = (k: number, len = 14) => Array.from({ length: k }, (_, i) => row(String(i).padEnd(len, 'x')));
  const at = (h: number, r: ReturnType<typeof rows>, o: { total?: number; max?: number; w?: number } = {}) => gunsFit({ w: o.w ?? 200, h, px: 14, rows: r, total: o.total ?? r.length, max: o.max ?? 8 });
  assert.deepEqual(at(100, rows(4)), { shown: 4, more: 0, columns: 1, px: 16 });
  assert.deepEqual(at(70, rows(6)), { shown: 2, more: 4, columns: 1, px: 15 }, 'the last line says how many more');
  assert.equal(at(70, rows(6), { w: 700 }).shown, 6, 'two columns');
  const cap = at(200, rows(6), { max: 3 });
  assert.deepEqual([cap.shown, cap.more], [3, 3], 'the cap');
  const twelve = at(400, rows(8), { total: 12 });
  assert.deepEqual([twelve.shown, twelve.more], [8, 4], 'eight have names');
  assert.equal(at(400, rows(4), { w: 600 }).px, 22, 'room to spare: larger type');
  assert.equal(at(5, rows(3)).shown, 1);
  // The guns of an entry that is left out all count.
  assert.deepEqual([at(45, [row('A', 2), row('B', 3), row('C')], { total: 6 }).shown, at(45, [row('A', 2), row('B', 3), row('C')], { total: 6 }).more], [1, 4]);
  // A long name: smaller type before it is cut, never under 11 px.
  assert.ok(at(100, rows(2, 24), { w: 200 }).px < 14);
  assert.equal(at(100, rows(2, 48), { w: 100 }).px, 11);
});

test('the source is fixed: a file gives a row cap and nothing else', () => {
  const file = { format: PANEL_FORMAT, version: 1, name: 'Guns', size: { default: [12, 4], min: [4, 2], max: [24, 12] }, elements: [{ kind: 'guns', at: [0, 0, 24, 24], rows: 40, signal: 'identity.handle', label: 'x', text: 'y' }] };
  const r = parsePanel(file);
  assert.ok(r.ok, JSON.stringify(r));
  const { panel } = r;
  const el = panel.elements[0] as unknown as Record<string, unknown>;
  assert.equal(el.kind, 'guns');
  assert.ok(!('signal' in el) && !('label' in el) && !('text' in el));
  assert.ok(el.rows === undefined || Number(el.rows) <= 8);
  assert.deepEqual(signalsOf(panel).sort(), [...GUN_SIGNALS].sort());
  for (const id of GUN_SIGNALS) assert.ok(signalDef(id)?.identity === false && !heldFromDevices(id), id);
});

test('the classic combat list guards its data and uses the same words', () => {
  const s = src('../src/components/telemetry/Cockpit.svelte');
  assert.match(s, /Array\.isArray\(frame\?\.guns\)/);
  assert.match(s, /gunWord\(g\.state\)/);
});

test('the classic cockpit: equal guns as one with their number, the rest counted in guns', () => {
  const g = (name: string, state = 'ready') => ({ name, state });
  assert.deepEqual(gunGroups([g('A'), g('A'), g('B'), g('A', 'off'), g('')], 3), { groups: [{ name: 'A', state: 'ready', n: 2 }, { name: 'B', state: 'ready', n: 1 }, { name: 'A', state: 'off', n: 1 }], more: 1 });
  assert.deepEqual(gunGroups([], 3), { groups: [], more: 0 });
});

test('fill: one to eight guns are all listed, as large as the box allows', () => {
  const at = (k: number, wide = 1) => gunsFit({ w: 560, h: 420, px: 16, rows: Array.from({ length: k }, (_, i) => ({ name: `Mock Mantis ${i}`, n: 1, word: 'Ready' })), total: k, max: 8, large: true, wide });
  for (let k = 1; k <= 8; k++) assert.deepEqual([at(k).shown, at(k).more], [k, 0], String(k));
  assert.ok(at(1).px > 16 * 1.6 && at(1).px <= 16 * 3);
  assert.ok(at(8).px > 16 && at(8).px <= at(1).px);
  assert.ok(at(1, 1.4).px < at(1).px, 'a wide face: smaller, not cut');
});

test('only `fill` spreads the rows: a panel saved with size xl keeps its look', () => {
  const s = src('../src/components/designer/elements/GunsElement.svelte');
  assert.match(s, /large: el\.fill/);
  assert.doesNotMatch(s, /'xl'/);
  const file = (o: object) => parsePanel({ format: PANEL_FORMAT, version: 1, name: 'Guns', size: { default: [12, 4], min: [4, 2], max: [24, 12] }, elements: [{ kind: 'guns', size: 'xl', at: [0, 0, 24, 24], ...o }] });
  const el = (o: object) => { const r = file(o); assert.ok(r.ok, JSON.stringify(r)); return r.panel.elements[0] as { fill?: boolean }; };
  assert.equal(el({}).fill, undefined);
  assert.equal(el({ fill: true }).fill, true);
});
