// "Added in" (spec first-seen-version): wording, version order, the "New in" facet and the
// "Added in" sort over the synthetic mock samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ADDED_RETRY, addedCmp, addedFact, addedHint, addedId, addedLabel, addedLines, addedShort, addedVersions, askAgainForAdded, versionCmp } from '../src/lib/addedin.ts';
import { missionList } from '../src/lib/bpmissions.ts';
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
  // "Or earlier": no first LIVE build is claimed, even when one is passed.
  assert.ok(!addedHint(A({ at_or_before: true, version: '4.10', build: '4.10.100.1', live: '4.10.160.3' })).includes('On LIVE'));
  // Gone across builds not published for it: only after its last build.
  assert.ok(addedLines(A({ removed: 'after 4.10.160.3' })).includes('Removed after build 4.10.160.3.'));
  // A fact list carries the first build and the caveat without the tooltip.
  assert.equal(addedFact(A({ earlier: '5.0.100.1' })), '5.0 (build 5.0.110.2, may date from 5.0.100.1)');
  assert.equal(addedFact(A({ at_or_before: true, version: '4.10' })), '4.10 or earlier');
  assert.ok(!addedHint(A({ at_or_before: true, version: '4.10' })).includes('1.0'));
});

test('order: oldest first, "or earlier" before its own build', () => {
  const list = [A({ build: '5.1.120.4', version: '5.1' }), A({ version: '4.10', build: '1.0.10.1', at_or_before: true }), A()];
  assert.deepEqual(list.sort(addedCmp).map((a) => a.version), ['4.10', '5.0', '5.1']);
  // An old 4.10 build whose Data.Version reads 1.0 sorts inside 4.10 (by its own numbers), not before every version.
  const old = [A({ version: '5.0' }), A({ version: '4.10', build: '4.10.197.1' }), A({ version: '4.10', build: '1.0.191.5' }), A({ version: '4.10', build: '4.10.100.1', at_or_before: true })];
  assert.deepEqual(old.sort(addedCmp).map((a) => `${a.version}/${a.build}`), ['4.10/4.10.100.1', '4.10/1.0.191.5', '4.10/4.10.197.1', '5.0/5.0.110.2']);
});

test('a download of the index in flight: ask again, a few times at most', () => {
  assert.equal(askAgainForAdded({ added_refreshing: true }, 0), true);
  assert.equal(askAgainForAdded({ added_refreshing: true }, ADDED_RETRY.max), false);
  assert.equal(askAgainForAdded({ added_refreshing: false }, 0), false);
  assert.equal(askAgainForAdded(null, 0), false);
  assert.equal(sample.added_refreshing, false);
});

test('"Mission new in": blueprints a new mission awards, and only those missions in the Missions list', () => {
  const v = view(P());
  assert.deepEqual(
    v.facets.mission_added.map((x) => [x.id, x.label]),
    [
      ['5.1', '5.1'],
      ['5.0', '5.0'],
    ],
  );
  const recover = sample.missions.findIndex((m) => m.title?.startsWith('Recover'));
  const five = view(P({ mission_added: ['5.0'] }));
  assert.ok(five.rows.length > 0);
  assert.ok(five.rows.every((r) => r.earn.some((e) => e.mission === recover)));
  const chans = new Set(['LIVE', 'PTU']);
  const list = missionList(sample, five.rows, { ownerChans: chans, chars: [] }, chans, '', 'all', ['5.0']);
  assert.deepEqual(
    list.map((m) => m.mission.title),
    [sample.missions[recover]!.title],
  );
  assert.deepEqual(clearFacets(P({ mission_added: ['5.0'] })).mission_added, []);
  assert.deepEqual(parsePrefs(JSON.stringify({ mission_added: ['5.1', null] })).mission_added, ['5.1']);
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
  assert.deepEqual(missionFacts(salvage).at(-1), { label: 'Added', value: '5.0 (build 5.0.111.3, may date from 5.0.110.2)' });
});

test('"New in" facet: versions newest first, never an "or earlier" one, and it filters', () => {
  const v = view(P());
  assert.deepEqual(
    v.facets.added.map((x) => [x.id, x.label]),
    [
      ['5.2', '5.2'],
      ['5.1', '5.1'],
      ['5.0', '5.0'],
      ['4.10', '4.10'],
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
