// Live values of plugins in the designer (lib/designer/pluginValues.ts;
// docs/plans/specs/plugin-sandbox.md 22.11): what each reads, that no rule may name one, that no
// other surface shows one, and that a panel with one always says whose it is. Made-up plugins.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { PluginList, PluginValueSource } from '../src/lib/contract/plugins.ts';
import type { SignalWire, TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { signalsForDesign } from '../src/lib/designer/deviceSignals.ts';
import { pickableSignals, signalWords } from '../src/lib/designer/catalog.ts';
import { newDesign, addPanel } from '../src/lib/designer/designs.ts';
import { FROM_PX, titleShare } from '../src/lib/designer/fit.ts';
import { BUILTIN_LOOKS, contrastRatio, sureColours, type Look } from '../src/lib/designer/look.ts';
import { addPart, blankOverlay, parseOverlay, patchPart } from '../src/lib/designer/overlayDesigns.ts';
import { overlaySample } from '../src/lib/designer/overlayUse.ts';
import { buttonHint, keyFace } from '../src/lib/designer/keys.ts';
import { parseLogic } from '../src/lib/designer/pageLogic.ts';
import { parsePanel, signalsOf, type Panel } from '../src/lib/designer/panel.ts';
import { SETTLE_MS, SourcesFollow } from '../src/lib/designer/pluginFollow.ts';
import { defOf, isPluginId, originWords, samplePluginValues, usePluginSources } from '../src/lib/designer/pluginValues.ts';
import { evalRule, validSignalId, validateRule } from '../src/lib/designer/rules.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { MISSING_WORD, readSignal, readingText, toRuleValues, toneFor, whyMissing, whySilent } from '../src/lib/designer/values.ts';
import { sampleValues } from '../src/lib/designer/viewer.ts';
import { humanName } from '../src/lib/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const SOURCES: PluginValueSource[] = samples.plugin_values;
const DECLARED = ['done', 'mode', 'note', 'queue', 'ready'].map((n) => `plugin.feed.${n}`);
const sig = (plugin?: Record<string, SignalWire>): TelemetrySignals => ({ version: 7, seq: 1, at_ms: 1_767_000_000_000, values: { 'ship.speed': 120, 'game.link': { key: 'streaming', on: true, pending: false, caution: false } }, ...(plugin && { plugin_values: plugin }) });
const state = (key: string): SignalWire => ({ key, on: null, pending: false, caution: false });
const panel = (elements: unknown[], more: object = {}): Panel => {
  const r = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'Work', elements, ...more });
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r.panel;
};

beforeEach(() => usePluginSources(() => SOURCES));

test('readings_for_plugin_values: every case is told apart', () => {
  const all = sig({ 'plugin.feed.queue': 90, 'plugin.feed.done': 4, 'plugin.feed.mode': state('BUSY'), 'plugin.feed.note': 'Made up', 'plugin.feed.ready': false });
  assert.deepEqual(readSignal(all, 'plugin.feed.queue'), { t: 'number', v: 90 });
  assert.deepEqual(readSignal(all, 'plugin.feed.done'), { t: 'number', v: 4 });
  assert.deepEqual(readSignal(all, 'plugin.feed.mode'), { t: 'state', key: 'BUSY', on: null, pending: false, caution: false });
  assert.deepEqual(readSignal(all, 'plugin.feed.note'), { t: 'text', v: 'Made up' });
  assert.deepEqual(readSignal(all, 'plugin.feed.ready'), { t: 'bool', v: false });
  // Never set, and a value that failed its check.
  assert.deepEqual(readSignal(sig({ 'plugin.feed.queue': null }), 'plugin.feed.queue'), { t: 'no_data' });
  assert.deepEqual(readSignal(sig({ 'plugin.feed.queue': { special: 'na' } }), 'plugin.feed.queue'), { t: 'na' });
  // Off, stopped, blocked, failed: declared, and not in the answer.
  assert.deepEqual(readSignal(sig({}), 'plugin.feed.queue'), { t: 'plugin_off' });
  assert.equal(MISSING_WORD.plugin_off, 'Plugin is off');
  // Not set again in the time it gave itself: the old number is not drawn.
  assert.deepEqual(readSignal(sig({ 'plugin.feed.queue': { special: 'stale' } }), 'plugin.feed.queue'), { t: 'plugin_old' });
  assert.equal(MISSING_WORD.plugin_old, 'Value is too old');
  // A game signal never says that.
  assert.deepEqual(readSignal({ ...sig({}), values: { 'ship.speed': { special: 'stale' } } }, 'ship.speed'), { t: 'na' });
  // Not declared, and a plugin that is not installed or not of this app.
  for (const id of ['plugin.feed.nope', 'plugin.other.queue', 'plugin.nobody.queue', 'plugin.feed', 'plugin.feed.queue.more']) assert.deepEqual(readSignal(all, id), { t: 'no_plugin' }, id);
  assert.equal(MISSING_WORD.no_plugin, 'Plugin not installed');
  // An answer without the block is not for this PC's windows.
  assert.deepEqual(readSignal(sig(), 'plugin.feed.queue'), { t: 'not_here' });
  assert.equal(MISSING_WORD.not_here, 'Not shown here');
  // Nothing read yet: neither says a plugin is missing.
  assert.deepEqual(readSignal(null, 'plugin.feed.queue'), { t: 'no_data' });
  usePluginSources(() => null);
  assert.deepEqual(readSignal(all, 'plugin.feed.queue'), { t: 'no_data' });
});

test('a value of another kind than declared is N/A, never drawn', () => {
  const bad: [string, SignalWire][] = [
    ['queue', 'soon'], ['queue', true], ['queue', -1], ['queue', 3601], ['queue', [1]], ['done', 'x'], ['mode', state('NOPE')], ['mode', 'BUSY'], ['note', 5], ['ready', 1], ['ready', { active: true, value: null }], ['ready', { count: 2 }],
  ];
  for (const [n, w] of bad) assert.deepEqual(readSignal(sig({ [`plugin.feed.${n}`]: w }), `plugin.feed.${n}`), { t: 'na' }, `${n} ${JSON.stringify(w)}`);
});

test('the line for a silent panel names the plugin, not the game', () => {
  const id = 'plugin.feed.queue';
  assert.equal(whySilent([id], [id], sig({ [id]: null })), 'No data from the plugin');
  // The tile says these itself, in words.
  for (const s of [sig({}), sig({ [id]: { special: 'stale' } }), sig()]) assert.equal(whySilent([id], [id], s), null);
  assert.equal(whyMissing({ t: 'plugin_off' }, id), 'Plugin is off');
  assert.equal(whyMissing({ t: 'plugin_old' }, id), 'Value is too old');
  assert.equal(whySilent(['ship.hull', id], [], sig({ [id]: null })), 'No data from the game');
});

test('no signal: not in the catalogue, drawn by kind, with the unit it declares', () => {
  for (const id of DECLARED) {
    assert.ok(isPluginId(id) && validSignalId(id), id);
    assert.ok(defOf(id), id);
  }
  assert.ok(!pickableSignals().some((g) => g.signals.some((d) => isPluginId(d.id))), 'only where they are asked for');
  const g = pickableSignals(() => true, '', true).filter((x) => x.family.startsWith('plugin'));
  assert.deepEqual(g.map((x) => [x.family, x.label, x.signals.map((d) => d.id)]), [['plugin-feed', 'Plugin: Feed', DECLARED]]);
  assert.equal(signalWords('plugin.feed.queue'), 'Queue');
  assert.equal(readingText(readSignal(sig({ 'plugin.feed.queue': 90 }), 'plugin.feed.queue'), defOf('plugin.feed.queue')), readingText({ t: 'number', v: 90 }, { ...defOf('nav.eta')!, kind: { t: 'number', unit: 's', min: 0, max: 3600, step: 1 } }));
  // The designer's sample data has a value for each, and it fits what is declared.
  const s = sampleValues('ship', 30);
  assert.deepEqual(Object.keys(samplePluginValues()).sort(), DECLARED);
  for (const id of DECLARED) assert.ok(!(readSignal(s, id).t in MISSING_WORD), id);
});

test('plugin_value_is_refused_in_rules: every rule, not a part\'s own tones', () => {
  const id = 'plugin.feed.queue';
  const no = { signal: id, above: 1 };
  for (const r of [no, { all: [{ signal: 'ship.speed', above: 1 }, no] }, { any: [{ all: [no] }] }]) {
    const c = validateRule(r);
    assert.ok(!c.ok);
    assert.match(c.error, /plugin/);
  }
  const at = [0, 0, 24, 24];
  const inPanel = (el: object) => parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'P', elements: [el] });
  const text = { kind: 'text', at, text: 'Hi', role: 'label' };
  for (const el of [
    { ...text, show: no },
    { kind: 'stack', at, cases: [{ when: no, elements: [text] }] },
    { kind: 'button', at, action: 'v_lights', label: 'L', states: [{ when: no, label: 'x' }] },
    { kind: 'button', at, action: 'v_lights', label: 'L', enabled: { when: no, reason: 'x' } },
    { kind: 'toggle', at, label: 'L', when: no, on: 'v_lights_on', off: 'v_lights_off' },
    { kind: 'steps', at, steps: [{ label: 'a', when: no }, { label: 'b', when: no }] },
    { kind: 'banner', at, items: [{ when: no, text: 'x' }] },
  ]) {
    const p = inPanel(el);
    assert.ok(p.ok);
    assert.ok(p.issues.some((i) => i.code === 'bad_rule'), el.kind);
    assert.ok(!JSON.stringify(p.panel).includes(id), el.kind);
  }
  // Follow-page rules, and when an overlay's part shows.
  assert.deepEqual(parseLogic({ on: true, rules: [{ when: no, page: 'a' }] }, ['a']), { logic: { on: true, rules: [], default: null, wait_ms: 1000 }, dropped: 1 });
  const o = addPart(blankOverlay('overlay-1'), 0, { panel: 'builtin-speed', cells: [8, 6] })!;
  assert.equal(parseOverlay(structuredClone(o.design))!.design.pages[0]!.parts.length, 1);
  assert.equal(parseOverlay(structuredClone(patchPart(o.design, 0, o.id, { show: no })))!.design.pages[0]!.parts.length, 0);
  // What a rule reads never has one, so a rule that got past the check holds for none.
  const rule = toRuleValues(sig({ [id]: 90 }));
  assert.ok(!(id in rule));
  assert.equal(evalRule(no, rule), false);
  // A part's own tones do.
  const p = panel([{ kind: 'readout', at, signal: id, tones: [{ above: 60, tone: 'warn' }] }]);
  const el = p.elements[0]!;
  assert.ok(el.kind === 'readout' && el.tones);
  assert.equal(toneFor(readSignal(sig({ [id]: 90 }), id), el.tones, defOf(id)), 'warn');
  assert.equal(toneFor(readSignal(sig({ [id]: 30 }), id), el.tones, defOf(id)), null);
});

test('the rule editor does not offer them', () => {
  const src = readFileSync(new URL('../src/components/designer/RuleBuilder.svelte', import.meta.url), 'utf8');
  assert.match(src, /<SignalPicker[^\n]*plugins=\{false\}/);
});

test('no other surface: a device is never asked for one, an overlay has none, the editor says so', () => {
  const p = panel([{ kind: 'readout', at: [0, 0, 24, 12], signal: 'plugin.feed.queue' }, { kind: 'readout', at: [0, 12, 24, 12], signal: 'ship.speed' }]);
  const d = addPanel(newDesign('d1', 'D', 'wide', 'hud'), 0, 'wide', 'mine', [8, 6], {}, 'p1')!;
  const asked = signalsForDesign(d, { mine: { panel: p } });
  assert.ok(asked.includes('ship.speed') && !asked.some(isPluginId));
  assert.equal('plugin_values' in overlaySample('ship', 10), false);
  const r = surfaceReport(p);
  const says = (s: string) => r.find((x) => x.surface === s)!.reasons.some((x) => /plugin/.test(x));
  assert.deepEqual(['main', 'display', 'device', 'overlay'].map(says), [false, false, true, true]);
  assert.ok(!r.some((x) => x.reasons.some((y) => /newer version/.test(y))));
});

test('panel_says_which_plugin: any part, any arrangement, whatever its rules show', () => {
  const at = [0, 0, 24, 24];
  const id = 'plugin.feed.queue';
  const calm = { kind: 'text', at, text: 'Hi', role: 'label' };
  const says = (p: Panel) => originWords(signalsOf(p));
  assert.equal(says(panel([calm])), null);
  for (const el of [
    { kind: 'readout', at, signal: id },
    { kind: 'bar', at, signal: id },
    { kind: 'gauge', at, signal: id },
    { kind: 'timer', at, signal: id },
    { kind: 'lamp', at, signal: 'plugin.feed.ready' },
    { kind: 'lamps', at, items: [{ signal: 'control.gear' }, { signal: 'plugin.feed.mode' }] },
    { kind: 'levels', at, items: [{ signal: id }] },
    { kind: 'list', at, signal: 'plugin.feed.note' },
    { kind: 'dial', at, signal: 'ship.speed', peak: id },
    { kind: 'progress', at, signal: 'mission.count', goal_signal: 'plugin.feed.done' },
    { kind: 'progress', at, signal: 'mission.count', time: id },
    { kind: 'button', at, action: 'v_lights', state: 'plugin.feed.ready' },
    { kind: 'stack', at, cases: [{ when: { signal: 'ship.speed', above: 1e9 }, elements: [{ kind: 'readout', at, signal: id }] }] },
    { kind: 'stack', at, cases: [{ when: { signal: 'ship.speed', above: 1 }, elements: [calm] }], else: [{ kind: 'readout', at, signal: id }] },
    { kind: 'readout', at, signal: id, show: { signal: 'ship.speed', above: 1e9 } },
  ]) assert.equal(says(panel([el])), 'from Feed', JSON.stringify(el));
  assert.equal(says(panel([calm], { shapes: { tall: { elements: [{ kind: 'readout', at, signal: id }] } } })), 'from Feed');
  // One of a plugin that is not there keeps the app's name for it; one the app does not know has none.
  assert.equal(originWords(['plugin.other.x', id]), 'from Other, Feed');
  assert.equal(originWords(['plugin.nobody.x', 'plugin.noone.y']), 'from a plugin');
});

test('panel_says_which_plugin: under every look, and bare panels too', () => {
  const hostile = (bg: string): Look => ({ ...BUILTIN_LOOKS.hud!, colour: { ...BUILTIN_LOOKS.hud!.colour, bg, text: bg, heading: bg, surface: bg } });
  const looks = { ...BUILTIN_LOOKS, black: hostile('#000000'), white: hostile('#ffffff'), grey: hostile('#767676'), clear: hostile('#80808000'), red: hostile('#ff0000') };
  for (const [name, look] of Object.entries(looks)) {
    const c = sureColours(look);
    assert.match(c.plate, /^#[0-9a-f]{6}$/, name);
    assert.ok(contrastRatio(c.ink, c.plate) >= 4.5, `${name}: ${c.ink} on ${c.plate}`);
  }
  assert.ok(contrastRatio(sureColours(undefined).ink, sureColours(undefined).plate) >= 4.5);
  // It takes room from the title, or a line of its own; it is never the one left out.
  assert.deepEqual(titleShare(200, 5, null), { room: 200, took: 0, wrap: false });
  const one = titleShare(200, 5, 'from Feed');
  assert.ok(!one.wrap && one.room < 200 && one.room + one.took === 200);
  assert.deepEqual(titleShare(120, 14, 'from Feed'), { room: 120, took: 0, wrap: true });
  assert.ok(FROM_PX >= 11);
  const body = readFileSync(new URL('../src/components/designer/PanelBody.svelte', import.meta.url), 'utf8');
  assert.match(body, /const from = \$derived\(originWords\(signalsOf\(panel\)\)\);/);
  assert.match(body, /<header class=\{bare && !from \? 'cp-sr' : 'cp-head'\}/);
  assert.match(body, /\n    \{#if from\}<span class="cp-from" style:color=\{sure\.ink\} style:background=\{sure\.plate\} style:font-family=\{FACE_STACK\.inter\}>\{from\}<\/span>\{\/if\}/, 'on no other condition');
  // Its rule reads nothing of the look, and no other rule touches it.
  const css = ['customPanel', 'controls', 'instruments', 'team', 'jumpView', 'palette'].map((f) => readFileSync(new URL(`../src/components/designer/${f}.css`, import.meta.url), 'utf8')).join('\n').replace(/\/\*[\s\S]*?\*\//g, '');
  const rules = [...css.matchAll(/([^{}]*\.cp-from[^{}]*)\{([^}]*)\}/g)];
  assert.equal(rules.length, 1);
  assert.doesNotMatch(rules[0]![2]!, /var\(--look|display|opacity|visibility/);
});

test('a key with a plugin\'s value as its state always says what it presses, whatever the value reads', () => {
  const action = 'v_power_toggle';
  const real = humanName(action);
  const hint = (id: string, s: TelemetrySignals | null, label?: string) => {
    const face = keyFace({ label: label ?? real, action, r: readSignal(s, id), def: defOf(id) });
    return buttonHint({ state: id, ...(label && { label }) }, label ?? real, real, face);
  };
  const id = 'plugin.feed.ready';
  const cases: [string, string, TelemetrySignals | null][] = [
    ['set', id, sig({ [id]: true })], ['not set', id, sig({ [id]: null })], ['of the wrong kind', id, sig({ [id]: 5 })], ['N/A', id, sig({ [id]: { special: 'na' } })],
    ['stopped', id, sig({})], ['too old', id, sig({ [id]: { special: 'stale' } })], ['not installed', 'plugin.nobody.x', sig({})], ['not for this window', id, sig()], ['nothing read', id, null],
  ];
  for (const [why, at, s] of cases) {
    assert.equal(hint(at, s, 'Cabin lights'), `Press: ${real}`, why);
    assert.doesNotMatch(hint(at, s), /Press:/, `${why}: its own name says it`);
  }
  // The same with a game signal's: the action goes before the note (owner, 2026-12-29).
  assert.equal(hint('control.doors', sig(), 'Cabin lights'), `Press: ${real}`);
  assert.match(readFileSync(new URL('../src/components/designer/elements/ButtonElement.svelte', import.meta.url), 'utf8'), /const hint = \$derived\(buttonHint\(el, name, real, now\.face\)\);/);
});

test('the declarations are read again when what is installed changes, not for a busy status', async () => {
  let at = 0;
  const timers: { due: number; fn: () => void }[] = [];
  const to = async (t: number) => {
    at = t;
    for (const x of timers.splice(0)) x.due <= at ? x.fn() : timers.push(x);
    await new Promise((r) => setImmediate(r));
  };
  let reads = 0;
  let fails = false;
  const took: PluginValueSource[][] = [];
  const f = new SourcesFollow({
    read: async () => {
      reads++;
      if (fails) throw new Error('made up');
      return reads < 3 ? [] : SOURCES;
    },
    took: (v) => void took.push(v),
    setTimer: (fn, ms) => timers.push({ due: at + ms, fn }),
  });
  const list = (sha256: string | null, activity: string, installed_at = 'a') => ({ api: '1', error: null, plugins: [{ id: 'tools.starorg.feed', activity, package: { state: 'ready', installed: sha256 && { sha256, installed_at } } }] }) as unknown as PluginList;
  await f.load();
  f.event(list(null, ''));
  await to(SETTLE_MS);
  assert.equal(reads, 2, 'the first event is compared with nothing');
  // Installed, and its status changes every 100 ms from then on: one read, in time.
  for (let i = 1; i <= 100; i++) {
    f.event(list('one', `step ${i}`));
    await to(SETTLE_MS + i * 100);
    if (i === 4) assert.deepEqual(took, [[], SOURCES], 'not put off by the next event');
  }
  assert.equal(reads, 3);
  // An update, the same file repaired, and gone.
  for (const [n, l] of [list('two', ''), list('two', '', 'b'), list(null, '')].entries()) {
    f.event(l);
    await to(at + SETTLE_MS);
    assert.equal(reads, 4 + n);
  }
  // Asks in a row are never put off: one read each 300 ms.
  const before = reads;
  for (let i = 0; i < 30; i++) {
    f.ask();
    await to(at + 100);
  }
  assert.equal(reads - before, 10);
  // A read that failed is tried again at the next event, whatever it says.
  fails = true;
  f.event(list('three', ''));
  await to(at + SETTLE_MS);
  fails = false;
  const failed = reads;
  f.event(list('three', ''));
  await to(at + SETTLE_MS);
  assert.equal(reads, failed + 1);
});
