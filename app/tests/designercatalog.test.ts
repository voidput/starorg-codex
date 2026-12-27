// The signal picker's catalogue (lib/designer/catalog.ts): words, groups, filters, search; never identity.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { kindWords, pickableSignals, signalWords } from '../src/lib/designer/catalog.ts';
import { accepts } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';

test('ids and kinds in plain words', () => {
  assert.equal(signalWords('ship.fuel.hydrogen'), 'Fuel hydrogen');
  assert.equal(signalWords('control.ifcs.g_safe'), 'IFCS G safe');
  assert.equal(kindWords(signalDef('control.gear')!), 'state: UP, DEPLOYING, DOWN, RETRACTING');
  assert.match(kindWords(signalDef('ship.speed')!), /^number, m\/s/);
});

test('groups by family; identity never offered; filters and search narrow it', () => {
  const all = pickableSignals();
  assert.ok(all.length >= 3);
  assert.ok(!all.some((g) => g.family === 'identity'));
  assert.ok(!all.flatMap((g) => g.signals).some((d) => d.identity && d.family !== 'nav'));
  assert.equal(all.find((g) => g.family === 'nav')?.signals.length, 34, 'where the player is may be bound: it stays hidden until they show it');
  assert.equal(all.find((g) => g.family === 'timers')?.signals.length, 23, 'the timers, worked out with Live telemetry off');
  const bars = pickableSignals((d) => accepts('bar', d)).flatMap((g) => g.signals);
  assert.ok(bars.length > 0 && bars.every((d) => accepts('bar', d)));
  const fuel = pickableSignals(() => true, 'fuel hydro').flatMap((g) => g.signals.map((d) => d.id));
  assert.deepEqual(fuel, ['ship.fuel.hydrogen']);
  assert.deepEqual(pickableSignals(() => true, 'zzzz'), []);
});

test('actions: the game list by category when it answers, else the known ones; dangerous marked; bad names never', async () => {
  const { actionChoices } = await import('../src/lib/designer/catalog.ts');
  const game = [
    { action_name: 'v_lights', category: 'lights_controller' },
    { action_name: 'v_self_destruct', category: 'spaceship_general' },
    { action_name: 'Bad Name', category: 'spaceship_general' },
  ];
  const g = actionChoices(game, { dangerous: ['v_self_destruct'], known: [] });
  assert.deepEqual(g.map((x) => x.label), ['Lights', 'Ship']);
  assert.deepEqual(g[1]!.actions, [{ action: 'v_self_destruct', words: 'Self destruct', dangerous: true }]);
  const k = actionChoices(null, { dangerous: [], known: ['v_lights', 'v_lights', 'NOPE'], query: 'light' });
  assert.deepEqual(k[0]!.actions.map((a) => a.action), ['v_lights']);
});
