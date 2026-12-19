// The commodity detail's layout helpers: fact tiles, which sections show, kiosk place text,
// price age and plain tier words, on the Rust mock's synthetic samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { detailPlan, factTiles, isMineable, kioskOption, kioskPlace, kioskShort, minedSummary, priceAge, priceAgeText, tierText } from '../src/lib/commodityDetail.ts';
import type { CommodityDetail } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const priced = samples.commodity_details_all_priced as CommodityDetail[];
const unpriced = samples.commodity_details_all as CommodityDetail[];
const byId = (all: CommodityDetail[], id: string) => {
  const c = all.find((x) => x.id === id);
  assert.ok(c, id);
  return structuredClone(c);
};

test('tierText: plain words for the hand and vehicle tiers', () => {
  assert.equal(tierText('FPSMineable'), 'Hand-mined');
  assert.equal(tierText('GroundVehicleMineable'), 'Vehicle-mined');
  assert.equal(tierText('Legendary'), 'Legendary');
  assert.equal(tierText(null), null);
});

test('kioskPlace: the system comes off the end once', () => {
  assert.deepEqual(kioskPlace({ location: 'Ruin Station, Terminus, Pyro', system: 'Pyro' }), { place: 'Ruin Station, Terminus', system: 'Pyro' });
  assert.deepEqual(kioskPlace({ location: 'Lorville, Hurston, Stanton', system: null }), { place: 'Lorville, Hurston', system: 'Stanton' });
  assert.deepEqual(kioskPlace({ location: 'Somewhere', system: 'Nyx' }), { place: 'Somewhere', system: 'Nyx' });
  assert.equal(kioskShort({ terminal: 'Guns Ruin', location: 'Ruin Station, Terminus, Pyro', system: 'Pyro' }), 'Guns Ruin · Pyro');
  assert.equal(kioskOption({ terminal: 'Guns Ruin', location: 'Ruin Station, Terminus, Pyro', system: 'Pyro', price: 10900, stale: true }), 'Guns Ruin · Pyro · 10,900 aUEC/SCU (old)');
});

test('priceAge: old after 14 days, today, unknown', () => {
  const now = new Date('2026-12-18T12:00:00Z');
  assert.deepEqual(priceAge('2026-11-21T09:00:00Z', now), { date: '21 Nov', days: 27, stale: true });
  assert.equal(priceAgeText('2026-11-21T09:00:00Z', now), '21 Nov (27 days old)');
  assert.equal(priceAgeText('2026-12-10T09:00:00Z', now), '10 Dec');
  assert.equal(priceAgeText('2026-12-18T09:00:00Z', now), 'today');
  assert.equal(priceAgeText('2025-12-10T09:00:00Z', now), '10 Dec 2025 (373 days old)');
  assert.equal(priceAge(null, now), null);
});

test('factTiles: a trade good gets sell, buy and profit', () => {
  const t = factTiles(byId(priced, 'ResourceType.Medical_Mocks'));
  assert.deepEqual(
    t.map((x) => x.key),
    ['sell', 'buy', 'profit', 'cargo'],
  );
  assert.equal(t[0]!.value, '2,010');
  assert.equal(t[1]!.value, '1,610');
  assert.equal(t[2]!.value, '+400');
  assert.equal(t[2]!.target, 'calc');
  assert.ok(t[2]!.sub.startsWith('24.8%'));
});

test('factTiles: a raw ore jumps to its mining places and opens its refined form', () => {
  const c = byId(priced, 'ResourceType.Raw_Fixtanium');
  const t = factTiles(c);
  assert.deepEqual(
    t.map((x) => x.key),
    ['sell', 'buy', 'quality', 'volatile', 'mined', 'form'],
  );
  const mined = t.find((x) => x.key === 'mined')!;
  assert.equal(mined.target, 'mined');
  assert.equal(mined.value, '4 places');
  assert.equal(mined.sub, 'Stanton, Pyro, Nyx, Lagrange');
  assert.equal(t.find((x) => x.key === 'buy')!.value, 'Not sold');
  assert.equal(t.find((x) => x.key === 'volatile')!.value, 'Explodes');
  assert.equal(t.find((x) => x.key === 'form')!.pick, 'ResourceType.Fixtanium');
  assert.equal(t.find((x) => x.key === 'quality')!.sub, 'rolls 501–1,000');
});

test('factTiles: no prices downloaded leaves the price tiles out; one fact is no row', () => {
  const ore = factTiles(byId(unpriced, 'ResourceType.Raw_Fixtanium'));
  assert.ok(!ore.some((x) => ['sell', 'buy', 'profit'].includes(x.key)));
  assert.ok(ore.some((x) => x.key === 'mined'));
  assert.deepEqual(factTiles(byId(priced, 'ResourceType.Testium_Gas')), []);
  assert.deepEqual(factTiles(byId(priced, 'ResourceType.Scrap')).map((x) => x.value), ['140', 'Not sold']);
  assert.deepEqual(factTiles(byId(priced, 'ResourceType.Bulk_Good_01')), []);
});

test('minedSummary: belts and spots, systems once', () => {
  assert.deepEqual(minedSummary(byId(priced, 'ResourceType.Stubbite')), { places: 2, systems: ['Nyx'] });
  assert.deepEqual(minedSummary({ mined: null }), { places: 0, systems: [] });
});

test('detailPlan: empty sections are hidden and named once', () => {
  const med = detailPlan(byId(priced, 'ResourceType.Medical_Mocks'));
  assert.equal(med.prices, 'table');
  assert.equal(med.cargo, true);
  assert.deepEqual(med.hidden, ['quality curve', 'mining place', 'refined or raw form', 'volatility']);
  assert.equal(med.nothing, false);

  const bulk = detailPlan(byId(priced, 'ResourceType.Bulk_Good_01'));
  assert.equal(bulk.prices, 'hidden');
  assert.equal(bulk.nothing, true);

  // Not downloaded: the price section stays with a way to get them.
  assert.equal(detailPlan(byId(unpriced, 'ResourceType.Bulk_Good_01')).prices, 'missing');
  assert.equal(detailPlan(byId(unpriced, 'ResourceType.Bulk_Good_01')).nothing, false);
});

test('detailPlan: a refined form points at its raw form instead of an empty mining section', () => {
  const p = detailPlan(byId(priced, 'ResourceType.Fixtanium'));
  assert.equal(p.refinedOnly, true);
  assert.equal(p.mined, 'none');
  assert.ok(!p.hidden.some((h) => h.startsWith('mining')));
  const notRead = byId(priced, 'ResourceType.Bulk_Good_01');
  notRead.mined = null;
  assert.ok(detailPlan(notRead).hidden.includes('mining places (mining data not read)'));
});

test('isMineable: a quality curve or a mining place', () => {
  assert.equal(isMineable(byId(priced, 'ResourceType.Stubbite')), true);
  assert.equal(isMineable(byId(priced, 'ResourceType.Fixtanium')), false);
  assert.equal(isMineable(byId(priced, 'ResourceType.Hydrogen')), false);
});
