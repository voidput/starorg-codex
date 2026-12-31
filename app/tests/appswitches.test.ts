// App switches (src/lib/designer/appSwitch.ts, src/lib/contract/appSwitches.ts, the mock).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { NOT_IN_VERSION, NO_SWITCH_HOST, SWITCH_IDS, SWITCH_LABEL, followView, switchView } from '../src/lib/designer/appSwitch.ts';
import { ICONS, ELEMENT_KINDS, parsePanel, toStored } from '../src/lib/designer/panel.ts';
import { SWITCH_ICON } from '../src/lib/designer/appSwitch.ts';
import { createAppSwitchesMock } from '../src/lib/contract/mock-app-switches.ts';
import type { AppSwitchState } from '../src/lib/contract/appSwitches.ts';

const s = (x: Partial<AppSwitchState>): AppSwitchState => ({ id: 'telemetry', name: 'Live telemetry', on: false, available: true, reason: null, asks: false, ...x });
const panel = (el: object) => ({ format: 'starorg-codex-panel', version: 1, name: 'P', size: { default: [24, 1], min: [8, 1], max: [24, 2] }, elements: [{ kind: 'app_switch', at: [0, 0, 8, 24], ...el }] });

test('the state is the one the app reports, in words as well as in light', () => {
  const on = switchView('telemetry', [s({ on: true })], true);
  assert.deepEqual([on.face.look, on.face.word, on.to, on.reason], ['on', 'On', false, null]);
  const off = switchView('telemetry', [s({})], true);
  assert.deepEqual([off.face.look, off.face.word, off.to], ['off', 'Off', true]);
  assert.equal(switchView('relay', [s({ id: 'relay', asks: true })], true).face.word, 'Off, asks first');
  // The app's name wins over this page's.
  assert.equal(switchView('telemetry', [s({ name: 'Another name' })], true).face.label, 'Another name');
});

test('a press on its way is neither on nor pressable', () => {
  const v = switchView('telemetry', [s({ on: true })], true, true);
  assert.deepEqual([v.face.look, v.to], ['moving', null]);
});

test('away from the PC, not known, not here, not possible: a still key that says why', () => {
  assert.deepEqual([switchView('telemetry', null, false).reason, switchView('telemetry', null, false).to], [NO_SWITCH_HOST, null]);
  assert.equal(switchView('telemetry', null, true).face.look, 'unknown');
  assert.equal(switchView('relay', [s({})], true).reason, NOT_IN_VERSION);
  assert.deepEqual([switchView('telemetry', [s({ available: false, reason: 'A recording is playing' })], true).reason, switchView('telemetry', [s({ on: null })], true).to], ['A recording is playing', null]);
});

test('page follow is on only while the pages follow', () => {
  const nav = { pages: [], current: 0, paused: false, follows: true, held: false, go() {}, follow() {}, hold() {} };
  assert.deepEqual([followView(nav).face.look, followView(nav).to], ['on', false]);
  assert.deepEqual([followView({ ...nav, held: true }).face.word, followView({ ...nav, held: true }).to], ['Off', true]);
  assert.deepEqual([followView({ ...nav, paused: true }).face.word, followView({ ...nav, paused: true }).to], ['Paused', true]);
  assert.equal(followView({ ...nav, follows: false }).to, null);
  assert.equal(followView(null).to, null);
});

test('the parser: a closed list, no words of the design, an unknown switch kept as it came', () => {
  assert.ok(ELEMENT_KINDS.includes('app_switch'));
  for (const id of SWITCH_IDS) {
    const r = parsePanel(panel({ switch: id, icon: 'bell', size: 'l', label: 'My own name', action: 'v_eject' }));
    assert.ok(r.ok);
    assert.deepEqual(r.panel.elements[0], { kind: 'app_switch', at: [0, 0, 8, 24], switch: id, icon: 'bell', size: 'l' });
    assert.ok(SWITCH_LABEL[id] && ICONS.includes(SWITCH_ICON[id]));
  }
  const raw = { kind: 'app_switch', at: [0, 0, 8, 24], switch: 'a_later_one', extra: 1 };
  const r = parsePanel(panel(raw), { source: 'stored' });
  assert.ok(r.ok);
  assert.equal(r.panel.elements[0]!.kind, 'placeholder');
  assert.deepEqual((toStored(r.panel) as { elements: unknown[] }).elements[0], raw);
});

test('the names here are the ones the app gives', () => {
  const rust = readFileSync(new URL('../src-tauri/src/contract/app_switches.rs', import.meta.url), 'utf8');
  for (const id of SWITCH_IDS) if (id !== 'page_follow' && !id.startsWith('plugin_')) assert.ok(rust.includes(`"${SWITCH_LABEL[id]}"`), SWITCH_LABEL[id]);
});

test('the mock: the relay only asks, stopping is direct, an unknown id is refused', async () => {
  const st = { streaming: false, relay: { enabled: false, url: 'wss://example.invalid', room: 'r' }, sent: [] as unknown[] };
  const h = {
    telemetry_status: () => ({ settings: { enabled: true }, streaming: st.streaming ? {} : null, replay: null, channels: [{ install: 'i', channel: 'LIVE', offered: true }] }),
    telemetry_start: () => void (st.streaming = true),
    telemetry_stop: () => void (st.streaming = false),
    telemetry_alerts: () => ({ settings: { notifications: 'in_app', sounds: { muted: false, critical_only: false } } }),
    telemetry_alerts_mute: () => ({}),
    game_overlay_status: () => ({ prefs: { enabled: false, design: null } }),
    game_overlay_set: () => ({}),
    overlay_status: () => ({ available: false }),
    overlay_configure: () => ({}),
    relay_status: () => ({ available: true, plugin: true, settings: st.relay }),
    set_relay_settings: ({ req }: { req: { settings: typeof st.relay } }) => { st.sent.push(req); st.relay = req.settings; },
    plugins_list: () => ({ plugins: [] }),
    plugin_set_enabled: () => ({ outcome: 'done' }),
  };
  const m = createAppSwitchesMock(h as never, (_c, msg) => { throw new Error(msg); });
  const asked: unknown[] = [];
  m.onAsk((a) => asked.push(a));
  const first = await m.handlers.app_switches_get({});
  assert.deepEqual(first.switches.map((x) => x.id), ['telemetry', 'alert_sounds', 'game_overlay', 'relay']);
  assert.equal(JSON.stringify(first).includes('example.invalid'), false);
  assert.equal((await m.handlers.app_switch_set({ req: { id: 'telemetry', on: true } })).switches[0]!.on, true);
  assert.equal((await m.handlers.app_switch_set({ req: { id: 'relay', on: true } })).outcome, 'asked');
  assert.deepEqual([asked, st.sent], [[{ id: 'relay', on: true }], []]);
  st.relay.enabled = true;
  assert.equal((await m.handlers.app_switch_set({ req: { id: 'relay', on: false } })).outcome, 'done');
  assert.equal(st.relay.enabled, false);
  await assert.rejects(m.handlers.app_switch_set({ req: { id: 'tools.starorg.mcp' as never, on: true } }), /not a switch/);
  await assert.rejects(m.handlers.app_switch_set({ req: { id: 'game_overlay', on: true } }), /Choose an overlay/);
});
