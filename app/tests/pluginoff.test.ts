// A plugin that is off (components/common/PluginOff.svelte): what a page may show for it, and
// where the link goes.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { PluginInfo, PluginList } from '../src/lib/contract/plugins.ts';
import { BRIDGE_PLUGIN, MCP_PLUGIN, RELAY_PLUGIN, TELEMETRY_PLUGIN, VIRPIL_PLUGIN, pluginAnchor, pluginOfAnchor, pluginPhase } from '../src/lib/plugins.ts';
import { categoryOfSection } from '../src/lib/settings.ts';

const row = (id: string, enabled: boolean, state: PluginInfo['state'] = enabled ? { state: 'running' } : { state: 'off' }): PluginInfo => ({ id, name: id, description: '', version: '1', kinds: [], experimental: false, session_only: false, tier: 'Built-in', enabled, state, activity: null, requires: [], optional: [], used_by: [], held_by: [], grants: [], setup: null, note: null });
const list = (...plugins: PluginInfo[]): PluginList => ({ api: '1', error: null, plugins });

test('a page draws nothing until the list is read, and shows its part when it cannot be', () => {
  assert.equal(pluginPhase(null, BRIDGE_PLUGIN), 'loading');
  assert.equal(pluginPhase(null, BRIDGE_PLUGIN, true), 'unknown');
  assert.equal(pluginPhase(list(), BRIDGE_PLUGIN), 'unknown');
  assert.equal(pluginPhase({ ...list(), error: 'refused' }, BRIDGE_PLUGIN), 'unknown');
});

test('the switch decides, not the state: a plugin that waits is on', () => {
  const waits = row(BRIDGE_PLUGIN, true, { state: 'waiting', cause: { kind: 'provider', id: TELEMETRY_PLUGIN, name: 'Live telemetry', state: 'off', reason: null } });
  const l = list(waits, row(MCP_PLUGIN, false), row(VIRPIL_PLUGIN, true, { state: 'unavailable', why: 'store_build', provider: null }), row(TELEMETRY_PLUGIN, true, { state: 'failed', text: 'x' }));
  assert.deepEqual([BRIDGE_PLUGIN, MCP_PLUGIN, VIRPIL_PLUGIN, TELEMETRY_PLUGIN].map((id) => pluginPhase(l, id)), ['on', 'off', 'unavailable', 'on']);
});

test('the link names the plugin; Settings knows it as Add-ons', () => {
  for (const id of [TELEMETRY_PLUGIN, BRIDGE_PLUGIN, RELAY_PLUGIN, MCP_PLUGIN, VIRPIL_PLUGIN]) {
    assert.equal(pluginOfAnchor(pluginAnchor(id)), id);
    assert.equal(categoryOfSection(pluginAnchor(id)), 'addons');
  }
  for (const no of ['plugins', 'plugin-', 'plugin-x', 'plugins-activity', 'telemetry-bridge']) assert.equal(pluginOfAnchor(no), null, no);
});

test('the ids are the manifests’', () => {
  for (const [id, f] of [[TELEMETRY_PLUGIN, 'src-tauri/src/plugins/telemetry'], [BRIDGE_PLUGIN, 'src-tauri/src/plugins/bridge'], [RELAY_PLUGIN, 'src-tauri/src/plugins/relay'], [MCP_PLUGIN, 'src-tauri/src/plugins/mcp'], [VIRPIL_PLUGIN, '../crates/starorg-plugin-virpil']] as const)
    assert.ok(readFileSync(new URL(`../${f}/plugin.toml`, import.meta.url), 'utf8').includes(`id = "${id}"`), id);
});
