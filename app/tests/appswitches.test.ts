// App switches (src/lib/designer/appSwitch.ts, src/lib/contract/appSwitches.ts, the mock).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { NOT_IN_VERSION, NOT_KNOWN, NO_SWITCH_HOST, SWITCH_ABOUT, SWITCH_IDS, SWITCH_LABEL, SWITCH_PLUGIN, followView, switchLine, switchView, switchesOf, unknownStates } from '../src/lib/designer/appSwitch.ts';
import { buildPreview, readShareText } from '../src/lib/designer/share.ts';
import { ICONS, ELEMENT_KINDS, parsePanel, toStored } from '../src/lib/designer/panel.ts';
import { SWITCH_ICON } from '../src/lib/designer/appSwitch.ts';
import { createAppSwitchesMock } from '../src/lib/contract/mock-app-switches.ts';
import type { AppSwitchState } from '../src/lib/contract/appSwitches.ts';

const s = (x: Partial<AppSwitchState>): AppSwitchState => ({ id: 'telemetry', name: 'Live telemetry', on: false, available: true, reason: null, asks: false, phase: null, ...x });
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

test('on and not working says so, looks unlike plain on, and can be switched off', () => {
  for (const [phase, word] of [['waiting', 'On, waiting'], ['not_connected', 'On, not connected'], ['failed', 'On, failed']] as const) {
    const v = switchView('relay', [s({ id: 'relay', on: true, phase })], true);
    assert.deepEqual([v.on, v.to, v.reason, v.face.word], [true, false, null, word]);
    assert.notEqual(v.face.look, 'on');
    // A cause from the app is never on the key: these words are fixed.
    assert.equal(v.face.tone, phase === 'failed' ? 'warn' : null);
  }
  assert.equal(switchView('relay', [s({ id: 'relay', on: false, phase: 'failed' })], true).face.word, 'Off');
});

test('nothing could be read: not known, never "not in this version"', () => {
  const all = unknownStates();
  assert.deepEqual(all.map((x) => x.id), SWITCH_IDS.filter((id) => id !== 'page_follow'));
  for (const x of all) {
    const v = switchView(x.id, all, true);
    assert.deepEqual([v.reason, v.on, v.to], [NOT_KNOWN, null, null], x.id);
  }
});

test("Dumper's Repo: the words say what it does", () => {
  assert.match(SWITCH_ABOUT.plugin_dumpers, /uploads the blueprints you own/);
  assert.doesNotMatch(SWITCH_ABOUT.plugin_dumpers, /reads/);
  assert.equal(switchLine(['relay', 'plugin_dumpers']), `Turns on and off in the app: Relay sharing, ${SWITCH_LABEL.plugin_dumpers}.`);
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
    relay_status: () => ({ available: true, plugin: true, settings: st.relay, blocked_by: [], publisher: { state: 'connecting' } }),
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

const PLUGIN_ROW = (id: string, x: object = {}) => ({ id, name: `Row ${id}`, enabled: false, party: 'first', package: null, state: { state: 'off' }, ...x });
/** The mock over parts of which each may fail to read. */
const parts = (over: Record<string, () => unknown> = {}) => {
  const rows = Object.values(SWITCH_PLUGIN).map((id) => PLUGIN_ROW(id!));
  const on = { overlay: false };
  const h = {
    telemetry_status: () => ({ settings: { enabled: true }, streaming: null, replay: null, channels: [{ install: 'i', channel: 'LIVE', offered: true }] }),
    telemetry_alerts: () => ({ settings: { notifications: 'in_app', sounds: { muted: false, critical_only: false } } }),
    game_overlay_status: () => ({ prefs: { enabled: false, design: 'd' }, reason: 'off' }),
    game_overlay_set: () => ({}),
    overlay_status: () => ({ available: true, enabled: on.overlay, port: 1, state: 'off', no_channel: false }),
    overlay_configure: ({ req }: { req: { enabled: boolean } }) => void (on.overlay = req.enabled),
    relay_status: () => ({ available: true, plugin: true, settings: { enabled: false }, blocked_by: [], publisher: { state: 'off' } }),
    plugins_list: () => ({ plugins: rows, error: null }),
    plugin_set_enabled: ({ req }: { req: { id: string; enabled: boolean } }) => {
      const p = rows.find((x) => x.id === req.id)! as { enabled: boolean; state: object };
      p.enabled = req.enabled;
      p.state = { state: req.enabled ? 'running' : 'off' };
      return { outcome: 'done' };
    },
    ...over,
  };
  return { on, rows, h, m: createAppSwitchesMock(h as never, (_c, msg) => { throw new Error(msg); }) };
};

test('the mock follows the app: what serves or sends asks, always; a plugin asks until it ran', async () => {
  const { m, h, on, rows } = parts();
  const press = async (id: string, want: boolean) => (await m.handlers.app_switch_set({ req: { id: id as never, on: want } })).outcome;
  for (const id of ['stream_overlay', 'relay', ...Object.keys(SWITCH_PLUGIN)]) assert.equal(await press(id, true), 'asked', id);
  assert.deepEqual([on.overlay, rows.some((r) => r.enabled)], [false, false]);
  for (const [id, plugin] of Object.entries(SWITCH_PLUGIN)) {
    h.plugin_set_enabled({ req: { id: plugin!, enabled: true } });
    await m.handlers.app_switches_get({});
    assert.equal(await press(id, false), 'done', id);
    assert.equal(await press(id, true), id === 'plugin_bridge' || id === 'plugin_dumpers' ? 'asked' : 'done', id);
  }
  // The same ids as in Rust.
  const rust = readFileSync(new URL('../src-tauri/src/contract/app_switches.rs', import.meta.url), 'utf8');
  const asks = /AppSwitch::StreamOverlay\s*\| AppSwitch::Relay\s*\| AppSwitch::PluginBridge\s*\| AppSwitch::PluginDumpers => TurningOn::Asks/;
  assert.match(rust, asks);
});

test('the mock: a part that cannot be read is not known, the others stay', async () => {
  const no = () => { throw new Error('no'); };
  const { m } = parts({ relay_status: no, plugins_list: no, overlay_status: no });
  const l = (await m.handlers.app_switches_get({})).switches;
  const by = (id: string) => l.find((x) => x.id === id)!;
  for (const id of ['relay', 'stream_overlay', 'plugin_dumpers', 'plugin_nav']) assert.deepEqual([by(id).on, by(id).available, by(id).reason], [null, false, NOT_KNOWN], id);
  assert.equal(by('telemetry').available, true);
});

test('the review names the switches of every arrangement and stack', () => {
  const sw = (id: string) => ({ kind: 'app_switch', at: [0, 0, 24, 24], switch: id });
  const stack = { kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { signal: 'ship.boost', is: true }, elements: [sw('relay')] }], else: [sw('alert_sounds')] };
  const read = (x: object) => {
    const r = parsePanel({ ...panel({}), ...x });
    assert.ok(r.ok);
    return r.panel;
  };
  assert.deepEqual(switchesOf(read({ elements: [stack] })).sort(), ['alert_sounds', 'relay']);
  const text = { kind: 'text', at: [0, 0, 24, 24], text: 'Hello' };
  const only = read({ elements: [text], shapes: { strip: { elements: [sw('plugin_bridge')] } } });
  assert.deepEqual(switchesOf(only), ['plugin_bridge']);
  assert.deepEqual(switchesOf(read({ elements: [text] })), []);
  // Through the review itself.
  const got = readShareText(JSON.stringify(toStored(only)));
  assert.ok(got.ok);
  const seen = buildPreview(got.doc);
  assert.ok(seen.ok);
  assert.deepEqual(seen.preview.panels.map((p) => p.switches), [['plugin_bridge']]);
});

test('a view-only window is never held, and a switch not known is no switch to a reader', () => {
  const read = (f: string) => readFileSync(new URL(`../src/components/designer/${f}`, import.meta.url), 'utf8');
  const v = read('DesignViewer.svelte');
  assert.match(v, /const stopped = \$derived\(held && !loose\)/);
  assert.match(v, /if \(!l \|\| stopped\) return;/);
  assert.match(v, /held: stopped,/);
  assert.match(v, /\{#if followKey\}[\s\S]{0,220}\{:else if paused \|\| stopped\}/);
  const e = read('elements/AppSwitchElement.svelte');
  assert.match(e, /role=\{view\.on === null \? undefined : 'switch'\} aria-checked=\{view\.on \?\? undefined\}/);
});
