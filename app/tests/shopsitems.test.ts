// The Shops screen's Items mode: one row per shop offer, the search over item / shop / place /
// system, the deal and category filters, the sort, best-price marks, the per-item comparison,
// highlighting and the windowed table with one open row. On the Rust mock's samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  ariaSort,
  bestMarks,
  categoryChips,
  compareItem,
  dealCounts,
  dealOk,
  highlightParts,
  itemCount,
  mapLimit,
  offerKey,
  offerRows,
  offerWindow,
  priceAgeText,
  searchOffers,
  shopIds,
  sortOffers,
} from '../src/lib/shops.ts';
import type { ShopDirectory, ShopItems } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const dir = samples.shop_inventory as ShopDirectory;
const all = samples.shop_items_all as ShopItems[];
const rows = offerRows(all);

test('every shop row becomes one offer with its shop and place', () => {
  const n = all.reduce((k, s) => k + s.items.length, 0);
  assert.equal(rows.length, n);
  assert.equal(new Set(rows.map((r) => r.id)).size, n);
  const r = rows.find((x) => x.shop === 'Levski Admin');
  assert.ok(r);
  assert.equal(r.system, 'Nyx');
  assert.equal(r.not_on_live, true);
  assert.equal(offerRows([null, undefined, { ...all[0], shop: null }]).length, 0);
});

test('the item key is the class name when linked, else the UEX name', () => {
  assert.equal(offerKey({ name: 'Viper Rifle', record: null }), 'uex:viper rifle');
  assert.equal(offerKey({ name: 'Viper Rifle', record: { guid: 'g', class_name: 'cls_viper' } }), 'cls_viper');
});

test('one search matches item, shop, place and system words', () => {
  const viper = searchOffers(rows, 'viper', '');
  assert.ok(viper.length > 0 && viper.every((r) => r.name.toLowerCase().includes('viper')));
  const grim = searchOffers(rows, 'grim hex', '');
  assert.ok(grim.length > 0 && grim.every((r) => r.location.includes('Grim HEX')));
  const pyro = searchOffers(rows, 'pyro', '');
  assert.ok(pyro.length > 0 && pyro.every((r) => r.system === 'Pyro'));
  assert.deepEqual(searchOffers(rows, 'zzzq', ''), []);
  assert.equal(searchOffers(rows, '', '').length, rows.length);
  const inStanton = searchOffers(rows, 'viper', 'Stanton');
  assert.ok(inStanton.length < viper.length && inStanton.every((r) => r.system === 'Stanton'));
});

test('deal counts and filter: all, to buy (a buy price), to sell (the shop pays)', () => {
  const c = dealCounts(rows);
  assert.equal(c.all, rows.length);
  assert.equal(c.buy, rows.filter((r) => r.price_buy !== null).length);
  assert.equal(c.sell, rows.filter((r) => r.price_sell !== null).length);
  assert.ok(c.sell > 0 && c.sell < c.all);
  const r = rows.find((x) => x.price_sell === null && x.price_buy !== null);
  assert.ok(r);
  assert.equal(dealOk(r, 'all'), true);
  assert.equal(dealOk(r, 'buy'), true);
  assert.equal(dealOk(r, 'sell'), false);
});

test('category chips count offers', () => {
  const chips = categoryChips(searchOffers(rows, 'viper', ''));
  assert.deepEqual(
    chips.map((c) => c.category),
    ['fps-weapons', 'fps-attachments'],
  );
});

test('sort by item: A to Z, one item together, best offer first', () => {
  const s = sortOffers(rows, 'item', 1, 'all');
  for (let i = 1; i < s.length; i++) assert.ok(s[i - 1].name.localeCompare(s[i].name, 'en', { sensitivity: 'base' }) <= 0);
  const chaff = s.filter((r) => r.name === 'Chaff Launcher');
  assert.ok(chaff.length >= 2);
  for (let i = 1; i < chaff.length; i++) assert.ok((chaff[i - 1].price_buy ?? Infinity) <= (chaff[i].price_buy ?? Infinity));
  const sell = sortOffers(rows, 'item', 1, 'sell').filter((r) => r.name === 'Chaff Launcher');
  assert.ok(sell[0].price_sell !== null);
  const rev = sortOffers(rows, 'item', -1, 'all');
  assert.ok(rev[0].name.localeCompare(rev[rev.length - 1].name) > 0);
});

test('sort by price keeps missing prices last both ways; updated newest first', () => {
  for (const dir of [1, -1] as const) {
    const s = sortOffers(rows, 'sell', dir, 'all');
    const firstNull = s.findIndex((r) => r.price_sell === null);
    assert.ok(firstNull > 0);
    assert.ok(s.slice(firstNull).every((r) => r.price_sell === null));
  }
  const pays = sortOffers(rows, 'sell', 1, 'all');
  assert.ok((pays[0].price_sell ?? 0) >= (pays[1].price_sell ?? 0));
  const buy = sortOffers(rows, 'buy', 1, 'all');
  assert.ok((buy[0].price_buy ?? 0) <= (buy[1].price_buy ?? 0));
  const upd = sortOffers(rows, 'updated', 1, 'all');
  assert.ok((upd[0].updated ?? '') >= (upd[upd.length - 1].updated ?? ''));
  const place = sortOffers(rows, 'place', 1, 'all');
  assert.equal(place[0].system, 'Nyx');
});

test('aria-sort follows each column natural order', () => {
  assert.equal(ariaSort('item', 'item', 1), 'ascending');
  assert.equal(ariaSort('item', 'item', -1), 'descending');
  assert.equal(ariaSort('sell', 'sell', 1), 'descending');
  assert.equal(ariaSort('updated', 'updated', -1), 'ascending');
  assert.equal(ariaSort('shop', 'item', 1), 'none');
});

test('cheapest and pays-most marks need two shops quoting the item', () => {
  const { cheapest, paysMost } = bestMarks(rows);
  const levski = rows.filter((r) => r.shop === 'Cafe Lorville');
  // Café items are also sold at Levski: the same price ties, both are marked.
  const fizz = rows.filter((r) => r.name === 'Fizz Can');
  assert.equal(fizz.length, 2);
  assert.ok(fizz.every((r) => cheapest.has(r.id)));
  assert.ok(levski.length > 0);
  const chaff = rows.filter((r) => r.name === 'Chaff Launcher');
  const min = Math.min(...chaff.map((r) => r.price_buy ?? Infinity));
  assert.deepEqual(
    chaff.filter((r) => cheapest.has(r.id)).map((r) => r.price_buy),
    [min],
  );
  // SYN-9 is sold by one shop only: no mark.
  const syn = rows.filter((r) => r.name === 'SYN-9 Repeater');
  assert.equal(syn.length, 1);
  assert.ok(!cheapest.has(syn[0].id));
  // Only one shop pays for Chaff Launcher: no "pays most".
  assert.ok(chaff.every((r) => !paysMost.has(r.id)));
});

test('compare one item: buy cheapest first, sell best first, the saving', () => {
  const key = rows.find((r) => r.name === 'Viper Rifle')!.key;
  const c = compareItem(rows, key);
  assert.equal(c.buy.length, 3);
  assert.ok(c.buy[0].price_buy! <= c.buy[1].price_buy! && c.buy[1].price_buy! <= c.buy[2].price_buy!);
  assert.equal(c.saving, c.buy[2].price_buy! - c.buy[0].price_buy!);
  assert.equal(c.sell.length, 0);
  const one = compareItem(rows, rows.find((r) => r.name === 'SYN-9 Repeater')!.key);
  assert.equal(one.saving, null);
  assert.equal(itemCount(rows.filter((r) => r.name.startsWith('Viper'))), 2);
});

test('highlight marks every query word, case-insensitive', () => {
  assert.deepEqual(highlightParts('Viper Rifle', 'vip'), [
    { text: 'Vip', hit: true },
    { text: 'er Rifle', hit: false },
  ]);
  assert.deepEqual(highlightParts('Grim HEX, Yela', 'grim hex'), [
    { text: 'Grim', hit: true },
    { text: ' ', hit: false },
    { text: 'HEX', hit: true },
    { text: ', Yela', hit: false },
  ]);
  assert.deepEqual(highlightParts('abc', ''), [{ text: 'abc', hit: false }]);
});

test('the window with no open row is a plain window with spacers', () => {
  assert.deepEqual(offerWindow(0, 400, 40, 1000, -1, 0, 5), { first: 0, end: 16, before: 0, after: 984 * 40 });
  assert.deepEqual(offerWindow(4000, 400, 40, 1000, -1, 0, 5), { first: 95, end: 116, before: 95 * 40, after: 884 * 40 });
  assert.deepEqual(offerWindow(0, 400, 40, 0), { first: 0, end: 0, before: 0, after: 0 });
});

test('an open row adds its detail height inside the window or to a spacer', () => {
  // Open row 2 with 200px detail, in view: the detail is drawn, not in a spacer.
  const w = offerWindow(0, 400, 40, 100, 2, 200, 0);
  assert.equal(w.before, 0);
  assert.equal(w.first, 0);
  // rows 0..2 (120px), detail 200px, then rows 3..4 fill to 400 -> end 5 (+1 for a partial row)
  assert.equal(w.end, 6);
  assert.equal(w.after, (100 - 6) * 40);
  // Scrolled past the open row: the detail is in the top spacer.
  const past = offerWindow(2000, 400, 40, 100, 2, 200, 0);
  assert.equal(past.first, 45);
  assert.equal(past.before, 45 * 40 + 200);
  // Open row below the window: the detail is in the bottom spacer.
  const below = offerWindow(0, 400, 40, 100, 80, 200, 0);
  assert.equal(below.after, (100 - below.end) * 40 + 200);
  // Total height is kept.
  for (const [x, open] of [
    [w, 2],
    [past, 2],
    [below, 80],
  ] as const) {
    const drawn = x.first <= open && open < x.end ? 200 : 0;
    assert.equal(x.before + (x.end - x.first) * 40 + drawn + x.after, 100 * 40 + 200);
  }
});

test('mapLimit keeps order and the limit', async () => {
  let live = 0;
  let peak = 0;
  const out = await mapLimit([1, 2, 3, 4, 5, 6, 7], 3, async (n) => {
    live++;
    peak = Math.max(peak, live);
    await new Promise((r) => setTimeout(r, 2));
    live--;
    return n * 2;
  });
  assert.deepEqual(out, [2, 4, 6, 8, 10, 12, 14]);
  assert.ok(peak <= 3);
  assert.deepEqual(await mapLimit([], 4, async () => 1), []);
});

test('every shop id of the directory; the price age line', () => {
  assert.equal(shopIds(dir).length, dir.shop_count);
  assert.deepEqual(shopIds(null), []);
  const now = new Date('2026-11-22T10:00:00Z');
  assert.equal(priceAgeText('2026-11-21T05:30:43Z', now), 'Prices from 21 Nov');
  assert.equal(priceAgeText(null, now), null);
});
