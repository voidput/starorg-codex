// The guns by name (lib/designer/guns.ts, the `guns` element): what a gun may be called and what is
// never claimed of it, the "+3 more", and that a file cannot change the source. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GUN_SIGNALS, GUN_WORD, gunWord, gunsFit, gunsOf } from '../src/lib/designer/guns.ts';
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
    rows: [{ name: 'Mock Badger', word: 'Ready' }, { name: 'Gun 2', word: 'Off', tone: 'warn' }, { name: 'Gun 3', word: 'Not known', tone: 'dim' }],
  });
  const g = gunsOf(ship('ship'));
  assert.ok(g.t === 'list' && g.rows.length === 4 && g.total === 4);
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
  const at = (h: number, total: number, rows = 8, w = 200) => gunsFit({ w, h, px: 14, total, rows });
  assert.deepEqual(at(100, 4), { shown: 4, more: 0, columns: 1, px: 14 });
  assert.deepEqual(at(70, 6), { shown: 2, more: 4, columns: 1, px: 14 }, 'the last line says how many more');
  assert.deepEqual(at(70, 6, 8, 700), { shown: 6, more: 0, columns: 2, px: 15 });
  assert.deepEqual(at(200, 6, 3), { shown: 3, more: 3, columns: 1, px: 14 }, 'the cap');
  assert.deepEqual(at(400, 12), { shown: 8, more: 4, columns: 1, px: 14 }, 'eight have names');
  assert.equal(at(400, 4, 8, 600).px, 22, 'room to spare: larger type');
  assert.equal(at(5, 3).shown, 1);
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
