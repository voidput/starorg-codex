// The colours of the ready-made panels start where the alert rules do (docs/telemetry-alerts.md):
// a value at a rule's limit is coloured as the rule fires, one step past it is not. The rules say
// "at or below" / "at or above"; the values move in the catalogue's steps.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { walk, type Element, type ToneRule } from '../src/lib/designer/panel.ts';
import { SHAPES } from '../src/lib/designer/shapes.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { toneFor } from '../src/lib/designer/values.ts';

type Limit = { at: number; op: 'le' | 'ge'; tone: 'warn' | 'danger' };
/** alerts.default.json, for the values a panel colours; critical rules as `danger`. */
const RULES: Record<string, Limit[]> = {
  'ship.hull': [{ at: 0.25, op: 'le', tone: 'danger' }, { at: 0.5, op: 'le', tone: 'warn' }],
  'ship.shield': [{ at: 0.25, op: 'le', tone: 'warn' }],
  'ship.fuel.hydrogen': [{ at: 0.1, op: 'le', tone: 'danger' }, { at: 0.2, op: 'le', tone: 'warn' }],
  'ship.fuel.quantum': [{ at: 0.2, op: 'le', tone: 'warn' }],
  'ship.boost': [{ at: 0.25, op: 'le', tone: 'warn' }],
  'ship.g': [{ at: 9, op: 'ge', tone: 'danger' }],
  'actor.health': [{ at: 0.3, op: 'le', tone: 'danger' }, { at: 0.5, op: 'le', tone: 'warn' }],
  'actor.oxygen': [{ at: 0.25, op: 'le', tone: 'danger' }],
  'actor.food': [{ at: 0.1, op: 'le', tone: 'danger' }, { at: 0.25, op: 'le', tone: 'warn' }],
  'actor.drink': [{ at: 0.1, op: 'le', tone: 'danger' }, { at: 0.25, op: 'le', tone: 'warn' }],
  'actor.heart_rate': [{ at: 160, op: 'ge', tone: 'warn' }],
  'actor.body_temperature': [{ at: 34, op: 'le', tone: 'danger' }, { at: 35, op: 'le', tone: 'warn' }, { at: 40, op: 'ge', tone: 'danger' }, { at: 39, op: 'ge', tone: 'warn' }],
};

/** Every (signal, tones) a built-in panel draws, in every shape and every case. */
function toned(): { where: string; signal: string; tones: ToneRule[] }[] {
  const out: { where: string; signal: string; tones: ToneRule[] }[] = [];
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
    const lists: [string, readonly Element[]][] = [['', p.elements], ...SHAPES.flatMap((s) => (p.shapes?.[s] ? [[s, p.shapes[s]!.elements] as [string, readonly Element[]]] : []))];
    for (const [shape, els] of lists)
      walk(els, shape, (e, path) => {
        const add = (signal: unknown, tones: unknown) => typeof signal === 'string' && Array.isArray(tones) && tones.length && out.push({ where: `${id} ${path}`, signal, tones: tones as ToneRule[] });
        add((e as { signal?: unknown }).signal, (e as { tones?: unknown }).tones);
        if (e.kind === 'levels') for (const i of e.items) add(i.signal, i.tones);
      });
  }
  return out;
}

const n = (v: number) => ({ t: 'number', v }) as const;

test('a colour starts at the limit of the alert rule for the same value, not a step before or after', () => {
  let checked = 0;
  for (const { where, signal, tones } of toned()) {
    const rules = RULES[signal];
    if (!rules) continue;
    const def = signalDef(signal);
    const step = def?.kind.t === 'number' ? (def.kind.step ?? 1) : 1;
    const tone = (v: number) => toneFor(n(v), tones, def);
    // A colour for the whole range (a switched-off state shown in one colour) is no limit.
    const span = signal.startsWith('actor.') || signal.startsWith('ship.') ? [rules[0]!.at - 50 * step, rules[0]!.at + 50 * step] : [];
    if (span.length && tone(span[0]!) === tone(span[1]!)) continue;
    for (const r of rules) {
      const past = r.op === 'le' ? r.at + step : r.at - step;
      assert.equal(tone(r.at), r.tone, `${where} ${signal} at ${r.at}`);
      assert.notEqual(tone(Math.round(past * 1000) / 1000), r.tone, `${where} ${signal} at ${past}`);
    }
    checked++;
  }
  assert.ok(checked >= 30, `${checked} checked`);
});

test('a ship without a quantum drive, or parked with the engines off, is no red ring', async () => {
  const { elementsFor } = await import('../src/lib/designer/panel.ts');
  for (const id of ['builtin-reserve-rings', 'builtin-reserve-bars']) {
    const parked = { 'control.power.main': 'OFF', 'ship.fuel.hydrogen': 0, 'ship.fuel.quantum': 0 };
    const levels = elementsFor(BUILTIN_PANELS[id]!, parked).find((e) => e.kind === 'levels');
    assert.ok(levels && levels.kind === 'levels', id);
    for (const s of ['ship.fuel.hydrogen', 'ship.fuel.quantum']) {
      const item = levels.items.find((i) => i.signal === s)!;
      assert.equal(toneFor(n(0), item.tones, signalDef(s)), 'dim', `${id} ${s}`);
    }
    // Flying with the main power on, an empty hydrogen tank is red.
    const flying = elementsFor(BUILTIN_PANELS[id]!, { 'control.power.main': 'ON', 'ship.fuel.hydrogen': 0 }).find((e) => e.kind === 'levels');
    assert.ok(flying && flying.kind === 'levels');
    assert.equal(toneFor(n(0), flying.items.find((i) => i.signal === 'ship.fuel.hydrogen')!.tones, signalDef('ship.fuel.hydrogen')), 'danger', id);
  }
});

test('Jump check puts the fuel up front from the quantum_low limit on, not for a ship without a drive', async () => {
  const { elementsFor } = await import('../src/lib/designer/panel.ts');
  const big = (fuel: number) => elementsFor(BUILTIN_PANELS['builtin-jump-check']!, { 'ship.fuel.quantum': fuel }).some((e) => e.kind === 'readout' && e.signal === 'ship.fuel.quantum' && e.size === 'xl');
  assert.deepEqual([big(0.2), big(0.05), big(0.21), big(0)], [true, true, false, false]);
});
