// What a panel shows (lib/designer/panelTopic.ts): the rule, held against every built-in panel taken
// as if a player had made it, and what each part of it does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FORM_GROUPS, MIXED, OTHER, actionTopic, panelRows, signalTopic, topicFor, topicOf } from '../src/lib/designer/panelTopic.ts';
import { PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';
import { SIGNALS } from '../src/lib/designer/signals.ts';
import type { Element, Panel } from '../src/lib/designer/panel.ts';

const at = [0, 0, 4, 4] as [number, number, number, number];
const panel = (elements: unknown[], more: Partial<Panel> = {}): Panel => ({ format: 'starorg-codex-panel', version: 1, name: 'Mine', size: { default: [6, 4], min: [2, 2], max: [24, 12] }, elements: elements as Element[], ...more });
const readout = (signal: string, more: object = {}) => ({ kind: 'readout', at, signal, ...more });

test('the built-in panels taken as a player’s own: their own group or an honest Mixed', () => {
  const wrong: string[] = [];
  const mixed: string[] = [];
  let own = 0;
  let all = 0;
  for (const g of PANEL_GROUPS) {
    // Dashboard rows, New instruments and Everywhere say how a panel is made: nothing a player makes lands there.
    if (FORM_GROUPS.includes(g.id)) continue;
    for (const [id, p] of Object.entries(g.panels)) {
      all++;
      const t = topicFor(null, structuredClone(p)).id;
      if (t === g.id) own++;
      else if (t === MIXED) mixed.push(id);
      else wrong.push(`${id}: ${t}`);
    }
  }
  // Hover shows height, speed, climb and the proximity lamp: flying, and nothing about mining.
  assert.deepEqual(wrong, ['builtin-hover: flight']);
  assert.ok(own / all >= 0.9, `${own} of ${all} in their own group; mixed: ${mixed.join(', ')}`);
});

test('a player’s panel never lands in a group that is no subject', () => {
  for (const g of PANEL_GROUPS) for (const p of Object.values(g.panels)) assert.ok(!FORM_GROUPS.includes(topicOf(p)));
  const as = (id: string) => topicOf(PANEL_GROUPS.flatMap((g) => Object.entries(g.panels)).find(([k]) => k === id)![1]);
  assert.deepEqual(['builtin-speed-dial', 'builtin-jump-steps', 'builtin-objectives', 'builtin-you', 'builtin-gear-key'].map(as), ['flight', 'quantum', 'missions', 'foot', 'controls']);
});

test('a built-in panel keeps its own group; the same panel as your own goes by the rule', () => {
  const dash = PANEL_GROUPS.find((g) => g.id === 'dash')!;
  const [id, p] = Object.entries(dash.panels).find(([k]) => k === 'builtin-you')!;
  assert.equal(topicFor(id, p).name, 'Dashboard rows');
  assert.equal(topicFor(null, p).name, 'On foot');
  // An own panel under a built-in's id is still the player's.
  const rows = panelRows({ [id]: { panel: structuredClone(p) } }, []);
  assert.deepEqual(rows.filter((r) => r.ref === id).map((r) => [r.from, r.topic.name]), [['yours', 'On foot'], ['built-in, Dashboard rows', 'Dashboard rows']]);
});

test('two thirds decide; less is Mixed; nothing known is Other', () => {
  assert.equal(topicOf(panel([readout('ship.speed'), readout('ship.altitude'), readout('actor.health')])), 'flight');
  assert.equal(topicOf(panel([readout('ship.speed'), readout('actor.health')])), MIXED);
  assert.equal(topicOf(panel([])), OTHER);
  assert.equal(topicOf(panel([{ kind: 'text', at, text: 'Flight' }])), OTHER, 'words are no evidence');
  assert.equal(topicOf(panel([{ kind: 'clock', at }])), OTHER);
  assert.equal(topicOf(panel([readout('plugin.some.value')])), OTHER, 'a plugin’s value says nothing known');
  assert.equal(topicOf(panel([{ kind: 'placeholder', at, wanted: 'hologram' }, readout('ship.speed')])), MIXED, 'a kind of a later version counts as unknown');
});

test('nested elements and other shapes count, each value once', () => {
  const nested = { kind: 'stack', at, cases: [{ when: { signal: 'game.in_ship', is: true }, elements: [{ kind: 'stack', at, cases: [], else: [readout('actor.health'), readout('actor.oxygen')] }] }] };
  assert.equal(topicOf(panel([nested])), 'foot');
  assert.equal(topicOf(panel([readout('ship.speed'), readout('ship.speed'), readout('ship.speed'), readout('actor.health')])), MIXED, 'one value drawn three times is one');
  assert.equal(topicOf(panel([], { shapes: { tall: { elements: [readout('ship.speed') as Element] } } })), 'flight');
  assert.equal(topicOf(panel([1, 2, 3, 4].map((n) => readout(`ship.gun${n}.state`)).concat([readout('ship.speed')]))), MIXED, 'guns 1 to 4 are one');
});

test('a condition says little, and where the player sits nothing', () => {
  assert.equal(topicOf(panel([readout('ship.speed', { show: { signal: 'control.gear', is: 'UP' } })])), 'flight');
  assert.equal(topicOf(panel([readout('ship.speed', { show: { signal: 'game.on_foot', is: false } })])), 'flight');
  // Only a condition to go by: it decides.
  assert.equal(topicOf(panel([{ kind: 'text', at, text: 'Go', show: { signal: 'ship.quantum.spool', above: 0.9 } }])), 'quantum');
});

test('keys: their action’s subject, Controls at half weight; their lamp is part of them', () => {
  const key = (action: string, more: object = {}) => ({ kind: 'button', at, action, ...more });
  assert.equal(topicOf(panel([key('v_lights', { state: 'control.lights' })])), 'controls');
  assert.equal(topicOf(panel([key('v_salvage_focus_left'), key('v_set_scan_mode')])), 'mining');
  assert.equal(topicOf(panel([readout('ship.shield'), key('v_power_toggle_shields', { state: 'control.power.shields' })])), 'combat');
  assert.deepEqual(['emote_wave', 'v_weapon_gimbals_state_toggle', 'v_set_mining_mode', 'v_target_hail', 'something_new'].map(actionTopic), ['foot', 'combat', 'controls', 'controls', 'controls']);
});

test('alerts: their subject, Status when of many, and never louder than three values', () => {
  const lamps = (...ids: string[]) => ({ kind: 'lamps', at, items: ids.map((id) => ({ signal: `alert.${id}` })) });
  assert.equal(topicOf(panel([lamps('missile_incoming', 'shields_low')])), 'combat');
  assert.equal(topicOf(panel([lamps('missile_incoming', 'oxygen_low', 'pull_up', 'hydrogen_low')])), 'status');
  const many = lamps('oxygen_low', 'health_low', 'hunger_low', 'thirst_low', 'radiation', 'body_cold', 'body_hot', 'unbreathable');
  assert.equal(topicOf(panel([many, ...['speed', 'g', 'heading', 'altitude', 'vertical_speed', 'landed'].map((x) => readout(`ship.${x}`))])), 'flight');
});

test('ground vehicles and mining go by where the panel shows: no value tells them apart', () => {
  assert.equal(topicOf(panel([readout('ship.speed')], { needs: { context: ['ground'] } })), 'ground');
  assert.equal(topicOf(panel([readout('ship.speed')], { needs: { context: ['mining', 'salvage'] } })), 'mining');
  assert.equal(topicOf(panel([readout('ship.speed')], { needs: { context: ['ship', 'ground'] } })), 'flight');
});

test('every value of the catalogue has a subject or is known to say none', () => {
  const ids = new Set(PANEL_GROUPS.map((g) => g.id));
  for (const s of SIGNALS) {
    const t = signalTopic(s.id);
    // A family a later version brings may come without a line in the table: Other, never a guess.
    assert.ok(t === null || t === OTHER || ids.has(t), `${s.id}: ${t}`);
    if (/^(control|ship|alert|mission|game|identity|actor|nav|timers)\./.test(s.id)) assert.notEqual(t, OTHER, s.id);
  }
});
