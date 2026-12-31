// The server the player is on, in the designer (lib/designer/serverValues.ts; docs/plans/specs/v2-panel-designer.md,
// "The server you are on, on your own screens"): what each part reads on each surface, that the identity signals
// stay as they were, and how the picker and the surface report speak of it. The Rust side's guards, on what is
// really sent: app/src-tauri/src/contract/tests_plugins.rs, overlay/panels_tests.rs, overlay/designs_tests.rs,
// bridge/tests.rs, game_overlay/host_tests.rs. Made-up names.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { SignalWire, TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { pickableSignals, signalWords } from '../src/lib/designer/catalog.ts';
import { designPage } from '../src/lib/designer/designOverlay.ts';
import { signalsForDesign } from '../src/lib/designer/deviceSignals.ts';
import { addPanel, newDesign } from '../src/lib/designer/designs.ts';
import { accepts, isPcOnly, parsePanel, signalsOf, toStored, type Panel } from '../src/lib/designer/panel.ts';
import { readValues } from '../src/lib/designer/panelOverlay.ts';
import { PC_GROUP, isPcId, withPcHidden } from '../src/lib/designer/pcValues.ts';
import { defOf } from '../src/lib/designer/pluginValues.ts';
import { evalRule, validSignalId, validateRule } from '../src/lib/designer/rules.ts';
import { SERVER_IDS, isServerId, sampleServerValues } from '../src/lib/designer/serverValues.ts';
import { SIGNALS, isIdentitySignal, signalDef } from '../src/lib/designer/signals.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { MISSING_WORD, neverShown, readSignal, toRuleValues, whySilent } from '../src/lib/designer/values.ts';
import { PREVIEW_T, sampleValues } from '../src/lib/designer/viewer.ts';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const sig = (server?: unknown): TelemetrySignals => ({ ...sampleValues('ship', PREVIEW_T, 1_000), server_values: server as Record<string, SignalWire> });
const readout = (signal: string, at = [0, 0, 24, 24]) => ({ kind: 'readout', at, signal });
const panel = (elements: unknown[]): Panel => {
  const r = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'Mine', size: { default: [8, 6] }, elements });
  assert.ok(r.ok, r.ok ? '' : r.error);
  assert.deepEqual([r.issues, r.newer, r.identity], [[], [], []], 'known to this build, and no identity signal');
  return r.panel;
};
const BOTH = panel([readout('pc.shard', [0, 0, 24, 12]), readout('pc.region', [0, 12, 24, 12])]);

test('the ids: beside the other values of this PC, in no catalogue, never of the identity class', () => {
  assert.deepEqual(SERVER_IDS, ['pc.shard', 'pc.region', 'pc.server', 'pc.region.code', 'pc.shard.number', 'pc.shard.id', 'pc.channel', 'pc.server.time', 'pc.queue.eta']);
  for (const id of SERVER_IDS) {
    assert.ok(validSignalId(id) && isPcId(id) && isServerId(id), id);
    assert.equal(signalDef(id), undefined, id);
    assert.equal(defOf(id)?.id, id);
    assert.equal(isIdentitySignal(id), false);
    assert.ok(accepts('readout', defOf(id)!), id);
    assert.ok(id.endsWith('.time') || id.endsWith('.eta') || !accepts('bar', defOf(id)!), id);
  }
});

test('the identity signals stay blocked: never read, never offered, refused by name', () => {
  const s = sig(sampleServerValues());
  for (const id of ['identity.shard', 'identity.shard_id']) {
    assert.ok(neverShown(signalDef(id)!), id);
    assert.equal(readSignal({ ...s, values: { ...s.values, [id]: 'CANARY' }, server_values: { ...s.server_values, [id]: 'CANARY' } }, id).t, 'identity', id);
    const r = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'Mine', size: { default: [8, 6] }, elements: [readout(id)] });
    assert.deepEqual(r.ok && r.identity.map((x) => x.signal), [id]);
  }
  assert.deepEqual(SIGNALS.filter(neverShown).length, SIGNALS.filter((d) => d.identity && !d.id.startsWith('nav.')).length);
});

test('readings: a name, none, the log switched off, not for this screen; a long id is drawn only by the part for it', () => {
  const v = sampleServerValues();
  assert.deepEqual(readSignal(sig(v), 'pc.shard'), { t: 'text', v: 'MOCK1A · 001' });
  assert.deepEqual(readSignal(sig(v), 'pc.region'), { t: 'text', v: 'Mock Region' });
  assert.equal(readSignal(null, 'pc.shard').t, 'no_data');
  assert.equal(readSignal(sig({ 'pc.shard': null }), 'pc.shard').t, 'no_data');
  assert.equal(readSignal(sig({ 'pc.shard': { special: 'na' } }), 'pc.shard').t, 'na', 'a recording');
  for (const s of [undefined, null, 'x']) assert.equal(readSignal(sig(s), 'pc.shard').t, 'not_here');
  assert.equal(MISSING_WORD.not_here, 'Not shown here');
  for (const bad of [5, true, 'mock_use1b_12345678_020', ['a']]) assert.equal(readSignal(sig({ 'pc.shard': bad }), 'pc.shard').t, 'na');
  assert.deepEqual(readSignal(sig(v), 'pc.server'), { t: 'text', v: 'Mock Region · shard 001' });
  assert.deepEqual(readSignal(sig(v), 'pc.server.time'), { t: 'number', v: 4980 });
  for (const bad of ['x', -1, true, { special: 'x' }]) assert.equal(readSignal(sig({ 'pc.server.time': bad }), 'pc.server.time').t, 'na');
  assert.equal(readSignal(sig({ 'pc.shard.id': 'mock_use1b_12345678_020' }), 'pc.shard.id').t, 'text');
  assert.equal(readSignal(sig({ 'pc.shard.id': 'a'.repeat(65) }), 'pc.shard.id').t, 'na');
  const off = sig({ 'pc.shard': 'MOCK1A · 001', 'pc.region': { special: 'needs_log' } });
  assert.equal(readSignal(off, 'pc.region').t, 'needs_log');
  assert.equal(whySilent(signalsOf(BOTH), signalsOf(BOTH), off), 'Turn on Read Game.log events');
  // Only this block may say so: a signal's or a place's own answer never does by itself.
  assert.equal(readSignal({ ...off, pc_values: { 'pc.place': { special: 'needs_log' } } }, 'pc.place').t, 'na');
});

test('the switch "Place and destination" leaves the server alone', () => {
  assert.equal(readSignal(withPcHidden(sig(sampleServerValues())), 'pc.shard').t, 'text');
  assert.equal(readSignal(withPcHidden(sig(sampleServerValues())), 'pc.place').t, 'hidden_here');
});

test('over the game the page takes them; a stream page has none, even sent one', () => {
  const sent = { values: { 'ship.speed': 212, ...sampleServerValues(), 'identity.shard': 'CANARY', 'pc.place': 'CANARY' } };
  const game = readValues(sent, 1, 5, true);
  assert.deepEqual(game.server_values, sampleServerValues());
  assert.equal(readSignal(game, 'pc.shard').t, 'text');
  assert.equal(readSignal(game, 'pc.place').t, 'not_here');
  assert.equal(readSignal(readValues({ values: {} }, 1, 5, true), 'pc.shard').t, 'no_data');
  const stream = readValues(sent, 1, 5);
  assert.ok(!('server_values' in stream) && !SERVER_IDS.some((id) => id in stream.values));
  for (const id of SERVER_IDS) assert.equal(readSignal(stream, id).t, 'not_here', id);
  // The pages themselves: only the game overlay's opens it.
  let v: { values: TelemetrySignals | null } | undefined;
  const page = designPage((x) => (v = x), () => 5);
  page.view({ link: 'streaming', page: 'p1', parts: [], ...sent });
  assert.ok(v?.values && readSignal(v.values, 'pc.shard').t === 'not_here');
});

test('no rule may name one, and no rule value has one', () => {
  for (const id of SERVER_IDS) assert.ok(!validateRule({ signal: id, is: 'x' }).ok, id);
  assert.ok(!Object.keys(toRuleValues(sig(sampleServerValues()))).some(isPcId));
});

test('the picker: plain names, found by server, shard and region; never where a rule asks', () => {
  assert.deepEqual(SERVER_IDS.map(signalWords), ['Server shard', 'Server region', 'Server region and shard', 'Server region code', 'Server shard number', 'Full shard id', 'Game channel', 'Time on this server', 'Login queue estimate']);
  const found = (q: string) => pickableSignals(() => true, q, true).flatMap((g) => (g.label === PC_GROUP ? g.signals.map((d) => d.id) : []));
  assert.deepEqual(found('server'), SERVER_IDS);
  assert.deepEqual(found('server name'), ['pc.shard', 'pc.region', 'pc.server']);
  assert.deepEqual(found('shard'), ['pc.shard', 'pc.server', 'pc.shard.number', 'pc.shard.id', 'pc.server.time']);
  assert.deepEqual(found('region'), ['pc.region', 'pc.server', 'pc.region.code']);
  assert.deepEqual(found('channel'), ['pc.channel']);
  assert.deepEqual(found('queue'), ['pc.queue.eta']);
  assert.ok(!pickableSignals(() => true, 'shard').some((g) => g.signals.some((d) => isPcId(d.id))));
  assert.ok(!pickableSignals(() => true, 'shard', true).some((g) => g.signals.some((d) => isIdentitySignal(d.id))));
});

test('the surface report: the app windows show it, a phone and a stream do not, over the game does', () => {
  const r = surfaceReport(BOTH);
  const of = (s: string) => r.find((x) => x.surface === s)!;
  assert.deepEqual([of('main').reasons, of('display').reasons], [[], []]);
  assert.ok(of('device').reasons.includes('Server shard stays on this PC: it reads "Not shown here"'));
  assert.ok(of('overlay').reasons.includes('Server region never goes to a stream: it reads "Not shown here". Over the game it shows'));
  assert.ok(!r.some((x) => x.reasons.some((y) => /newer version|who you are/.test(y))));
});

test('a design keeps the part, without its value, and a phone is never asked for one', () => {
  assert.ok(!isPcOnly(BOTH), 'its tile keeps its place on a phone');
  const d = addPanel(newDesign('d1', 'D', 'wide', 'hud'), 0, 'wide', 'mine', [8, 6], {}, 'p1')!;
  assert.ok(!signalsForDesign(d, { mine: { panel: BOTH } }).some(isPcId));
  const saved = JSON.stringify(toStored(BOTH));
  assert.ok(saved.includes('pc.shard') && saved.includes('pc.region') && !saved.includes('MOCK1A'));
});

test('one ready-made panel has them, "Server info", and no ready-made cockpit or overlay has that', () => {
  assert.deepEqual(Object.entries(BUILTIN_PANELS).filter(([, p]) => signalsOf(p).some(isServerId)).map(([id]) => id), ['builtin-server-info']);
  for (const d of [...BUILTIN_DESIGNS, ...BUILTIN_OVERLAYS]) assert.ok(!/builtin-server-info|"pc\.(server|shard|region|channel|queue)/.test(JSON.stringify(d)));
});

test('"Server info": says so in the menu, and what is needed while the log is off, in every shape', () => {
  const p = BUILTIN_PANELS['builtin-server-info']!;
  const bodies = [p.elements, ...Object.values(p.shapes ?? {}).map((s) => s!.elements)];
  for (const [stack, ...more] of bodies) {
    assert.ok(stack?.kind === 'stack' && !more.length);
    const at = (key: string) => stack.cases.find((c) => evalRule(c.when, { 'game.log.place': key }))?.elements ?? stack.else!;
    const words = (key: string) => at(key).flatMap((e) => (e.kind === 'text' ? [e.text] : []));
    assert.deepEqual([words('menu'), words('arena'), words('game')], [['Not on a server'], ['In an arena match'], []]);
    const read = at('game').flatMap((e) => (e.kind === 'readout' ? [e.signal] : []));
    for (const id of ['pc.region', 'pc.shard.number', 'pc.server.time', 'pc.channel']) assert.ok(read.includes(id), id);
    // With the log off nothing says where the player is: the parts of a server, waiting for it.
    assert.equal(stack.cases.some((c) => evalRule(c.when, {})), false);
  }
  const off = { ...sig(Object.fromEntries(SERVER_IDS.map((id) => [id, { special: 'needs_log' as const }]))) };
  assert.equal(whySilent(signalsOf(BOTH), signalsOf(BOTH), off), 'Turn on Read Game.log events');
});

test("the generated answers: only the one for the app's own windows has the block", () => {
  const all = JSON.parse(src('../src/lib/contract/samples.gen.json')) as Record<string, { server_values?: unknown }>;
  assert.deepEqual(all.telemetry_signals_own!.server_values, sampleServerValues());
  for (const [k, v] of Object.entries(all)) if (k !== 'telemetry_signals_own') assert.ok(!/"pc\.(server|shard|region|channel|queue)|server_values/.test(JSON.stringify(v)), k);
});
