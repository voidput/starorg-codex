// Wikelo trade plan: totals with picks, saved marks, windowed list (src/lib/wikelo.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  MARKS_PREFIX,
  amountShort,
  choose,
  chosenOf,
  cleanMarks,
  copyText,
  groupTrades,
  listLayout,
  listWindow,
  loadMarks,
  markSpace,
  recipeSig,
  revealItem,
  saveMarks,
  shortNames,
  tradePlan,
} from '../src/lib/wikelo.ts';
import samples from '../src/lib/contract/samples.gen.json' with { type: 'json' };
import type { WikeloDetail, WikeloList, WikeloNeed } from '../src/lib/contract/types.ts';

const list = samples.wikelo_list as unknown as WikeloList;
const detail = samples.wikelo_detail as unknown as WikeloDetail;
const hands = detail.trade!.hand_ins;
const LATTICE = 'h1.p1';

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

test('shared leading words are dropped from hand-in names', () => {
  assert.deepEqual(shortNames(['Metamaterial Test #173', 'Metamaterial Test #188']), ['#173', '#188']);
  assert.deepEqual(shortNames(['Pouchweed']), ['Pouchweed']);
  assert.deepEqual(shortNames(['Test A', 'Test']), ['Test A', 'Test']);
  assert.deepEqual(shortNames(['Same', 'Same']), ['Same', 'Same']);
});

test('the Tiburon plan sums raw materials in recipe order, with the first option picked', () => {
  const p = tradePlan(hands, {});
  assert.deepEqual(
    p.rows.map((r) => `${amountShort(r)} ${r.name}`),
    ['110 SCU Savrilium', '88 SCU Widow', '44 × Pouchweed', '11 × Carinite (Pure)', '44 SCU Elespo'],
  );
  assert.equal(p.rows[0].min_quality, 600);
  assert.deepEqual(p.rows[0].uses, ['#173 · substrate']);
  assert.equal(p.rows[4].picked, true);
  assert.equal(p.rows[0].picked, false);
  assert.equal(p.crafts, 22);
  assert.equal(p.seconds, 1540);
  assert.equal(p.crafted, true);
  assert.equal(p.choices.length, 1);
  assert.equal(p.choices[0].id, LATTICE);
  assert.equal(p.choices[0].owner, 'Metamaterial Test #188');
  assert.deepEqual(p.choices[0].chosen, [0]);
});

test('a pick swaps the option in the totals', () => {
  const p = tradePlan(hands, { [LATTICE]: [1] });
  assert.equal(p.rows.at(-1)!.name, 'Valakkar Fang (Apex)');
  assert.ok(!p.rows.some((r) => r.name === 'Elespo'));
  // out-of-range picks fall back to the first option
  assert.equal(tradePlan(hands, { [LATTICE]: [7] }).rows.at(-1)!.name, 'Elespo');
});

test('choosing: one-of swaps, N-of drops the oldest, a picked option stays', () => {
  assert.deepEqual(choose([0], 1, 1), [1]);
  assert.deepEqual(choose([0, 1], 2, 2), [1, 2]);
  const same = [0];
  assert.equal(choose(same, 1, 0), same);
  assert.deepEqual(chosenOf({}, 'x', 2, 3), [0, 1]);
  assert.deepEqual(chosenOf({ x: [2, 2] }, 'x', 2, 3), [0, 1]);
});

test('the same material from two hand-ins is one row, summed, with the higher quality', () => {
  const leaf = (amount: number, q: number | null): WikeloNeed => ({ key: 'Ore', name: 'Ore', amount, unit: 'SCU', min_quality: q, recipe: null });
  const made = (name: string, ore: WikeloNeed): WikeloNeed => ({
    key: name,
    name,
    amount: 1,
    unit: 'x',
    min_quality: null,
    recipe: { blueprint: name, crafts: 1, seconds: 60, parts: [{ label: 'CORE', pick: 1, options: [ore] }], more_tiers: false, other_blueprints: 0 },
  });
  const p = tradePlan([made('Widget A', leaf(2, 300)), made('Widget B', leaf(3, 500))], {});
  assert.equal(p.rows.length, 1);
  assert.equal(p.rows[0].amount, 5);
  assert.equal(p.rows[0].min_quality, 500);
  assert.deepEqual(p.rows[0].uses, ['A · core', 'B · core']);
  const plain = tradePlan([leaf(2, null)], {});
  assert.deepEqual(plain.rows[0].uses, ['hand in as is']);
  assert.equal(plain.crafted, false);
});

test('marks are saved per trade and come back only for the same recipe', () => {
  const { m, s } = mem();
  const sig = recipeSig(hands);
  saveMarks(s, 't-tib', sig, { picks: { [LATTICE]: [1] }, got: ['Savrilium|SCU'] });
  assert.ok(m.has(MARKS_PREFIX + 't-tib'));
  assert.deepEqual(loadMarks(s, 't-tib', sig, hands), { picks: { [LATTICE]: [1] }, got: ['Savrilium|SCU'] });
  // a changed recipe resets the trade's marks
  const changed = structuredClone(hands);
  changed[0].recipe!.parts[0].options[0].amount = 120;
  assert.notEqual(recipeSig(changed), sig);
  assert.deepEqual(loadMarks(s, 't-tib', recipeSig(changed), changed), { picks: {}, got: [] });
  // nothing marked: the key is removed
  saveMarks(s, 't-tib', sig, { picks: {}, got: [] });
  assert.ok(!m.has(MARKS_PREFIX + 't-tib'));
});

test('odd, foreign or blocked storage gives no marks and never throws', () => {
  const sig = recipeSig(hands);
  assert.deepEqual(cleanMarks(null, sig, hands), { picks: {}, got: [] });
  assert.deepEqual(cleanMarks('x', sig, hands), { picks: {}, got: [] });
  assert.deepEqual(
    cleanMarks({ sig, picks: { [LATTICE]: [5], 'h9.p0': [0], 'h0.p0': [0] }, got: ['Nope|x', 'Widow|SCU', 4, 'Widow|SCU', 'carryable_tbo_creature_trophy_vlkapexfang|x'] }, sig, hands),
    { picks: {}, got: ['Widow|SCU', 'carryable_tbo_creature_trophy_vlkapexfang|x'] },
  );
  const { m, s } = mem();
  m.set(MARKS_PREFIX + 't-tib', '{not json');
  assert.deepEqual(loadMarks(s, 't-tib', sig, hands), { picks: {}, got: [] });
  assert.deepEqual(loadMarks(blocked, 't-tib', sig, hands), { picks: {}, got: [] });
  assert.deepEqual(loadMarks(null, 't-tib', sig, hands), { picks: {}, got: [] });
  assert.doesNotThrow(() => saveMarks(blocked, 't-tib', sig, { picks: {}, got: ['Widow|SCU'] }));
  assert.equal(markSpace(hands).slots.size, 1);
});

test('the copied list names every material with its amount', () => {
  const p = tradePlan(hands, {});
  const text = copyText('Aegis Tiburon Wikelo War Special', p.rows);
  assert.equal(text.split('\n')[0], 'Wikelo: Aegis Tiburon Wikelo War Special');
  assert.equal(text.split('\n')[1], '- 110 SCU Savrilium (quality 600+)');
});

test('the windowed list places headers and rows and draws only what is in view', () => {
  const { items, total } = listLayout(groupTrades(list.trades), 30, 54);
  assert.equal(items[0].kind, 'head');
  assert.equal(items[1].top, 30);
  assert.equal(total, 30 + 54 * list.trades.length);
  const many = Array.from({ length: 1000 }, (_, i) => ({ top: i * 50, height: 50 }));
  assert.deepEqual(listWindow(many, 0, 200, 2), { first: 0, end: 7 });
  assert.deepEqual(listWindow(many, 5000, 200, 2), { first: 98, end: 107 });
  assert.deepEqual(listWindow([], 0, 200), { first: 0, end: 0 });
  assert.equal(revealItem({ top: 100, height: 50 }, 0, 400), null);
  assert.equal(revealItem({ top: 500, height: 50 }, 0, 400), 150);
  assert.equal(revealItem({ top: 100, height: 50 }, 300, 400, 30), 70);
});

test('search words are marked in a name', async () => {
  const { markParts, tradeName } = await import('../src/lib/wikelo.ts');
  assert.deepEqual(markParts('Aegis Tiburon', 'tib'), [
    { text: 'Aegis ', hit: false },
    { text: 'Tib', hit: true },
    { text: 'uron', hit: false },
  ]);
  assert.deepEqual(markParts('Polaris', ''), [{ text: 'Polaris', hit: false }]);
  assert.equal(tradeName({ rewards: [], title: 'Vehicle Apollo Triage' }), 'Vehicle Apollo Triage');
});
