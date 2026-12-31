// A plugin that comes as a package (src/lib/pluginpackage.ts): what its row says and offers in each
// package state, the install and update question, and what is counted. Made-up packages only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { bytesText, installModel, packageReady, packageView, tierText, wantsInstall } from '../src/lib/pluginpackage.ts';
import { pluginMark, pluginsSummary } from '../src/lib/plugins.ts';
import { RELAY_PLUGIN_STATES, relayReviews, withRelayPackage, type RelayPluginDemo } from '../src/lib/contract/mock-relay-slot.ts';
import type { PluginInfo, PluginList, PluginReview } from '../src/lib/contract/plugins.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const relayRow: PluginInfo = { ...(samples.plugins_list_packages.plugins[0] as PluginInfo), id: 'tools.starorg.relay', name: 'Telemetry relay', enabled: false, state: { state: 'off' } };
const base: PluginList = { api: '1', error: null, plugins: [relayRow] };
const at = (demo: RelayPluginDemo) => {
  const l = withRelayPackage(base, demo);
  return { l, p: l.plugins[0]!, k: l.plugins[0]!.package!, v: packageView(l.plugins[0]!.package!, l.packages) };
};

test('every state says something or offers something, and never a way round a stop', () => {
  for (const s of RELAY_PLUGIN_STATES) {
    const { v, k } = at(s);
    assert.ok(v.text || v.actions.length, s);
    if (k.state !== 'ready' && k.state !== 'not_installed') assert.ok(v.chip && v.text, s);
    if (k.state === 'blocked_by_starorg') assert.ok(v.actions.includes('why_stopped') && !v.actions.includes('install'), s);
  }
});

test('not installed: Install in place of the switch, and the row is not counted', () => {
  const { l, p, v } = at('none');
  assert.deepEqual(v.actions, ['install']);
  assert.equal(wantsInstall(p), true);
  assert.equal(packageReady(p), false);
  assert.equal(tierText(p), 'Not installed');
  assert.equal(pluginsSummary(l.plugins), '0 of 0 plugins on');
  assert.equal(pluginMark(p, l.plugins).words, 'not installed');
});

test('installed: the tier line has the version and the start of the hash; Remove is there', () => {
  const { l, p, v } = at('installed');
  assert.equal(tierText(p), 'Installed plugin (sandboxed) · version 1.0.0 · 5b1c9e0f7a24');
  assert.deepEqual([v.chip, v.text, v.notes, v.actions], [null, null, [], ['remove']]);
  assert.equal(pluginsSummary(l.plugins), '0 of 1 plugins on');
  assert.equal(tierText({ tier: 'Built-in', version: '0.1.0' }), 'Built-in · version 0.1.0');
});

test('stopped by StarOrg: the compiled-in words, the one link, an update when there is one, Remove', () => {
  const { v } = at('blocked');
  assert.equal(v.text, 'Stopped by StarOrg: a security problem was found in this version.');
  assert.deepEqual(v.actions, ['update', 'why_stopped', 'remove']);
  assert.deepEqual(at('blocked_new').v.actions, ['why_stopped']);
});

test('an update is only offered, a withdrawn and an unlisted copy are named', () => {
  assert.match(at('update').v.notes[0]!.text, /only when you choose Update/);
  assert.equal(at('update').v.actions[0], 'update');
  assert.match(at('yanked').v.notes[0]!.text, /withdrawn/);
  assert.match(at('unlisted').v.notes[0]!.text, /Not published/);
});

test('each list that does not read has its own way out, and a newer one has none', () => {
  assert.deepEqual(at('damaged').v.actions, ['repair_list']);
  assert.deepEqual(at('unreadable').v.actions, ['remove_all']);
  assert.deepEqual(at('newer').v.actions, []);
  assert.match(at('newer').v.text!, /update the app/);
  assert.deepEqual(packageView({ ...at('installed').k, state: 'installed_list_not_opened', text: 'the list of installed plugins cannot be opened' }, { from_file: true, list_unreadable: false, stop_list_damaged: false }).actions, []);
});

test('the install question: every line, nothing marked new; the update: what is new and what ends', () => {
  const { review, update } = relayReviews();
  const i = installModel(review, 'ends');
  assert.equal(i.title, 'Install Telemetry relay?');
  assert.equal(i.lines.length, review.lines.length);
  assert.ok(i.lines.every((l) => !l.more) && !i.asksMore && i.ends === null);
  const u = installModel(update, 'ends');
  assert.equal(u.title, 'Update Telemetry relay?');
  assert.match(u.version, /1\.1\.0.*replaces version 1\.0\.0/);
  assert.deepEqual([u.asksMore, u.lines.filter((l) => l.more).length, u.ends, u.confirm], [true, 1, 'ends', 'Update']);
  // The Rust samples: dropped grants, content and levels are said too.
  const s = installModel(samples.plugin_review_update as PluginReview);
  assert.equal(s.dropped, 'It no longer asks for: extra memory.');
  assert.deepEqual(s.content, ['Widget: status (changed)']);
  assert.deepEqual(installModel(samples.plugin_review as PluginReview).levels.map((l) => l.pick), ['off', 'events']);
  assert.equal(installModel({ ...review, standing: 'not_published', standing_text: 'not published' }).standing.ok, false);
});

test('sizes are rounded up', () => {
  assert.deepEqual([bytesText(12), bytesText(1536), bytesText(1024), bytesText(1048577)], ['12 bytes', '1.5 KiB', '1 KiB', '1.1 MiB']);
});
