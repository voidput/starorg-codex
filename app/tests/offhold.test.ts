import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { OFF_HOLD_ACTIONS, offHold } from '../src/lib/cockpit/offHold.ts';
import { COCKPIT_CONTROLS } from '../src/lib/cockpit/cockpitControls.ts';

const st = (on: boolean | null, o: { verified?: boolean; available?: boolean } = {}) => ({ on, verified: true, available: true, ...o });

test('the action that only does the risky thing is always held', () => {
  assert.equal(offHold('v_power_set_shields_off'), 'switch off');
  assert.equal(offHold('v_power_set_weapons_off', st(false)), 'switch off');
  assert.equal(offHold('v_ifcs_gsafe_off', st(true)), 'switch off');
  assert.equal(offHold('v_open_all_doors'), 'open');
  assert.equal(offHold('v_unlock_all_doors'), 'unlock');
  assert.equal(offHold('v_unlock_all_ports'), 'unlock');
});

test('the other way is a tap', () => {
  for (const a of ['v_power_set_shields_on', 'v_power_set_weapons_on', 'v_ifcs_gsafe_on', 'v_close_all_doors', 'v_lock_all_doors', 'v_lock_all_ports', 'v_lights_off', 'v_atc_request']) assert.equal(offHold(a, st(true)), null, a);
  // The gear and the dangerous ones are not this guard's.
  for (const a of ['v_retract_landing_system', 'v_deploy_landing_system', 'v_toggle_landing_system', 'v_power_set_off', 'v_power_toggle', 'v_power_set_thrusters_off']) assert.equal(offHold(a, st(true)), null, a);
});

test('a toggle is a tap only while the game confirms it goes the harmless way', () => {
  assert.equal(offHold('v_power_toggle_shields', st(false)), null);
  assert.equal(offHold('v_power_toggle_shields', st(true)), 'switch off');
  assert.equal(offHold('v_power_toggle_shields'), 'switch');
  assert.equal(offHold('v_power_toggle_weapons', st(null)), 'switch');
  assert.equal(offHold('v_ifcs_toggle_gforce_safety', st(false, { available: false })), 'switch');
  assert.equal(offHold('v_toggle_all_doors', st(true)), null);
  assert.equal(offHold('v_toggle_all_doors', st(false)), 'open');
  // The doors' reported state is not confirmed by the game: never trusted.
  assert.equal(offHold('v_toggle_all_doors', st(true, { verified: false })), 'open or close');
  assert.equal(offHold('v_toggle_all_doorlocks', st(false)), null);
  assert.equal(offHold('v_toggle_all_doorlocks', st(true)), 'unlock');
  assert.equal(offHold('v_toggle_all_portlocks', st(false)), 'lock or unlock');
});

test('every guarded action exists, and all the Cockpit page holds are held on panels', () => {
  const map = JSON.parse(readFileSync(new URL('../../crates/starorg-telemetry/data/action_state_map.json', import.meta.url), 'utf8')) as { groups: { actions: Record<string, unknown> }[]; stateless: string[] };
  const known = new Set([...map.groups.flatMap((g) => Object.keys(g.actions)), ...map.stateless]);
  for (const a of OFF_HOLD_ACTIONS) assert.ok(known.has(a), a);
  for (const [id, c] of Object.entries(COCKPIT_CONTROLS)) if (c.offByHold) assert.ok(offHold(c.off!) && offHold(c.toggle!, st(true)), id);
});
