// The Commodities screen's Mining tab: the samples' shapes, the list search, kind filter and
// sort, the place sort (most common or best quality first), labels, and the deep link
// (`?screen=mining` is the same screen on its second tab), on the Rust mock's samples.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parseSignature, pushRecent, RECENT_MAX, scanMatchText, airText, airTitle, bodyFacts, gravityText, gravityTitle, curveSource, difficultyInputs, filterMinerals, bestPicks, flyingFactor, flyingWords, kindLabel, patchChance, patchText, perPatchText, placeKey, placeName, placeWeights, powerText, quantumText, sortByColumn, rankPlaces, timesText, rangeText, scaleNote, shareText, sortMinerals, sortPlaces, trusted } from '../src/lib/mining.ts';
import { findNav, isCommoditiesScreen, isScreen, navItems } from '../src/lib/nav.ts';
import { currentId, stepId } from '../src/lib/commodities.ts';
import type { MineralDetail, MiningDirectory, MiningInfo, MiningPlace, MiningScan } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const list = samples.mining_list as MiningDirectory;
const rows = list.minerals;
const all = samples.mining_details_all as MineralDetail[];
const fix = (samples.mining_detail as MiningInfo).mineral!;

test('the samples: summaries in the list, every detail on its own, physics and lasers read', () => {
  assert.equal(list.state, 'ready');
  assert.equal((samples.mining_list_not_read as MiningDirectory).state, 'not-read');
  assert.ok(list.physics && list.lasers_read);
  assert.deepEqual(Object.keys(rows[0]!).sort(), ['best_high', 'best_high_uncertain', 'difficulty', 'has_override', 'id', 'kinds', 'name', 'places', 'refined', 'spots']);
  assert.ok(list.spawns_read && list.spots_read);
  assert.deepEqual(
    all.map((m) => m.id),
    rows.map((r) => r.id),
  );
  assert.equal(fix.id, 'ResourceType.Raw_Fixtanium');
  assert.equal(fix.commodity?.id, fix.id, 'links back to the Commodities row');
  assert.equal(fix.refined?.name, 'Fixtanium');
  assert.ok(fix.places.every((p) => p.rock_mass === null), 'rock mass is never made up');
  assert.deepEqual(
    list.lasers.map((l) => [l.size, l.max]),
    [
      [1, 3600],
      [2, 4200],
    ],
  );
});

test('search matches name, id and refined form; the kind chip narrows', () => {
  assert.deepEqual(
    filterMinerals(rows, 'fixtanium', '').map((r) => r.name),
    ['Fixtanium (Raw)'],
  );
  assert.deepEqual(
    filterMinerals(rows, '', 'vehicle').map((r) => r.name),
    ['Mockite (Ore)'],
  );
  assert.deepEqual(
    filterMinerals(rows, '', 'hand').map((r) => r.name),
    ['Stubbite'],
  );
  assert.equal(filterMinerals(rows, 'synthium', 'hand').length, 0);
  assert.equal(filterMinerals(rows, '', 'ship').length, 2);
  assert.equal(filterMinerals(null, '', '').length, 0);
});

test('minerals sort by name, or best quality first with unknown last', () => {
  assert.deepEqual(sortMinerals(rows, 'name'), rows);
  const q = sortMinerals(rows, 'quality');
  assert.equal(q[0]!.name, 'Fixtanium (Raw)');
  const highs = q.map((r) => r.best_high ?? -1);
  assert.deepEqual(
    highs,
    [...highs].sort((a, b) => b - a),
  );
  const unknown = { ...rows[0]!, id: 'x', name: 'Aaa', best_high: null };
  assert.equal(sortMinerals([unknown, ...rows], 'quality').at(-1)!.id, 'x');
  // An uncertain best share never outranks a certain one, however high.
  const shaky = { ...rows[0]!, id: 'y', name: 'Zzz', best_high: 0.99, best_high_uncertain: true };
  const ranked = sortMinerals([shaky, ...rows], 'quality');
  assert.ok(ranked.findIndex((r) => r.id === 'y') > ranked.findIndex((r) => r.best_high !== null && !r.best_high_uncertain));
  // The list helpers take minerals too.
  assert.equal(currentId(rows, null), rows[0]!.id);
  assert.equal(stepId(rows, rows[0]!.id, 1), rows[1]!.id);
});

test('places: most common as the backend sends them, best quality puts the override first', () => {
  assert.deepEqual(
    sortPlaces(fix.places, 'common').map((p) => p.location),
    ['StantonBelt_Aaron', 'Pyro1', 'Nyx1', 'Lagrange_B'],
  );
  const best = sortPlaces(fix.places, 'quality');
  assert.equal(best[0]!.location, 'Nyx1');
  assert.equal(best[0]!.quality.override_location, 'Nyx System');
  // Ties keep their common order; the Lagrange point (curve not known, scale ×0.79) goes after
  // every trusted place.
  assert.deepEqual(
    best.slice(1).map((p) => p.location),
    ['StantonBelt_Aaron', 'Pyro1', 'Lagrange_B'],
  );
  const lag = best.at(-1)!;
  assert.ok(!trusted(lag.quality));
  assert.equal(scaleNote(lag), 'quality scale ×0.79: effect not known, share may be lower');
  assert.equal(scaleNote(best[0]!), null);
  assert.match(curveSource(lag.quality), /^not known/);
  // Even a far higher share does not lift an untrusted row above a trusted one.
  const lifted = { ...lag, quality: { ...lag.quality, high: 0.99 } };
  assert.equal(sortPlaces([lifted, ...fix.places.filter((p) => p !== lag)], 'quality').at(-1)!.location, 'Lagrange_B');
  const blank: MiningPlace = { ...fix.places[0]!, location: 'Blank', quality: { range: { min: null, max: null, mean: null, stddev: null }, override_location: null, high: null, top: [], top_share: null } };
  assert.equal(sortPlaces([blank, ...fix.places], 'quality').at(-1)!.location, 'Blank');
  assert.deepEqual(sortPlaces(undefined, 'quality'), []);
});

test('labels: place, kind, curve source, difficulty inputs and numbers', () => {
  const nyx = fix.places.find((p) => p.location === 'Nyx1')!;
  assert.equal(placeName(nyx), 'Nyx I · Nyx');
  assert.equal(placeName({ place: 'Lagrange B', location: 'Lagrange_B', system: null }), 'Lagrange B');
  assert.equal(placeName({ place: '', location: 'Pyro5a', system: 'Pyro' }), 'Pyro5a · Pyro');
  assert.equal(curveSource(nyx.quality), 'Nyx System override');
  assert.equal(curveSource(fix.places[0]!.quality), 'same as base');
  assert.equal(rangeText(nyx.quality.range), '501–1000');
  assert.equal(rangeText(null), '–');
  assert.equal(kindLabel('vehicle'), 'ROC');
  assert.equal(kindLabel(null), '–');
  const d = nyx.difficulty!;
  assert.equal(d.grade, 'hard');
  assert.equal(difficultyInputs(d), 'resistance 0.9 · instability 900 · window thinness 2 → 6 of 6 points');
  assert.match(difficultyInputs({ ...d, window_thinness: null, missing: ['window thinness'], points: 4, max_points: 4 }), /not known: window thinness/);
  assert.equal(powerText(14790.4), '14,790');
  assert.equal(powerText(null), '–');
  assert.equal(shareText(10, 30), '10–30 %');
  assert.equal(shareText(null, null), '–');
});

test('the ship estimate says what it lacks; ROC and hand rocks follow from their kind', () => {
  const r = fix.places[0]!.recommendation;
  assert.equal(r.tool, 'ship');
  assert.ok(r.estimate);
  assert.match(r.reason, /Rock mass not known/);
  assert.match(r.formula ?? '', /1 − resistance/);
  assert.deepEqual(
    r.options.map((o) => [o.ship, o.laser_count, o.power]),
    [
      ['Prospector', 1, 3600],
      ['MOLE', 3, 12600],
    ],
  );
  const roc = all.find((m) => m.name === 'Mockite (Ore)')!.places[0]!.recommendation;
  assert.equal(roc.tool, 'roc');
  assert.ok(!roc.estimate && !roc.options.length);
});

test('Mining is its own sidebar entry and deep link onto the Commodities screen', () => {
  assert.ok(isScreen('mining'));
  assert.equal(findNav('mining').label, 'Mining');
  assert.ok(isCommoditiesScreen('mining') && isCommoditiesScreen('commodities'));
  assert.ok(!isCommoditiesScreen('shops'));
  const ids = navItems(false).map((i) => i.id);
  assert.equal(ids.indexOf('mining'), ids.indexOf('commodities') + 1, 'right after Commodities');
});

test('spawn weights compare places of one mining kind; no weight stays unknown', () => {
  const p = (location: string, kind: string | null, spawn_share: number | null) => ({ ...fix.places[0]!, location, kind, spawn_share });
  const places = [p('A', 'ship', 0.2), p('B', 'ship', 0.05), p('C', 'hand', 15), p('D', 'hand', null), p('E', null, 0)];
  const w = placeWeights(places);
  assert.deepEqual(
    places.map((x) => w.get(placeKey(x))),
    [1, 0.25, 1, null, null],
  );
  assert.equal(placeWeights(null).size, 0);
  assert.deepEqual([1, 0.5, 0.333, 0.001, null].map(timesText), ['most', '0.5×', '0.33×', '< 0.01×', '–']);
});

test('patch size and good rocks per patch; nothing without a patch size', () => {
  const patch = { min_size: 10, max_size: 25, mean_size: 18 };
  assert.equal(patchText(patch), '10–25');
  assert.equal(patchText({ min_size: 4, max_size: 4, mean_size: 4 }), '4');
  assert.equal(patchText(null), '–');
  assert.equal(perPatchText(0.1, patch), '≈ 1.8');
  assert.equal(perPatchText(0.004, patch), '≈ 0.07');
  assert.equal(perPatchText(0.0001, patch), '< 0.01');
  assert.equal(perPatchText(0.1, null), '–');
  assert.equal(perPatchText(null, patch), '–');
  assert.ok(Math.abs(patchChance(0.1, patch)! - (1 - 0.9 ** 18)) < 1e-12);
  assert.equal(patchChance(0.1, null), null);
});

test('the body of a place: air pressure in the column, size and gravity when opened', () => {
  // The mock: Hurston with air, Yela without, Pyro I with only its star map size, belts none.
  const places = all.flatMap((m) => m.places);
  const at = (location: string) => places.find((p) => p.location === location)!;
  const hurston = at('Stanton1').body_info!;
  assert.equal(airText(hurston), '0.9 atm');
  assert.match(airTitle(hurston), /read from the game files/i);
  assert.deepEqual(bodyFacts(hurston), ['radius 1,000 km', 'gravity 9.81 m/s²', 'air 0.9 atm at the surface', 'air up to 80 km', 'surface air density 0.98 kg/m³ (est.)', 'climb 7.1 km before quantum travel (est.)']);
  const yela = at('Stanton2c').body_info!;
  assert.equal(airText(yela), 'none');
  assert.deepEqual(bodyFacts(yela), ['radius 313 km', 'gravity 1.47 m/s²', 'no air', 'climb 2 km before quantum travel (est.)']);
  const pyro = at('Pyro1').body_info!;
  assert.equal(airText(pyro), '–');
  assert.deepEqual(bodyFacts(pyro), ['radius 280 km']);
  const belt = at('StantonBelt_Aaron');
  assert.equal(belt.body_info, null);
  assert.equal(airText(belt.body_info), '–');
  assert.match(airTitle(belt.body_info), /no planet or moon/);
  assert.deepEqual(bodyFacts(null), []);
  const thin = { ...hurston, pressure: 0.004 };
  assert.equal(airText(thin), '< 0.01 atm');
  assert.equal(bodyFacts({ ...hurston, gas_giant: true, radius: 5_000 })[0], 'gas giant');
  assert.equal(bodyFacts({ ...hurston, radius: 5_000 })[0], 'radius 5 km');
  // Gravity in g: one decimal, two below 0.2.
  assert.equal(gravityText(hurston), '1 g');
  assert.equal(gravityText(yela), '0.15 g');
  assert.equal(gravityText({ ...hurston, gravity: 3.53 }), '0.4 g');
  assert.equal(gravityText(pyro), '–');
  assert.equal(gravityText(null), '–');
  assert.match(gravityTitle(hurston), /9\.81 m\/s².*read from the game files/i);
  assert.match(gravityTitle(null), /no planet or moon/);
});

test('recommended places: good rocks for the search time, flying counts a little, unknowns unranked', () => {
  const base = fix.places[0]!;
  const quality = { ...base.quality, high: 0.1, full_scale: true, source: 'base' as const };
  const body = (pressure: number, g: number) => ({ radius: 1, gravity: g * 9.81, pressure, atmosphere_height: 1, surface_density: null, quantum_altitude: null, gas_giant: false });
  const p = (location: string, over: Partial<MiningPlace>): MiningPlace => ({ ...base, location, kind: 'hand', spawn_share: 10, patch: { min_size: 10, max_size: 20, mean_size: 15 }, quality, body_info: null, ...over });
  const places = [
    p('Thick', { body_info: body(1.5, 1) }),
    p('Thin', { body_info: body(0.1, 0.3) }),
    p('ThinTwin', { body_info: body(0.1, 0.3) }),
    p('Half', { spawn_share: 5, body_info: body(0, 0) }),
    p('NoPatch', { patch: null }),
    p('Scaled', { quality: { ...quality, full_scale: false } }),
    p('Ship', { kind: 'ship' }),
  ];
  const r = rankPlaces(places);
  const rank = (l: string) => r.get(placeKey(places.find((x) => x.location === l)!))!;
  assert.deepEqual(['Thin', 'ThinTwin', 'Thick', 'Half'].map((l) => rank(l).rank), [1, 1, 2, 3], 'the same rocks: thin air first; half the patches loses to thick air');
  assert.equal(rank('NoPatch').rank, null);
  assert.match(rank('NoPatch').missing!, /patch size/);
  assert.match(rank('Scaled').missing!, /quality scale/);
  assert.equal(rank('Ship').rank, 1, 'ranked within its own kind');
  assert.deepEqual(
    sortPlaces(places, 'recommended').map((x) => x.location),
    ['Thin', 'ThinTwin', 'Thick', 'Half', 'NoPatch', 'Scaled', 'Ship'],
  );
  assert.equal(flyingFactor(null), 1);
  assert.ok(flyingFactor(body(9, 9)) > 0.6, 'the deduction is capped');
  assert.deepEqual(flyingWords(body(0.1, 0.3)), ['thin air', 'low gravity']);
  assert.deepEqual(flyingWords(body(0, 1)), ['no air', 'high gravity']);
  assert.deepEqual(flyingWords(body(0.6, 0.6)), []);
  const picks = bestPicks(places);
  assert.equal(picks.length, 1, 'the ship kind has one place: no pick');
  assert.deepEqual(picks[0]!.places.map((x) => x.location), ['Thin', 'ThinTwin']);
  assert.deepEqual(picks[0]!.flying, ['thin air', 'low gravity']);
});

test('one column sorts the places; unknown values last both ways; ties keep the given order', () => {
  const base = fix.places[0]!;
  const body = (pressure: number | null) => (pressure === null ? null : { radius: 1, gravity: 9.81, pressure, atmosphere_height: 1, surface_density: null, quantum_altitude: null, gas_giant: false });
  const p = (location: string, pressure: number | null, mean: number | null): MiningPlace => ({ ...base, location, place: location, system: null, body_info: body(pressure), patch: mean === null ? null : { min_size: 1, max_size: mean, mean_size: mean } });
  const places = [p('B', 0.9, 4), p('A', 0.1, 18), p('C', null, null), p('D', 0.1, 4)];
  const order = (...a: Parameters<typeof sortByColumn>) => sortByColumn(...a).map((x) => x.location);
  assert.deepEqual(order(places, 'air', 'asc'), ['A', 'D', 'B', 'C']);
  assert.deepEqual(order(places, 'air', 'desc'), ['B', 'A', 'D', 'C']);
  assert.deepEqual(order(places, 'patch', 'desc'), ['A', 'B', 'D', 'C']);
  assert.deepEqual(order(places, 'name', 'asc'), ['A', 'B', 'C', 'D']);
  assert.deepEqual(order(places, 'name', 'desc'), ['D', 'C', 'B', 'A']);
});

test('climb to quantum: text, words, and a long climb counts a little against a place', () => {
  const b = (quantum_altitude: number | null) => ({ radius: 1, gravity: 0, pressure: 0, atmosphere_height: 1, surface_density: null, quantum_altitude, gas_giant: false });
  assert.equal(quantumText(b(2000)), '2 km');
  assert.equal(quantumText(b(7125)), '7.1 km');
  assert.equal(quantumText(b(117271)), '117 km');
  assert.equal(quantumText(b(null)), '–');
  assert.equal(quantumText(null), '–');
  assert.deepEqual(flyingWords(b(2000)), ['no air', 'low gravity', 'short climb to quantum']);
  assert.ok(flyingWords(b(7125)).includes('long climb to quantum'));
  assert.equal(flyingFactor(b(2000)), 1, 'the 2 km every body asks for costs nothing');
  assert.ok(flyingFactor(b(7125)) < 1 && flyingFactor(b(7125)) > flyingFactor(b(500_000)));
  assert.ok(Math.abs(flyingFactor(b(500_000)) - 0.9) < 1e-12, 'capped');
});

test('by place: a place lists the resources of the kind picked, and the search finds places or resources', async () => {
  const { filterPlaces } = await import('../src/lib/mining.ts');
  const ore = (name: string, kind: string) => ({ mineral: `id:${name}`, name, kind, tier: null, patch_share: null, rock_share: null, patch: null, high: null, high_trusted: false, max_percent: null });
  const places = [
    { key: 'Stanton1', place: 'Hurston', system: 'Stanton', body_info: null, ores: [ore('Quantainium', 'ship'), ore('Hadanite', 'hand')] },
    { key: 'Stanton2c', place: 'Yela', system: 'Stanton', body_info: null, ores: [ore('Aphorite', 'hand')] },
  ];
  assert.deepEqual(filterPlaces(places, '', '').map((p) => p.place), ['Hurston', 'Yela']);
  assert.deepEqual(filterPlaces(places, '', 'ship').map((p) => [p.place, p.ores.map((o) => o.name)]), [['Hurston', ['Quantainium']]]);
  assert.deepEqual(filterPlaces(places, 'aphorite', '').map((p) => p.place), ['Yela']);
  assert.deepEqual(filterPlaces(places, 'stanton hurston', '').map((p) => p.place), ['Hurston']);
  assert.deepEqual(filterPlaces(undefined, '', ''), []);
});

test('a planet-file place names the ground the rock is on most', async () => {
  const { groundText, groundList } = await import('../src/lib/mining.ts');
  const g = (ground: string, key: string, density: number | null) => ({ ground, key, density });
  assert.equal(groundText({ grounds: [g('granite', 'granite_02', 0.06), g('semi-arid', 'semi_arid_01', 0.02)] }), 'granite');
  // A tie names every top ground once: two granites are one word, two kinds are two.
  assert.equal(groundText({ grounds: [g('granite', 'granite_01', 0.0351), g('granite', 'granite_02', 0.0351)] }), 'granite');
  assert.equal(groundText({ grounds: [g('granite', 'granite_01', 0.03), g('limestone', 'limestone_02', 0.03), g('arid', 'arid_01', 0.01)] }), 'granite, limestone');
  assert.equal(groundText({ grounds: [g('arid', 'arid_01', null), g('balanced', 'balanced_01', null)] }), 'arid, balanced');
  assert.equal(groundText({ grounds: [] }), '');
  assert.equal(groundText({}), '');
  assert.equal(groundList({ grounds: [g('granite', 'granite_02', 0.06), g('arid', 'arid_01', null)] }), 'granite (granite_02, density 0.06) · arid (arid_01)');
});

test('signature lookup: what may be typed, the session list, and a match in words', () => {
  assert.deepEqual(['7170', ' 7,170 ', '7.170', '7 170', "1'000'000"].map(parseSignature), [7170, 7170, 7170, 7170, 1_000_000]);
  assert.deepEqual(['', '0', '-5', '7,17', '71.5', '1e4', 'abc', '1000001'].map(parseSignature), Array(8).fill(null));
  assert.deepEqual(pushRecent([3, 2, 1], 2), [2, 3, 1], 'once each, the newest first');
  assert.equal(pushRecent([1, 2, 3, 4, 5, 6], 7).length, RECENT_MAX);

  const scans = samples.mining_scans as MiningScan[];
  const of = (n: number) => scans.find((s) => s.signature === n)!;
  const one = of(3900);
  assert.ok(one.exact && one.matches.length === 1);
  assert.deepEqual(scanMatchText(one.matches[0]!), { count: '1 ×', rock: 'Fixtanium (Raw)', sum: '1 × 3,900 = 3,900', off: '', holds: 'Synthium, Fixtanium' });
  assert.equal(of(8400).matches[0]!.rocks, 2, 'a cluster is a count of one rock');
  assert.deepEqual(of(54600).matches.map((m) => m.rocks), [13, 14], 'two readings, the fewest rocks first');
  const near = of(4000);
  assert.equal(near.exact, false);
  const offs = near.matches.map((m) => Math.abs(m.off!));
  assert.deepEqual(offs, [...offs].sort((a, b) => a - b), 'the nearest first');
  assert.equal(scanMatchText(near.matches[0]!).off, 'off by 100');
  assert.equal(scanMatchText({ ...near.matches[0]!, names: [], more_names: 0, holds: ['A', 'B'], more_holds: 3 }).holds, 'A, B +3 more');
});
