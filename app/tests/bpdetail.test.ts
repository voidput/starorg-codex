// Blueprints page (list + detail): modes, filter count, list lines, the shown blueprint, and
// where to get it (missions by how sure they are, and what else each awards), over the
// synthetic contract samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEFAULT_PREFS, query, type FinderPrefs } from '../src/lib/bpfinder.ts';
import {
  categoryValue,
  clearFacets,
  earnSections,
  earnSummary,
  filterCount,
  lineIndex,
  missionFacts,
  missionHit,
  missionIndex,
  modeOf,
  oddsText,
  ownedIn,
  rowMeta,
  shownKey,
  siblings,
  treeLines,
  unfiltered,
  withCategory,
  withMode,
  withNotOwned,
} from '../src/lib/bpdetail.ts';
import type { BlueprintFinder } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const sample: BlueprintFinder = samples.blueprint_finder;
const chars = samples.list_characters.characters;
const nameOf = (id: string) => chars.find((c: { id: string }) => c.id === id)?.name ?? id;
const P = (over: Partial<FinderPrefs> = {}): FinderPrefs => ({ ...DEFAULT_PREFS, ...over });
const view = (p: FinderPrefs, maybeOwned = true) => query(sample, p, { channels: ['LIVE'], characterName: nameOf, maybeOwned });
const names = (rows: { name: string }[]) => rows.map((r) => r.name);
const LIVE = new Set(['LIVE']);
const row = (name: string) => sample.rows.find((r) => r.name === name)!;

test('two modes: All blueprints and Owned; Not owned only is a filter of All', () => {
  assert.equal(modeOf(P({ owned: 'all' })), 'all');
  assert.equal(modeOf(P({ owned: 'missing' })), 'all');
  assert.equal(modeOf(P({ owned: 'owned' })), 'owned');
  assert.equal(withMode(P({ owned: 'missing' }), 'owned').owned, 'owned');
  assert.equal(withMode(P({ owned: 'owned' }), 'all').owned, 'all');
  assert.equal(withNotOwned(P({ owned: 'all' }), true).owned, 'missing');
  assert.equal(withNotOwned(P({ owned: 'missing' }), false).owned, 'all');
});

test('Owned keeps "maybe owned" rows and counts them; without the flag it does not', () => {
  const strict = view(P({ owned: 'owned' }), false);
  const loose = view(P({ owned: 'owned' }));
  assert.equal(strict.owned.owned, 10);
  // The two blueprints an ambiguous owned name could be.
  assert.equal(loose.owned.owned, 12);
  assert.equal(loose.rows.length, 12);
  const extra = loose.rows.filter((r) => !strict.rows.includes(r));
  assert.equal(extra.length, 2);
  assert.ok(extra.every((r) => r.maybe.length > 0));
  // All and Missing are unchanged: Missing still lists them, flagged.
  assert.equal(loose.owned.all, 40);
  assert.equal(view(P({ owned: 'missing' })).rows.length, 30);
});

test('search finds blueprints by the title of a mission that awards them', () => {
  const v = view(P({ owned: 'all', search: 'warlord' }));
  assert.equal(v.rows.length, 4);
  assert.ok(v.rows.every((r) => r.earn.some((e) => sample.missions[e.mission]!.title === 'Eliminate the Sample Warlord')));
  // The list says which mission matched; a name match needs no reason.
  assert.equal(missionHit(sample, v.rows[0]!, 'warlord', LIVE), 'Eliminate the Sample Warlord');
  assert.equal(missionHit(sample, row('Synthetic Rifle Mk2'), 'rifle', LIVE), null);
  assert.equal(missionHit(sample, row('Synthetic Rifle Mk2'), '', LIVE), null);
});

test('filter count and clear leave the mode and the search alone', () => {
  const p = P({ owned: 'missing', kind: ['armor'], channel: ['PTU'], search: 'x' });
  assert.equal(filterCount(p, false), 2);
  assert.equal(filterCount(p, true), 3);
  assert.equal(filterCount(P({ owned: 'owned' }), false), 0, 'the mode is not a filter');
  const c = clearFacets(p);
  assert.deepEqual([c.owned, c.kind, c.channel, c.search], ['all', [], [], 'x']);
  assert.equal(clearFacets(P({ owned: 'owned', earn: ['chance'] })).owned, 'owned');
  assert.ok(unfiltered(P({ owned: 'owned' }), true));
  assert.ok(!unfiltered(P({ search: ' rifle ' }), true));
});

test('compact category select: none, one, or several picked in Filters', () => {
  assert.equal(categoryValue(P()), 'any');
  assert.equal(categoryValue(P({ kind: ['armor'] })), 'armor');
  assert.equal(categoryValue(P({ kind: ['armor', 'fps-ammo'] })), '*');
  assert.deepEqual(withCategory(P({ kind: ['armor', 'fps-ammo'] }), '*').kind, ['armor', 'fps-ammo'], '"Several" keeps the picks');
  assert.deepEqual(withCategory(P({ kind: ['armor'] }), 'any').kind, []);
  assert.deepEqual(withCategory(P(), 'fps-weapon').kind, ['fps-weapon']);
});

test('list lines: flat rows, or groups with their rows; collapsed groups keep the header', () => {
  const flat = treeLines(view(P({ owned: 'all' })), new Set());
  assert.equal(flat.length, 40);
  assert.ok(flat.every((l) => l.kind === 'row' && l.level === 1 && l.parent === null));
  assert.deepEqual([flat[0]!.pos, flat[0]!.size, flat.at(-1)!.pos], [1, 40, 40]);
  const v = view(P({ owned: 'all', group: 'mission' }));
  const lines = treeLines(v, new Set(['none']));
  const heads = lines.filter((l) => l.kind === 'group');
  assert.equal(heads.length, v.groups!.length);
  const none = heads.find((l) => l.group === 'none')!;
  assert.equal(none.expanded, false);
  assert.ok(!lines.some((l) => l.parent === none.id), 'a collapsed group lists no rows');
  // A blueprint under two missions has two lines with distinct ids.
  const mk2 = lines.filter((l) => l.row?.name === 'Synthetic Rifle Mk2');
  assert.equal(mk2.length, 2);
  assert.notEqual(mk2[0]!.id, mk2[1]!.id);
  assert.ok(mk2.every((l) => l.level === 2 && l.parent?.startsWith('g:')));
  assert.deepEqual([heads[0]!.pos, heads[0]!.size], [1, v.groups!.length]);
  const firstKids = lines.filter((l) => l.parent === heads[0]!.id);
  assert.deepEqual(firstKids.map((l) => l.pos), firstKids.map((_, i) => i + 1));
  assert.ok(firstKids.every((l) => l.size === v.groups![0]!.rows.length));
  assert.equal(lineIndex(lines, mk2[0]!.row!.key), lines.indexOf(mk2[0]!));
  assert.equal(lineIndex(lines, null), -1);
});

test('the shown blueprint: the pick for this list, else the first hit', () => {
  const v = view(P({ owned: 'all' }));
  const known = (k: string) => sample.rows.some((r) => r.key === k);
  const mk2 = row('Synthetic Rifle Mk2').key;
  assert.equal(shownKey(v, null, 'a', known), v.rows[0]!.key);
  assert.equal(shownKey(v, { key: mk2, at: 'a' }, 'a', known), mk2);
  assert.equal(shownKey(v, { key: mk2, at: 'a' }, 'b', known), v.rows[0]!.key, 'the search changed');
  assert.equal(shownKey(v, { key: 'gone', at: 'a' }, 'a', known), v.rows[0]!.key);
  assert.equal(shownKey({ rows: [] }, null, 'a', known), null);
});

test('where to get it: surest first, with plain wording and the mission facts', () => {
  const mk2 = row('Synthetic Rifle Mk2');
  const s = earnSections(sample, mk2, LIVE)!;
  assert.deepEqual(
    s.map((x) => [x.award, x.entries.map((e) => e.mission?.title)]),
    [
      ['guaranteed-pool', ['Eliminate the Sample Warlord']],
      ['chance', ['Recover the Cargo near [Location]']],
    ],
  );
  assert.equal(earnSummary(s), '2 missions: 1 from a pool, 1 by chance');
  const e = s[0]!.entries[0]!;
  assert.equal(oddsText(e.earn, e.mission!.contracts), 'Blueprint reward: Guaranteed · pool of 5, 17% of the draws');
  const facts = missionFacts(e.mission!);
  assert.ok(facts.some((f) => f.label === 'System'));
  assert.ok(facts.every((f) => f.value.length > 0));
  // Not known (contracts not read) is null; read but awarded by none is empty.
  const visor = sample.rows.find((r) => r.record === null)!;
  assert.equal(earnSections(sample, visor, LIVE), null);
  assert.deepEqual(earnSections(sample, row('Synthetic Rifle Mk1'), LIVE), []);
  assert.equal(earnSections(sample, row('Synthetic Rifle Mk1'), new Set(['PTU']))![0]!.award, 'guaranteed');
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
  const rifle = row('Synthetic Rifle Mk1');
  assert.ok(ownedIn(rifle, LIVE, []));
  assert.ok(!ownedIn(rifle, LIVE, ['nobody']));
  assert.ok(names(view(P({ owned: 'owned' })).rows).includes('Synthetic Rifle Mk1'));
});
