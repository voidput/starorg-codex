// What testers read on the ready-made panels: a jump that is ready says so, the phases light in
// their order whichever state the game spools in, and a warning names the alert and what to do.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { JUMP_STEPS } from '../src/lib/designer/builtins/_panels.ts';
import { bannerOf } from '../src/lib/designer/instruments.ts';
import { elementsFor, type BannerEl, type ReadoutEl } from '../src/lib/designer/panel.ts';
import { evalRule, type RuleValues } from '../src/lib/designer/rules.ts';

const drive = (state: string, spool: number, calibration: number, more: RuleValues = {}): RuleValues => ({ 'ship.quantum.state': state, 'ship.quantum.spool': spool, 'ship.quantum.calibration': calibration, ...more });
const lit = (v: RuleValues) => JUMP_STEPS.find((s) => evalRule(s.when, v))?.label;
const banner = (id: string, v: RuleValues) => {
  const b = elementsFor(BUILTIN_PANELS[id]!, v).find((e) => e.kind === 'banner') as BannerEl;
  const view = bannerOf(b.items, v, null);
  return view.t === 'on' ? view.item.text : b.calm;
};

test('the jump phases light in their order, spooling while idle or while aligning', () => {
  for (const state of ['idle', 'aligning']) {
    assert.equal(lit(drive(state, 0.4, 0)), 'Spool', state);
    assert.equal(lit(drive(state, 1, 0.4)), 'Align', state);
    assert.equal(lit(drive(state, 1, 1)), 'Ready', state);
    // The game's ratios often stop a little short of 1.
    assert.equal(lit(drive(state, 0.99, 0.99)), 'Ready', state);
  }
  assert.equal(lit(drive('idle', 0, 0)), 'Idle');
  assert.equal(lit(drive('aligning', 0, 0)), 'Spool');
  assert.equal(lit(drive('traveling', 1, 1)), 'Jump');
  assert.equal(lit(drive('cooldown', 0, 0)), 'Cool');
  // A drive that is off is in no phase of a jump: its own step, never Idle.
  assert.equal(lit(drive('off', 0, 0)), 'Off');
});

test('the Jump panel: a drive that is off says so; under the floor no Jump ready, and no warning at rest', () => {
  const jump = (v: RuleValues) => banner('builtin-jump-large', v);
  assert.equal(jump(drive('off', 0, 0)), 'Drive off');
  const low = { 'ship.quantum.floor': 'low' };
  for (const state of ['idle', 'aligning']) {
    // Spooled and calibrated under the floor: the jump is refused, so not green.
    assert.equal(jump(drive(state, 1, 1, low)), 'Too low: climb', state);
    assert.equal(jump(drive(state, 1, 1, { 'ship.quantum.floor': 'clear' })), 'Jump ready', state);
  }
  // Low over a moon with the drive at rest: nothing to climb for, until the quantum mode is on.
  assert.equal(jump(drive('idle', 0, 0, low)), 'Drive idle');
  assert.equal(jump(drive('idle', 0, 0, { ...low, 'control.operator_mode': 'QUANTUM' })), 'Too low: climb');
  assert.equal(jump(drive('cooldown', 0, 0, low)), 'Drive cooling down');
});

test('a spooled and aligned drive reads Jump ready, with no alert needed; before it, the next thing to do', () => {
  const jump = (v: RuleValues) => banner('builtin-jump-large', v);
  for (const state of ['idle', 'aligning']) {
    assert.equal(jump(drive(state, 1, 1)), 'Jump ready', state);
    assert.equal(jump(drive(state, 1, 1, { 'alert.qt_available': false })), 'Jump ready', state);
    assert.equal(jump(drive(state, 1, 0.3)), 'Align to your target', state);
    assert.equal(jump(drive(state, 0.5, 0)), 'Spooling', state);
    assert.equal(jump(drive(state, 0.5, 0, { 'ship.quantum.floor': 'low' })), 'Too low: climb', state);
  }
  assert.equal(jump(drive('idle', 0, 0)), 'Drive idle');
  assert.equal(jump(drive('cooldown', 0, 0)), 'Drive cooling down');
  const word = (v: RuleValues) => {
    const r = elementsFor(BUILTIN_PANELS['builtin-quantum']!, v).find((e) => e.kind === 'readout' && e.signal === 'ship.quantum.state') as ReadoutEl;
    return r.map?.[v['ship.quantum.state'] as string];
  };
  assert.deepEqual(['idle', 'aligning'].map((s) => word(drive(s, 1, 1))), ['Ready', 'Ready']);
  assert.deepEqual([word(drive('idle', 0.5, 0)), word(drive('aligning', 0.5, 0)), word(drive('idle', 1, 0)), word(drive('aligning', 1, 0.5)), word(drive('idle', 0, 0))], ['Spooling', 'Spooling', 'Spooled', 'Aligning', 'Idle']);
});

test('the warning line names the alert and what to do, the worst first; nothing points at lights', () => {
  const quiet: RuleValues = { 'alert.active.severity': 'none' };
  const line = (v: RuleValues) => banner('builtin-alert-line', { ...quiet, ...v });
  assert.equal(line({}), undefined, 'quiet: nothing is drawn');
  assert.equal(line({ 'alert.active.severity': 'warn', 'alert.boost_low': true }), 'Boost low: ease off');
  assert.equal(line({ 'alert.active.severity': 'warn', 'alert.gear_overspeed': true }), 'Too fast for the gear: gear up');
  assert.equal(line({ 'alert.active.severity': 'warn', 'alert.hunger_low': true, 'alert.shields_low': true }), 'Shields low: break off');
  assert.equal(line({ 'alert.active.severity': 'critical', 'alert.hunger_low': true, 'alert.hydrogen_critical': true }), 'Fuel critical: land or refuel');
  assert.equal(line({ 'alert.active.severity': 'critical', 'alert.hydrogen_critical': true, 'alert.pull_up': true }), 'Pull up');
  // An alert with no words of its own (a Game.log event) still outranks a named warning.
  assert.equal(line({ 'alert.active.severity': 'critical', 'alert.boost_low': true }), 'Critical alert');
  assert.equal(line({ 'alert.active.severity': 'warn' }), 'Warning');
  assert.equal(banner('builtin-alerts', { ...quiet, 'alert.active.severity': 'warn', 'alert.radiation': true }), 'Radiation: move away');
  assert.doesNotMatch(JSON.stringify(BUILTIN_PANELS), /the lights|Act now|Not ready to jump/i);
});

test('every alert of the catalogue that warns has words on the warning line', async () => {
  const { SIGNALS } = await import('../src/lib/designer/signals.ts');
  const said = JSON.stringify(BUILTIN_PANELS['builtin-alert-line']);
  const silent = SIGNALS.filter((s) => s.kind.t === 'alert_level' && s.kind.severity !== 'info' && !s.retired && !said.includes(`"${s.id}"`)).map((s) => s.id);
  // Game.log events and one-off notices: no state to act on from a panel.
  const EVENTS = /^alert\.(you_died|you_down|injury_\w+|session_\w+|leaving_armistice)$/;
  // The lock stages are read from the missile lamp, which holds as long as the lock does.
  const BY_LAMP = /^alert\.missile_lock(ed)?$/;
  assert.deepEqual(silent.filter((id) => !EVENTS.test(id) && !BY_LAMP.test(id)), []);
  assert.ok(said.includes('"ship.lamp.misl"'));
});

test('a missile lock is said as long as the lamp shows it, also after an evaded missile', () => {
  // The transition alerts are false here: the lamp came back from MAJOR_FLASHING (not in their `from`).
  const after = (key: string): RuleValues => ({ 'alert.active.severity': 'none', 'alert.missile_lock': false, 'alert.missile_locked': false, 'alert.missile_incoming': false, 'ship.lamp.misl': key });
  for (const key of ['major', 'minor']) {
    assert.equal(banner('builtin-alert-line', after(key)), 'Missile lock: evade', key);
    assert.equal(banner('builtin-alerts', after(key)), 'Missile lock: evade', key);
    assert.equal(banner('builtin-warning-banner', after(key)), 'Missile lock: evade', key);
  }
  assert.equal(banner('builtin-threats', after('major')), 'Missile locked');
  assert.equal(banner('builtin-threats', after('minor')), 'Lock warning');
  // Inbound (flashing): the stage 3 alert holds and outranks the lamp.
  assert.equal(banner('builtin-threats', { ...after('major'), 'alert.missile_incoming': true }), 'Missile inbound');
  for (const key of ['off', 'nominal']) {
    assert.equal(banner('builtin-threats', after(key)), undefined, key);
    assert.equal(banner('builtin-alert-line', after(key)), undefined, key);
  }
  // The lights of Alerts, large: the lock lamp reads the lamp, not the alert that is false now.
  // They stand in the message's stack: under it while one holds, over the whole panel while none does.
  const stack = BUILTIN_PANELS['builtin-alerts-large']!.elements.find((e) => e.kind === 'stack');
  assert.ok(stack && stack.kind === 'stack' && stack.cases.every((c) => c.elements.some((e) => e.kind === 'lamps')));
  const lamps = stack.else?.find((e) => e.kind === 'lamps');
  assert.ok(lamps && lamps.kind === 'lamps' && lamps.items.some((i) => i.signal === 'ship.lamp.misl' && i.map?.major === 'Locked'));
});
