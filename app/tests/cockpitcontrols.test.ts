// What the cockpit's elements press (lib/cockpit/cockpitControls.ts;
// docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5). The table is checked against the
// action-state map and the Rust DANGEROUS list, so neither can drift from it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { COCKPIT_CONTROLS, COCKPIT_DANGEROUS, LAMP_CONTROL, chooseAction, cockpitActions, cockpitChoice, cockpitPlan, pressable, windowReason, type CockpitControl, type CockpitInput } from '../src/lib/cockpit/cockpitControls.ts';
import { LAMP_KEYS } from '../src/lib/telemetry.ts';
import type { TelemetryControlState } from '../src/lib/contract/telemetry.ts';

interface MapFile {
  groups: { id: string; kind: string; verified: boolean; actions: Record<string, unknown> }[];
}
const map = JSON.parse(readFileSync(new URL('../../crates/starorg-telemetry/data/action_state_map.json', import.meta.url), 'utf8')) as MapFile;
const trigger = readFileSync(new URL('../../crates/starorg-telemetry/src/trigger.rs', import.meta.url), 'utf8');
const DANGEROUS = (() => {
  const m = trigger.match(/pub const DANGEROUS: &\[&str\] = &\[([\s\S]*?)\];/);
  assert.ok(m, 'DANGEROUS in trigger.rs');
  return [...m[1]!.matchAll(/"([a-z0-9_]+)"/g)].map((x) => x[1]!);
})();

function ctl(action: string, group: string, text: string, o: Partial<TelemetryControlState> = {}): TelemetryControlState {
  return { action_name: action, group, text, tone: 'muted', on: null, lit: false, caution: false, verified: true, available: true, reason: null, ...o };
}

/** Every action of the control listed, the group in a state. */
function input(control: CockpitControl, o: { on?: boolean | null; text?: string; verified?: boolean; available?: boolean; listed?: string[] | 'all'; kind?: 'local' | 'remote'; holdable?: string[]; dangerous?: string[]; pcOnly?: string[] } = {}): CockpitInput {
  const spec = COCKPIT_CONTROLS[control];
  const acts = cockpitActions(spec);
  const listed = o.listed === undefined || o.listed === 'all' ? acts : o.listed;
  const text = o.text ?? (o.on === true ? 'ON' : o.on === false ? 'OFF' : 'NO DATA');
  const states = new Map(acts.map((a) => [a, ctl(a, spec.group, text, { on: o.on ?? null, verified: o.verified ?? true, available: o.available ?? o.on !== undefined })]));
  return { control: (a) => states.get(a), listed: (a) => listed.includes(a), dangerous: o.dangerous ?? [], pcOnly: o.pcOnly, holdable: o.holdable, kind: o.kind ?? 'local' };
}

test('every action of the table is in the map, in the named group; verified equals the map', () => {
  const groups = new Map(map.groups.map((g) => [g.id, g]));
  for (const [id, spec] of Object.entries(COCKPIT_CONTROLS)) {
    const g = groups.get(spec.group);
    assert.ok(g, `${id}: group ${spec.group} is in the map`);
    assert.equal(spec.verified, g!.verified, `${id}: verified as the map says`);
    for (const a of cockpitActions(spec)) assert.ok(a in g!.actions, `${id}: ${a} is an action of ${spec.group}`);
    const roles = g!.actions;
    if (spec.toggle) assert.ok(roles[spec.toggle] === 'toggle', `${id}: ${spec.toggle} is the toggle`);
    if (spec.on) assert.equal(roles[spec.on], 'on', `${id}: ${spec.on}`);
    if (spec.off) assert.equal(roles[spec.off], 'off', `${id}: ${spec.off}`);
  }
  // The owner's facts: SHLD and WPN verified; PROX, RADR, PWR, QDRV not.
  for (const c of ['shields', 'weapons', 'thrusters', 'lights', 'gear', 'gsafe'] as const) assert.equal(COCKPIT_CONTROLS[c].verified, true, c);
  for (const c of ['prox', 'radar', 'power', 'qdrive'] as const) assert.equal(COCKPIT_CONTROLS[c].verified, false, c);
});

test('the dangerous ones are exactly the Rust DANGEROUS entries among the cockpit actions', () => {
  const all = Object.values(COCKPIT_CONTROLS).flatMap(cockpitActions);
  assert.deepEqual([...COCKPIT_DANGEROUS].sort(), all.filter((a) => DANGEROUS.includes(a)).sort());
  // Switching power or thrusters on is not dangerous: a plain tap.
  for (const a of ['v_power_set_on', 'v_power_set_thrusters_on']) assert.ok(!DANGEROUS.includes(a), a);
  for (const a of ['v_power_toggle', 'v_power_set_off', 'v_power_toggle_thrusters', 'v_power_set_thrusters_off', 'v_toggle_qdrive_engagement']) assert.ok(DANGEROUS.includes(a), a);
});

test('lamps: all ten keys, COOL, HIT and MISL plain', () => {
  assert.deepEqual(Object.keys(LAMP_CONTROL).sort(), [...LAMP_KEYS].sort());
  for (const k of ['cool', 'hit', 'misl']) assert.equal(LAMP_CONTROL[k], null, k);
  assert.equal(LAMP_CONTROL.shld, 'shields');
  assert.equal(LAMP_CONTROL.wpn, 'weapons');
});

test('the action: the set action for the opposite state, the toggle when not listed or unknown', () => {
  const spec = COCKPIT_CONTROLS.lights;
  const all = () => true;
  assert.equal(chooseAction(spec, false, all), 'v_lights_on');
  assert.equal(chooseAction(spec, true, all), 'v_lights_off');
  assert.equal(chooseAction(spec, null, all), 'v_lights', 'unknown: the toggle');
  assert.equal(chooseAction(spec, true, (a) => a !== 'v_lights_off'), 'v_lights', 'the set action not listed: the toggle');
  assert.equal(chooseAction(spec, true, () => false), null);
  assert.equal(chooseAction(COCKPIT_CONTROLS.mode_scm, null, all), 'v_master_mode_set_scm');
  assert.equal(chooseAction(COCKPIT_CONTROLS.mode_scm, null, () => false), null);
  // Through the choice, with the frame's states.
  assert.equal(cockpitChoice('lights', input('lights', { on: false })).tap, 'v_lights_on');
  assert.equal(cockpitChoice('lights', input('lights', { on: true })).tap, 'v_lights_off');
  assert.equal(cockpitChoice('lights', input('lights', { on: true, available: false })).tap, 'v_lights', 'no data: the toggle');
});

test('power and thrusters: on is a plain tap, off and the toggle arm on the PC', () => {
  for (const c of ['power', 'thrusters'] as const) {
    const off = cockpitChoice(c, input(c, { on: false }));
    assert.equal(off.mode, 'tap', c);
    assert.equal(off.dangerous, false, c);
    const on = cockpitChoice(c, input(c, { on: true }));
    assert.equal(on.mode, 'arm', c);
    assert.equal(on.dangerous, true);
    const unknown = cockpitChoice(c, input(c));
    assert.equal(unknown.tap, c === 'power' ? 'v_power_toggle' : 'v_power_toggle_thrusters');
    assert.equal(unknown.mode, 'arm', `${c}: the toggle arms`);
  }
  // Arming wins over holdable, and sends no hold.
  const q = cockpitChoice('qdrive', input('qdrive', { holdable: ['v_toggle_qdrive_engagement'] }));
  assert.equal(q.mode, 'arm');
  // Dangerous by the list too, even when the table does not name it.
  assert.equal(cockpitChoice('lights', input('lights', { on: false, dangerous: ['v_lights_on'] })).mode, 'arm');
});

test('holdable: the game lists it so and the PC presses; a device taps', () => {
  assert.equal(cockpitChoice('radar', input('radar', { holdable: ['v_invoke_ping'] })).mode, 'holdable');
  assert.equal(cockpitChoice('radar', input('radar')).mode, 'tap');
  assert.equal(cockpitChoice('radar', input('radar', { holdable: ['v_invoke_ping'], kind: 'remote' })).mode, 'tap');
});

test('Shields and G-safe: tap on, 600 ms hold off; while on a tap sends nothing', () => {
  for (const c of ['shields', 'gsafe'] as const) {
    const spec = COCKPIT_CONTROLS[c];
    const off = cockpitChoice(c, input(c, { on: false }));
    assert.equal(off.mode, 'tap_on_hold_off', c);
    assert.equal(off.tap, spec.on);
    assert.equal(off.off, null, `${c}: already off, no hold for off`);
    const on = cockpitChoice(c, input(c, { on: true }));
    assert.equal(on.tap, null, `${c}: a tap never switches it off`);
    assert.equal(on.off, spec.off);
    // Unknown: on and off by their set actions only, never the toggle (a brush could drop shields).
    const unknown = cockpitChoice(c, input(c));
    assert.equal(unknown.tap, spec.on);
    assert.equal(unknown.off, spec.off);
    const toggleOnly = cockpitChoice(c, input(c, { listed: [spec.toggle!] }));
    assert.equal(toggleOnly.tap, null);
    assert.equal(toggleOnly.off, null);
    assert.equal(cockpitChoice(c, input(c, { on: false, listed: [spec.toggle!] })).tap, spec.toggle, 'surely off: the toggle switches on');
    assert.equal(cockpitChoice(c, input(c, { on: true, listed: [spec.toggle!] })).off, spec.toggle, 'surely on: the toggle switches off');
    // A phone keeps tap on / hold off (no hold_ms is sent: the off action is a plain press).
    assert.equal(cockpitChoice(c, input(c, { on: true, kind: 'remote' })).mode, 'tap_on_hold_off');
  }
});

test('unverified groups never claim a state: no state word, no "?", no aria-pressed, whatever the frame says', () => {
  for (const c of ['prox', 'power', 'radar', 'qdrive'] as const) {
    for (const on of [true, false, null]) {
      const ch = cockpitChoice(c, input(c, { on, verified: true }));
      assert.equal(ch.claim, null, `${c} ${on}`);
      assert.equal(ch.pressed, null);
      // Two-state switches show no word (their mark alone); one-shot actions name what they do, never a state.
      assert.equal(ch.badge, c === 'radar' ? 'PING' : '', c);
      assert.ok(!/^(ON|OFF)$/.test(ch.badge), c);
      assert.equal(ch.unverified, true);
    }
  }
  // A verified group the frame calls unverified claims nothing either.
  const v = cockpitChoice('shields', input('shields', { on: true, verified: false }));
  assert.equal(v.claim, null);
  assert.equal(v.badge, '');
  // Verified: the state word and aria-pressed; not reported: "–".
  const s = cockpitChoice('shields', input('shields', { on: true }));
  assert.equal(s.claim, 'on');
  assert.equal(s.pressed, true);
  assert.equal(s.badge, 'ON');
  assert.equal(cockpitChoice('weapons', input('weapons')).badge, '–');
  assert.equal(cockpitChoice('weapons', input('weapons')).pressed, null);
  // A single action (NAV / SCM, Peak G reset) is no two-state switch.
  assert.equal(cockpitChoice('mode_nav', input('mode_nav', { on: true, text: 'NAV' })).pressed, null);
});

test('gear: moving shows as busy', () => {
  assert.equal(cockpitChoice('gear', input('gear', { on: true, text: 'DEPLOYING' })).moving, true);
  assert.equal(cockpitChoice('gear', input('gear', { on: false, text: 'RETRACTING' })).moving, true);
  assert.equal(cockpitChoice('gear', input('gear', { on: true, text: 'DOWN' })).moving, false);
  assert.equal(cockpitChoice('gear', input('gear', { on: true, text: 'DOWN' })).tap, 'v_retract_landing_system');
});

test('a device never gets a dangerous press or a hold', () => {
  for (const [c, spec] of Object.entries(COCKPIT_CONTROLS) as [CockpitControl, (typeof COCKPIT_CONTROLS)[CockpitControl]][]) {
    for (const on of [true, false, null]) {
      const acts = cockpitActions(spec);
      const ch = cockpitChoice(c, input(c, { on, kind: 'remote', holdable: acts }));
      assert.ok(ch.mode === 'tap' || ch.mode === 'tap_on_hold_off', `${c} ${on}: ${ch.mode}`);
      const why = pressable({ replay: false, data: true, stale: false, away: false, ready: 'ready', kind: 'remote', choice: ch });
      if (ch.tap && DANGEROUS.includes(ch.tap)) assert.equal(why, 'On the PC only', `${c} ${on}`);
      if (why === null) assert.ok(!(ch.tap && DANGEROUS.includes(ch.tap)) && !(ch.off && DANGEROUS.includes(ch.off)), `${c} ${on}`);
      assert.ok(!(ch.off && DANGEROUS.includes(ch.off)), `${c}: no dangerous off on a device`);
      // The list calls the hold-for-off action dangerous: a device never gets it, nor the hold.
      if (spec.offByHold) {
        const d = cockpitChoice(c, input(c, { on, kind: 'remote', dangerous: [spec.off!, spec.toggle!] }));
        assert.equal(d.off, null, `${c} ${on}: a dangerous off on a device`);
        if (on !== false) assert.equal(d.mode, 'tap', `${c} ${on}: no hold for a dangerous off on a device`);
      }
    }
  }
  // The PC names more for a device: those read "On the PC only" too.
  const pc = cockpitChoice('lights', input('lights', { on: false, kind: 'remote', pcOnly: ['v_lights_on'] }));
  assert.equal(pressable({ replay: false, data: true, stale: false, away: false, ready: 'ready', kind: 'remote', choice: pc }), 'On the PC only');
  // Power on from a phone is a plain tap (not dangerous), power off is the PC's.
  const on = cockpitChoice('power', input('power', { on: false, kind: 'remote' }));
  assert.equal(on.tap, 'v_power_set_on');
  assert.equal(pressable({ replay: false, data: true, stale: false, away: false, ready: 'ready', kind: 'remote', choice: on }), null);
  assert.equal(pressable({ replay: false, data: true, stale: false, away: false, ready: 'ready', kind: 'remote', choice: cockpitChoice('power', input('power', { on: true, kind: 'remote' })) }), 'On the PC only');
});

test('pressable: null, or the reason in order', () => {
  const ch = cockpitChoice('lights', input('lights', { on: false }));
  const base = { replay: false, data: true, stale: false, away: false, ready: 'ready' as const, kind: 'local' as const, choice: ch };
  assert.equal(pressable(base), null);
  assert.equal(pressable({ ...base, replay: true, data: false }), 'Replay');
  assert.equal(pressable({ ...base, data: false, stale: true }), 'No data');
  assert.equal(pressable({ ...base, stale: true, away: true }), 'Link stale');
  assert.equal(pressable({ ...base, away: true, ready: 'game_actions_off' }), 'Away');
  assert.equal(pressable({ ...base, ready: 'game_actions_off' }), 'Game actions off');
  assert.equal(pressable({ ...base, ready: 'not_running' }), 'Game not running');
  assert.equal(pressable({ ...base, choice: cockpitChoice('lights', input('lights', { listed: [] })) }), 'Not available now');
  // A device: the dangerous one says "On the PC only" before the readiness.
  const q = cockpitChoice('qdrive', input('qdrive', { kind: 'remote' }));
  assert.equal(pressable({ ...base, kind: 'remote', ready: 'device_off', choice: q }), 'On the PC only');
  assert.equal(pressable({ ...base, kind: 'remote', ready: 'device_off', choice: ch }), 'Actions are off for this device');
  // The one window line: the same reasons without the control's own.
  assert.equal(windowReason({ ...base, ready: 'game_actions_off' }), 'Game actions off');
  assert.equal(windowReason(base), null);
});

test('the press plan: what a released press calls, with the action pinned at the press', () => {
  const lights = cockpitChoice('lights', input('lights', { on: false }));
  const ok = { disabled: null, pending: false };
  assert.deepEqual(cockpitPlan(lights, { kind: 'tap' }, ok), { call: 'tap', action: 'v_lights_on', holdMs: null, say: null, hint: null });
  // Nothing while it cannot be pressed or waits.
  assert.equal(cockpitPlan(lights, { kind: 'tap' }, { ...ok, disabled: 'Link stale' }).call, null);
  assert.equal(cockpitPlan(lights, { kind: 'tap' }, { ...ok, pending: true }).call, null);
  // Pinned at the press: the choice moved meanwhile (the state changed): cancelled, nothing sent.
  const pin = { tap: 'v_lights_on', off: null };
  assert.equal(cockpitPlan(lights, { kind: 'tap' }, { ...ok, pin }).call, 'tap');
  const moved = cockpitPlan(cockpitChoice('lights', input('lights', { on: true })), { kind: 'tap' }, { ...ok, pin });
  assert.deepEqual(moved, { call: null, action: null, holdMs: null, say: 'Cancelled', hint: 'NOT SENT' });
  // A hold: the tap action with the held time.
  const radar = cockpitChoice('radar', input('radar', { holdable: ['v_invoke_ping'] }));
  assert.deepEqual(cockpitPlan(radar, { kind: 'hold', ms: 2400 }, { ...ok, pin: { tap: 'v_invoke_ping', off: null } }), { call: 'tap', action: 'v_invoke_ping', holdMs: 2400, say: null, hint: null });
  // Armed: the armed action, confirmed; the state moved mid-hold: never the opposite one.
  const thrOn = cockpitChoice('thrusters', input('thrusters', { on: true }));
  assert.equal(thrOn.tap, 'v_power_set_thrusters_off');
  assert.deepEqual(cockpitPlan(thrOn, { kind: 'confirmed' }, { ...ok, pin: { tap: 'v_power_set_thrusters_off', off: null } }), { call: 'arm', action: 'v_power_set_thrusters_off', holdMs: null, say: null, hint: null });
  const thrOff = cockpitChoice('thrusters', input('thrusters', { on: false }));
  assert.equal(cockpitPlan(thrOff, { kind: 'confirmed' }, { ...ok, pin: { tap: 'v_power_set_thrusters_off', off: null } }).call, null, 'armed for off, the state read off: not sent');
  // The poll failed mid-hold (the state unknown: the toggle): not sent either.
  const pwrUnknown = cockpitChoice('power', input('power'));
  assert.equal(pwrUnknown.tap, 'v_power_toggle');
  assert.equal(cockpitPlan(pwrUnknown, { kind: 'confirmed' }, { ...ok, pin: { tap: 'v_power_set_off', off: null } }).call, null);
  // Tap on, hold off: the off action by the hold; a tap while on says how to switch it off.
  const shOn = cockpitChoice('shields', input('shields', { on: true }));
  assert.deepEqual(cockpitPlan(shOn, { kind: 'off' }, { ...ok, pin: { tap: null, off: 'v_power_set_shields_off' } }), { call: 'tap', action: 'v_power_set_shields_off', holdMs: null, say: null, hint: null });
  assert.deepEqual(cockpitPlan(shOn, { kind: 'tap' }, { ...ok, pin: { tap: null, off: 'v_power_set_shields_off' } }), { call: null, action: null, holdMs: null, say: 'Already on. Hold 0.6 seconds to switch off.', hint: 'HOLD = OFF' });
  // An assistive click: no pin, the tap or else the off action (the PC's dialog decides for a dangerous one).
  assert.equal(cockpitPlan(shOn, { kind: 'click' }, ok).action, 'v_power_set_shields_off');
  assert.equal(cockpitPlan(lights, { kind: 'click' }, ok).action, 'v_lights_on');
  // A dangerous tap from the plan never arms by a click: it is a tap (the store opens the dialog).
  assert.equal(cockpitPlan(thrOn, { kind: 'click' }, ok).call, 'tap');
});
