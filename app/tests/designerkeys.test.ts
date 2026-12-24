// Controls (lib/designer/keys.ts; docs/plans/specs/v2-panel-designer.md, step U7): the states a
// button shows, the one action a press sends, the guard that fixes it when the finger goes down,
// page targets and fitting. And what a file from outside may put in them.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { TEMPLATES } from '../src/lib/designer/editor.ts';
import { SETTLE_MS, aboutAction, blockedBy, buttonNow, controlName, guardAction, guardClick, guardDown, guardStart, guardUp, gridFor, keyFace, keyFit, keyName, pageTarget, saysIt, setsTo, stateIndex, unreadable, type PageNav } from '../src/lib/designer/keys.ts';
import { DANGEROUS_ACTIONS, MAX_CHOICES, MAX_STATES, PANEL_FORMAT, buttonsOf, parsePanel, signalsOf, walk, type ButtonEl, type Panel, type PanelParse } from '../src/lib/designer/panel.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { FULL_ACTIONS } from '../src/lib/contract/mock-actions.ts';
import { humanName } from '../src/lib/telemetry.ts';
import { evalRule } from '../src/lib/designer/rules.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { readSignal, toRuleValues } from '../src/lib/designer/values.ts';
import { exportPanel, readShareText, buildPreview } from '../src/lib/designer/share.ts';
import { mockSignals } from '../src/lib/contract/mock-signals.ts';
import { BUILTIN_LOOKS, contrastRatio } from '../src/lib/designer/look.ts';
import { LOOK_FILES } from '../src/lib/designer/builtins/looks.gen.ts';
import { LOOK_MAKER_IDS } from '../src/lib/designer/makers.ts';
import { makerLook } from '../src/lib/designer/builtins/_looks.ts';

const doc = (elements: unknown[]) => ({ format: PANEL_FORMAT, version: 1, name: 'Keys', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements });
function ok(r: PanelParse): Extract<PanelParse, { ok: true }> {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const at = [0, 0, 12, 12];
const signals = () => mockSignals({ streaming: true, replay: false, t: 30, step: 'ship', lights: true, gear: true, shields: true, now: 1_760_000_000_000, seq: 1 });
const gear = TEMPLATES.three.element as unknown as ButtonEl;

test('the first state that holds is shown and names the one action; none: the button itself', () => {
  const sig = signals();
  const show = (v: Record<string, string | number | boolean>) => buttonNow(gear, 'Gear', sig, v as never);
  assert.deepEqual([show({ 'control.gear': 'DOWN' }).face.word, show({ 'control.gear': 'DOWN' }).action, show({ 'control.gear': 'DOWN' }).face.look], ['DOWN', 'v_retract_landing_system', 'on']);
  assert.deepEqual([show({ 'control.gear': 'UP' }).action, show({ 'control.gear': 'UP' }).face.look], ['v_deploy_landing_system', 'off']);
  assert.deepEqual([show({ 'control.gear': 'DEPLOYING' }).face.look, show({ 'control.gear': 'DEPLOYING' }).action], ['moving', 'v_toggle_landing_system']);
  assert.deepEqual([show({ 'control.gear': 'ODD' }).index, show({ 'control.gear': 'ODD' }).action], [-1, 'v_toggle_landing_system']);
  // Two states that both hold: the first, always, however often it is asked.
  const both = [{ when: { signal: 'game.running', is: true } }, { when: { not: { signal: 'game.running', is: false } } }] as never;
  for (let i = 0; i < 50; i++) assert.equal(stateIndex(both, { 'game.running': true } as never), 0);
});

test('nothing read: "no data", never "off"', () => {
  const n = buttonNow(gear, 'Gear', null, {});
  assert.equal(n.face.look, 'unknown');
  assert.notEqual(n.face.word, '');
  assert.ok(unreadable([{ signal: 'control.gear', is: 'UP' }], null));
  assert.equal(unreadable([], null), null);
  // One action whatever the state is: a normal key with a small note, whether nothing was read or the group is unverified.
  for (const r of [{ t: 'state', key: 'OPEN', pending: false }, { t: 'no_data' }]) {
    const doors = keyFace({ label: 'Doors', action: 'v_toggle_all_doors', r: r as never, def: { family: 'control', verified: false } as never });
    assert.deepEqual([doors.look, doors.word, doors.note], ['plain', '', 'State unknown']);
  }
  // Without a ship, or on one that has none, there is nothing to press for.
  assert.equal(keyFace({ label: 'Doors', action: 'v_toggle_all_doors', r: { t: 'na' } as never, def: undefined }).look, 'unknown');
  // States that all send the same action do not need to be known either.
  const same = buttonNow({ action: 'v_lights', states: [{ when: { signal: 'control.lights', is: 'ON' }, label: 'ON' }] }, 'Lights', null, {});
  assert.deepEqual([same.face.look, same.face.note], ['plain', 'State unknown']);
});

test('no name contradicts its state: a key that flips is never called by one of its states', () => {
  const name = (a: string) => {
    const { state } = aboutAction(a);
    return controlName(keyName(humanName(a)), a, state, state ? signalDef(state) : undefined);
  };
  assert.equal(name('v_ifcs_vector_decoupling_toggle'), 'Coupling');
  assert.equal(name('v_weapon_gimbals_state_toggle'), 'Gimbals');
  assert.equal(name('v_toggle_all_doorlocks'), 'Door locks');
  assert.equal(name('v_set_guns_mode'), 'Guns');
  for (const a of new Set(Object.values(FULL_ACTIONS).flat())) {
    const def = aboutAction(a).state ? signalDef(aboutAction(a).state!) : undefined;
    if (!def || setsTo(a) || def.kind.t !== 'state') continue;
    const words = name(a).toUpperCase().split(/[^A-Z]+/);
    if (/on or off/i.test(name(a))) continue;
    assert.ok(!def.kind.keys.some((k) => words.includes(k)), `${a}: ${name(a)}`);
  }
});

test('one action, one icon in every built-in panel and shape; no icon for two different things', () => {
  const icons = new Map<string, Set<string>>();
  for (const p of Object.values(BUILTIN_PANELS)) for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((s) => s!.elements)]) walk(els, '', (e) => {
    const note = (action: string, icon: string | undefined) => {
      const i = icon ?? aboutAction(action).icon;
      if (i) icons.set(action, (icons.get(action) ?? new Set()).add(i));
    };
    if (e.kind === 'button') note(e.action, e.icon);
    if (e.kind === 'selector') e.items.forEach((c) => note(c.action, c.icon));
  });
  for (const [a, set] of icons) assert.equal(set.size, 1, `${a}: ${[...set].join(', ')}`);
  // Two actions share an icon only when they are about the same value.
  const by = new Map<string, string>();
  for (const a of new Set(Object.values(FULL_ACTIONS).flat())) {
    const { icon, state } = aboutAction(a);
    if (!icon) continue;
    const about = state ?? a;
    const had = by.get(icon);
    assert.ok(had === undefined || had === about || /flashlight/.test(a), `${icon}: ${had} and ${about}`);
    by.set(icon, about);
  }
});

test('a key that sets one value is lit while it is in force and says nothing of another', () => {
  const sig = signals();
  const def = signalDef('control.operator_mode');
  const r = readSignal(sig, 'control.operator_mode');
  const f = (action: string) => keyFace({ label: 'x', action, r: { ...r, t: 'state', key: 'FLIGHT' } as never, def: { ...def!, verified: true } as never });
  assert.deepEqual([f('v_set_flight_mode').look, f('v_set_flight_mode').word], ['on', 'ACTIVE']);
  assert.deepEqual([f('v_set_guns_mode').look, f('v_set_guns_mode').word], ['off', '']);
  assert.deepEqual(setsTo('v_lights_off'), ['OFF']);
  assert.equal(setsTo('v_lights'), null);
  assert.equal(keyName('Set flight mode'), 'Flight');
  // What a press does is said on the key where its label does not.
  assert.deepEqual([saysIt('Gear', 'Gear down'), saysIt('Lights', 'Open all doors'), saysIt('', 'Gear down')], [true, false, false]);
  assert.notEqual(aboutAction('v_set_guns_mode').icon, aboutAction('v_ifcs_toggle_esp').icon);
});

test('the press guard: the action of the finger\'s going down, and none that just changed', () => {
  let g = guardStart('a');
  g = guardDown(g, 1000);
  g = guardAction(g, 'b', 1010); // The state moved while the finger is down.
  assert.equal(guardClick(g, 1500), 'a');
  g = guardUp(g);
  // Changed less than 300 ms before the finger came down.
  g = guardAction(g, 'c', 2000);
  assert.equal(guardClick(guardDown(g, 2000 + SETTLE_MS - 1), 2400), null);
  assert.equal(guardClick(guardDown(g, 2000 + SETTLE_MS), 9000), 'c');
  // A click without a beginning is judged as if it began now.
  assert.equal(guardClick(g, 2100), null);
  assert.equal(guardClick(g, 2300), 'c');
  // The same action again is no change; rules that never settle never let a press through.
  assert.equal(guardAction(g, 'c', 5000).since, 2000);
  for (let t = 3000; t < 6000; t += 100) {
    g = guardAction(g, t % 200 ? 'x' : 'y', t);
    assert.equal(guardClick(guardDown(g, t + 90), t + 95), null);
  }
});

test('nothing here or in the key presses by itself', () => {
  const key = readFileSync(new URL('../src/components/designer/elements/ControlKey.svelte', import.meta.url), 'utf8');
  assert.doesNotMatch(key, /\.click\(|dispatchEvent|\.tap\(|setInterval/);
  const pure = readFileSync(new URL('../src/lib/designer/keys.ts', import.meta.url), 'utf8');
  assert.doesNotMatch(pure, /setTimeout|setInterval|telemetryApi|invoke\(/);
});

test('page buttons: next, previous, named, follow; the ends and a missing page say why', () => {
  const nav = (current: number, paused = false, follows = true): PageNav => ({ pages: [{ id: 'a', name: 'Main' }, { id: 'b', name: 'Combat' }], current, paused, follows, go() {}, follow() {} });
  assert.deepEqual([pageTarget({ go: 'next' }, nav(0)).index, pageTarget({ go: 'next' }, nav(1)).reason, pageTarget({ go: 'previous' }, nav(0)).reason], [1, 'The last page', 'The first page']);
  const n = pageTarget({ go: 'named', page: ' combat ' }, nav(1));
  assert.deepEqual([n.index, n.on], [1, true]);
  assert.match(pageTarget({ go: 'named', page: 'Gone' }, nav(0)).reason!, /Gone/);
  assert.equal(pageTarget({ go: 'follow' }, nav(0)).on, true);
  assert.equal(pageTarget({ go: 'follow' }, nav(0, true)).on, false);
  assert.ok(pageTarget({ go: 'follow' }, nav(0, false, false)).reason);
  assert.ok(pageTarget({ go: 'next' }, null).reason);
});

test('fit: words never under 9 px on a tile a finger can hit (11 px from 60 px wide), icon first to go; a grid holds every choice', () => {
  for (const [w, h] of [[44, 44], [60, 50], [120, 44], [200, 200], [90, 300]] as const) {
    const f = keyFit({ w, h, label: 6, word: 6, sub: 0, icon: true, px: 15 });
    assert.ok(Math.min(f.label, f.word) >= (w >= 60 && f.stack ? 11 : 9), `${w}x${h}`);
    if (f.stack) assert.ok((f.label + f.word) * 1.2 + f.icon <= h + 1, `${w}x${h}`);
  }
  for (let n = 2; n <= MAX_CHOICES; n++) for (const [w, h] of [[600, 90], [90, 600], [300, 300]] as const) {
    const g = gridFor(n, w, h);
    assert.ok(g.cols * g.rows >= n && g.cols * (g.rows - 1) < n);
  }
});

test('touch: each key of a selector and a stepper is measured, and page keys and switches', () => {
  const small = touchIssues(ok(parsePanel(doc([
    { kind: 'selector', at: [0, 0, 24, 4], items: Array.from({ length: 8 }, (_, i) => ({ label: `M${i}`, action: 'v_set_flight_mode' })) },
    { kind: 'stepper', at: [0, 4, 6, 4], minus: 'v_dec_scan_focus_level', plus: 'v_inc_scan_focus_level' },
    { kind: 'page', at: [0, 8, 2, 4], go: 'next' },
    { kind: 'toggle', at: [4, 8, 2, 4], when: { signal: 'control.lights', is: 'ON' }, on: 'v_lights_on', off: 'v_lights_off' },
  ]))).panel, { w: 300, h: 300 });
  assert.equal(small.length, 4);
});

// ---- A file from outside ------------------------------------------------------------------------------

test('hostile states: a harmless label on another action is listed and marked, in every state', () => {
  const el = { kind: 'button', at, action: 'v_lights', label: 'Lights', states: [{ when: { signal: 'control.lights', is: 'ON' }, label: 'Lights', action: 'v_toggle_all_doors' }, { when: { signal: 'control.lights', is: 'OFF' }, label: 'OFF' }] };
  const list = buttonsOf(ok(parsePanel(doc([el]))).panel);
  assert.deepEqual(list.map((b) => b.action), ['v_lights', 'v_toggle_all_doors', 'v_lights']);
  assert.equal(list[1]!.relabelled, true);
});

test('hostile: dangerous actions go from every state, choice, side and switch on an import', () => {
  const bad = DANGEROUS_ACTIONS[0]!;
  const w = { signal: 'control.lights', is: 'ON' };
  const p = doc([
    { kind: 'button', at: [0, 0, 6, 6], action: 'v_lights', label: 'Lights', states: [{ when: w, label: 'ON', action: bad }, { when: w, label: 'OK' }] },
    { kind: 'toggle', at: [6, 0, 6, 6], when: w, on: 'v_lights_on', off: bad, label: 'Lights' },
    { kind: 'selector', at: [12, 0, 6, 6], items: [{ label: 'A', action: bad }, { label: 'B', action: 'v_set_guns_mode' }, { label: 'C', action: 'v_set_flight_mode' }] },
    { kind: 'stepper', at: [18, 0, 6, 6], minus: bad, plus: 'v_inc_scan_focus_level' },
  ]) as unknown as Panel;
  const text = JSON.stringify({ format: 'x', ...p });
  assert.ok(text.includes(bad));
  const shared = readShareText(exportPanel(p, '2.0.0').text);
  assert.ok(shared.ok);
  const pv = buildPreview((shared as { doc: never }).doc);
  assert.ok(pv.ok);
  const panel = pv.preview.panels[0]!;
  assert.ok(!JSON.stringify(panel.panel).includes(bad), JSON.stringify(panel.panel));
  assert.equal(panel.removed.length, 4);
});

test('hostile: 1000 states, 1000 choices, junk in them, a broken `enabled` stays shut', () => {
  const w = { signal: 'control.lights', is: 'ON' };
  const r = ok(parsePanel(doc([
    { kind: 'button', at: [0, 0, 6, 6], action: 'v_lights', states: Array.from({ length: 1000 }, (_, i) => ({ when: w, label: `S${i}`, look: 'url(x)', onclick: 'x' })) },
    { kind: 'selector', at: [6, 0, 6, 6], items: Array.from({ length: 1000 }, (_, i) => ({ label: `C${i}`, action: 'v_set_guns_mode' })) },
    { kind: 'button', at: [12, 0, 6, 6], action: 'v_lights', states: 'x', enabled: { when: { signal: 'no', nope: 1 } } },
    { kind: 'button', at: [18, 0, 6, 6], action: 'v_lights', enabled: 'yes' },
  ])));
  const [a, b, c, d] = r.panel.elements as [ButtonEl, { items: unknown[] }, ButtonEl, ButtonEl];
  assert.equal(a.states!.length, MAX_STATES);
  assert.ok(!('onclick' in a.states![0]!) && a.states![0]!.look === undefined);
  assert.equal(b.items.length, MAX_CHOICES);
  assert.equal(c.states, undefined);
  for (const e of [c, d]) for (const v of [{}, { 'game.running': true }, { 'game.running': false }]) assert.ok(blockedBy(e.enabled, v as never), 'shut');
  assert.ok(r.issues.length > 0);
  assert.ok(signalsOf(r.panel).includes('control.lights'));
});

test('templates parse with nothing to report, and their rules read what the game reports', () => {
  for (const [id, t] of Object.entries(TEMPLATES)) {
    const r = ok(parsePanel(doc([{ ...t.element, at }])));
    assert.deepEqual(r.issues, [], id);
    for (const s of signalsOf(r.panel)) assert.ok(signalDef(s), s);
  }
  assert.equal(typeof evalRule({ signal: 'control.gear', is: 'DOWN' }, toRuleValues(signals())), 'boolean');
});

test('a lit key can be read: dark or light words on the accent in every look and maker', () => {
  const { shape, type, effects, frame, variants } = BUILTIN_LOOKS['maker-drake']!;
  const PARTS = { shape, type, effects, frame, variants };
  for (const l of [...Object.values(BUILTIN_LOOKS), ...LOOK_FILES.map((l) => l.look), ...LOOK_MAKER_IDS.map((m) => makerLook(m, 1, 'n', PARTS).look)]) {
    const c = contrastRatio(l.colour.on_accent, l.colour.accent);
    assert.ok(c >= 4.5, `${l.name}: ${c.toFixed(2)}`);
    // Lit and quiet tiles are told apart by lightness too.
    assert.ok(contrastRatio(l.colour.accent, l.colour.surface, '#000000') >= 3, `${l.name}: lit against quiet`);
  }
});
