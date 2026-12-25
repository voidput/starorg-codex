// The rule builder's model (lib/designer/ruleEdit.ts): edits by path, the caps of 3.2 (depth 4, 16 leaves).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { addInto, canAdd, choicesFor, defaultLeaf, leafParts, makeLeaf, nodeAt, opsFor, removeNode, ruleDepth, ruleLeafCount, ruleWords, setGroupKind, setNode } from '../src/lib/designer/ruleEdit.ts';
import { RULE_MAX_LEAVES, type Rule } from '../src/lib/designer/rules.ts';
import { signalDef } from '../src/lib/designer/signals.ts';

const gear = { signal: 'control.gear', is: 'DOWN' } as const;
const slow = { signal: 'ship.speed', below: 40 } as const;

test('adding to no rule gives the leaf; to a leaf an all group; into a group by path', () => {
  let r = addInto(undefined, [], gear)!;
  assert.deepEqual(r, gear);
  r = addInto(r, [], slow)!;
  assert.deepEqual(r, { all: [gear, slow] });
  r = addInto(r, [], { signal: 'ship.altitude_radar', below: 100 }, 'any')!;
  assert.equal(ruleDepth(r), 3);
  r = addInto(r, [2], gear)!;
  assert.deepEqual(nodeAt(r, [2, 1]), gear);
  assert.equal(ruleWords(r), 'control.gear is DOWN and ship.speed is below 40 and (ship.altitude_radar is below 100 or control.gear is DOWN)');
});

test('the caps: no fifth level, no seventeenth leaf', () => {
  let r: Rule = { all: [{ any: [{ all: [gear] }] }] };
  assert.equal(ruleDepth(r), 4);
  assert.equal(canAdd(r, [0, 0], true), false, 'a group there would be level 5');
  assert.equal(canAdd(r, [0, 0]), true);
  r = { all: [gear] };
  for (let i = 1; i < RULE_MAX_LEAVES; i++) r = addInto(r, [], slow)!;
  assert.equal(ruleLeafCount(r), 16);
  assert.equal(canAdd(r, []), false);
  assert.equal(addInto(r, [], slow), null);
});

test('remove drops emptied groups; removing the root gives no rule; kinds switch', () => {
  const r: Rule = { all: [gear, { any: [slow] }] };
  assert.deepEqual(removeNode(r, [1, 0]), { all: [gear] });
  assert.equal(removeNode(r, []), undefined);
  assert.equal(removeNode({ all: [gear] }, [0]), undefined);
  assert.deepEqual(setGroupKind(r, [1], 'all'), { all: [gear, { all: [slow] }] });
  assert.deepEqual(setNode(r, [0], slow), { all: [slow, { any: [slow] }] });
});

test('leaves are made and read by parts; invalid values give null', () => {
  assert.deepEqual(makeLeaf('ship.speed', 'between', ['50', 10]), { signal: 'ship.speed', between: [10, 50] });
  assert.equal(makeLeaf('ship.speed', 'above', 'fast'), null);
  assert.equal(makeLeaf('ship.speed', 'is', { x: 1 }), null);
  assert.deepEqual(leafParts({ signal: 'a.b', not: 'X' }), { signal: 'a.b', op: 'not', value: 'X' });
  const gearDef = signalDef('control.gear');
  assert.deepEqual(opsFor(gearDef), ['is', 'not']);
  assert.deepEqual(choicesFor(gearDef), ['UP', 'DEPLOYING', 'DOWN', 'RETRACTING']);
  assert.equal(defaultLeaf('control.gear', gearDef).signal, 'control.gear');
  assert.ok(opsFor(signalDef('ship.speed')).includes('between'));
});
