// The panel designer's rule shape (lib/designer/rules.ts; docs/plans/specs/v2-panel-designer.md
// 3.2), over the shared fixture fixtures/designer-rules.json that a Rust twin reads too.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { RULE_MAX_DEPTH, RULE_MAX_LEAVES, RULE_MAX_TEXT, SIGNAL_ID_MAX, evalRule, ruleSignals, validSignalId, validateRule, type Rule } from '../src/lib/designer/rules.ts';

interface Fixture {
  limits: { depth: number; leaves: number; text: number; signal_id: number };
  valid: { name: string; rule: unknown; rebuilt?: unknown; cases: { values: Record<string, unknown>; holds: boolean }[] }[];
  invalid: { name: string; rule: unknown }[];
}
const fx = JSON.parse(readFileSync(new URL('../../fixtures/designer-rules.json', import.meta.url), 'utf8')) as Fixture;

test('the fixture limits are the module limits', () => {
  assert.deepEqual(fx.limits, { depth: RULE_MAX_DEPTH, leaves: RULE_MAX_LEAVES, text: RULE_MAX_TEXT, signal_id: SIGNAL_ID_MAX });
});

test('fixture: every valid rule validates, rebuilds as stated and holds as stated', () => {
  for (const v of fx.valid) {
    const r = validateRule(v.rule);
    assert.ok(r.ok, `${v.name}: ${r.ok ? '' : r.error}`);
    if (!r.ok) continue;
    assert.deepEqual(r.rule, v.rebuilt ?? v.rule, v.name);
    for (const c of v.cases) assert.equal(evalRule(r.rule, c.values), c.holds, `${v.name} ${JSON.stringify(c.values)}`);
  }
});

test('fixture: every invalid rule is refused with a reason', () => {
  for (const v of fx.invalid) {
    const r = validateRule(v.rule);
    assert.equal(r.ok, false, v.name);
    if (!r.ok) assert.ok(r.error.length > 0, v.name);
  }
});

test('hostile: a rule 50 deep and one 5 000 deep are refused without a stack overflow', () => {
  for (const n of [50, 5000]) {
    let r: unknown = { signal: 'ship.speed', above: 1 };
    for (let i = 0; i < n; i++) r = { any: [r] };
    const out = validateRule(r);
    assert.equal(out.ok, false);
    if (!out.ok) assert.match(out.error, /deeper/);
  }
});

test('hostile: a group of 10 000 leaves is refused at once', () => {
  const r = { all: Array.from({ length: 10_000 }, () => ({ signal: 'ship.speed', above: 1 })) };
  const t = performance.now();
  assert.equal(validateRule(r).ok, false);
  assert.ok(performance.now() - t < 50);
});

test('hostile: prototype names and non-finite numbers', () => {
  assert.equal(validateRule(JSON.parse('{"__proto__": {"signal": "ship.speed", "above": 1}}')).ok, false);
  assert.equal(validateRule({ signal: 'ship.speed', above: Infinity }).ok, false);
  assert.equal(validateRule({ signal: 'ship.speed', above: NaN }).ok, false);
  const r = validateRule({ signal: 'ship.speed', above: 1 });
  assert.ok(r.ok);
  if (r.ok) {
    // Values from an object's prototype are never read.
    assert.equal(evalRule(r.rule, Object.create({ 'ship.speed': 5 })), false);
    assert.equal(evalRule(r.rule, { 'ship.speed': NaN }), false);
  }
});

test('signal ids: dotted lower-case words, at most 64 characters', () => {
  assert.ok(validSignalId('control.ifcs.g_safe'));
  assert.ok(!validSignalId('identity'));
  assert.ok(!validSignalId(`ship.${'a'.repeat(60)}`));
  assert.ok(!validSignalId(`ship.speed${String.fromCharCode(0x202e)}`));
  assert.ok(!validSignalId(42));
});

test('ruleSignals lists each id once, in order', () => {
  const r = validateRule({ any: [{ signal: 'b.x', is: 1 }, { all: [{ signal: 'a.y', above: 1 }, { signal: 'b.x', below: 9 }] }] });
  assert.ok(r.ok);
  assert.deepEqual(ruleSignals((r as { rule: Rule }).rule), ['b.x', 'a.y']);
});
