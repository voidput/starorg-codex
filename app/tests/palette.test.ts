/** Ctrl+K: where each hit opens, what was not read, the keys, and the mock's matching. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GROUP_LABEL, MIN_QUERY, SETUP_COMMANDS, screenOf, step, stillMatches, unread } from '../src/lib/palette.ts';
import { FEATURES } from '../src/components/wizard/features.ts';
import { fold, group, rank } from '../src/lib/contract/mock-palette.ts';

test('every kind of hit has a label and a screen', () => {
  const rs = readFileSync(new URL('../../crates/starorg-core/src/palette.rs', import.meta.url), 'utf8');
  const body = /pub enum HitKind \{([^}]*)\}/.exec(rs)![1]!;
  const kinds = [...body.matchAll(/^\s+([A-Z]\w+),/gm)].map((m) => m[1]!.replace(/(?!^)([A-Z])/g, '-$1').toLowerCase());
  assert.deepEqual(Object.keys(GROUP_LABEL).sort(), kinds.sort());
  assert.equal(Number(/MIN_QUERY: usize = (\d+)/.exec(rs)![1]), MIN_QUERY);
  assert.equal(screenOf({ to: 'ship', hull: 'x' }), 'ships');
  assert.equal(screenOf({ to: 'blueprint', key: 'x' }), 'blueprints');
  assert.equal(screenOf({ to: 'blueprint-mission', title: 't', record: 'r', generator: 'g' }), 'blueprints');
  assert.equal(screenOf({ to: 'mission-text', key: 'x' }), 'strings');
  assert.equal(screenOf({ to: 'shop-item', key: 'x' }), 'shops');
  assert.equal(screenOf({ to: 'loot-item', id: 'x' }), 'loot');
  assert.equal(screenOf({ to: 'record', name: 'x' }), 'explorer');
});

test('what was not read is said with the way to read it', () => {
  assert.deepEqual(unread({ game_data: 'ready', shops: 'ready', loot: 'ready' }, 'LIVE'), []);
  const missing = unread({ game_data: 'missing', shops: 'missing', loot: 'missing' }, 'PTU');
  assert.deepEqual(missing.map((u) => u.id), ['read', 'shops']);
  assert.equal(missing[0]!.text, 'Ships, missions, blueprints and loot of PTU not read yet');
  assert.equal(unread({ game_data: 'ready', shops: 'ready', loot: 'outdated' }, 'LIVE')[0]!.text, 'Loot of LIVE not read yet');
  // Setup comes before any reading.
  assert.deepEqual(unread({ game_data: 'not-set-up', shops: 'ready', loot: 'missing' }, 'PTU').map((u) => u.id), ['setup']);
});

test('setup opens from here, all of it or one part', () => {
  assert.deepEqual(SETUP_COMMANDS[0], { id: 'setup', label: 'Open setup', only: null });
  // Every feature of setup, and starting up, has its command.
  assert.deepEqual(SETUP_COMMANDS.slice(1).map((c) => c.only).sort(), [...FEATURES, 'startup'].sort());
  assert.equal(new Set(SETUP_COMMANDS.map((c) => c.id)).size, SETUP_COMMANDS.length);
  // The row for a channel that is not set up says the same words.
  assert.equal(unread({ game_data: 'not-set-up', shops: 'ready', loot: 'missing' }, 'PTU')[0]!.action, SETUP_COMMANDS[0]!.label);
});

test('the keys stay inside the list', () => {
  assert.equal(step(0, 3, 'ArrowDown'), 1);
  assert.equal(step(2, 3, 'ArrowDown'), 2);
  assert.equal(step(0, 3, 'ArrowUp'), 0);
  assert.equal(step(0, 0, 'ArrowDown'), -1);
  assert.equal(step(0, 0, 'ArrowUp'), -1);
  assert.equal(step(1, 30, 'PageDown'), 9);
  assert.equal(step(1, 30, 'x'), null);
});

test('hits of the last answer stay only while they still match', () => {
  assert.ok(stillMatches({ name: 'Frost Cooler' }, 'cool fr'));
  assert.ok(!stillMatches({ name: 'Frost Cooler' }, 'frosty'));
});

test('the mock ranks as Rust does and caps a group', () => {
  assert.equal(fold('  A03 "Canuto"  Rifle '), 'a03 canuto rifle');
  assert.deepEqual(['frost cooler', 'frost', 'cool', 'ooler ros', 'frost x'].map((q) => rank('frost cooler', q)), [0, 1, 2, 3, null]);
  const hits = Array.from({ length: 30 }, (_, i) => ({ name: `Frost ${i}`, detail: '', target: { to: 'shop-item' as const, key: String(i) } }));
  const [g] = group('shop-item', hits, 'frost', 5);
  assert.deepEqual([g!.total, g!.hits.length], [30, 5]);
  assert.deepEqual(group('shop-item', hits, 'f', 5), []);
});
