// The Devices screen (docs/plans/specs/v2-devices-and-bindings.md, D14 to D17; v2-virpil-leds.md
// V9): the state-to-copy map over the Rust samples (the real registry and engine over the mock
// device), the layout rows, the picker, the rule editor's words, the Virpil cards and the
// in-browser mock's rules. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  bindingsOf,
  canRetry,
  channelLine,
  deviceDetails,
  deviceName,
  deviceText,
  dotView,
  draftProblem,
  draftRules,
  layoutRows,
  modeText,
  moveRule,
  pickerGroups,
  providerText,
  rowLine,
  ruleFileText,
  screenState,
  showText,
  skipText,
  stateChip,
  supportCard,
  TEXT,
  whenChoices,
  whenText,
  acceptsTests,
  acceptFor,
  copyChoices,
  importLine,
  leftOutText,
} from '../src/lib/devices.ts';
import { createDevicesMock, devicesMockFor, nearest2bit, type DevicesMockData } from '../src/lib/contract/mock-devices.ts';
import { DEVICES_ITEM } from '../src/lib/nav.ts';
import type { DeviceDetail, DevicesStatus, DeviceSummary } from '../src/lib/contract/devices.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const list: DevicesStatus = samples.devices_list;
/** As once the driver can send. */
const works = (s: DevicesStatus): DevicesStatus => ({ ...s, lights_work: true });
const row = (id: string): DeviceSummary => list.devices.find((d) => d.id === id)!;
const PANEL = 'ffff:0001:ff00/SN-0001';
const NO_ACCESS = '3344:8003:ff00/MOCK-V3';
const UNTESTED = '3344:8002:ff00/MOCK-V2';
const UNKNOWN = '3344:8001:ff00/MOCK-V1';

const mockData = (): DevicesMockData => ({
  list: samples.devices_list,
  off: samples.devices_list_off,
  unavailable: samples.devices_list_unavailable,
  waiting: samples.devices_list_provider_waiting,
  outputs: [samples.device_outputs, samples.device_outputs_strip, samples.device_outputs_remembered, samples.device_outputs_no_access, samples.device_outputs_untested, samples.device_outputs_unknown],
  bindings: [samples.device_bindings],
  catalogue: samples.signals_catalogue,
});

const fail = (code: string, message: string): never => {
  throw Object.assign(new Error(message), { code });
};

test('every screen state has its copy (D17)', () => {
  assert.equal(screenState(list), 'list');
  assert.equal(screenState(samples.devices_list_off), 'off');
  assert.equal(screenState(samples.devices_list_unavailable), 'unavailable');
  assert.equal(screenState({ ...list, availability: 'store_build' }), 'store');
  assert.equal(screenState(samples.devices_list_provider_waiting), 'provider');
  assert.equal(screenState({ ...list, devices: [] }), 'empty');
  assert.equal(TEXT.off, 'Devices are off. Turn them on in Settings to light your hardware from the game.');
  assert.equal(TEXT.empty, 'No supported device found. Plug one in; it shows up here within a few seconds.');
  assert.equal(TEXT.unavailable, 'Device lights are not part of this version.');
  assert.equal(providerText(works(samples.devices_list_provider_waiting)), "Waiting for Live telemetry: pick a channel. Your lights show the device's own colours until then.");
  assert.match(providerText({ ...works(list), provider: { state: 'off', reason: null, setup: 'telemetry' } }), /Live telemetry is off/);
  assert.equal(channelLine(list), 'Lights for LIVE');
  assert.match(channelLine({ ...works(list), driving: { install: 'inst-7f3a', channel: 'PTU' } }), /streams PTU now/);
});

test('each device state says what to do, never colour alone', () => {
  const panel = row(PANEL);
  assert.deepEqual(stateChip(panel), { label: 'Connected', tone: 'success' });
  assert.equal(deviceName(panel), 'Right panel');
  assert.equal(rowLine(panel), 'Test panel · 1 light bound');
  assert.equal(deviceText(panel, list, null), TEXT.waiting);
  assert.equal(modeText('live', 2), 'Following the game.');
  assert.equal(modeText(null, 0), TEXT.noBindings);
  const remembered = row('ffff:0003:ff00/SN-0003');
  assert.equal(stateChip(remembered).label, 'Not connected');
  assert.equal(deviceText(remembered, list, null), TEXT.disconnected);
  const na = row(NO_ACCESS);
  assert.equal(stateChip(na).label, 'No permission');
  assert.equal(deviceText(na, list, samples.device_outputs_no_access.linux_rule), TEXT.noAccess);
  assert.equal(deviceText(na, list, null), TEXT.noAccessOther);
  const busy = { ...panel, state: 'busy' as const };
  assert.equal(deviceText(busy, list, null), TEXT.busy);
  assert.ok(canRetry(busy));
  assert.equal(deviceText({ ...panel, state: 'error' }, list, null), TEXT.error);
  assert.ok(!canRetry(panel));
  assert.equal(rowLine({ ...panel, connected: 2 }), '2 connected, same settings · Test panel · 1 light bound');
  // The provider waits: every connected device says why.
  assert.match(deviceText(panel, samples.devices_list_provider_waiting, null)!, /Waiting for Live telemetry/);
});

test('the layout follows the groups; an unmapped model is one row by address', () => {
  const panel: DeviceDetail = samples.device_outputs;
  const rows = layoutRows(panel);
  assert.deepEqual(rows.map((r) => r.name), ['Left', 'Right']);
  assert.equal(rows[0]!.outputs.length, 5);
  const strip: DeviceDetail = samples.device_outputs_strip;
  assert.ok(!strip.mapped);
  assert.deepEqual(layoutRows(strip).map((r) => r.name), ['By address']);
  assert.deepEqual(layoutRows(samples.device_outputs_no_access), []);
  assert.equal(TEXT.unmapped, 'Positions for this model are not mapped yet. Use Test to find a light.');
  assert.deepEqual(dotView({ kind: 'release' }), { fill: null, text: "Device's own colour" });
  assert.deepEqual(dotView({ kind: 'colour', colour: '#00ff00' }), { fill: '#00ff00', text: 'green' });
  assert.deepEqual(dotView({ kind: 'off' }, true), { fill: '#ffffff', text: 'Test: white' });
});

test('a dot with two bindings lists them in priority order', () => {
  const b = samples.device_bindings.bindings;
  const led0 = bindingsOf(b, 'led.0');
  assert.deepEqual(led0.map((x: { signal: string }) => x.signal), ['alert.missile_incoming', 'control.gear']);
  assert.match(skipText(b[2].skipped), /newer version/);
});

test('the picker lists bindable signals by family and finds by words', () => {
  const groups = pickerGroups(samples.signals_catalogue.signals, '');
  assert.equal(groups[0]!.label, 'Ship controls');
  assert.ok(!groups.some((g) => g.family === 'identity'), 'identity signals cannot be bound');
  const gear = pickerGroups(samples.signals_catalogue.signals, 'gear');
  assert.ok(gear.flatMap((g) => g.signals).some((s) => s.id === 'control.gear'));
  assert.deepEqual(pickerGroups(samples.signals_catalogue.signals, 'nothing-like-this'), []);
});

test('the rule editor speaks plainly and keeps a draft sane', () => {
  assert.equal(whenText({ kind: 'state', key: 'DOWN' }), 'State is DOWN');
  assert.equal(whenText({ kind: 'below', value: 25 }), 'Below 25');
  assert.equal(showText('release'), "the device's own colour");
  assert.equal(showText('pass'), 'nothing (the next binding decides)');
  assert.equal(showText('#ff0000'), 'red');
  const gear = samples.signals_catalogue.signals.find((s: { id: string }) => s.id === 'control.gear');
  const choices = whenChoices(gear);
  assert.ok(choices.some((c) => c.kind === 'state' && c.key === 'DOWN'));
  assert.ok(choices.some((c) => c.kind === 'caution'));
  const draft = draftRules(samples.device_bindings.bindings[0]);
  assert.equal(draft[0]!.when.kind, 'caution');
  const moved = moveRule(draft, 0, 1);
  assert.equal(moved[1]!.when.kind, 'caution');
  assert.equal(moveRule(draft, 0, -1), draft);
  assert.equal(draftProblem(draft), null);
  assert.match(draftProblem(Array.from({ length: 17 }, () => ({ when: { kind: 'any' as const }, show: 'off', blink: 'none' as const })))!, /16 rules/);
  assert.match(draftProblem([{ when: { kind: 'below', value: Number.NaN }, show: 'off', blink: 'none' }])!, /number/);
  assert.ok(acceptsTests(['game', 'replay', 'mock']));
  assert.deepEqual(acceptFor(false), ['game']);
});

test('Virpil cards say plainly that the lights do nothing yet (V9)', () => {
  const notRead = supportCard(row(NO_ACCESS).support!, 'no_access');
  assert.equal(notRead.title, 'Model not read yet');
  assert.ok(notRead.lines.includes(TEXT.noLightsYet));
  const unknown = supportCard(row(UNKNOWN).support!);
  assert.equal(unknown.title, 'Not supported yet');
  assert.ok(unknown.lines.includes(TEXT.noLightsYet));
  assert.ok(unknown.canCopy);
  const untested = supportCard(row(UNTESTED).support!);
  assert.equal(untested.title, 'Untested model');
  assert.ok(untested.lines.includes(TEXT.noLightsYet));
  assert.ok(!untested.canTry, 'nothing to try while nothing can be sent');
  assert.ok(supportCard({ ...row(UNTESTED).support!, lights_work: true }).canTry);
  assert.match(TEXT.noLightsYet, /do nothing yet/);
  // Copy device details: no serial, no label.
  const text = deviceDetails(row(UNTESTED));
  assert.ok(text.includes('3344:8002:ff00'));
  assert.ok(!text.includes('MOCK-V2'));
  const rule = samples.device_outputs_no_access.linux_rule;
  assert.equal(ruleFileText(rule), `# /etc/udev/rules.d/70-starorg-codex-virpil.rules\n${rule.rule}\n`);
});

test('the in-browser mock binds, customises, tests and forgets with the backend rules', () => {
  const m = createDevicesMock(devicesMockFor(null, mockData()), fail);
  const ch = list.channel;
  const saved = m.handlers.device_binding_save({ req: { channel: ch, device: PANEL, binding: { output: 'led.4', signal: 'control.lights' } } });
  assert.equal(saved.bindings.length, 4);
  assert.equal(saved.bindings[3]!.defaults[1]!.text, 'On: green');
  assert.equal(m.handlers.devices_list({ req: { channel: ch } }).devices.find((d) => d.id === PANEL)!.bound, 2);
  assert.throws(() => m.handlers.device_binding_save({ req: { channel: ch, device: PANEL, binding: { output: 'led.99', signal: 'control.gear' } } }), /no such light/);
  assert.throws(() => m.handlers.device_binding_save({ req: { channel: ch, device: PANEL, binding: { output: 'led.1', signal: 'nope' } } }), /unknown signal/);
  const mapped = m.handlers.device_binding_save({ req: { channel: ch, device: PANEL, index: 3, expect: { output: 'led.4', signal: 'control.lights' }, binding: { output: 'led.4', signal: 'control.lights', rules: [{ when: { kind: 'any' }, show: '#ffbf00', blink: 'none' }] } } });
  assert.equal(mapped.bindings[3]!.rules![0]!.shown, '#ffaa00');
  assert.throws(() => m.handlers.device_binding_delete({ req: { channel: ch, device: PANEL, index: 0, expect: { output: 'led.4', signal: 'control.lights' } } }), /changed in the meantime/, 'another binding is there now');
  const after = m.handlers.device_binding_delete({ req: { channel: ch, device: PANEL, index: 3, expect: { output: 'led.4', signal: 'control.lights' } } });
  assert.equal(after.bindings.length, 3);
  m.handlers.device_test_output({ req: { device: PANEL, output: 'led.2' } });
  assert.ok(m.handlers.device_outputs({ req: { channel: ch, device: PANEL } }).outputs[2]!.testing);
  const forgot = m.handlers.device_forget({ req: { channel: ch, device: 'ffff:0003:ff00/SN-0003' } });
  assert.ok(!forgot.devices.some((d) => d.id === 'ffff:0003:ff00/SN-0003'));
  const ro = createDevicesMock(devicesMockFor('readonly', mockData()), fail);
  assert.throws(() => ro.handlers.device_binding_save({ req: { channel: ch, device: PANEL, binding: { output: 'led.4', signal: 'control.lights' } } }), /newer version/);
  const off = createDevicesMock(devicesMockFor('off', mockData()), fail);
  assert.equal(screenState(off.handlers.devices_list({ req: { channel: ch } })), 'off');
  assert.throws(() => off.handlers.device_test_output({ req: { device: PANEL, output: 'led.2' } }), /off/);
  assert.equal(nearest2bit('#ffbf00'), '#ffaa00');
  assert.equal(nearest2bit('#100000'), '#550000', 'a dim colour never maps to off');
});

test('layout files and copying say what they do (D16)', () => {
  const p = samples.device_layout_import_preview.preview;
  assert.equal(importLine(p), `${p.lights} lights, replaces the ${p.replaces} you have on this device.`);
  assert.equal(importLine({ ...p, lights: 1, replaces: 0 }), '1 light, this device has none yet.');
  assert.ok(p.skipped.length >= 1, 'the unknown signal is listed');
  assert.equal(leftOutText(p.skipped[0].why), 'this version does not know the signal');
  assert.ok(!JSON.stringify(samples.device_layout_export).includes('SN-0001'), 'the file name has no serial');
  assert.deepEqual(copyChoices([{ channel: 'LIVE' }, { channel: 'PTU' }], 'LIVE'), [{ id: 'PTU', label: 'PTU' }]);
  const m = createDevicesMock(devicesMockFor(null, mockData()), fail);
  const ch = list.channel;
  assert.deepEqual(m.handlers.device_layout_import({ req: { channel: ch, device: PANEL } }), { preview: null, bindings: null }, 'nothing exported yet: as if cancelled');
  m.handlers.device_layout_export({ req: { channel: ch, device: PANEL } });
  const prev = m.handlers.device_layout_import({ req: { channel: ch, device: PANEL } }).preview!;
  assert.equal(prev.lights, 2);
  assert.equal(prev.skipped[0]!.why, 'unknown_signal');
  assert.throws(() => m.handlers.device_layout_import({ req: { channel: ch, device: 'ffff:0002:ff00' } }), /another device/);
  const done = m.handlers.device_layout_import({ req: { channel: ch, device: PANEL, token: prev.token } });
  assert.equal(done.bindings!.bindings.length, 2);
  assert.throws(() => m.handlers.device_layout_import({ req: { channel: ch, device: PANEL, token: prev.token } }), /gone/);
});

test('while the driver cannot send, no text says that lights follow the game', () => {
  const promise = /follow the game|light your hardware|sets LED|until then|gives them back|go back to the device|Following|lights its first light|Use Test/;
  assert.equal(list.lights_work, false, 'as this version ships');
  const said: string[] = [TEXT.offNoLights, TEXT.aboutNoLights, TEXT.boundNoLights, TEXT.noBindingsNoLights, TEXT.unmappedNoLights, TEXT.noLightsYet, DEVICES_ITEM.description];
  for (const state of ['off', 'waiting', 'failed', 'unavailable'] as const) said.push(providerText({ ...list, provider: { state, reason: 'x', setup: null } }));
  said.push(channelLine({ ...list, driving: { install: 'inst-7f3a', channel: 'PTU' } }));
  for (const id of [UNTESTED, UNKNOWN]) {
    const d = row(id);
    said.push(...supportCard(d.support!).lines);
    for (const mode of ['live', 'idle', 'released', 'unbound', null] as const) {
      for (const bound of [0, 2]) said.push(deviceText({ ...d, mode, bound }, list, null) ?? '');
    }
  }
  for (const t of said) assert.doesNotMatch(t, promise);
  const screen = readFileSync(new URL('../src/components/screens/DevicesScreen.svelte', import.meta.url), 'utf8');
  const markup = screen.slice(screen.lastIndexOf('</script>'));
  assert.doesNotMatch(markup.replace(/\{[^}]*\}/g, ''), promise, 'nothing written into the page itself');
  for (const t of ['TEXT.off ', 'TEXT.about ', 'FIRST_CONNECT.text ']) assert.match(markup, new RegExp(`lights_work \\? ${t.trim().replace('.', '\\.')} :`), t);
  const manifest = readFileSync(new URL('../../crates/starorg-plugin-virpil/plugin.toml', import.meta.url), 'utf8');
  assert.match(/^description = "(.*)"$/m.exec(manifest)![1]!, /No light changes yet/);
  // Once it can: the texts say so.
  assert.equal(deviceText({ ...row(UNTESTED), mode: 'live', bound: 1, support: { ...row(UNTESTED).support!, lights_work: true } }, list, null), 'Following the game.');
});
