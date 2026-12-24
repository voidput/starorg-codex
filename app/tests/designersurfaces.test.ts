// Where a panel shows (lib/designer/surfaces.ts), against the app's own command lists.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DISPLAY_SERVES, surfaceReport } from '../src/lib/designer/surfaces.ts';
import { REMOTE_SERVED } from '../src/lib/remote/transport.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { mapKeysFor } from '../src/lib/designer/catalog.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import type { Panel } from '../src/lib/designer/panel.ts';

const display = (JSON.parse(readFileSync(new URL('../src-tauri/display-commands.json', import.meta.url), 'utf8')) as { commands: string[] }).commands;
const serves = { display, device: REMOTE_SERVED };

test('a plain panel shows here and on the display; not on a device or the overlay, with the reason', () => {
  const r = surfaceReport(BUILTIN_PANELS['builtin-speed']!, serves);
  assert.deepEqual(r.map((x) => [x.surface, x.shown]), [['main', true], ['display', true], ['device', false], ['overlay', true]]);
  assert.match(r[2]!.reasons[0]!, /not sent to paired devices/);
  assert.deepEqual(r[1]!.reasons, []);
});

test('identity and unknown bindings are named on every surface that shows it', () => {
  const p: Panel = { format: 'starorg-codex-panel', version: 1, name: 'X', size: { default: [4, 4], min: [4, 4], max: [4, 4] }, elements: [{ kind: 'readout', at: [0, 0, 12, 12], signal: 'identity.ship_name' }, { kind: 'readout', at: [12, 0, 12, 12], signal: 'ship.warp_core' }] };
  const r = surfaceReport(p, serves);
  assert.ok(r[0]!.reasons.some((x) => /Ship name is about who you are/.test(x)));
  assert.ok(r[1]!.reasons.some((x) => /ship\.warp_core is not in this version/.test(x)));
});

test('a surface that serves values but not presses says its buttons show state only', () => {
  const r = surfaceReport(BUILTIN_PANELS['builtin-gear-lights']!, { display: ['telemetry_signals'], device: [] });
  assert.ok(r[1]!.shown && r[1]!.reasons.some((x) => /state only/.test(x)));
});

test('map keys per signal kind', () => {
  assert.deepEqual(mapKeysFor(signalDef('control.gear')), ['UP', 'DEPLOYING', 'DOWN', 'RETRACTING']);
  assert.deepEqual(mapKeysFor(signalDef('game.on_foot')), ['true', 'false']);
  assert.deepEqual(mapKeysFor(signalDef('ship.speed')), []);
});

test('the display list the designer assumes is the one Rust serves', () => {
  for (const c of DISPLAY_SERVES) assert.ok(display.includes(c), c);
  assert.ok(!(REMOTE_SERVED as readonly string[]).includes('telemetry_signals'), 'when devices get custom panels, update surfaces.ts');
  assert.deepEqual(surfaceReport(BUILTIN_PANELS['builtin-speed']!), surfaceReport(BUILTIN_PANELS['builtin-speed']!, serves));
});

test('the overlay says what CrimeStat off does to the alert summaries', () => {
  const p: Panel = { format: 'starorg-codex-panel', version: 1, name: 'O', size: { default: [8, 6], min: [8, 6], max: [8, 6] }, elements: [
    { kind: 'readout', at: [0, 0, 8, 8], signal: 'alert.active.count' },
    { kind: 'lamp', at: [8, 0, 8, 8], signal: 'alert.fired' },
  ] };
  const { reasons } = surfaceReport(p).find((x) => x.surface === 'overlay')!;
  assert.ok(reasons.some((x) => /leaves CrimeStat alerts out unless/.test(x)), reasons.join(' | '));
  assert.ok(reasons.some((x) => /it counts CrimeStat alerts too/.test(x)), reasons.join(' | '));
});

test('the overlay says what it will and will not show, per binding', () => {
  const p: Panel = { format: 'starorg-codex-panel', version: 1, name: 'O', size: { default: [8, 6], min: [8, 6], max: [8, 6] }, elements: [
    { kind: 'readout', at: [0, 0, 8, 8], signal: 'game.crime_stat' },
    { kind: 'readout', at: [8, 0, 8, 8], signal: 'identity.balance' },
    { kind: 'button', at: [16, 0, 8, 8], action: 'v_lights', state: 'control.lights' },
    { kind: 'spark', at: [0, 8, 24, 8], signal: 'ship.speed' },
  ] };
  const o = surfaceReport(p).find((x) => x.surface === 'overlay')!;
  assert.ok(o.shown);
  for (const re of [/Crime stat only with the source's CrimeStat switch/, /Balance is about who you are/, /control shows its state only/, /history line reads N\/A/]) assert.ok(o.reasons.some((x) => re.test(x)), `${re}: ${o.reasons.join(' | ')}`);
});
