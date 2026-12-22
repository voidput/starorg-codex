// Blueprints page: modes, filter count, why a search lists a blueprint, and how to get it
// (missions by how sure they are, and what else each awards), over the synthetic contract
// samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEFAULT_PREFS, missionTitle, query, type FinderPrefs } from '../src/lib/bpfinder.ts';
import { clearFacets, filterCount, missionFacts, missionIndex, oddsText, routes, rowMeta, searchEntry, siblings } from '../src/lib/bpdetail.ts';
import type { BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintOwner, BlueprintRow } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const sample: BlueprintFinder = samples.blueprint_finder;
const chars = samples.list_characters.characters;
const nameOf = (id: string) => chars.find((c: { id: string }) => c.id === id)?.name ?? id;
const P = (over: Partial<FinderPrefs> = {}): FinderPrefs => ({ ...DEFAULT_PREFS, ...over });
const view = (p: FinderPrefs) => query(sample, p, { channels: ['LIVE'], characterName: nameOf });
/** The title of the mission a search found a row by. */
const missionHit = (data: BlueprintFinder, r: BlueprintRow, search: string) => {
  const hit = searchEntry(data, r, search, LIVE);
  return hit ? missionTitle(hit.mission) : null;
};
const names = (rows: { name: string }[]) => rows.map((r) => r.name);
const LIVE = new Set(['LIVE']);
const row = (name: string) => sample.rows.find((r) => r.name === name)!;

test('three modes: maybe owned counts as Not owned', () => {
  const v = view(P({ owned: 'all' }));
  assert.deepEqual([v.owned.all, v.owned.owned, v.owned.missing], [40, 10, 30]);
  const missing = view(P({ owned: 'missing' }));
  assert.equal(missing.rows.length, 30);
  assert.equal(missing.rows.filter((r) => r.maybe.length > 0 && !r.owners.some((o) => o.channel === 'LIVE')).length, 2, 'the maybe rows are in Not owned');
  assert.ok(view(P({ owned: 'owned' })).rows.every((r) => r.owners.some((o) => o.channel === 'LIVE')));
});

test('search finds blueprints by the title of a mission that awards them', () => {
  const v = view(P({ owned: 'all', search: 'warlord' }));
  assert.equal(v.rows.length, 4);
  assert.ok(v.rows.every((r) => r.earn.some((e) => sample.missions[e.mission]!.title === 'Eliminate the Sample Warlord')));
  // The list says which mission matched; a name match needs no reason.
  assert.equal(missionHit(sample, v.rows[0]!, 'warlord'), 'Eliminate the Sample Warlord');
  assert.equal(missionHit(sample, row('Synthetic Rifle Mk2'), 'rifle'), null);
  assert.equal(missionHit(sample, row('Synthetic Rifle Mk2'), ''), null);
});

test('filter count and clear leave the mode, the search and the Ownership pick alone', () => {
  const p = P({ owned: 'missing', kind: ['armor'], channel: ['PTU'], search: 'x', character: ['1000000000001'] });
  assert.equal(filterCount(p, false), 1);
  assert.equal(filterCount(p, true), 2);
  assert.equal(filterCount(P({ owned: 'missing' }), false), 0, 'Not owned is a mode, not a filter');
  assert.equal(filterCount(P({ character: ['1000000000001'] }), false), 0, 'whose ownership counts is not a filter');
  const c = clearFacets(p);
  assert.deepEqual([c.owned, c.kind, c.channel, c.search, c.character], ['missing', [], [], 'x', ['1000000000001']]);
  assert.equal(clearFacets(P({ owned: 'owned', earn: ['chance'] })).owned, 'owned');
});

test('where to get it: plain wording and the mission facts', () => {
  const mk2 = row('Synthetic Rifle Mk2');
  const e = routes(sample, mk2, LIVE)![0]!;
  assert.equal(oddsText(e.earn, e.mission!.contracts), 'Blueprint reward: Guaranteed · pool of 5, 17% of the draws');
  const facts = missionFacts(e.mission!);
  assert.ok(facts.some((f) => f.label === 'System'));
  // Every faction with its change, guild first, a faction's affinity after its standing, a rival's loss last.
  assert.equal(facts.find((f) => f.label === 'Reputation')?.value, 'Guild Synthetic Mercenary +300, Synthetic Security Bureau +250, Synthetic Security Bureau affinity +50, Synthetic Rival −900');
  assert.ok(facts.every((f) => f.value.length > 0));
  assert.equal(routes(sample, row('Synthetic Rifle Mk1'), new Set(['PTU']))![0]!.earn.award, 'guaranteed');
});

test('from a mission: the other blueprints it awards, surest first, to jump to', () => {
  const idx = missionIndex(sample);
  const mk2 = row('Synthetic Rifle Mk2');
  const warlord = mk2.earn.find((e) => sample.missions[e.mission]!.title === 'Eliminate the Sample Warlord')!.mission;
  const rowOf = (k: string) => sample.rows.find((r) => r.key === k);
  const sib = siblings(idx, warlord, mk2.key, LIVE, rowOf);
  assert.equal(sib.length, 3);
  assert.ok(!sib.some((x) => x.key === mk2.key), 'not itself');
  assert.ok(sib.every((x, i) => i === 0 || ['guaranteed', 'guaranteed-pool', 'chance'].indexOf(sib[i - 1]!.award) <= ['guaranteed', 'guaranteed-pool', 'chance'].indexOf(x.award)));
  // Every row a mission lists names that mission.
  for (const [m, keys] of idx) for (const k of keys) assert.ok(rowOf(k)!.earn.some((e) => e.mission === m));
  assert.deepEqual(siblings(idx, 999, mk2.key, LIVE, rowOf), []);
});

test('row text and ownership', () => {
  assert.match(rowMeta(row('Synthetic Cannon S3')), /^Ship weapon · .*S3/);
  assert.ok(names(view(P({ owned: 'owned' })).rows).includes('Synthetic Rifle Mk1'));
});

// Synthetic rows (no player data): one mission title shares a word with a blueprint name.
const mission = (title: string): BlueprintMission => ({ title, record: title.replace(/ /g, '_'), generator: `gen_${title.replace(/ /g, '_')}`, factions: [], reputation: [], systems: [], kinds: [], requires: null, contracts: 1 });
const earnOf = (m: number): BlueprintEarn => ({ mission: m, award: 'chance', odds: '25%', variants: 1, pool: '4', pick: null, channels: ['LIVE'] });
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

test('search ranks the blueprint typed above ones only a mission title names', () => {
  const data = synth([mk('Aardvark Plate', { earn: [earnOf(0)] }), mk('Falcon Rifle'), mk('Zulu Rifle')], [mission('Falcon Hunt')]);
  const v = query(data, P({ owned: 'all', search: 'falcon' }), { channels: ['LIVE'], characterName: nameOf });
  assert.deepEqual(names(v.rows), ['Falcon Rifle', 'Aardvark Plate']);
  // Without a search the chosen sort alone decides.
  assert.deepEqual(names(query(data, P({ owned: 'all' }), { channels: ['LIVE'], characterName: nameOf }).rows), ['Aardvark Plate', 'Falcon Rifle', 'Zulu Rifle']);
});

test('"via <mission>" names the mission that has the words the blueprint lacks', () => {
  const data = synth([mk('Zulu Rifle', { earn: [earnOf(0), earnOf(1)] })], [mission('Mock Rifle Range'), mission('Falcon Hunt')]);
  const r = data.rows[0]!;
  assert.equal(missionHit(data, r, 'falcon rifle'), 'Falcon Hunt');
  assert.equal(missionHit(data, r, 'zulu rifle'), null, 'its own text has every word');
  assert.equal(missionHit(data, r, 'range'), 'Mock Rifle Range');
  // A fuzzy own-text match is no reason: a mission title with the word is.
  assert.equal(missionHit(data, r, 'zlrf'), null);
});

test('Owned leaves maybe-owned rows out, and so do the character and channel numbers', () => {
  const data = synth([mk('Owned Thing', { owners: [owner('1000000000001')] }), mk('Mock Pistol', { maybe: [owner('1000000000001')] })], []);
  const v = query(data, P({ owned: 'owned' }), { channels: ['LIVE'], characterName: nameOf });
  assert.deepEqual(names(v.rows), ['Owned Thing']);
  assert.equal(v.owned.owned, 1);
  assert.equal(v.facets.character.find((c) => c.id === '1000000000001')!.count, 1);
  assert.equal(v.facets.channel.find((c) => c.id === 'LIVE')!.count, 1);
});

test('how to get it: one list, surest first, with the chance per completion', () => {
  const mk2 = row('Synthetic Rifle Mk2');
  const r = routes(sample, mk2, LIVE)!;
  assert.deepEqual(r.map((x) => [x.earn.award, x.mission?.title]), [
    ['guaranteed-pool', 'Eliminate the Sample Warlord'],
    ['chance', 'Recover the Cargo near [Location]'],
  ]);
  // A guaranteed pool: its share of the draws.
  assert.equal(r[0]!.chance, 0.17);
  assert.equal(routes(sample, sample.rows.find((x) => x.record === null)!, LIVE), null, 'missions not known');
  assert.deepEqual(routes(sample, row('Synthetic Rifle Mk1'), LIVE), []);
  // Within one kind of award the likelier mission comes first.
  const data = synth([mk('Zulu Rifle', { earn: [{ ...earnOf(0), odds: '10%' }, { ...earnOf(1), odds: '50%' }] })], [mission('Alpha Run'), mission('Bravo Run')]);
  assert.deepEqual(routes(data, data.rows[0]!, LIVE)!.map((x) => x.mission?.title), ['Bravo Run', 'Alpha Run']);
});

test('search also finds a blueprint by the faction or the system of a mission that awards it', () => {
  const m = { ...mission('Quiet Job'), reputation: ['Mock Guild'], systems: ['Nyx'] };
  const data = synth([mk('Zulu Rifle', { earn: [earnOf(0)] }), mk('Other Thing')], [m]);
  const by = (search: string) => names(query(data, P({ owned: 'all', search }), { channels: ['LIVE'], characterName: nameOf }).rows);
  assert.deepEqual(by('nyx'), ['Zulu Rifle']);
  assert.deepEqual(by('mock guild'), ['Zulu Rifle']);
  assert.equal(searchEntry(data, data.rows[0]!, 'nyx', LIVE)?.mission.title, 'Quiet Job');
  assert.equal(missionHit(data, data.rows[0]!, 'nyx'), 'Quiet Job');
});
