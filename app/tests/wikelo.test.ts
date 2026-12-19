// Wikelo screen wording (src/lib/wikelo.ts) and its samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { amountText, durationText, filterTrades, groupTrades, limitText, qty, repeatsName } from '../src/lib/wikelo.ts';
import samples from '../src/lib/contract/samples.gen.json' with { type: 'json' };
import type { WikeloDetail, WikeloList } from '../src/lib/contract/types.ts';

const list = samples.wikelo_list as unknown as WikeloList;
const detail = samples.wikelo_detail as unknown as WikeloDetail;

test('amounts read as SCU or a count, with the quality asked for', () => {
  assert.equal(amountText({ name: 'Savrilium', amount: 110, unit: 'SCU', min_quality: 600 }), '110 SCU Savrilium (quality 600+)');
  assert.equal(amountText({ name: 'Pouchweed', amount: 44, unit: 'x', min_quality: null }), '44 × Pouchweed');
  assert.equal(qty(1540), '1,540');
  assert.equal(qty(0.125), '0.13');
});

test('durations read in hours, minutes and seconds', () => {
  assert.equal(durationText(70), '1 min 10 s');
  assert.equal(durationText(1540), '25 min 40 s');
  assert.equal(durationText(3900), '1 h 5 min');
  assert.equal(durationText(45), '45 s');
});

test('the list searches every word and groups by what the trade gives', () => {
  assert.equal(list.state, 'ready');
  const tib = filterTrades(list.trades, 'tiburon');
  assert.deepEqual(tib.map((t) => t.title), ['Tiburon? You want?']);
  assert.deepEqual(filterTrades(list.trades, 'metamaterial 173').map((t) => t.title), ['Tiburon? You want?']);
  assert.equal(filterTrades(list.trades, 'nothing-like-this').length, 0);
  const groups = groupTrades(list.trades);
  assert.equal(groups[0].kind, 'ship');
  assert.ok(groups.every((g) => g.trades.length > 0));
  assert.equal(limitText(1), 'Once per player');
  assert.equal(limitText(null), '');
});

test('the Tiburon sample totals to raw materials', () => {
  const t = detail.trade!;
  assert.equal(t.summary.title, 'Tiburon? You want?');
  assert.deepEqual(t.totals.fixed.map(amountText), ['110 SCU Savrilium (quality 600+)', '88 SCU Widow', '11 × Carinite (Pure)', '44 × Pouchweed']);
  assert.equal(t.totals.choices[0].options.map(amountText).join(' | '), '44 SCU Elespo | 44 × Valakkar Fang (Apex)');
  assert.equal(durationText(t.totals.craft_seconds), '25 min 40 s');
});

test('a title that only repeats the reward name is not shown twice', () => {
  assert.equal(repeatsName('Vehicle Apollo Triage', 'Vehicle Apollo Triage'), true);
  assert.equal(repeatsName('Vehicles Polaris', 'Polaris'), true);
  assert.equal(repeatsName('Tiburon? You want?', 'Aegis Tiburon Wikelo War Special'), false);
  assert.equal(repeatsName('', 'Polaris'), true);
});
