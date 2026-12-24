// The browser mock's halves of telemetry_signals and the cockpit layouts file
// (lib/contract/mock-signals.ts, mock-cockpit.ts): the Rust rules, synthetic values only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mockSignals, type MockSignalsInput } from '../src/lib/contract/mock-signals.ts';
import { createCockpitMock, envelopeProblem } from '../src/lib/contract/mock-cockpit.ts';
import { SIGNALS } from '../src/lib/designer/signals.ts';

const base: MockSignalsInput = { streaming: true, replay: false, t: 12, step: 'ship', lights: true, gear: false, shields: true, now: 1_795_000_000_000, seq: 1 };

test('mock signals: every plain signal, no identity one, moving with time', () => {
  const a = mockSignals(base);
  for (const d of SIGNALS) assert.equal(d.id in a.values, !d.identity, d.id);
  assert.ok(!JSON.stringify(a).includes('identity.'));
  const b = mockSignals({ ...base, t: 20 });
  assert.notEqual(a.values['ship.speed'], b.values['ship.speed']);
  assert.deepEqual(a.values['control.gear'], { key: 'UP', on: false, pending: false, caution: false });
});

test('mock signals: no stream is NO DATA, on foot is NO SHIP, a replay has no alert engine', () => {
  const off = mockSignals({ ...base, streaming: false });
  assert.equal(off.values['ship.speed'], null);
  assert.deepEqual(off.values['game.link'], { key: 'off', on: null, pending: false, caution: false });
  assert.equal(off.values['game.running'], false);
  const foot = mockSignals({ ...base, step: 'foot' });
  assert.deepEqual(foot.values['ship.hull'], { special: 'no_ship' });
  assert.deepEqual(foot.values['control.lights'], { special: 'no_ship' });
  const rep = mockSignals({ ...base, replay: true });
  assert.deepEqual(rep.values['alert.hull_half'], { special: 'na' });
});

test('mock cockpit file: rev counts up, a stale base_rev and a bad envelope are refused', () => {
  const fail = (code: string, m: string): never => {
    throw Object.assign(new Error(m), { code });
  };
  const m = createCockpitMock(fail);
  assert.equal(m.handlers.cockpit_layouts_get().state, 'none');
  const doc = { v: 1, rev: 0, panels: { p1: { name: 'x' } }, looks: {}, layouts: [] };
  assert.equal(m.handlers.cockpit_layouts_save({ req: { doc, base_rev: 0 } }).doc.rev, 1);
  assert.throws(() => m.handlers.cockpit_layouts_save({ req: { doc, base_rev: 0 } }), { code: 'stale' });
  assert.throws(() => m.handlers.cockpit_layouts_save({ req: { doc: { ...doc, panels: { 'bad id': {} } }, base_rev: 1 } }), { code: 'invalid' });
  assert.equal(m.handlers.cockpit_layouts_get().doc.rev, 1);
  assert.match(envelopeProblem({ ...doc, v: 2 }) ?? '', /version/);
  assert.match(envelopeProblem({ ...doc, layouts: Array(17).fill({}) }) ?? '', /16/);
});
