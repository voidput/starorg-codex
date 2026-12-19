// Telemetry bridge card (Settings -> Advanced -> Experimental): its words (src/lib/bridge.ts) and the TS
// mock (mock-telemetry.ts) against the Rust mock's samples. Off by default, saved with its
// port, waiting until Live telemetry is on, and never Live telemetry's own port. Synthetic
// values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { BRIDGE_WARNING, TRIGGERS_WARNING, bridgeView, dangerousLabel, parsePort, streamsText, triggersNote, withApproval } from '../src/lib/bridge.ts';
import { BRIDGE_DEFAULT_PORT, createTelemetryMock, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import type { TelemetryBridgeStatus } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

function mock() {
  const logs: string[] = [];
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: samples.telemetry_event_frame, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw Object.assign(new Error(msg), { code: c });
    },
    log: (msg) => logs.push(msg),
    every: () => () => {},
  });
  return { h: m.handlers, logs };
}

const ptu = { install: 'inst-7f3a', channel: 'PTU' };
const status = (over: Partial<TelemetryBridgeStatus>): TelemetryBridgeStatus => ({
  settings: { enabled: true, port: 8765 },
  default_port: 8765,
  state: 'off',
  listening_port: null,
  detail: null,
  streams: 0,
  triggers: { allow_triggers: false, approved: [] },
  game_actions_on: false,
  dangerous: ['v_eject', 'v_self_destruct'],
  ...over,
});

test('the Rust samples: off by default on 8765, and switched on it waits for Live telemetry', () => {
  const off = samples.telemetry_bridge_status as TelemetryBridgeStatus;
  assert.deepEqual(
    { ...off, dangerous: off.dangerous.length },
    { settings: { enabled: false, port: 8765 }, default_port: 8765, state: 'off', listening_port: null, detail: null, streams: 0, triggers: { allow_triggers: false, approved: [] }, game_actions_on: false, dangerous: 9 },
    'key presses from the bridge off, nothing approved',
  );
  assert.equal(BRIDGE_DEFAULT_PORT, off.default_port);
  const on = samples.telemetry_bridge_configure as TelemetryBridgeStatus;
  assert.equal(on.state, 'waiting');
  assert.ok(on.settings.enabled);
  assert.match(on.detail ?? '', /Live telemetry/);
});

test('the TS mock: off by default, waits for telemetry, listens with it, refuses its port', async () => {
  const { h, logs } = mock();
  assert.deepEqual(await h.telemetry_bridge_status({}), samples.telemetry_bridge_status);
  const waiting = await h.telemetry_bridge_configure({ req: { enabled: true, port: 8765 } });
  assert.deepEqual(waiting, samples.telemetry_bridge_configure, 'same answer as the Rust mock');
  await h.telemetry_configure({ req: { target: ptu, settings: { enabled: true, port: 50051, triggers: false }, replace_other: false } });
  const on = await h.telemetry_bridge_status({});
  assert.equal(on.state, 'listening');
  assert.equal(on.listening_port, 8765);
  assert.deepEqual(logs.filter((l) => l.startsWith('Telemetry bridge')), ['Telemetry bridge: listening on 127.0.0.1:8765']);
  const moved = await h.telemetry_bridge_configure({ req: { enabled: true, port: 8766 } });
  assert.equal(moved.listening_port, 8766);
  for (const port of [80, 1023, 50051, 70000]) {
    await assert.rejects(async () => h.telemetry_bridge_configure({ req: { enabled: true, port } }), (e: { code: string }) => e.code === 'invalid', String(port));
  }
  assert.equal((await h.telemetry_bridge_status({})).settings.port, 8766, 'a refused port is not saved');
  const off = await h.telemetry_bridge_configure({ req: { enabled: false, port: 8766 } });
  assert.equal(off.state, 'off');
  assert.equal(off.listening_port, null);
  assert.ok(logs.includes('Telemetry bridge: stopped (127.0.0.1:8766)'));
  // Activity names only the loopback port.
  assert.ok(logs.filter((l) => l.startsWith('Telemetry bridge')).every((l) => /^Telemetry bridge: (listening on |stopped \()127\.0\.0\.1:\d+\)?$/.test(l)));
});

test('the status row says listening, port in use, waiting or off in plain words', () => {
  const l = bridgeView(status({ state: 'listening', listening_port: 8765, streams: 2 }));
  assert.equal(l.label, 'Listening');
  assert.equal(l.tone, 'success');
  assert.match(l.sentence, /127\.0\.0\.1:8765/);
  const taken = bridgeView(status({ state: 'port_in_use', detail: 'Port 8765 is already in use by another program, so the bridge is off.' }));
  assert.equal(taken.label, 'Port in use');
  assert.equal(taken.tone, 'destructive');
  assert.match(taken.sentence, /already in use/);
  assert.equal(bridgeView(status({ state: 'failed', detail: 'x' })).label, 'Not started');
  const w = bridgeView(status({ state: 'waiting', detail: 'Waiting for Live telemetry to be turned on.' }));
  assert.equal(w.label, 'Waiting for telemetry');
  assert.equal(w.sentence, 'Waiting for Live telemetry to be turned on.');
  assert.equal(bridgeView(status({ state: 'off', settings: { enabled: false, port: 8765 } })).label, 'Off');
  assert.equal(streamsText(0), 'No program is reading the live stream.');
  assert.equal(streamsText(1), '1 program is reading the live stream.');
  assert.equal(streamsText(3), '3 programs are reading the live stream.');
  assert.match(BRIDGE_WARNING, /any program on this PC/);
});

test('the port field takes 1024 to 65535 and never Live telemetry\'s own port', () => {
  assert.deepEqual(parsePort(' 8766 ', 50051), { port: 8766 });
  assert.deepEqual(parsePort('65535', null), { port: 65535 });
  for (const bad of ['', 'abc', '80', '1023', '65536', '8765.5', '-1', '1e4']) assert.ok('error' in parsePort(bad, 50051), bad);
  const same = parsePort('50051', 50051);
  assert.ok('error' in same && /Live telemetry/.test(same.error));
});

test('key presses from the bridge: off and empty by default, only dangerous actions approved', async () => {
  const { h, logs } = mock();
  const keys = samples.telemetry_bridge_triggers as TelemetryBridgeStatus;
  assert.deepEqual(keys.triggers, { allow_triggers: true, approved: ['v_self_destruct'] });
  assert.equal((await h.telemetry_bridge_status({})).triggers.allow_triggers, false);
  await h.telemetry_bridge_configure({ req: { enabled: true, port: 8765 } });
  const on = await h.telemetry_bridge_triggers({ req: { allow_triggers: true, approved: ['v_self_destruct'] } });
  assert.deepEqual(on, keys, 'same answer as the Rust mock');
  await assert.rejects(async () => h.telemetry_bridge_triggers({ req: { allow_triggers: true, approved: ['v_lights'] } }), (e: { code: string }) => e.code === 'invalid');
  assert.deepEqual((await h.telemetry_bridge_status({})).triggers.approved, ['v_self_destruct'], 'a refused list is not saved');
  const both = await h.telemetry_bridge_triggers({ req: { allow_triggers: true, approved: ['v_self_destruct', 'v_eject', 'v_eject'] } });
  assert.deepEqual(both.triggers.approved, ['v_eject', 'v_self_destruct']);
  // The bridge's port command keeps them.
  const moved = await h.telemetry_bridge_configure({ req: { enabled: true, port: 8766 } });
  assert.deepEqual(moved.triggers, both.triggers);
  assert.ok(logs.includes('Telemetry bridge: key presses from programs on this PC allowed'));
  assert.ok(logs.includes('Telemetry bridge: dangerous actions approved: v_eject, v_self_destruct'));
});

test('key press words: the warning, why presses are still refused, the approval list', () => {
  assert.match(TRIGGERS_WARNING, /any program on this PC can press game keys/);
  assert.equal(triggersNote(status({})), null, 'off: nothing to add');
  const keys = { allow_triggers: true, approved: [] };
  assert.match(triggersNote(status({ triggers: keys })) ?? '', /Allow game actions/);
  assert.match(triggersNote(status({ triggers: keys, game_actions_on: true, settings: { enabled: false, port: 8765 } })) ?? '', /bridge itself is off/);
  assert.equal(triggersNote(status({ triggers: keys, game_actions_on: true })), null);
  assert.equal(dangerousLabel('v_self_destruct'), 'Self destruct');
  assert.equal(dangerousLabel('v_unknown_thing'), 'v_unknown_thing');
  assert.deepEqual(withApproval(['v_self_destruct'], 'v_eject', true), ['v_eject', 'v_self_destruct']);
  assert.deepEqual(withApproval(['v_eject', 'v_self_destruct'], 'v_eject', false), ['v_self_destruct']);
  assert.deepEqual(withApproval(['v_eject'], 'v_eject', true), ['v_eject']);
});
