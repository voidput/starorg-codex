// "Added in" (spec first-seen-version): wording, version order, the "New in" facet and the
// "Added in" sort over the synthetic mock samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { addedCmp, addedHint, addedId, addedLabel, addedLines, addedShort, addedVersions, versionCmp } from '../src/lib/addedin.ts';
import { DEFAULT_PREFS, parsePrefs, query, type FinderPrefs } from '../src/lib/bpfinder.ts';
import { clearFacets, missionFacts } from '../src/lib/bpdetail.ts';
import type { AddedIn, BlueprintFinder } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const sample: BlueprintFinder = samples.blueprint_finder;
const P = (over: Partial<FinderPrefs> = {}): FinderPrefs => ({ ...DEFAULT_PREFS, owned: 'all', ...over });
const view = (p: FinderPrefs, channels = ['LIVE', 'PTU']) => query(sample, p, { channels, characterName: (id) => id });

const A = (over: Partial<AddedIn> = {}): AddedIn => ({ version: '5.0', build: '5.0.110.2', at_or_before: false, live: '5.0.111.3', ptu_only: false, removed: null, earlier: null, origin: 'index', ...over });

test('versions compare as numbers', () => {
  assert.ok(versionCmp('4.10', '4.9') > 0);
  assert.ok(versionCmp('5.0.110.2', '5.0.111.3') < 0);
  assert.equal(versionCmp('5.0', '5.0.0'), 0);
  assert.deepEqual(addedVersions([A({ version: '4.10' }), A(), A({ version: '5.1' }), null, A({ version: '4.10', at_or_before: true })]), ['5.1', '5.0', '4.10']);
});

test('wording: added in, or earlier, never the full build in the headline', () => {
  assert.equal(addedLabel(A()), 'Added in 5.0');
  assert.equal(addedLabel(A({ version: '4.10', at_or_before: true })), '4.10 or earlier');
  assert.equal(addedShort(A({ ptu_only: true, live: null })), '5.0, PTU only so far');
  assert.equal(addedId(A({ at_or_before: true })), null);
  const lines = addedLines(A({ earlier: '5.0.100.1', removed: '5.1.120.4' }));
  assert.deepEqual(lines, [
    'First seen in build 5.0.110.2.',
    'Builds before it were not published for this, so it may date from build 5.0.100.1.',
    'On LIVE from build 5.0.111.3.',
    'Removed in build 5.1.120.4.',
    'From the published first-seen index.',
  ]);
  assert.match(addedHint(A({ at_or_before: true, version: '4.10', origin: 'local' })), /^Already in the oldest build known, so added in 4\.10 or earlier\. .*this computer\.$/);
  assert.ok(!addedHint(A({ at_or_before: true, version: '4.10' })).includes('1.0'));
});

test('order: oldest first, "or earlier" before its own build', () => {
  const list = [A({ build: '5.1.120.4', version: '5.1' }), A({ version: '4.10', build: '1.0.10.1', at_or_before: true }), A()];
  assert.deepEqual(list.sort(addedCmp).map((a) => a.version), ['4.10', '5.0', '5.1']);
});

test('samples: blueprints and missions carry synthetic added data', () => {
  const by = (n: string) => sample.rows.find((r) => r.name === n)!.added;
  assert.equal(by('Synthetic Cooler S3')?.version, '5.0');
  assert.equal(by('PTU Prototype Shield')?.ptu_only, true);
  assert.equal(by('Synthetic Rifle Mk1')?.origin, 'local');
  assert.equal(by('Synthetic Cooler S1')?.at_or_before, true);
  assert.ok(sample.rows.filter((r) => r.record === null).every((r) => r.added === null));
  const salvage = sample.missions.find((m) => m.title?.startsWith('Recover'))!;
  assert.equal(salvage.added?.earlier, '5.0.110.2');
  assert.deepEqual(missionFacts(salvage).at(-1), { label: 'Added', value: '5.0' });
});

test('"New in" facet: versions newest first, never an "or earlier" one, and it filters', () => {
  const v = view(P());
  assert.deepEqual(
    v.facets.added.map((x) => [x.id, x.label]),
    [
      ['5.2', 'New in 5.2'],
      ['5.1', 'New in 5.1'],
      ['5.0', 'New in 5.0'],
      ['4.10', 'New in 4.10'],
    ],
  );
  const five = view(P({ added: ['5.0'] }));
  assert.deepEqual(five.rows.map((r) => r.name).sort(), ['Synthetic Cannon S3', 'Synthetic Cooler S3', 'Synthetic Rifle Mk2']);
  assert.equal(v.facets.added.find((x) => x.id === '5.0')?.count, 3);
  assert.deepEqual(clearFacets(P({ added: ['5.0'] })).added, []);
  assert.deepEqual(parsePrefs(JSON.stringify({ added: ['5.0', 7] })).added, ['5.0']);
});

test('"Added in" sort: newest first on its first click, unknown last both ways', () => {
  const desc = view(P({ sort: 'added', desc: true })).rows;
  assert.equal(desc[0]!.name, 'Synthetic Rifle Mk1');
  const asc = view(P({ sort: 'added', desc: false })).rows;
  assert.equal(asc.at(-1)!.added, null);
  assert.equal(desc.at(-1)!.added, null);
});
