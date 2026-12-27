// The ready-made panels say what is so, outside the moment they are about: a jump's progress
// outside a jump, ping without the debug display, a refinery notice that was collected, a bike's
// speed, a door the game does not report.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { elementsFor, walk, type Element } from '../src/lib/designer/panel.ts';
import type { RuleValues } from '../src/lib/designer/rules.ts';

const drawn = (id: string, v: RuleValues, shape?: Parameters<typeof elementsFor>[2]) => elementsFor(BUILTIN_PANELS[id]!, v, shape) as Element[];
const texts = (els: Element[]) => els.filter((e) => e.kind === 'text').map((e) => (e as { text: string }).text);

test('Jump progress: the share in a jump; outside one the drive in words, never an empty face', () => {
  for (const shape of [undefined, 'strip'] as const) {
    assert.equal(drawn('builtin-jump-progress', { 'ship.quantum.state': 'traveling', 'ship.quantum.progress': 0.4 }, shape)[0]!.kind, 'progress', shape);
    const idle = drawn('builtin-jump-progress', { 'ship.quantum.state': 'idle' }, shape)[0]!;
    assert.ok(idle.kind === 'readout' && idle.signal === 'ship.quantum.state' && idle.map?.idle === 'Not in a jump', shape);
    assert.deepEqual(texts(drawn('builtin-jump-progress', { 'ship.quantum.state': 'traveling' }, shape)), ['No progress from the game'], shape);
    // The value goes the frame a jump ends: Arrived comes from Game.log.
    assert.deepEqual(texts(drawn('builtin-jump-progress', { 'ship.quantum.state': 'cooldown', 'game.log.quantum_arrived.since': 5 }, shape)), ['Arrived'], shape);
  }
});

test('Frame rate, ping and ships nearby: without the debug display, ping says why', () => {
  for (const shape of [undefined, 'wide'] as const) {
    const els = drawn('builtin-foot-more', { 'game.running': true }, shape);
    assert.deepEqual(texts(els), ['Ping: debug display off'], shape);
    assert.ok(drawn('builtin-foot-more', { 'game.running': true, 'game.net.ping': 40 }, shape).some((e) => e.kind === 'readout' && e.signal === 'game.net.ping'), shape);
  }
});

test('Refinery notices: Collect for ten minutes after a notice, then how long ago; the count alone never asks', () => {
  assert.deepEqual(texts(drawn('builtin-refinery', { 'alert.refinery_done': 1, 'game.log.refinery_done.since': 60 })), ['Collect at the refinery']);
  const later = drawn('builtin-refinery', { 'alert.refinery_done': 1, 'game.log.refinery_done.since': 3600 });
  assert.deepEqual(texts(later), []);
  assert.ok(later.some((e) => e.kind === 'readout' && e.signal === 'game.log.refinery_done.since'));
  assert.deepEqual(texts(drawn('builtin-refinery', { 'alert.refinery_done': 0 })), ['No notice from a refinery yet']);
});

test('Drive, large: a grav-lev bike gets a scale past its boost speed; wheels keep theirs', () => {
  for (const shape of [undefined, 'strip', 'tall', 'column'] as const) {
    const dial = (v: RuleValues) => drawn('builtin-drive-large', v, shape).find((e) => e.kind === 'dial');
    assert.equal(dial({ 'ship.vehicle_type': 'gravlev' })?.kind === 'dial' && dial({ 'ship.vehicle_type': 'gravlev' })!.max, 320, shape);
    assert.equal(dial({ 'ship.vehicle_type': 'ground' })?.kind === 'dial' && dial({ 'ship.vehicle_type': 'ground' })!.max, 80, shape);
  }
});

test('no ready-made key shows a state the game is not known to report for doors', () => {
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) walk(p.elements, '', (e) => assert.ok(!JSON.stringify(e).includes('"control.doors"'), id));
});
