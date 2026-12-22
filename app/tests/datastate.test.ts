// The one wording for game data a screen cannot show (src/lib/dataState.ts): not read yet, or
// read by another version and so outdated here. Every cached-data screen uses it. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { OUTDATED_BODY, gameDataLead, gameDataTitle } from '../src/lib/dataState.ts';

const src = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');

test('not read and outdated read differently, the same on every screen', () => {
  assert.equal(gameDataTitle('LIVE', false), 'Game data of LIVE not read yet');
  assert.equal(gameDataTitle('LIVE', true), 'Game data of LIVE needs reading again for this version');
  assert.equal(gameDataLead(true), 'needs reading again for this version');
  assert.match(OUTDATED_BODY, /Activity says why/);
  for (const f of ['WikeloScreen', 'LootScreen', 'ShopsScreen', 'CommoditiesScreen']) {
    const s = src(`../src/components/screens/${f}.svelte`);
    assert.match(s, /gameDataTitle\(/, f);
    assert.match(s, /outdated/, f);
  }
  assert.match(src('../src/components/blueprints/PlanMaterials.svelte'), /shown\.state === 'outdated'/);
});
