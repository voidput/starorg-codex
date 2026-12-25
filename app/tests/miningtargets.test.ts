// Ore targets: keys, matching, add/merge/remove, plan rows, storage (src/lib/miningTargets.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { TARGETS_MAX, TARGETS_PREFIX, addTargets, loadTargets, planTargets, removeTarget, saveTargets, targetFor, targetKey } from '../src/lib/miningTargets.ts';
import type { TotalRow } from '../src/lib/wikelo.ts';

const mem = () => {
  const m = new Map<string, string>();
  return { m, s: { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) } };
};
const blocked = {
  getItem: () => {
    throw new Error('blocked');
  },
  setItem: () => {
    throw new Error('blocked');
  },
  removeItem: () => {
    throw new Error('blocked');
  },
};
const row = (name: string, amount: number, unit = 'SCU', min_quality: number | null = null): TotalRow => ({ id: `${name}|${unit}`, key: name, name, unit, amount, min_quality, uses: [], picked: false });

test('keys are trimmed and lowercased', () => {
  assert.equal(targetKey('  Taranite '), 'taranite');
});

test('a mineral matches by name or refined name, case ignored', () => {
  const t = addTargets([], [{ name: 'Quantanium', scu: null, min_quality: null, from: 'hand' }]);
  assert.equal(targetFor(t, 'QUANTANIUM')?.key, 'quantanium');
  assert.equal(targetFor(t, 'Quantanium (Raw)', 'Quantanium')?.key, 'quantanium');
  assert.equal(targetFor(t, 'Quantanium (Raw)', null), null);
  assert.equal(targetFor(t, 'Agricium'), null);
});

test('adding again moves last; a plan amount replaces, a hand entry keeps it; larger quality wins', () => {
  let t = addTargets([], [
    { name: 'Agricium', scu: 2, min_quality: 300, from: 'plan' },
    { name: 'Gold', scu: null, min_quality: null, from: 'hand' },
  ]);
  t = addTargets(t, [{ name: 'agricium', scu: null, min_quality: 100, from: 'hand' }]);
  assert.deepEqual(t.map((x) => x.key), ['gold', 'agricium']);
  assert.equal(t[1].scu, 2);
  assert.equal(t[1].min_quality, 300);
  assert.equal(t[1].from, 'plan');
  t = addTargets(t, [{ name: 'Agricium', scu: 0.5, min_quality: 500, from: 'plan' }]);
  assert.equal(t[1].scu, 0.5);
  assert.equal(t[1].min_quality, 500);
  assert.deepEqual(removeTarget(t, 'gold').map((x) => x.key), ['agricium']);
});

test('the cap drops the oldest', () => {
  const add = Array.from({ length: TARGETS_MAX + 5 }, (_, i) => ({ name: `Ore ${i}`, scu: null, min_quality: null, from: 'hand' as const }));
  const t = addTargets([], add);
  assert.equal(t.length, TARGETS_MAX);
  assert.equal(t[0].key, 'ore 5');
});

test('plan targets: SCU rows not ticked, with amount and quality', () => {
  const rows = [row('Taranite', 1.5, 'SCU', 400), row('Copper', 0.2), row('Some Part', 2, 'x'), row('Iron', 0)];
  const got = new Set(['Copper|SCU']);
  assert.deepEqual(planTargets(rows, got), [{ name: 'Taranite', scu: 1.5, min_quality: 400, from: 'plan' }]);
});

test('storage round trip per scope; empty forgets; junk and blocked storage read as none', () => {
  const { m, s } = mem();
  const t = addTargets([], [{ name: 'Beryl', scu: 1, min_quality: null, from: 'plan' }]);
  saveTargets(s, 'i/LIVE', t);
  assert.deepEqual(loadTargets(s, 'i/LIVE'), t);
  assert.deepEqual(loadTargets(s, 'i/PTU'), []);
  saveTargets(s, 'i/LIVE', []);
  assert.equal(m.has(TARGETS_PREFIX + 'i/LIVE'), false);
  m.set(TARGETS_PREFIX + 'x', '{"not":"a list"}');
  assert.deepEqual(loadTargets(s, 'x'), []);
  m.set(TARGETS_PREFIX + 'y', JSON.stringify([{ name: 'Hadanite', scu: -1, from: 'odd' }, { name: '' }, 7]));
  assert.deepEqual(loadTargets(s, 'y'), [{ key: 'hadanite', name: 'Hadanite', scu: null, min_quality: null, from: 'hand' }]);
  assert.deepEqual(loadTargets(blocked, 'i/LIVE'), []);
  saveTargets(blocked, 'i/LIVE', t);
  assert.deepEqual(loadTargets(null, 'i/LIVE'), []);
});
