// Collapsible sections: the stored lists of collapsed cards and finder groups, the arrow keys,
// and the blueprint markers summary / preview order.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { CARDS_KEY, GROUPS_KEY, arrowToggle, parseCollapsed, readCollapsed, withCollapsed, writeCollapsed } from '../src/lib/collapse.ts';
import { emWord, markerLine, markerSummary } from '../src/lib/bpmarkers.ts';
import type { Profile } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

/** A Map-backed localStorage for node. */
function fakeStorage() {
  const m = new Map<string, string>();
  (globalThis as { localStorage?: unknown }).localStorage = {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, String(v)),
    removeItem: (k: string) => void m.delete(k),
  };
  return m;
}

test('stored lists: malformed reads as nothing collapsed, duplicates and non-strings dropped', () => {
  assert.deepEqual(parseCollapsed(null), []);
  assert.deepEqual(parseCollapsed('not json'), []);
  assert.deepEqual(parseCollapsed('{"a":1}'), []);
  assert.deepEqual(parseCollapsed('["a", 3, "b", "a", null]'), ['a', 'b']);
  assert.deepEqual(parseCollapsed(JSON.stringify(['x'.repeat(201), 'ok'])), ['ok']);
});

test('withCollapsed adds once and removes, keeping the rest', () => {
  assert.deepEqual(withCollapsed([], 'a', true), ['a']);
  assert.deepEqual(withCollapsed(['a', 'b'], 'a', true), ['b', 'a']);
  assert.deepEqual(withCollapsed(['a', 'b'], 'a', false), ['b']);
  assert.deepEqual(withCollapsed(['b'], 'a', false), ['b']);
});

test('persistence: a card collapsed survives a reload; expanding the last one removes the key', () => {
  const m = fakeStorage();
  writeCollapsed(CARDS_KEY, withCollapsed(readCollapsed(CARDS_KEY), 'blueprints.finder', true));
  writeCollapsed(CARDS_KEY, withCollapsed(readCollapsed(CARDS_KEY), 'blueprints.starorg', true));
  assert.deepEqual(readCollapsed(CARDS_KEY), ['blueprints.finder', 'blueprints.starorg']);
  writeCollapsed(CARDS_KEY, withCollapsed(readCollapsed(CARDS_KEY), 'blueprints.finder', false));
  assert.deepEqual(readCollapsed(CARDS_KEY), ['blueprints.starorg']);
  writeCollapsed(CARDS_KEY, withCollapsed(readCollapsed(CARDS_KEY), 'blueprints.starorg', false));
  assert.equal(m.has(CARDS_KEY), false);
});

test('persistence: finder groups are kept per channel, scope and group-by', () => {
  fakeStorage();
  const live = GROUPS_KEY('steam', 'LIVE', 'channel', 'kind');
  writeCollapsed(live, ['armor']);
  assert.deepEqual(readCollapsed(live), ['armor']);
  assert.deepEqual(readCollapsed(GROUPS_KEY('steam', 'PTU', 'channel', 'kind')), []);
  assert.deepEqual(readCollapsed(GROUPS_KEY('steam', 'LIVE', 'all', 'kind')), []);
  assert.deepEqual(readCollapsed(GROUPS_KEY('steam', 'LIVE', 'channel', 'manufacturer')), []);
});

test('blocked storage: reads as nothing collapsed, writes are dropped', () => {
  (globalThis as { localStorage?: unknown }).localStorage = {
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
  assert.deepEqual(readCollapsed(CARDS_KEY), []);
  assert.doesNotThrow(() => writeCollapsed(CARDS_KEY, ['a']));
});

test('arrow keys: Left collapses an open header, Right expands a closed one, else not handled', () => {
  assert.equal(arrowToggle('ArrowLeft', true), false);
  assert.equal(arrowToggle('ArrowRight', false), true);
  assert.equal(arrowToggle('ArrowLeft', false), null);
  assert.equal(arrowToggle('ArrowRight', true), null);
  assert.equal(arrowToggle('Enter', true), null);
});

const profile = (): Profile => structuredClone(samples.get_profile);

test('marker summary of the sample profile: one line, every marker', () => {
  const p = profile();
  assert.equal(emWord(4), 'blue');
  assert.equal(emWord(0), 'plain');
  assert.equal(emWord(2), 'EM2');
  const s = markerSummary(p);
  assert.deepEqual(s.map((x) => x.label), ['[Owned]', '[Missing]', '[BP Owned]']);
  // samples (Recommended): blueprint list on, [Owned] on and blue (EM4), [Missing] off,
  // [BP Owned] on (the default since 1.13) and blue.
  assert.equal(markerLine(p), '[Owned] blue · [Missing] off · [BP Owned] blue');
  p.mission.title_owned = false;
  assert.equal(markerLine(p), '[Owned] blue · [Missing] off · [BP Owned] off');
});

test('marker summary follows the switches and says why a marker is off', () => {
  const p = profile();
  p.missions = true;
  p.mission.blueprints = true;
  p.mission.owned_marker = true;
  p.mission.owned_em = 4;
  p.mission.owned_line = false;
  p.mission.missing_marker = true;
  p.mission.missing_em = 0;
  p.mission.title_blueprint = true;
  p.mission.title_owned = true;
  p.mission.title_em = true;
  p.mission.title_bp_em = 3;
  assert.equal(markerLine(p), '[Owned] blue · [Missing] plain · [BP Owned] underline');
  p.mission.owned_line = true;
  p.mission.title_em = false;
  assert.equal(markerLine(p), '[Owned] blue, whole line · [Missing] plain · [BP Owned] plain');
  p.mission.blueprints = false;
  assert.equal(markerLine(p), '[Owned] off (no blueprint list) · [Missing] off (no blueprint list) · [BP Owned] plain');
  p.missions = false;
  assert.equal(markerLine(p), '[Owned] off (contracts off) · [Missing] off (contracts off) · [BP Owned] off (contracts off)');
});

