// A plugin that is off (components/common/PluginOff.svelte): what a page may show for it, and
// where the link goes.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { PluginInfo, PluginList } from '../src/lib/contract/plugins.ts';
import { BRIDGE_PLUGIN, DEVTOOLS_PLUGIN, DUMPERS_PLUGIN, JOYSTICKS_PLUGIN, NAV_PLUGIN, MCP_PLUGIN, MODEL_EXPORTS, SOUND_EXPORTS, optionOn, RELAY_PLUGIN, SETTINGS_BACKUP_PLUGIN, TELEMETRY_PLUGIN, TRADE_LOG_PLUGIN, VIRPIL_PLUGIN, pluginAnchor, pluginOfAnchor, pluginPhase } from '../src/lib/plugins.ts';
import type { RelayStatus } from '../src/lib/contract/relay.ts';
import { createPluginsMock, pluginsMockFor } from '../src/lib/contract/mock-plugins.ts';
import { telemetryOffText } from '../src/lib/cockpitOff.ts';
import { COCKPIT_SCREENS } from '../src/lib/nav.ts';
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
  for (const id of [TELEMETRY_PLUGIN, BRIDGE_PLUGIN, RELAY_PLUGIN, MCP_PLUGIN, VIRPIL_PLUGIN, JOYSTICKS_PLUGIN, SETTINGS_BACKUP_PLUGIN, TRADE_LOG_PLUGIN]) {
    assert.equal(pluginOfAnchor(pluginAnchor(id)), id);
    assert.equal(categoryOfSection(pluginAnchor(id)), 'addons');
  }
  for (const no of ['plugins', 'plugin-', 'plugin-x', 'plugins-activity', 'telemetry-bridge']) assert.equal(pluginOfAnchor(no), null, no);
});

test('the ids are the manifests’', () => {
  for (const [id, f] of [[TELEMETRY_PLUGIN, 'src-tauri/src/plugins/telemetry'], [BRIDGE_PLUGIN, 'src-tauri/src/plugins/bridge'], [RELAY_PLUGIN, 'src-tauri/src/plugins/relay'], [MCP_PLUGIN, 'src-tauri/src/plugins/mcp'], [JOYSTICKS_PLUGIN, 'src-tauri/src/plugins/joysticks'], [NAV_PLUGIN, 'src-tauri/src/plugins/nav'], [SETTINGS_BACKUP_PLUGIN, 'src-tauri/src/plugins/settingsbackup'], [TRADE_LOG_PLUGIN, 'src-tauri/src/plugins/tradelog'], [VIRPIL_PLUGIN, '../crates/starorg-plugin-virpil']] as const)
    assert.ok(readFileSync(new URL(`../${f}/plugin.toml`, import.meta.url), 'utf8').includes(`id = "${id}"`), id);
});

test('every Cockpit page says what it needs Live telemetry for', () => {
  for (const s of COCKPIT_SCREENS) assert.match(telemetryOffText(s), /^[A-Z].*\.$/, s);
  const app = readFileSync(new URL('../src/App.svelte', import.meta.url), 'utf8');
  // Off is known, not assumed: null (still reading) draws neither the page nor PluginOff.
  assert.match(app, /telemetryOn = \$derived\(telemetry\.status \? telemetry\.enabled : null\)/);
  assert.match(app, /telemetryOn === false && screen !== 'tele-designer'/);
});

test('the mock: the app’s own plugins over the other mocks, and a build without devices', () => {
  const sample = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')).plugins_list as PluginList;
  const off = pluginsMockFor('off', sample);
  assert.deepEqual(off.plugins.map((p) => p.id), [TELEMETRY_PLUGIN, BRIDGE_PLUGIN, MCP_PLUGIN, RELAY_PLUGIN, JOYSTICKS_PLUGIN, NAV_PLUGIN, SETTINGS_BACKUP_PLUGIN, TRADE_LOG_PLUGIN, DEVTOOLS_PLUGIN, DUMPERS_PLUGIN, VIRPIL_PLUGIN]);
  assert.ok(off.plugins.every((p) => pluginPhase(off, p.id) === 'off'));
  assert.equal(pluginPhase(pluginsMockFor('nodevices', sample), VIRPIL_PLUGIN), 'unavailable');
  let bridge = false;
  const relay = { available: true, settings: { enabled: false }, publisher: { state: 'off' }, blocked_by: [], host: null, groups: [] } as unknown as RelayStatus;
  const m = createPluginsMock(off, undefined, { relay: () => relay, setRelayPlugin() {}, telemetryRuns: false, switches: { [TELEMETRY_PLUGIN]: { get: () => true }, [BRIDGE_PLUGIN]: { get: () => bridge, set: (on) => void (bridge = on) } } });
  assert.equal(pluginPhase(m.handlers.plugins_list(), BRIDGE_PLUGIN), 'off');
  m.handlers.plugin_set_enabled({ req: { id: BRIDGE_PLUGIN, enabled: true } });
  assert.ok(bridge, 'the switch is the bridge’s own');
  assert.equal(pluginPhase(m.handlers.plugins_list(), BRIDGE_PLUGIN), 'on');
});

test('the mock: Developer tools is the settings mock’s Developer mode; its exports show only while on', () => {
  const sample = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')).plugins_list as PluginList;
  let dev = false;
  const relay = { available: true, settings: { enabled: false }, publisher: { state: 'off' }, blocked_by: [], host: null, groups: [] } as unknown as RelayStatus;
  const m = createPluginsMock(sample, undefined, { relay: () => relay, setRelayPlugin() {}, telemetryRuns: false, devtools: { get: () => dev, set: (on) => void (dev = on) } });
  assert.equal(pluginPhase(m.handlers.plugins_list(), DEVTOOLS_PLUGIN), 'off');
  m.handlers.plugin_set_enabled({ req: { id: DEVTOOLS_PLUGIN, enabled: true } });
  assert.ok(dev, 'the switch is Developer mode');
  let l = m.handlers.plugin_set_option({ req: { id: DEVTOOLS_PLUGIN, key: MODEL_EXPORTS, on: true } });
  assert.ok(optionOn(l, DEVTOOLS_PLUGIN, MODEL_EXPORTS));
  assert.ok(!optionOn(l, DEVTOOLS_PLUGIN, SOUND_EXPORTS), 'off by default');
  // Off: no export shows, though the option keeps its value for the next time.
  dev = false;
  l = m.handlers.plugins_list();
  assert.ok(!optionOn(l, DEVTOOLS_PLUGIN, MODEL_EXPORTS));
  assert.ok(l.plugins.find((p) => p.id === DEVTOOLS_PLUGIN)!.options.find((o) => o.key === MODEL_EXPORTS)!.on);
  assert.ok(!optionOn(null, DEVTOOLS_PLUGIN, MODEL_EXPORTS), 'not read yet');
});
