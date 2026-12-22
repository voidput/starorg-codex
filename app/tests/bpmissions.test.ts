// Blueprints page, the Plan's Missions list: one entry per mission with what it awards and how
// much of it is still missing, most missing first; the mode, the search and the filters. Over the
// synthetic contract samples and synthetic rows. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEFAULT_PREFS, missionTitle, query, type FinderPrefs } from '../src/lib/bpfinder.ts';
import { leftText, missionKeys, missionLeft, missionList, missionSummary, missionWhere, tally } from '../src/lib/bpmissions.ts';
import { missionIndex } from '../src/lib/bpdetail.ts';
import type { BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintOwner, BlueprintRow } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const sample: BlueprintFinder = samples.blueprint_finder;
const LIVE = new Set(['LIVE']);
const ANY = { ownerChans: LIVE, chars: [] as string[] };
const P = (over: Partial<FinderPrefs> = {}): FinderPrefs => ({ ...DEFAULT_PREFS, ...over });
/** The rows the Missions list starts from: every filter but the mode and the search. */
const base = (data: BlueprintFinder, over: Partial<FinderPrefs> = {}) => query(data, P({ ...over, owned: 'all', search: '' }), { channels: ['LIVE'], characterName: (id) => id }).rows;
const summary = (l: ReturnType<typeof missionList>) => l.map((m) => [missionTitle(m.mission), m.owned, m.total, m.missing]);

test('one entry per mission: owned of total and missing, most missing first', () => {
  const l = missionList(sample, base(sample), ANY, LIVE, '', 'all');
  assert.deepEqual(summary(l), [
    ['Eliminate the Sample Warlord', 1, 4, 3],
    ['Recover the Cargo near [Location]', 1, 4, 3],
    ['Synthetic Courier Run', 0, 2, 2],
    ['SYN_Debug_Reward', 0, 1, 1],
  ]);
  // Still missing first, then owned; each part surest first.
  const w = l[0]!;
  const firstOwned = w.awards.findIndex((a) => a.state === 'owned');
  assert.ok(w.awards.slice(0, firstOwned).every((a) => a.state !== 'owned'));
  assert.ok(w.awards.slice(firstOwned).every((a) => a.state === 'owned'));
  assert.equal(missionKeys(l).size, new Set(l.flatMap((m) => m.awards.map((a) => a.row.key))).size);
});

test('modes: Not owned keeps missions with something left to get; Owned those with something owned', () => {
  const missing = missionList(sample, base(sample), ANY, LIVE, '', 'missing');
  assert.ok(missing.every((m) => m.missing > 0));
  const owned = missionList(sample, base(sample), ANY, LIVE, '', 'owned');
  assert.deepEqual(owned.map((m) => missionTitle(m.mission)), ['Eliminate the Sample Warlord', 'Recover the Cargo near [Location]']);
  // The counts stay over everything the mission awards.
  assert.deepEqual(summary(owned)[0], ['Eliminate the Sample Warlord', 1, 4, 3]);
});

test('filters narrow what each mission lists; a mission with nothing left drops out', () => {
  const l = missionList(sample, base(sample, { kind: ['fps-weapon'] }), ANY, LIVE, '', 'all');
  assert.ok(l.every((m) => m.awards.every((a) => a.row.kind === 'fps-weapon')));
  assert.ok(l.length > 0 && l.length < 4);
});

// Synthetic rows: maybe owned, search by mission and by blueprint.
const mission = (title: string, over: Partial<BlueprintMission> = {}): BlueprintMission => ({ title, record: title.replace(/ /g, '_'), generator: `gen_${title.replace(/ /g, '_')}`, factions: [], reputation: [], systems: [], kinds: [], requires: null, contracts: 1, rep_changes: [], ...over });
const earn = (m: number, over: Partial<BlueprintEarn> = {}): BlueprintEarn => ({ mission: m, award: 'chance', odds: '25%', variants: 1, pool: '4', pick: null, channels: ['LIVE'], ...over });
const owner = (character: string): BlueprintOwner => ({ channel: 'LIVE', character, sources: ['log'], acquired: '2026-01-01T00:00:00Z', favorite: false, ambiguous: false });
const mk = (name: string, over: Partial<BlueprintRow> = {}): BlueprintRow => ({
  key: `bp_${name.toLowerCase().replace(/ /g, '_')}`,
  name,
  record: `BP_${name.replace(/ /g, '_')}`,
  kind: 'fps-weapon',
  type_label: null,
  class: null,
  manufacturer: null,
  manufacturer_name: null,
  size: null,
  grade: null,
  channels: ['LIVE'],
  candidates: [],
  owners: [],
  maybe: [],
  earn: [],
  earn_read: ['LIVE'],
  ...over,
});
const synth = (rows: BlueprintRow[], missions: BlueprintMission[]): BlueprintFinder => ({ ...sample, rows, missions });

test('maybe owned counts as missing (and is told apart); the surest entry of a mission wins', () => {
  const data = synth(
    [mk('Alpha Rifle', { owners: [owner('p')], earn: [earn(0)] }), mk('Bravo Rifle', { maybe: [owner('p')], earn: [earn(0)] }), mk('Charlie Rifle', { earn: [earn(0), earn(0, { award: 'guaranteed', odds: 'Guaranteed', pool: '1' })] })],
    [mission('Quiet Job', { reputation: ['Mock Guild'], systems: ['Nyx'] })],
  );
  const [m] = missionList(data, data.rows, ANY, LIVE, '', 'missing');
  assert.deepEqual([m!.owned, m!.missing, m!.maybe, m!.total], [1, 2, 1, 3]);
  assert.deepEqual(m!.awards.map((a) => [a.row.name, a.state]), [['Charlie Rifle', 'none'], ['Bravo Rifle', 'maybe'], ['Alpha Rifle', 'owned']]);
  assert.equal(m!.awards[0]!.earn.award, 'guaranteed');
  assert.equal(m!.awards[0]!.chance, 1);
  assert.equal(missionWhere(m!.mission), 'Mock Guild · Nyx');
  assert.equal(missionWhere({ ...m!.mission, reputation: ['Mock Guild', 'Mock Company'] }), 'Mock Guild, Mock Company · Nyx');
  assert.deepEqual(missionSummary([m!]), { missions: 1, withMissing: 1, missing: 2 });
  // Owned only by a character not counted: missing.
  const [n] = missionList(data, data.rows, { ownerChans: LIVE, chars: ['q'] }, LIVE, '', 'all');
  assert.equal(n!.owned, 0);
});

test('search: a mission by its own words lists everything it awards; a blueprint by its name lists its missions', () => {
  const data = synth([mk('Alpha Rifle', { earn: [earn(0), earn(1)] }), mk('Bravo Plate', { earn: [earn(0)] })], [mission('Quiet Job', { systems: ['Nyx'] }), mission('Loud Job')]);
  const by = (q: string) => missionList(data, data.rows, ANY, LIVE, q, 'all').map((m) => [missionTitle(m.mission), m.awards.map((a) => a.row.name)]);
  assert.deepEqual(by('nyx'), [['Quiet Job', ['Alpha Rifle', 'Bravo Plate']]]);
  assert.deepEqual(by('alpha'), [['Loud Job', ['Alpha Rifle']], ['Quiet Job', ['Alpha Rifle']]]);
  assert.deepEqual(by('quiet plate'), [['Quiet Job', ['Bravo Plate']]]);
  assert.deepEqual(by('zz'), []);
});

// What a mission still holds for you: the detail's mission cards.

test('tally: maybe counts as missing and is told apart', () => {
  assert.deepEqual(tally(['owned', 'maybe', 'none', 'owned']), { total: 4, owned: 2, missing: 2, maybe: 1 });
  assert.deepEqual(tally([]), { total: 0, owned: 0, missing: 0, maybe: 0 });
});

test('leftText: nothing new, or K of N the mission awards still new (no pool claim)', () => {
  assert.equal(leftText({ total: 5, owned: 5, missing: 0, maybe: 0 }), 'Nothing new for you here: you own all 5');
  assert.equal(leftText({ total: 1, owned: 1, missing: 0, maybe: 0 }), 'Nothing new for you here: you own it');
  assert.equal(leftText({ total: 5, owned: 2, missing: 3, maybe: 1 }), '3 of the 5 blueprints this mission awards are still new to you');
  assert.equal(leftText({ total: 2, owned: 1, missing: 1, maybe: 0 }), '1 of the 2 blueprints this mission awards is still new to you');
  assert.equal(leftText({ total: 1, owned: 0, missing: 1, maybe: 0 }), 'The one blueprint this mission awards is still new to you');
});

test('missionLeft: every blueprint the mission awards on the channels, the shown one included', () => {
  const data = synth(
    [
      mk('Alpha Rifle', { owners: [owner('p')], earn: [earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '4' })] }),
      mk('Bravo Rifle', { maybe: [owner('p')], earn: [earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '4' })] }),
      mk('Charlie Rifle', { owners: [owner('p')], earn: [earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '4' })] }),
      mk('Delta Rifle', { earn: [earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '4' })] }),
      // Another build only: not counted on LIVE.
      mk('Echo Rifle', { channels: ['PTU'], earn: [earn(0, { channels: ['PTU'] })], earn_read: ['PTU'] }),
      mk('Foxtrot Rifle', { owners: [owner('p')], earn: [earn(1, { award: 'guaranteed', odds: 'Guaranteed', pool: '1' })] }),
    ],
    [mission('Pool Job'), mission('Sure Job')],
  );
  const idx = missionIndex(data);
  const byKey = new Map(data.rows.map((r) => [r.key, r]));
  const rowOf = (k: string) => byKey.get(k);
  const left = missionLeft(data, idx, 0, LIVE, rowOf, ANY);
  assert.deepEqual(left, { total: 4, owned: 2, missing: 2, maybe: 1 });
  assert.equal(leftText(left), '2 of the 4 blueprints this mission awards are still new to you');
  const sure = missionLeft(data, idx, 1, LIVE, rowOf, ANY);
  assert.equal(leftText(sure), 'Nothing new for you here: you own it');
  // Another character picked: nothing of p's counts.
  assert.deepEqual(missionLeft(data, idx, 0, LIVE, rowOf, { ownerChans: LIVE, chars: ['q'] }), { total: 4, owned: 0, missing: 4, maybe: 0 });
  // The Plan's Missions list says the same numbers for the same mission.
  const plan = missionList(data, data.rows, ANY, LIVE, '', 'all').find((m) => m.mission.title === 'Pool Job')!;
  assert.deepEqual({ total: plan.total, owned: plan.owned, missing: plan.missing, maybe: plan.maybe }, left);
});

test('the detail and the Plan agree on every mission of the samples', () => {
  const idx = missionIndex(sample);
  const byKey = new Map(sample.rows.map((r) => [r.key, r]));
  const list = missionList(sample, base(sample), ANY, LIVE, '', 'all');
  assert.ok(list.length > 0);
  for (const m of list) {
    const i = sample.missions.indexOf(m.mission);
    const l = missionLeft(sample, idx, i, LIVE, (k) => byKey.get(k), ANY);
    assert.deepEqual({ total: m.total, owned: m.owned, missing: m.missing, maybe: m.maybe }, l, missionTitle(m.mission));
  }
});

test('missionLeft counts the whole mission, not the pool on the card: one title with two pools', () => {
  const pool = (n: string) => earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: n });
  const data = synth(
    [
      // A pool of 3 and a pool of 2 under one mission.
      mk('Alpha Rifle', { owners: [owner('p')], earn: [pool('3')] }),
      mk('Bravo Rifle', { earn: [pool('3')] }),
      mk('Charlie Rifle', { earn: [pool('3')] }),
      mk('Delta Plate', { earn: [pool('2')] }),
      mk('Echo Plate', { earn: [pool('2')] }),
    ],
    [mission('Two Pool Job')],
  );
  const byKey = new Map(data.rows.map((r) => [r.key, r]));
  const left = missionLeft(data, missionIndex(data), 0, LIVE, (k) => byKey.get(k), ANY);
  assert.deepEqual(left, { total: 5, owned: 1, missing: 4, maybe: 0 });
  const text = leftText(left);
  assert.equal(text, '4 of the 5 blueprints this mission awards are still new to you');
  assert.ok(!/pool/.test(text), 'a count over both pools names no pool');
});

test('missionLeft groups like the Plan: one title interned twice is one mission', () => {
  // The same mission twice in the payload (its facts differ between LIVE and PTU).
  const data = synth(
    [
      mk('Alpha Rifle', { channels: ['LIVE', 'PTU'], owners: [owner('p')], earn: [earn(0), earn(1, { channels: ['PTU'] })], earn_read: ['LIVE', 'PTU'] }),
      mk('Bravo Rifle', { channels: ['LIVE', 'PTU'], earn: [earn(0)], earn_read: ['LIVE', 'PTU'] }),
      mk('Charlie Rifle', { channels: ['PTU'], earn: [earn(1, { channels: ['PTU'] })], earn_read: ['PTU'] }),
    ],
    [mission('Twice Job', { systems: ['Nyx'] }), mission('Twice Job', { systems: ['Nyx', 'Pyro'] })],
  );
  const both = new Set(['LIVE', 'PTU']);
  const ctx = { ownerChans: both, chars: [] as string[] };
  const byKey = new Map(data.rows.map((r) => [r.key, r]));
  const idx = missionIndex(data);
  const plan = missionList(data, data.rows, ctx, both, '', 'all');
  assert.equal(plan.length, 1);
  const want = { total: plan[0]!.total, owned: plan[0]!.owned, missing: plan[0]!.missing, maybe: plan[0]!.maybe };
  assert.deepEqual(want, { total: 3, owned: 1, missing: 2, maybe: 0 });
  for (const i of [0, 1]) assert.deepEqual(missionLeft(data, idx, i, both, (k) => byKey.get(k), ctx), want, `index ${i}`);
});

test('with a filter on, the Plan counts what the filter keeps; the detail the whole mission', () => {
  const data = synth([mk('Alpha Rifle', { earn: [earn(0)] }), mk('Bravo Plate', { kind: 'armor', earn: [earn(0)] })], [mission('Mixed Job')]);
  const byKey = new Map(data.rows.map((r) => [r.key, r]));
  const [plan] = missionList(data, data.rows.filter((r) => r.kind === 'fps-weapon'), ANY, LIVE, '', 'all');
  assert.equal(plan!.total, 1);
  assert.equal(missionLeft(data, missionIndex(data), 0, LIVE, (k) => byKey.get(k), ANY).total, 2);
});
