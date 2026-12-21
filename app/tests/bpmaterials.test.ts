// Blueprints Plan materials: which blueprints count, the sum, ticks and picks (src/lib/bpmaterials.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { PLAN_MARKS_MAX, PLAN_MARKS_PREFIX, loadPlanMarks, materialKeys, materialsText, planLoad, planMaterials, planPick, planTick, savePlanMarks } from '../src/lib/bpmaterials.ts';
import { mockMaterials } from '../src/lib/contract/mock-finder.ts';
import { amountShort, tradePlan } from '../src/lib/wikelo.ts';
import type { BlueprintCost, BlueprintFinder, BlueprintMaterials, BlueprintRow, WikeloDetail } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const finder: BlueprintFinder = samples.blueprint_finder;
const mats: BlueprintMaterials = samples.blueprint_materials;
const keyOf = (name: string) => finder.rows.find((r) => r.name === name && r.record !== null)!.key;
const costs = (...names: string[]): BlueprintCost[] => names.map((n) => mats.blueprints.find((b) => b.key === keyOf(n))!);

const mem = () => {
  const m = new Map<string, string>();
  return { m, s: { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) } };
};
const blocked = {
  getItem: (): string | null => {
    throw new Error('blocked');
  },
  setItem: () => {
    throw new Error('blocked');
  },
  removeItem: () => {
    throw new Error('blocked');
  },
};

test('owned blueprints and name rows are left out; each blueprint counts once, in list order', () => {
  const rows = finder.rows.slice(0, 6);
  const owned = (r: BlueprintRow) => r.name === rows[1].name;
  const nameRow: BlueprintRow = { ...rows[0], key: 'name:sample visor', record: null };
  const keys = materialKeys([...rows, nameRow, rows[2]], owned);
  assert.deepEqual(keys, rows.filter((r) => r.record !== null && !owned(r)).map((r) => r.key));
  assert.ok(!keys.includes('name:sample visor'));
});

test('the sum of one craft each: SCU first by name, then items; shared materials add up', () => {
  const { plan, counted, noRecipe } = planMaterials(costs('Synthetic Cooler S1', 'Synthetic Cooler S2', 'Synthetic Armor Core'), {});
  assert.equal(counted, 3);
  assert.deepEqual(noRecipe, []);
  assert.deepEqual(
    plan.rows.map((r) => `${amountShort(r)} ${r.name}`),
    ['0.08 SCU Aluminum', '0.75 SCU Copper', '1.5 SCU Iron', '2 × Synthetic Fibre'],
  );
  const copper = plan.rows.find((r) => r.name === 'Copper')!;
  // Grade A asks for quality 500+; the highest floor of the blueprints wins.
  assert.equal(copper.min_quality, 500);
  assert.deepEqual(copper.uses, ['Synthetic Cooler S1', 'Synthetic Cooler S2']);
  assert.equal(plan.seconds, 60 + 120 + 60);
});

test('a blueprint without a recipe is named apart, not summed', () => {
  const none: BlueprintCost = { key: 'name:x', need: null };
  const { counted, noRecipe, plan } = planMaterials([...costs('Synthetic Cooler S1'), none], {});
  assert.equal(counted, 1);
  assert.deepEqual(noRecipe, ['name:x']);
  assert.ok(!plan.rows.some((r) => r.uses.includes('hand in as is')));
  assert.equal(planMaterials([], {}).plan.rows.length, 0);
});

test('a choice slot follows its blueprint when the list changes; picking swaps the option', () => {
  const shield = keyOf('Sample Shield S1');
  const slot = `${shield}.p2`;
  const one = planMaterials(costs('Sample Shield S1'), {});
  assert.deepEqual(one.plan.choices.map((c) => [c.id, c.chosen]), [[slot, [0]]]);
  assert.ok(one.plan.rows.some((r) => r.name === 'Quartz' && r.picked));
  const picks = planPick(one.plan, {}, slot, 1)!;
  assert.deepEqual(picks, { [slot]: [1] });
  assert.equal(planPick(one.plan, {}, 'nope', 0), null);
  // Another blueprint in front: the pick still applies to the shield.
  const two = planMaterials(costs('Synthetic Cooler S1', 'Sample Shield S1'), picks);
  assert.ok(two.plan.rows.some((r) => r.name === 'Tin'));
  assert.ok(!two.plan.rows.some((r) => r.name === 'Quartz'));
});

test('ticks and picks are kept per channel and build; another build drops them', () => {
  const { m, s } = mem();
  savePlanMarks(s, 'i/LIVE', 'LIVE 1', { picks: { 'k.p2': [1] }, got: ['Iron|SCU'] });
  assert.deepEqual(loadPlanMarks(s, 'i/LIVE', 'LIVE 1'), { picks: { 'k.p2': [1] }, got: ['Iron|SCU'] });
  assert.deepEqual(loadPlanMarks(s, 'i/LIVE', 'LIVE 2'), { picks: {}, got: [] });
  assert.deepEqual(loadPlanMarks(s, 'i/PTU', 'LIVE 1'), { picks: {}, got: [] });
  savePlanMarks(s, 'i/LIVE', 'LIVE 1', { picks: {}, got: [] });
  assert.equal(m.size, 0);
});

test('saved marks are checked, capped, and survive blocked storage', () => {
  const { m, s } = mem();
  m.set(PLAN_MARKS_PREFIX + 'i/LIVE', JSON.stringify({ build: 'b', picks: { a: [0], b: [-1], c: 'x', d: [] }, got: ['x', 3, 'x'] }));
  assert.deepEqual(loadPlanMarks(s, 'i/LIVE', 'b'), { picks: { a: [0] }, got: ['x'] });
  m.set(PLAN_MARKS_PREFIX + 'i/LIVE', '{not json');
  assert.deepEqual(loadPlanMarks(s, 'i/LIVE', 'b'), { picks: {}, got: [] });
  const many = Array.from({ length: PLAN_MARKS_MAX + 5 }, (_, i) => `r${i}`);
  savePlanMarks(s, 'i/LIVE', 'b', { picks: {}, got: many });
  const kept = loadPlanMarks(s, 'i/LIVE', 'b').got;
  assert.equal(kept.length, PLAN_MARKS_MAX);
  assert.equal(kept.at(-1), many.at(-1));
  assert.doesNotThrow(() => savePlanMarks(blocked, 'i/LIVE', 'b', { picks: {}, got: ['x'] }));
  assert.deepEqual(loadPlanMarks(blocked, 'i/LIVE', 'b'), { picks: {}, got: [] });
  assert.deepEqual(loadPlanMarks(null, 'i/LIVE', 'b'), { picks: {}, got: [] });
});

test('ticking keeps the newest last; the list text names the count', () => {
  assert.deepEqual(planTick(['a', 'b'], 'a', true), ['b', 'a']);
  assert.deepEqual(planTick(['a', 'b'], 'a', false), ['b']);
  const { plan } = planMaterials(costs('Synthetic Cooler S1'), {});
  assert.equal(materialsText(1, plan.rows), 'Blueprint plan: materials for 1 blueprint\n- 0.25 SCU Copper (quality 500+)\n- 0.5 SCU Iron');
});

test('plan options only rename the slots and the "for" lines: the amounts are the trade sum', () => {
  // The default (Wikelo) output itself is pinned in wikeloplan.test.ts.
  const hands = (samples.wikelo_detail as WikeloDetail).trade!.hand_ins;
  const base = tradePlan(hands, {});
  const roots = hands.map((_, i) => `bp${i}`);
  const named = tradePlan(hands, { 'bp1.p1': [0] }, { roots, uses: hands.map(() => 'Listed') });
  const amounts = (p: typeof base) => p.rows.map((r) => [r.id, r.amount, r.unit, r.min_quality]);
  assert.deepEqual(amounts(named), amounts(base));
  assert.deepEqual(base.choices.map((c) => c.id), ['h1.p1']);
  assert.deepEqual(named.choices.map((c) => c.id), ['bp1.p1']);
  assert.deepEqual(base.rows[0].uses, ['#173 · substrate']);
  assert.deepEqual(named.rows.map((r) => r.uses), base.rows.map((r) => r.uses.map((u) => u.replace(/^#\d+/, 'Listed'))));
  assert.equal(named.seconds, base.seconds);
});

test("the loading state: an error shows for the list asked for now only; the channel's last sum stays", () => {
  const scope = 'i/LIVE';
  const a = `${scope}\nk1`;
  const b = `${scope}\nk1\nk2`;
  // First load: nothing yet, busy.
  assert.deepEqual(planLoad({ want: a, scope, dataFor: '', failedFor: null }), { keep: false, fresh: false, failed: false, busy: true });
  // A failed refresh: the old sum stays (dimmed) and the error shows; not busy.
  assert.deepEqual(planLoad({ want: b, scope, dataFor: a, failedFor: b }), { keep: true, fresh: false, failed: true, busy: false });
  // The list changes again: the older list's error is not shown, the new one loads.
  assert.deepEqual(planLoad({ want: `${b}\nk3`, scope, dataFor: a, failedFor: b }), { keep: true, fresh: false, failed: false, busy: true });
  // Another channel: neither the old sum nor the old error.
  const ptu = planLoad({ want: 'i/PTU\nk1', scope: 'i/PTU', dataFor: a, failedFor: a });
  assert.deepEqual(ptu, { keep: false, fresh: false, failed: false, busy: true });
  // An answer for the list on screen wins over an older error.
  assert.deepEqual(planLoad({ want: a, scope, dataFor: a, failedFor: a }), { keep: true, fresh: true, failed: false, busy: false });
  // A scope that is a prefix of another is not the same channel.
  assert.equal(planLoad({ want: 'i/LIVE\nk1', scope: 'i/LIVE', dataFor: 'i/LIVE2\nk1', failedFor: null }).keep, false);
});

test("the TS mock answers per channel: another channel's blueprint has no recipe, the build is the channel's", () => {
  const live = finder.rows.find((r) => r.record !== null && r.channels.length === 1 && r.channels[0] === 'LIVE')!;
  const both = finder.rows.find((r) => r.record !== null && r.channels.includes('LIVE') && r.channels.includes('PTU'))!;
  assert.ok(mats.blueprints.find((b) => b.key === live.key)?.need, 'the LIVE sample has a recipe for the LIVE-only blueprint');
  const ptu = mockMaterials(finder, mats, 'PTU', [live.key, both.key, 'name:x']);
  assert.equal(ptu.state, 'ready');
  assert.equal(ptu.build, 'PTU mock');
  assert.deepEqual(ptu.blueprints.map((b) => [b.key, b.need !== null]), [[live.key, false], [both.key, true], ['name:x', false]]);
  const onLive = mockMaterials(finder, mats, 'LIVE', [live.key]);
  assert.equal(onLive.build, 'LIVE mock');
  assert.ok(onLive.blueprints[0].need);
  // A channel without a catalogue reads as not read yet.
  assert.deepEqual(mockMaterials(finder, mats, 'HOTFIX', [both.key]), { state: 'missing', build: null, blueprints: [] });
});
