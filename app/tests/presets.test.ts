// A preset on the Enhancements screen keeps both per-patch lists (spec patch-repos: presets
// carry no patch switches). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { withPreset } from '../src/lib/presets.ts';
import type { Profile } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const base = (): Profile => structuredClone(samples.get_profile) as Profile;

test('a preset keeps the switched-off and the switched-on patches', () => {
  const draft = { ...base(), patches_disabled: ['name-fixes'], patches_enabled: ['official/pure-carinite'] };
  const preset = { ...base(), patches_disabled: [], patches_enabled: [] };
  const out = withPreset(preset, draft);
  assert.deepEqual(out.patches_disabled, ['name-fixes']);
  assert.deepEqual(out.patches_enabled, ['official/pure-carinite']);
  // The lists are copies: editing the new draft leaves the old one alone.
  out.patches_enabled.push('x');
  assert.deepEqual(draft.patches_enabled, ['official/pure-carinite']);
});

test('without a draft both lists start empty', () => {
  const out = withPreset({ ...base(), patches_enabled: ['from-preset'] }, null);
  assert.deepEqual(out.patches_disabled, []);
  assert.deepEqual(out.patches_enabled, []);
});

test('a preset keeps where the component name tags go (asked in setup, not part of a preset)', () => {
  const draft = base();
  draft.tags.components.placement = 'suffix';
  const preset = base();
  preset.tags.components.placement = 'prefix';
  const out = withPreset(preset, draft);
  assert.equal(out.tags.components.placement, 'suffix');
  assert.equal(out.tags.ship_weapons.placement, preset.tags.ship_weapons.placement, 'other tag kinds come from the preset');
  assert.equal(preset.tags.components.placement, 'prefix', 'the preset is not changed');
  assert.equal(withPreset(preset, null).tags.components.placement, 'prefix');
});
