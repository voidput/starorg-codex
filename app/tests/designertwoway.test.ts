// Two-way buttons (lib/designer/twoWay.ts; docs/plans/specs/v2-panel-designer.md, "Two-way button"):
// one key per switch that shows its state and whose press does the opposite. For the doors, their
// locks and VTOL the state is only what the app last sent, and no wrong state may turn a tap into
// the risky half.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { offHold } from '../src/lib/cockpit/offHold.ts';
import { FULL_ACTIONS } from '../src/lib/contract/mock-actions.ts';
import { mockSignals } from '../src/lib/contract/mock-signals.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { addTwoWay } from '../src/lib/designer/editor.ts';
import { MOVING_WORDS, buttonHint, buttonNow, keyFace, keyWords, pressOnly } from '../src/lib/designer/keys.ts';
import { DANGEROUS_ACTIONS, PANEL_FORMAT, buttonsOf, parsePanel, signalsOf, type ButtonEl, type Panel, type StackEl } from '../src/lib/designer/panel.ts';
import { evalRule } from '../src/lib/designer/rules.ts';
import { SENT_NONE, isSentId } from '../src/lib/designer/sent.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { signalWords } from '../src/lib/designer/signalWords.ts';
import { TWO_WAY, TWO_WAY_IDS, twoWay, type TwoWay, type TwoWayId } from '../src/lib/designer/twoWay.ts';
import { readSignal, readingText, toRuleValues } from '../src/lib/designer/values.ts';
import { humanName } from '../src/lib/telemetry.ts';

const MAP = JSON.parse(readFileSync(new URL('../../crates/starorg-telemetry/data/action_state_map.json', import.meta.url), 'utf8')) as { groups: { id: string; actions: Record<string, unknown>; verified: boolean }[] };
const LISTED = new Set(Object.values(FULL_ACTIONS).flat());
const all = (f: (id: TwoWayId, t: TwoWay) => void) => TWO_WAY_IDS.forEach((id) => f(id, TWO_WAY[id]));
const live = (over: Record<string, unknown> = {}) => {
  const s = mockSignals({ streaming: true, replay: false, t: 30, step: 'ship', lights: true, gear: true, shields: true, now: 1_760_000_000_000, seq: 1 });
  return { ...s, values: { ...s.values, ...over } } as typeof s;
};
const st = (key: string, pending = false) => ({ key, on: null, pending, caution: false });
const keyOf = (id: TwoWayId): ButtonEl => {
  const e = twoWay(id, [0, 0, 8, 8]);
  return (e.kind === 'stack' ? e.cases[0]!.elements[0]! : e) as ButtonEl;
};
const show = (id: TwoWayId, key: string) => {
  const el = keyOf(id);
  const sig = live({ [TWO_WAY[id].signal]: st(key) });
  const now = buttonNow(el, el.label!, sig, toRuleValues(sig));
  return { ...now, hint: buttonHint(el, el.label!, humanName(now.action), now.face) };
};

test('every switch of the table: a state the game confirms or what was last sent, its own actions, and never a blind toggle', () => {
  all((id, t) => {
    const def = signalDef(t.signal);
    assert.ok(def?.kind.t === 'state', `${id}: ${t.signal}`);
    const keys = [...t.on.keys, ...t.off.keys, ...(t.moving ?? []), ...(t.sent ? ['NONE'] : [])].sort();
    assert.deepEqual(keys, [...def.kind.keys].sort(), `${id}: a state without words`);
    // `verified` of a last-sent signal says the app knows what it sent: it is marked as sent instead.
    assert.ok(def.verified && isSentId(t.signal) === !!t.sent, id);
    const group = MAP.groups.find((g) => t.on.action in g.actions)!;
    assert.equal(group.verified, !t.sent, `${id}: the game ${group.verified ? 'reports' : 'does not report'} it`);
    for (const a of [t.on.action, t.off.action]) {
      assert.ok(LISTED.has(a), `${id}: ${a} is in the game's list`);
      assert.ok(a in group.actions, `${id}: ${a}`);
      if (id !== 'esp') assert.notEqual(group.actions[a], 'toggle', `${id}: ${a}`);
    }
  });
});

test('a press does the opposite, and a tap never does the risky half', () => {
  all((id, t) => {
    for (const k of t.on.keys) assert.equal(show(id, k).action, t.off.action, `${id} ${k}`);
    for (const k of t.off.keys) assert.equal(show(id, k).action, t.on.action, `${id} ${k}`);
    // A state nobody foresaw: the harmless half.
    const odd = show(id, 'ODD');
    assert.equal(odd.index, -1);
    assert.equal(offHold(odd.action), null, `${id}: ${odd.action} needs a hold`);
    assert.ok(!DANGEROUS_ACTIONS.includes(odd.action), id);
  });
  // The risky halves are the guards' own, whatever the state reads.
  for (const a of ['v_open_all_doors', 'v_unlock_all_doors', 'v_power_set_shields_off', 'v_power_set_weapons_off', 'v_ifcs_gsafe_off']) assert.ok(offHold(a), a);
  assert.ok(DANGEROUS_ACTIONS.includes('v_power_set_thrusters_off'));
});

test('on its way it takes no press; a button with one action for every state still does', () => {
  for (const k of ['DEPLOYING', 'RETRACTING']) {
    const m = show('gear', k);
    assert.deepEqual([m.face.word, m.face.look, m.wait], ['MOVING', 'moving', MOVING_WORDS]);
  }
  for (const k of ['UP', 'DOWN']) assert.equal(show('gear', k).wait, undefined);
  const spool = buttonNow({ action: 'v_lights', states: [{ when: { signal: 'control.gear', is: 'DEPLOYING' }, label: 'BUSY', look: 'moving' }] }, 'Lights', live(), { 'control.gear': 'DEPLOYING' });
  assert.deepEqual([spool.face.look, spool.wait], ['moving', undefined]);
  // Both elements that draw a key say why.
  const src = readFileSync(new URL('../src/components/designer/elements/ButtonElement.svelte', import.meta.url), 'utf8');
  assert.match(src, /now\.wait \?\? null/);
});

test('the face says the state, and where there is room what a press does', () => {
  assert.deepEqual([show('gear', 'DOWN').face.word, show('gear', 'DOWN').hint], ['DOWN', 'Press: up']);
  assert.deepEqual([show('gear', 'UP').face.word, show('gear', 'UP').hint], ['UP', 'Press: down']);
  assert.equal(show('shields', 'ON').hint, 'Hold: off');
  assert.equal(show('shields', 'OFF').hint, 'Press: on');
  assert.equal(show('esp', 'ARMED').hint, 'Press: off');
  // A name that is not the action's keeps the line that is never left out.
  assert.equal(pressOnly(show('coupling', 'COUPLED').hint), 'Press: Decoupled on');
  assert.equal(pressOnly(show('gear', 'DOWN').hint), '');
  // That line is known by its capital: every action's name has one.
  for (const a of LISTED) assert.match(humanName(a), /^[^\p{Ll}]/u, a);
  const at = (w: number, h: number) => keyWords({ w, h, label: 'Gear', word: 'DOWN', press: '', note: 'Press: up', icon: true, px: 15 });
  assert.ok(at(160, 120).fit.sub > 0);
  // Never at the cost of the state.
  for (const [w, h] of [[60, 44], [90, 50], [120, 60]] as const) assert.ok(at(w, h).fit.word >= keyWords({ w, h, label: 'Gear', word: 'DOWN', press: '', icon: true, px: 15 }).fit.word * 0.8, `${w}x${h}`);
});

test('doors: what was last sent, never as if it were so; both choices until then', () => {
  for (const id of ['doors', 'door_locks', 'vtol'] as const) {
    const t: TwoWay = TWO_WAY[id];
    const stack = twoWay(id, [0, 0, 8, 8]) as StackEl;
    const holds = (key: string) => evalRule(stack.cases[0]!.when, { [t.signal]: key });
    assert.deepEqual([holds('NONE'), holds(t.on.keys[0]), holds(t.off.keys[0])], [false, true, true], id);
    // No value at all (no data, no ship): both choices too.
    assert.equal(evalRule(stack.cases[0]!.when, {}), false);
    assert.deepEqual(stack.else!.map((e) => (e as ButtonEl).action), [t.on.action, t.off.action]);
    for (const k of [t.on.keys[0], t.off.keys[0]]) assert.deepEqual([show(id, k).face.look, show(id, k).face.word], ['sent', `Last sent: ${k.toLowerCase()}`]);
  }
  assert.deepEqual([show('doors', 'OPEN').action, show('doors', 'OPEN').hint], ['v_close_all_doors', 'Press: close']);
  assert.deepEqual([show('doors', 'CLOSED').action, show('doors', 'CLOSED').hint], ['v_open_all_doors', 'Hold: open']);
  assert.equal(pressOnly(show('door_locks', 'LOCKED').hint), 'Press: Unlock doors');
});

test('"Last sent" on every other part that reads it: a key by its state, a lamp, a value', () => {
  const sig = live({ 'control.sent.doors': st('OPEN') });
  const def = signalDef('control.sent.doors')!;
  const r = readSignal(sig, def.id);
  assert.equal(readingText(r, def), 'Last sent: open');
  assert.equal(readingText(readSignal(live(), def.id), def), SENT_NONE);
  const face = keyFace({ label: 'Doors', action: 'v_toggle_all_doors', r, def });
  assert.deepEqual([face.look, face.word], ['sent', 'Last sent: open']);
  assert.equal(signalWords('control.sent.door_locks'), 'Door locks, last sent');
  const lamp = readFileSync(new URL('../src/components/designer/elements/LampFace.svelte', import.meta.url), 'utf8');
  assert.match(lamp, /const lit = \$derived\(!unverified && !sent &&/);
  const controls = readFileSync(new URL('../src/components/designer/elements/ControlsElement.svelte', import.meta.url), 'utf8');
  assert.match(controls, /sent \? 'sent' : on \? 'on' : 'off'/);
});

test('"Last sent: open" in a small key: shorter, never cut and never a bare state', () => {
  const words = (w: number) => keyWords({ w, h: 80, label: 'Doors', word: 'Last sent: closed', press: '', icon: true, px: 15 }).word;
  assert.equal(words(160), 'Last sent: closed');
  assert.equal(words(90), 'Last sent:\nclosed');
  assert.equal(words(44), 'Sent:\nclosed');
  assert.equal(keyWords({ w: 84, h: 36, label: 'Doors', word: 'Last sent: closed', press: '', icon: true, px: 15 }).word, 'Sent: closed');
  assert.equal(words(36), 'Closed?');
  for (let w = 44; w < 200; w += 4) {
    const k = keyWords({ w, h: 80, label: 'Doors', word: 'Last sent: closed', press: '', icon: true, px: 15 });
    assert.ok(/sent|\?/i.test(k.word), `${w}: ${k.word}`);
    assert.ok(Math.max(...k.word.split('\n').map((x) => x.length)) * 0.62 * k.fit.word <= w + 0.6, `${w}: "${k.word}" at ${k.fit.word}px`);
  }
});

test('the Designer adds a switch by its name: a panel that parses back unchanged, with no new kind', () => {
  const empty = { format: PANEL_FORMAT, version: 1, name: 'Keys', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements: [] };
  let panel = (parsePanel(empty) as { panel: Panel }).panel;
  const ref = { arr: 'default' as const };
  for (const id of TWO_WAY_IDS.slice(0, 5)) {
    const r = addTwoWay(panel, ref, id);
    assert.ok(r.ok, id);
    panel = r.panel;
  }
  const back = parsePanel(JSON.parse(JSON.stringify(panel)));
  assert.ok(back.ok, back.ok ? '' : back.error);
  assert.deepEqual(back.panel.elements, panel.elements);
  assert.deepEqual(panel.elements.map((e) => e.kind), ['button', 'button', 'stack', 'stack', 'button']);
});

test('the ready-made panels use them where a pair of keys was, and none sends a blind door toggle', () => {
  const sends = (id: string) => buttonsOf(BUILTIN_PANELS[id]!).map((b) => b.action);
  for (const id of ['builtin-doors', 'builtin-gear-key']) assert.ok(signalsOf(BUILTIN_PANELS[id]!).includes('control.sent.doors'), id);
  assert.ok(signalsOf(BUILTIN_PANELS['builtin-doors']!).includes('control.sent.door_locks'));
  for (const id of ['builtin-gear-key', 'builtin-gear-lights', 'builtin-switches', 'builtin-switches-large']) assert.ok(sends(id).includes('v_deploy_landing_system'), id);
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) for (const a of ['v_toggle_all_doors', 'v_toggle_all_doorlocks']) assert.ok(!buttonsOf(p).some((b) => b.action === a), `${id}: ${a}`);
  // Saved cockpits place them by id and size.
  assert.deepEqual([BUILTIN_PANELS['builtin-doors']!.size, BUILTIN_PANELS['builtin-gear-key']!.size], [
    { default: [7, 4], min: [6, 4], max: [16, 8] },
    { default: [10, 4], min: [9, 3], max: [24, 8] },
  ]);
});
