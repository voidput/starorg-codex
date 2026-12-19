// Blueprints page, the Plan's Missions list: one entry per mission with what it awards and how
// much of it is still missing, most missing first; the mode, the search and the filters. Over the
// synthetic contract samples and synthetic rows. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEFAULT_PREFS, missionTitle, query, type FinderPrefs } from '../src/lib/bpfinder.ts';
import { missionKeys, missionList, missionSummary, missionWhere } from '../src/lib/bpmissions.ts';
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
const mission = (title: string, over: Partial<BlueprintMission> = {}): BlueprintMission => ({ title, record: title.replace(/ /g, '_'), generator: `gen_${title.replace(/ /g, '_')}`, factions: [], reputation: [], systems: [], kinds: [], requires: null, contracts: 1, ...over });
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
