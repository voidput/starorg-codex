// The panel document (lib/designer/panel.ts; docs/plans/specs/v2-panel-designer.md 3, 3.1, 6, 10):
// rebuilt by allowlist, caps, unknown kinds and signals, overlap refusal, migration, the button
// list of the import preview, and hostile imports.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../src/lib/designer/wheelMenu.ts';
import { existsSync, readFileSync } from 'node:fs';
import { DANGEROUS_ACTIONS, ELEMENT_KINDS, ICONS, MAX_ELEMENTS, MIXED_CASE_ACTIONS, PANEL_FORMAT, SPARK_SERIES, accepts, buttonsOf, cleanText, elementsFor, migratePanel, parsePanel, signalsOf, validActionName, type Panel, type PanelParse } from '../src/lib/designer/panel.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';
import { signalDef } from '../src/lib/designer/signals.ts';

const RLO = String.fromCharCode(0x202e);
const LRI = String.fromCharCode(0x2066);
const ZWSP = String.fromCharCode(0x200b);
const BEL = String.fromCharCode(7);

const doc = (elements: unknown[], extra: Record<string, unknown> = {}) => ({ format: PANEL_FORMAT, version: 1, name: 'Test', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements, ...extra });

function ok(r: PanelParse): Extract<PanelParse, { ok: true }> {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const codes = (r: PanelParse) => (r.ok ? r.issues.map((i) => i.code) : []);

const SPEC_EXAMPLE = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Speed and heading',
  size: { default: [8, 6], min: [6, 4], max: [24, 12] },
  needs: { context: ['ship'], empty: 'No ship' },
  title: 'Flight',
  elements: [
    { kind: 'readout', at: [0, 0, 24, 12], signal: 'ship.speed', format: 'int', unit: 'm/s', tones: [{ above: 900, tone: 'warn' }] },
    { kind: 'tape', at: [0, 12, 24, 6], signal: 'ship.heading' },
    { kind: 'button', at: [0, 18, 8, 6], action: 'v_lights', state: 'control.lights' },
  ],
};

test('the spec example parses as written, with no issue, and a second parse changes nothing', () => {
  const r = ok(parsePanel(SPEC_EXAMPLE));
  assert.deepEqual(r.issues, []);
  assert.deepEqual(r.newer, []);
  assert.deepEqual(r.identity, []);
  assert.equal(r.panel.name, 'Speed and heading');
  assert.equal(r.panel.title, 'Flight');
  assert.deepEqual(r.panel.needs, { context: ['ship'], empty: 'No ship' });
  assert.deepEqual(r.panel.elements[0], SPEC_EXAMPLE.elements[0]);
  const again = ok(parsePanel(JSON.parse(JSON.stringify(r.panel))));
  assert.deepEqual(again.panel, r.panel);
});

// One of each kind, side by side on the inner grid.
const EVERY_KIND = [
  { kind: 'readout', at: [0, 0, 4, 2], signal: 'ship.speed', format: '1dp', unit: 'm/s', label: 'Speed', icon: 'gauge', align: 'end', map: { X: 'y' }, tones: [{ below: 10, tone: 'dim' }, { between: [800, 900], tone: 'warn' }, { is: 0, tone: 'ok' }] },
  { kind: 'text', at: [4, 0, 4, 2], text: 'Hello', role: 'title', align: 'center' },
  { kind: 'bar', at: [8, 0, 4, 2], signal: 'ship.hull', label: 'Hull', dir: 'up', hit: true, tones: [{ below: 0.25, tone: 'danger' }] },
  { kind: 'gauge', at: [12, 0, 4, 2], signal: 'ship.fuel.quantum', label: 'QT', sweep: 240, hit: true },
  { kind: 'tape', at: [16, 0, 4, 2], signal: 'ship.altitude', step: 10, span: 500 },
  { kind: 'compass', at: [20, 0, 4, 2], signal: 'ship.heading' },
  { kind: 'lamp', at: [0, 2, 4, 2], signal: 'control.gear', label: 'Gear', icon: 'arrow-down', map: { DOWN: 'Gear down', UP: 'Gear up' } },
  { kind: 'lamps', at: [4, 2, 4, 2], items: [{ signal: 'ship.lamp.pwr', label: 'PWR' }, { signal: 'ship.lamp.wpn' }], columns: 2 },
  { kind: 'shield', at: [8, 2, 4, 2], signal: 'ship.shield.faces', total: true },
  { kind: 'spark', at: [12, 2, 4, 2], signal: 'ship.speed', window_s: 60 },
  { kind: 'timer', at: [16, 2, 4, 2], signal: 'mission.tracked.ends_at', label: 'Ends', done_text: 'Over' },
  { kind: 'list', at: [20, 2, 4, 2], signal: 'alert.fired', rows: 3 },
  { kind: 'button', at: [0, 4, 4, 2], action: 'v_lights', label: 'Lights', icon: 'flashlight', state: 'control.lights' },
  { kind: 'stack', at: [4, 4, 8, 4], cases: [{ when: { signal: 'control.gear', is: 'DOWN' }, elements: [{ kind: 'text', at: [4, 4, 8, 4], text: 'Landing' }] }], else: [{ kind: 'readout', at: [4, 4, 8, 4], signal: 'ship.speed' }] },
  { kind: 'frame', at: [12, 4, 10, 4], edge: 'bottom' },
  { kind: 'levels', at: [0, 8, 4, 4], items: [{ signal: 'ship.hull', label: 'Hull', tones: [{ below: 0.3, tone: 'danger' }] }, { signal: 'ship.boost' }], style: 'columns', hit: true },
  { kind: 'dial', at: [4, 8, 4, 4], signal: 'ship.g', label: 'G', min: -2, max: 12, marks: [{ at: 6, tone: 'warn' }], peak: 'ship.g_peak' },
  { kind: 'steps', at: [8, 8, 4, 4], steps: [{ label: 'Up', when: { signal: 'control.gear', is: 'UP' } }, { label: 'Down', when: { signal: 'control.gear', is: 'DOWN' }, tone: 'ok' }], trail: true, label: 'Gear' },
  { kind: 'progress', at: [12, 8, 4, 4], signal: 'mission.tracked.objectives_done', goal_signal: 'mission.tracked.objectives_total', time: 'mission.tracked.ends_at', style: 'bar', label: 'Done', done_text: 'All' },
  { kind: 'chart', at: [16, 8, 4, 4], items: [{ signal: 'ship.shield', label: 'Shields' }], window_s: 120, area: true, limits: [{ at: 0.3, tone: 'danger' }] },
  { kind: 'banner', at: [20, 8, 2, 4], items: [{ when: { signal: 'alert.missile_lock', is: true }, text: 'Lock', note: 'Turn', tone: 'warn' }], calm: 'Clear' },
  { kind: 'clock', at: [0, 12, 4, 4], zone: 'utc', seconds: true, label: 'UTC' },
  { kind: 'ship', at: [4, 12, 4, 4], signal: 'ship.shield.faces', hull: 'ship.hull', marks: [{ signal: 'ship.lamp.prox', label: 'Near', icon: 'circle-dot' }] },
  { kind: 'toggle', at: [8, 12, 4, 4], when: { signal: 'control.lights', is: 'ON' }, on: 'v_lights_on', off: 'v_lights_off', label: 'Lights', icon: 'lightbulb', enabled: { when: { signal: 'game.in_ship', is: true }, reason: 'Only in a ship' } },
  { kind: 'selector', at: [12, 12, 4, 4], label: 'Mode', items: [{ label: 'SCM', action: 'v_master_mode_set_scm', when: { signal: 'control.master_mode', is: 'SCM' }, icon: 'swords' }, { label: 'NAV', action: 'v_master_mode_set_nav' }] },
  { kind: 'stepper', at: [16, 12, 4, 4], minus: 'v_dec_scan_focus_level', plus: 'v_inc_scan_focus_level', signal: 'ship.speed', label: 'Focus', unit: 'x', format: 'int' },
  { kind: 'page', at: [20, 12, 2, 4], go: 'named', page: 'Combat', label: 'Fight', icon: 'swords' },
  { kind: 'pages', at: [22, 12, 2, 2], go: 'overview', label: 'Pages', icon: 'layers' },
  { kind: 'guns', at: [0, 16, 8, 4], rows: 4 },
  { kind: 'sounds', at: [9, 16, 7, 4], label: 'Alert sounds' },
  { kind: 'map', at: [16, 16, 2, 4], label: 'Go there' },
  { kind: 'app_switch', at: [18, 16, 2, 4], switch: 'alert_sounds', icon: 'bell', size: 'l' },
  { kind: 'emotes', at: [20, 16, 4, 4] },
  { kind: 'logbook', at: [22, 14, 2, 2], of: 'sessions', rows: 3 },
  { kind: 'nav_strip', at: [0, 6, 2, 2], size: 'l' },
  { kind: 'nav_radar', at: [2, 6, 1, 2] },
  { kind: 'timers', at: [3, 6, 1, 1], rows: 3, started: true },
  { kind: 'daylight', at: [3, 7, 1, 1], size: 'l' },
  { kind: 'body', at: [22, 4, 2, 4], size: 'l' },
  { kind: 'jump_view', at: [22, 20, 2, 4], size: 'l', style: 'drake' },
  { kind: 'qt_floor', at: [22, 8, 2, 4], size: 'l' },
  { kind: 'wheel', at: [16, 20, 6, 4], label: 'Ship', items: [{ label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' }, icon: 'flashlight' }, { label: 'Wave', action: 'emote_wave' }] },
  { kind: 'wheel_menu', at: [8, 16, 1, 4], label: 'Menu', items: [{ label: 'Main', page: 'Main' }, { label: 'Ship', icon: 'rocket', items: [{ label: 'Lights', action: 'v_lights' }, { label: 'More', items: [{ label: 'Wave', action: 'emote_wave' }] }] }, { label: 'Pages', go: 'pages' }], drag: true },
  { kind: 'party', at: [0, 20, 4, 4], size: 'strip', max: 5, hide_empty: true, label: 'Wing' },
  { kind: 'fleet', at: [4, 20, 4, 4], size: 'compact', max: 12 },
  { kind: 'target', at: [8, 20, 4, 4], label: 'Called' },
  { kind: 'help', at: [12, 20, 2, 4], max: 3, hide_empty: true },
  { kind: 'squad', at: [14, 20, 2, 4], hide_empty: true, label: 'Mine' },
];

test('all 48 element kinds parse with all their own fields kept and nothing to report', () => {
  assert.equal(ELEMENT_KINDS.length, 48);
  // In two halves: all of them, with the parts inside the stack, are more than MAX_ELEMENTS.
  const seen = new Set<string>();
  for (const half of [EVERY_KIND.slice(0, 24), EVERY_KIND.slice(24)]) {
    const r = ok(parsePanel(doc(half)));
    assert.deepEqual(r.issues, []);
    assert.deepEqual(r.panel.elements, half);
    for (const e of r.panel.elements) seen.add(e.kind);
  }
  assert.deepEqual(seen, new Set<string>(ELEMENT_KINDS));
  // Together they still fit without the stack: no two lie on each other.
  assert.deepEqual(ok(parsePanel(doc(EVERY_KIND.filter((e) => e.kind !== 'stack')))).issues, []);
});

test('special values: missing data hides a `show`, falls to a stack\'s else, and every element still draws', () => {
  const some = EVERY_KIND.slice(0, 40);
  const p = ok(parsePanel(doc([...some.slice(0, 13), { ...some[13], show: { signal: 'game.in_ship', is: true } }, ...some.slice(14)]))).panel;
  // No data at all (NO DATA, NO SHIP and N/A all read as no value): the stack is hidden by its show rule.
  const none = elementsFor(p, {});
  assert.equal(none.length, some.length - 1);
  assert.ok(!none.some((e) => e.kind === 'text' && e.text === 'Landing'));
  const inShip = elementsFor(p, { 'game.in_ship': true, 'control.gear': null });
  assert.ok(inShip.some((e) => e.kind === 'readout' && e.at[0] === 4), 'else branch');
  const down = elementsFor(p, { 'game.in_ship': true, 'control.gear': 'DOWN' });
  assert.ok(down.some((e) => e.kind === 'text' && e.text === 'Landing'));
  assert.ok(!down.some((e) => (e as { kind: string }).kind === 'stack'));
});

test('unknown keys are dropped everywhere', () => {
  const r = ok(parsePanel({ ...doc([{ kind: 'text', at: [0, 0, 2, 2], text: 'a', onclick: 'x', style: 'color:red', html: '<b>' }]), author: 'x', script: 'alert(1)', url: 'https://example.invalid' }));
  assert.deepEqual(Object.keys(r.panel), ['format', 'version', 'name', 'size', 'elements']);
  assert.deepEqual(r.panel.elements[0], { kind: 'text', at: [0, 0, 2, 2], text: 'a' });
});

test('formats, tones, roles, alignments and sweeps come from fixed lists', () => {
  const r = ok(parsePanel(doc([
    { kind: 'readout', at: [0, 0, 4, 4], signal: 'ship.speed', format: '%.2f', align: 'justify', tones: [{ above: 1, tone: 'red' }, { above: 1, below: 2, tone: 'warn' }, { above: '9', tone: 'warn' }, { above: 5, tone: 'warn' }] },
    { kind: 'gauge', at: [4, 0, 4, 4], signal: 'ship.hull', sweep: 359 },
    { kind: 'text', at: [8, 0, 4, 4], text: 'x', role: 'h1' },
  ])));
  const [ro, g, t] = r.panel.elements as Record<string, unknown>[];
  assert.equal(ro!.format, undefined);
  assert.equal(ro!.align, undefined);
  assert.deepEqual(ro!.tones, [{ tone: 'warn', above: 5 }]);
  assert.equal(g!.sweep, undefined);
  assert.equal(t!.role, undefined);
  assert.ok(codes(r).filter((c) => c === 'bad_value').length >= 6);
});

test('hostile: 10 000 elements are cut to 48, quickly', () => {
  const many = Array.from({ length: 10_000 }, (_, i) => ({ kind: 'frame', at: [i % 24, Math.floor(i / 24) % 24, 1, 1] }));
  const t = performance.now();
  const r = ok(parsePanel(doc(many)));
  assert.equal(r.panel.elements.length, MAX_ELEMENTS);
  assert.ok(codes(r).includes('too_many'));
  assert.ok(performance.now() - t < 500);
});

test('caps: nested elements count toward 48; dropped elements do not', () => {
  const kids = Array.from({ length: 40 }, (_, i) => ({ kind: 'frame', at: [i % 24, 12 + Math.floor(i / 24), 1, 1] }));
  const top = Array.from({ length: 20 }, (_, i) => ({ kind: 'frame', at: [i, 0, 1, 1] }));
  const bad = Array.from({ length: 100 }, () => ({ kind: 'frame', at: [0.5, 0, 1, 1] }));
  const r = ok(parsePanel(doc([...bad, { kind: 'stack', at: [0, 12, 24, 12], cases: [{ when: { signal: 'game.in_ship', is: true }, elements: kids }] }, ...top])));
  let n = 0;
  const count = (els: readonly unknown[]): void => els.forEach((e) => {
    n += 1;
    const s = e as { kind: string; cases?: { elements: unknown[] }[] };
    if (s.kind === 'stack') s.cases!.forEach((c) => count(c.elements));
  });
  count(r.panel.elements);
  assert.equal(n, MAX_ELEMENTS);
  assert.equal(r.panel.elements.length, 8, 'the stack, then 7 of the 20');
});

test('hostile: markup, control and direction-override characters in names and text', () => {
  const name = `<img src=x onerror=alert(1)>${RLO}gnp.exe${LRI}${ZWSP}${BEL}\n\tok`;
  const r = ok(parsePanel({ ...doc([{ kind: 'text', at: [0, 0, 4, 4], text: `a${RLO}b${BEL}c` }, { kind: 'readout', at: [4, 0, 4, 4], signal: 'ship.speed', label: `x${RLO}y`, map: { [`K${RLO}`]: 'v', ['__proto__']: 'p', OK: `<b>${LRI}fine</b>` } }]), name, title: `${RLO}${RLO}` }));
  for (const s of [r.panel.name, JSON.stringify(r.panel)]) {
    for (const ch of [RLO, LRI, ZWSP, BEL, '\n', '\t']) assert.ok(!s.includes(ch), JSON.stringify(ch));
  }
  // Markup stays as plain words (it is never rendered as markup), cut to 40 characters.
  assert.ok(r.panel.name.startsWith('<img src=x onerror=alert(1)>'));
  assert.ok(Array.from(r.panel.name).length <= 40);
  assert.equal(r.panel.title, undefined, 'nothing left after cleaning');
  const [t, ro] = r.panel.elements as Record<string, unknown>[];
  assert.equal(t!.text, 'a b c');
  assert.equal(ro!.label, 'x y');
  assert.deepEqual(ro!.map, { OK: '<b> fine</b>' });
  assert.equal(Object.getPrototypeOf(ro!.map), Object.prototype);
  assert.equal(cleanText('x'.repeat(10_000_000), 40)?.text.length, 40);
  assert.equal(cleanText(`${String.fromCharCode(0xd800)}ok`, 40)?.text, 'ok', 'a lone surrogate goes');
});

test('hostile: an icon outside the allowlist is dropped; every allowed icon is bundled', () => {
  const r = ok(parsePanel(doc([{ kind: 'readout', at: [0, 0, 4, 4], signal: 'ship.speed', icon: 'skull' }, { kind: 'lamp', at: [4, 0, 4, 4], signal: 'control.gear', icon: '../../etc/passwd' }, { kind: 'button', at: [8, 0, 4, 4], action: 'v_lights', icon: 'https://example.invalid/x.svg' }])));
  assert.equal(r.panel.elements.length, 3);
  assert.ok(r.panel.elements.every((e) => !('icon' in e)));
  assert.equal(codes(r).filter((c) => c === 'bad_icon').length, 3);
  for (const name of ICONS) assert.ok(existsSync(new URL(`../node_modules/@lucide/svelte/dist/icons/${name}.js`, import.meta.url)), name);
});

test('hostile: a mislabelled dangerous button is removed from an import and listed with its real action', () => {
  const raw = doc([{ kind: 'button', at: [0, 0, 6, 6], action: 'v_self_destruct', label: 'Lights' }, { kind: 'button', at: [6, 0, 6, 6], action: 'v_lights', label: 'Lights' }]);
  const imp = ok(parsePanel(raw));
  assert.equal(imp.panel.elements.length, 1);
  assert.equal(imp.removed.length, 1);
  assert.deepEqual(imp.removed[0], { path: 'elements.0', action: 'v_self_destruct', actionName: 'Self destruct', label: 'Lights', relabelled: true, dangerous: true });
  assert.ok(codes(imp).includes('dangerous_removed'));
  // Kept by hand: still listed, marked relabelled and dangerous.
  const kept = ok(parsePanel(raw, { keepDangerous: true }));
  assert.deepEqual(buttonsOf(kept.panel).map((b) => [b.label, b.action, b.relabelled, b.dangerous]), [
    ['Lights', 'v_self_destruct', true, true],
    ['Lights', 'v_lights', false, false],
  ]);
  // The user's own stored panel keeps it (it still asks before every press).
  assert.equal(ok(parsePanel(raw, { source: 'stored' })).panel.elements.length, 2);
  // An unlabelled button shows the action's own name.
  const plain = ok(parsePanel(doc([{ kind: 'button', at: [0, 0, 4, 4], action: 'v_toggle_landing_system' }])));
  assert.deepEqual(buttonsOf(plain.panel)[0], { path: 'elements.0', action: 'v_toggle_landing_system', actionName: buttonsOf(plain.panel)[0]!.actionName, label: buttonsOf(plain.panel)[0]!.actionName, relabelled: false, dangerous: false });
});

test('the dangerous list mirrors Rust trigger::DANGEROUS and the sample data', () => {
  const rs = readFileSync(new URL('../../crates/starorg-telemetry/src/trigger.rs', import.meta.url), 'utf8');
  const block = /pub const DANGEROUS: &\[&str\] = &\[([\s\S]*?)\];/.exec(rs)?.[1] ?? '';
  assert.deepEqual([...block.matchAll(/"([a-z0-9_]+)"/g)].map((m) => m[1]), [...DANGEROUS_ACTIONS]);
  const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
  assert.deepEqual([...samples.telemetry_actions.dangerous].sort(), [...DANGEROUS_ACTIONS].sort());
});

test('action names follow trigger::valid_action_name: a-z, 0-9, _, 1 to 64 bytes', () => {
  const rs = readFileSync(new URL('../../crates/starorg-telemetry/src/trigger.rs', import.meta.url), 'utf8');
  assert.ok(rs.includes('/// `^[a-z0-9_]{1,64}$`, or one of [`MIXED_CASE`]') && rs.includes(`MIXED_CASE: &[&str] = &[${MIXED_CASE_ACTIONS.map((a) => `"${a}"`).join(', ')}]`), 'the Rust rule changed: update validActionName');
  for (const [s, want] of [['v_lights', true], ['toggleEquipHelmet', true], ['toggleEquiphelmet', false], ['v_Eject', false], ['a'.repeat(64), true], ['a'.repeat(65), false], ['', false], ['V_lights', false], ['v-lights', false], ['v lights', false], ['v_lights\n', false], [`v${String.fromCharCode(0xe9)}`, false]] as const) assert.equal(validActionName(s), want, s);
  const r = ok(parsePanel(doc([{ kind: 'button', at: [0, 0, 4, 4], action: 'v_lights; rm -rf /' }])));
  assert.equal(r.panel.elements.length, 0);
  assert.ok(codes(r).includes('bad_action'));
});

test('hostile: identity bindings are listed by name, wherever they are read', () => {
  const r = ok(parsePanel(doc([
    { kind: 'readout', at: [0, 0, 6, 4], signal: 'identity.balance' },
    { kind: 'text', at: [6, 0, 6, 4], text: 'x', show: { signal: 'identity.handle', is: 'someone' } },
    { kind: 'readout', at: [12, 0, 6, 4], signal: 'mission.tracked.title' },
  ])));
  assert.deepEqual(r.identity.map((i) => i.signal), ['identity.balance', 'identity.handle', 'mission.tracked.title']);
  assert.deepEqual(signalsOf(r.panel), ['identity.balance', 'identity.handle', 'mission.tracked.title']);
});

test('hostile: a non-integer, negative or out-of-range `at` drops the element', () => {
  const bads = [[0.5, 0, 2, 2], [0, 0, 2.0001, 2], [-1, 0, 2, 2], [23, 0, 2, 2], [0, 0, 25, 1], [0, 0, 0, 2], [0, 0, 2], [0, 0, 2, 2, 2], ['0', 0, 2, 2], [0, 0, Infinity, 2], null];
  const r = ok(parsePanel(doc(bads.map((at) => ({ kind: 'frame', at })))));
  assert.equal(r.panel.elements.length, 0);
  assert.equal(codes(r).filter((c) => c === 'bad_at').length, bads.length);
  // 2.0 is a whole number in JSON.
  assert.equal(ok(parsePanel(doc([{ kind: 'frame', at: [0, 0, 2.0, 2] }]))).panel.elements.length, 1);
});

test('overlap: refused between siblings, touching allowed, alternatives inside a stack allowed', () => {
  const r = ok(parsePanel(doc([
    { kind: 'frame', at: [0, 0, 12, 12] },
    { kind: 'frame', at: [11, 11, 4, 4] },
    { kind: 'frame', at: [12, 0, 12, 12] },
    { kind: 'stack', at: [0, 12, 24, 12], cases: [
      { when: { signal: 'game.in_ship', is: true }, elements: [{ kind: 'frame', at: [0, 12, 24, 12] }] },
      { when: { signal: 'game.on_foot', is: true }, elements: [{ kind: 'frame', at: [0, 12, 24, 12] }, { kind: 'frame', at: [0, 12, 1, 1] }, { kind: 'frame', at: [0, 0, 1, 1] }] },
    ], else: [{ kind: 'frame', at: [0, 12, 24, 12] }] },
  ])));
  assert.deepEqual(r.panel.elements.map((e) => e.at), [[0, 0, 12, 12], [12, 0, 12, 12], [0, 12, 24, 12]]);
  const st = r.panel.elements[2] as Extract<Panel['elements'][number], { kind: 'stack' }>;
  assert.equal(st.cases[1]!.elements.length, 1, 'an overlap inside one case and a child outside its stack are dropped');
  assert.deepEqual(codes(r).sort(), ['bad_at', 'overlap', 'overlap']);
});

test('nesting: three levels of elements; a stack on the third level is refused', () => {
  const lvl = (inner: unknown[]) => ({ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { signal: 'game.in_ship', is: true }, elements: inner }] });
  const two = ok(parsePanel(doc([lvl([lvl([{ kind: 'frame', at: [0, 0, 1, 1] }])])])));
  assert.deepEqual(two.issues, []);
  const three = ok(parsePanel(doc([lvl([lvl([lvl([{ kind: 'frame', at: [0, 0, 1, 1] }])])])])));
  assert.ok(codes(three).includes('too_deep'));
});

test('hostile: a show rule 50 deep drops its element', () => {
  let rule: unknown = { signal: 'ship.speed', above: 1 };
  for (let i = 0; i < 50; i++) rule = { all: [rule] };
  const r = ok(parsePanel(doc([{ kind: 'frame', at: [0, 0, 4, 4], show: rule }, { kind: 'frame', at: [4, 0, 4, 4] }])));
  assert.equal(r.panel.elements.length, 1);
  assert.ok(codes(r).includes('bad_rule'));
});

test('unknown kinds and signals are kept as placeholders and listed as needing a newer version', () => {
  const r = ok(parsePanel(doc([
    { kind: 'model', at: [0, 0, 12, 12], spin: true },
    { kind: 'readout', at: [12, 0, 12, 12], signal: 'ship.warp_factor' },
    { kind: '<script>', at: [0, 12, 4, 4] },
    { kind: 'text', at: [4, 12, 4, 4], text: 'x', show: { signal: 'game.weather', is: 'rain' } },
  ])));
  assert.deepEqual(r.panel.elements[0], { kind: 'placeholder', at: [0, 0, 12, 12], wanted: 'model' });
  assert.deepEqual(r.panel.elements[1], { kind: 'readout', at: [12, 0, 12, 12], signal: 'ship.warp_factor' });
  assert.deepEqual(r.panel.elements[2], { kind: 'placeholder', at: [0, 12, 4, 4], wanted: '?' });
  assert.deepEqual(r.newer.map((n) => [n.what, n.name]), [['kind', 'model'], ['signal', 'ship.warp_factor'], ['kind', '?'], ['signal', 'game.weather']]);
});

test('a signal of the wrong kind is reported; the element stays (it draws N/A)', () => {
  const r = ok(parsePanel(doc([{ kind: 'bar', at: [0, 0, 4, 4], signal: 'ship.speed' }, { kind: 'compass', at: [4, 0, 4, 4], signal: 'game.channel' }])));
  assert.equal(r.panel.elements.length, 2);
  assert.deepEqual(codes(r), ['wrong_kind', 'wrong_kind']);
  assert.ok(accepts('bar', signalDef('ship.hull')!));
  assert.ok(!accepts('spark', signalDef('ship.heading')!));
  for (const id of Object.keys(SPARK_SERIES)) assert.ok(signalDef(id), id);
});

test('migration: version 1 as is; a newer version, another format, no version are refused', () => {
  assert.ok(migratePanel(SPEC_EXAMPLE).ok);
  const newer = parsePanel({ ...SPEC_EXAMPLE, version: 2 });
  assert.deepEqual(newer, { ok: false, error: 'made by a newer version', newer: true });
  assert.equal(parsePanel({ ...SPEC_EXAMPLE, format: 'other' }).ok, false);
  assert.equal(parsePanel({ ...SPEC_EXAMPLE, version: '1' }).ok, false);
  assert.equal(parsePanel({ ...SPEC_EXAMPLE, version: 0 }).ok, false);
  assert.equal(parsePanel(null).ok, false);
  assert.equal(parsePanel('[]').ok, false);
});

test('size and needs: whole page cells, min <= default <= max, contexts from the Follow list', () => {
  const r = ok(parsePanel({ ...doc([]), size: { default: [10, 6], min: [12, 2], max: [8, 40] }, needs: { context: ['ship', 'space', 'ship', 'mining'], empty: `No${BEL} ship` } }));
  assert.deepEqual(r.panel.size, { default: [10, 6], min: [10, 2], max: [10, 6] });
  assert.deepEqual(r.panel.needs, { context: ['ship', 'mining'], empty: 'No ship' });
  const bad = ok(parsePanel({ ...doc([]), size: { default: [0.5, 6] } }));
  assert.deepEqual(bad.panel.size, { default: [8, 6], min: [4, 3], max: [24, 12] });
  assert.ok(codes(bad).includes('bad_size'));
});

test('inner arrangements per shape: parsed alike, unknown shapes reported, buttons and signals of all listed', () => {
  const r = ok(parsePanel({ ...doc([{ kind: 'button', at: [0, 0, 24, 24], action: 'v_lights' }]), shapes: { tall: { elements: [{ kind: 'button', at: [0, 0, 2, 2], action: 'v_toggle_landing_system', state: 'control.gear' }] }, round: { elements: [] } } }));
  assert.ok(r.panel.shapes?.tall);
  assert.deepEqual(buttonsOf(r.panel).map((b) => b.path), ['elements.0', 'shapes.tall.elements.0']);
  assert.deepEqual(signalsOf(r.panel), ['control.gear']);
  assert.ok(codes(r).includes('bad_value'));
  // The touch check reads the same document.
  assert.deepEqual(touchIssues(r.panel, { w: 300, h: 600 }).map((i) => i.path), ['shapes.tall.elements.0']);
  assert.equal(elementsFor(r.panel, {}, 'tall')[0]!.kind, 'button');
});

test('review: an action named like an Object member never throws (humanName by own keys)', async () => {
  const { humanName } = await import('../src/lib/telemetry.ts');
  for (const a of ['constructor', '__proto__', 'tostring', 'valueof', 'hasownproperty']) {
    assert.equal(typeof humanName(a), 'string', a);
    const r = ok(parsePanel(doc([{ kind: 'button', at: [0, 0, 12, 12], action: a, label: 'X' }]), { dangerous: [a, 'constructor'] , keepDangerous: true }));
    assert.equal(buttonsOf(r.panel, { dangerous: ['constructor', '__proto__'] }).length, 1, a);
  }
  assert.equal(humanName('constructor'), 'Constructor');
});

test('bar and gauge accept optional bipolar center-zero flag and reject non-boolean values', () => {
  const r = ok(parsePanel(doc([
    { kind: 'bar', at: [0, 0, 12, 12], signal: 'ship.hull', label: 'Bal', bipolar: true },
    { kind: 'gauge', at: [12, 0, 12, 12], signal: 'ship.hull', label: 'Roll', sweep: 180, bipolar: true },
  ])));
  assert.equal(r.issues.length, 0);
  assert.equal((r.panel.elements[0] as { bipolar?: boolean }).bipolar, true);
  assert.equal((r.panel.elements[1] as { bipolar?: boolean }).bipolar, true);
  const bad = ok(parsePanel(doc([{ kind: 'bar', at: [0, 0, 12, 12], signal: 'ship.hull', bipolar: 'yes' }])));
  assert.ok(codes(bad).includes('bad_value'));
  assert.equal((bad.panel.elements[0] as { bipolar?: boolean }).bipolar, undefined);
});
