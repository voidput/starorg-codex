// This PC's own values in the designer (lib/designer/pcValues.ts; docs/plans/specs/v2-panel-designer.md,
// "The names of places, on this PC only"): what each reads, that no rule may name one, that only this
// PC's own windows show one, the window's switch, and that nothing for another surface names them.
// The Rust side's guards: app/src-tauri/src/contract/tests_plugins.rs. Made-up names.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import type { SignalWire, TelemetryPlace, TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { pickableSignals, signalWords } from '../src/lib/designer/catalog.ts';
import { addPanel, newDesign } from '../src/lib/designer/designs.ts';
import { signalsForDesign } from '../src/lib/designer/deviceSignals.ts';
import { SERVER_IDS } from '../src/lib/designer/serverValues.ts';
import { overlaySample } from '../src/lib/designer/overlayUse.ts';
import { parseLogic } from '../src/lib/designer/pageLogic.ts';
import { accepts, isBare, parsePanel, signalsOf, type Panel } from '../src/lib/designer/panel.ts';
import { PC_GROUP, PC_IDS, isPcHidden, isPcId, pcDef, pcOffered, samplePcValues, withPcHidden } from '../src/lib/designer/pcValues.ts';
import { defOf } from '../src/lib/designer/pluginValues.ts';
import { validSignalId, validateRule } from '../src/lib/designer/rules.ts';
import { SIGNALS, isIdentitySignal, signalDef } from '../src/lib/designer/signals.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { MISSING_WORD, readSignal, readingText, toRuleValues, whySilent } from '../src/lib/designer/values.ts';
import { PREVIEW_T, VIEW_PLACES_KEY, VIEW_THEME_KEY, placesShown, sampleValues } from '../src/lib/designer/viewer.ts';
import { placeText } from '../src/lib/telemetry.ts';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const sig = (pc?: unknown): TelemetrySignals => ({ ...sampleValues('ship', PREVIEW_T, 1_000), pc_values: pc as Record<string, SignalWire> });
const panel = (elements: unknown[], more: object = {}): Panel => {
  const r = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'Mine', size: { default: [8, 6] }, elements, ...more });
  assert.ok(r.ok, r.ok ? '' : r.error);
  assert.deepEqual(r.issues, []);
  assert.deepEqual(r.newer, [], 'known to this build');
  return r.panel;
};
const readout = (signal: string, at = [0, 0, 24, 24]) => ({ kind: 'readout', at, signal });

test('the ids: valid, in no catalogue, never of the identity class', () => {
  assert.deepEqual(PC_IDS, ['pc.place', 'pc.place.full', 'pc.destination', 'pc.qt.floor', 'pc.qt.body', 'pc.qt.air', 'pc.qt.min', 'pc.qt.read']);
  for (const id of PC_IDS) {
    assert.ok(validSignalId(id) && isPcId(id), id);
    assert.equal(signalDef(id), undefined, id);
    assert.equal(defOf(id)?.id, id);
    assert.equal(isIdentitySignal(id), false);
  }
  assert.ok(!SIGNALS.some((d) => isPcId(d.id)));
  assert.equal(defOf('pc.wallet'), undefined);
});

test('readings: a value, no data, not for this window, hidden here, a wrong kind, an unknown id', () => {
  assert.deepEqual(readSignal(sig({ 'pc.place': 'Mock Station' }), 'pc.place'), { t: 'text', v: 'Mock Station' });
  assert.deepEqual(readSignal(sig({ 'pc.qt.floor': 21_000 }), 'pc.qt.floor'), { t: 'number', v: 21_000 });
  assert.equal(readSignal(sig({ 'pc.qt.read': false }), 'pc.qt.read').t, 'bool');
  // No answer yet, no value, no key.
  assert.equal(readSignal(null, 'pc.place').t, 'no_data');
  assert.equal(readSignal(sig({ 'pc.place': null }), 'pc.place').t, 'no_data');
  assert.equal(readSignal(sig({}), 'pc.place').t, 'no_data');
  // An answer without the block is not for this PC's own windows.
  for (const pc of [undefined, null, 'x']) assert.equal(readSignal(sig(pc), 'pc.place').t, 'not_here');
  assert.equal(MISSING_WORD.not_here, 'Not shown here');
  assert.equal(readSignal(withPcHidden(sig({ 'pc.place': 'Mock Station' })), 'pc.place').t, 'hidden_here');
  assert.equal(MISSING_WORD.hidden_here, 'Hidden on this window');
  // Never drawn: another kind, below nought, longer than it can be, a name not its own.
  for (const [id, v] of [['pc.place', 5], ['pc.qt.floor', 'high'], ['pc.qt.floor', -1], ['pc.destination', 'x'.repeat(49)], ['pc.qt.read', 'yes']] as const) assert.equal(readSignal(sig({ [id]: v }), id).t, 'na', id);
  assert.equal(readSignal(sig({ 'pc.wallet': 5 }), 'pc.wallet').t, 'unknown_signal');
});

test('text and heights read as those of the catalogue do', () => {
  const s = sig(samplePcValues());
  assert.equal(readingText(readSignal(s, 'pc.place'), defOf('pc.place'), { now: 0 }), 'Mock Planet · Mock Station');
  assert.equal(readingText(readSignal(s, 'pc.qt.floor'), defOf('pc.qt.floor'), { now: 0 }), readingText({ t: 'number', v: 21_000 }, signalDef('ship.altitude'), { now: 0 }));
});

test("the window's switch: the marker is told by identity, and an answer without the block stays as it is", () => {
  const s = sig({ 'pc.place': 'Mock Station' });
  const hidden = withPcHidden(s);
  assert.ok(isPcHidden(hidden.pc_values) && !isPcHidden({}) && !isPcHidden(s.pc_values));
  assert.ok(!JSON.stringify(hidden).includes('Mock Station'));
  assert.equal(hidden.values, s.values, 'every other signal as it was');
  assert.equal(readSignal(sig({}), 'pc.place').t, 'no_data', 'an empty block is not a hidden one');
  const other = sig(undefined);
  assert.equal(withPcHidden(other), other);
  assert.equal(withPcHidden(null), null);
  assert.equal(whySilent(['pc.place'], ['pc.place'], hidden), MISSING_WORD.hidden_here);
});

test("the switch's key: per window, one for both cockpits of the main window, shown unless '0'", () => {
  assert.equal(VIEW_PLACES_KEY('display'), 'starorg.cockpit.display.places');
  assert.equal(VIEW_PLACES_KEY('display-2'), 'starorg.cockpit.display-2.places');
  assert.equal(VIEW_PLACES_KEY('main'), 'starorg.cockpit.main.places');
  assert.equal(VIEW_PLACES_KEY('live'), VIEW_PLACES_KEY('main'));
  assert.notEqual(VIEW_PLACES_KEY('display'), VIEW_THEME_KEY('display'));
  assert.deepEqual([null, '1', '', 'no', '0'].map(placesShown), [true, true, true, true, false]);
});

test('the switch reaches every part: viewer, page, panel, the display bar, and both places it is set', () => {
  const at = (p: string) => src(`../src/components/${p}`);
  assert.match(at('designer/DesignViewer.svelte'), /viewPlaces\(win\)[\s\S]*hidePc=\{!places\.on\}/);
  assert.match(at('designer/DesignPage.svelte'), /<CustomPanel [^\n]*\{hidePc\}/);
  assert.match(at('designer/CustomPanel.svelte'), /live && \(hidePc \?\? !mainPlaces\.on\) \? withPcHidden\(given\) : given/);
  assert.match(at('telemetry/display/DisplayDesignShell.svelte'), /viewPlaces\(viewWin\(mySlot\(\)\)\)[\s\S]*places\.on \?/);
  for (const f of ['telemetry/displays/DisplaySettings.svelte', 'screens/CockpitViewScreen.svelte']) {
    assert.match(at(f), /label="Place and destination"/);
    assert.ok(at(f).includes("Only on this PC's own windows. Never on a stream, a phone or the relay."), f);
  }
});

test('no rule may name one: an editor rule, page logic, and no rule value has one', () => {
  for (const id of PC_IDS) assert.ok(!validateRule({ signal: id, is: 'x' }).ok, id);
  assert.equal(parseLogic({ on: true, rules: [{ when: { signal: 'pc.place', is: 'Mock Station' }, page: 'p1' }] }, ['p1'])?.dropped, 1);
  assert.ok(!Object.keys(toRuleValues(sig(samplePcValues()))).some(isPcId));
  assert.match(src('../src/components/designer/RuleBuilder.svelte'), /<SignalPicker[^\n]*plugins=\{false\}/);
});

test('the picker: a group of their own with the five a part can show, then those of the server; never where a rule asks', () => {
  assert.ok(!pickableSignals().some((x) => x.signals.some((d) => isPcId(d.id))), 'the list a rule picks from');
  const g = pickableSignals(() => true, '', true).find((x) => x.family === 'pc')!;
  assert.equal(g.label, PC_GROUP);
  assert.deepEqual(g.signals.map((d) => d.id), ['pc.place', 'pc.place.full', 'pc.destination', 'pc.qt.floor', 'pc.qt.body', ...SERVER_IDS]);
  assert.deepEqual(g.signals.slice(0, 5).map((d) => signalWords(d.id)), ['Place', 'Full place', 'Destination', 'Quantum floor height', 'Quantum floor body']);
  assert.deepEqual(pcOffered().map((d) => d.id), g.signals.map((d) => d.id));
  assert.ok(accepts('readout', pcDef('pc.place')!) && !accepts('bar', pcDef('pc.place')!));
});

test('no other surface: a device is never asked for one, an overlay has none, the editor says so', () => {
  const p = panel([readout('pc.place', [0, 0, 24, 12]), readout('ship.speed', [0, 12, 24, 12])]);
  const d = addPanel(newDesign('d1', 'D', 'wide', 'hud'), 0, 'wide', 'mine', [8, 6], {}, 'p1')!;
  const asked = signalsForDesign(d, { mine: { panel: p } });
  assert.ok(asked.includes('ship.speed') && !asked.some(isPcId), asked.join());
  assert.equal('pc_values' in overlaySample('ship', 10), false);
  const r = surfaceReport(p);
  const says = (s: string) => r.find((x) => x.surface === s)!.reasons.length > 0;
  assert.deepEqual(['main', 'display', 'device', 'overlay'].map(says), [false, false, true, true]);
  assert.ok(!r.some((x) => x.reasons.some((y) => /newer version/.test(y))));
});

test('a line of them one row high and without a title is drawn bare; anything else keeps its plate', () => {
  const line = { size: { default: [12, 1] } };
  assert.ok(isBare(panel([readout('pc.place')], line)));
  assert.ok(!isBare(panel([readout('pc.place')], { ...line, title: 'Place' })));
  assert.ok(!isBare(panel([readout('pc.place')])), 'two rows and more have room for the head');
  assert.ok(!isBare(panel([readout('ship.speed')], line)));
  assert.ok(!isBare(panel([readout('pc.place', [0, 0, 12, 24]), readout('ship.speed', [12, 0, 12, 24])], line)));
});

test('the where line: the cases the Rust side answers too (fixtures/place-text.json)', () => {
  const { cases } = JSON.parse(src('../../fixtures/place-text.json')) as { cases: { name: string; place: TelemetryPlace | null; full: string | null; short: string | null }[] };
  assert.ok(cases.length >= 5);
  for (const c of cases) assert.deepEqual(placeText(c.place), c.full === null ? null : { full: c.full, short: c.short }, c.name);
});

test("the generated answer holds them, and only as the app's own window gets it", () => {
  const all = JSON.parse(src('../src/lib/contract/samples.gen.json')) as Record<string, { pc_values?: Record<string, unknown> }>;
  const own = all.telemetry_signals_own!.pc_values!;
  assert.deepEqual(Object.keys(own).sort(), [...PC_IDS].sort());
  const others = Object.entries(all).filter(([k]) => k !== 'telemetry_signals_own');
  for (const [k, v] of others) for (const id of PC_IDS) assert.ok(!JSON.stringify(v).includes(`"${id}"`), k);
});

test('source guard: nothing a phone, the relay or an overlay page is built from names the block', () => {
  const root = new URL('../src/', import.meta.url);
  const files = (dir: string): string[] => readdirSync(new URL(dir, root), { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => `${e.parentPath}/${e.name}`);
  const own = ['RemoteApp.svelte', 'remote.ts', 'GameOverlayApp.svelte', 'gameOverlay.ts', 'DesignOverlayApp.svelte', 'designOverlay.ts', 'PanelOverlayApp.svelte', 'panelOverlay.ts', 'OverlayApp.svelte', 'overlay.ts', 'lib/designer/gameOverlayPage.ts', 'lib/designer/designOverlay.ts', 'lib/designer/panelStream.ts', 'lib/contract/gameOverlay.ts', 'components/designer/DesignOverlayView.svelte'].map((f) => new URL(f, root).pathname);
  const all = [...files('components/remote/'), ...files('lib/remote/'), ...own];
  assert.ok(all.length > 25);
  for (const f of all) assert.doesNotMatch(readFileSync(f, 'utf8'), /pc_values|pcValues|samplePcValues/, f);
});

test("the designer's live previews follow the main window's switch, and its inspector does too", () => {
  const panel = src('../src/components/designer/CustomPanel.svelte');
  assert.match(panel, /hidePc = undefined/);
  assert.match(panel, /viewPlaces\('main'\)/);
  assert.match(panel, /live && \(hidePc \?\? !mainPlaces\.on\) \? withPcHidden\(given\)/);
  assert.match(src('../src/components/designer/PanelEditor.svelte'), /places\.on \? signals\.latest : withPcHidden\(signals\.latest\)/);
  assert.match(src('../src/components/designer/DesignPage.svelte'), /hidePc = undefined/);
});
