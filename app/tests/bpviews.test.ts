// Blueprints page views (Table, Collection, Plan): the remembered view, ownership state and
// progress, the award badge, the one shared selection, sorting by column, the table's windowing
// around the expanded row, the Plan's neighbours and the search highlight. Synthetic data only
// (placeholder names). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEFAULT_PREFS, SORTS, earnScore, perRun, query, type FinderPrefs } from '../src/lib/bpfinder.ts';
import { routes } from '../src/lib/bpdetail.ts';
import {
  COLUMNS,
  VIEW_KEY,
  ariaSort,
  awardTag,
  chanceText,
  gapReveal,
  gapTop,
  gapWindow,
  highlight,
  keepSelection,
  listSummary,
  loadView,
  markable,
  ownState,
  ownersOf,
  parseView,
  pct,
  progress,
  relatives,
  relativesLabel,
  saveView,
  shownRoute,
  sortBy,
  sortLabel,
  stepKey,
  tallyText,
} from '../src/lib/bpviews.ts';
import type { BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintOwner, BlueprintRow } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const sample: BlueprintFinder = samples.blueprint_finder;
const LIVE = new Set(['LIVE']);
const P = (over: Partial<FinderPrefs> = {}): FinderPrefs => ({ ...DEFAULT_PREFS, ...over });
const names = (rows: { name: string }[]) => rows.map((r) => r.name);

const mission = (title: string, over: Partial<BlueprintMission> = {}): BlueprintMission => ({ title, record: title.replace(/ /g, '_'), generator: `gen_${title.replace(/ /g, '_')}`, factions: [], reputation: [], systems: [], kinds: [], requires: null, contracts: 1, ...over });
const earn = (m: number, over: Partial<BlueprintEarn> = {}): BlueprintEarn => ({ mission: m, award: 'chance', odds: '25%', variants: 1, pool: '4', pick: null, channels: ['LIVE'], ...over });
const owner = (character: string, channel = 'LIVE'): BlueprintOwner => ({ channel, character, sources: ['log'], acquired: '2026-01-01T00:00:00Z', marked: null, favorite: false, ambiguous: false });
const mk = (name: string, over: Partial<BlueprintRow> = {}): BlueprintRow => ({
  key: `bp_${name.toLowerCase().replace(/ /g, '_')}`,
  name,
  record: `BP_${name.replace(/ /g, '_')}`,
  kind: 'ship-component',
  type_label: 'Shield',
  class: null,
  manufacturer: null,
  manufacturer_name: null,
  size: null,
  grade: null,
  channels: ['LIVE'],
  candidates: [],
  owners: [],
  maybe: [],
  earn: [],
  earn_read: ['LIVE'],
  ...over,
});
const synth = (rows: BlueprintRow[], missions: BlueprintMission[]): BlueprintFinder => ({ ...sample, rows, missions });
const ANY = { ownerChans: LIVE, chars: [] as string[] };

test('the view is remembered per viewer; anything unknown or blocked reads as Table', () => {
  const m = new Map<string, string>();
  const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  assert.equal(loadView(store), 'table');
  saveView(store, 'plan');
  assert.equal(m.get(VIEW_KEY), 'plan');
  assert.equal(loadView(store), 'plan');
  assert.equal(parseView('grid'), 'table');
  const blocked = {
    getItem: () => {
      throw new Error('blocked');
    },
    setItem: () => {
      throw new Error('blocked');
    },
  };
  assert.equal(loadView(blocked), 'table');
  assert.doesNotThrow(() => saveView(blocked, 'collection'));
  assert.equal(loadView(null), 'table');
});

test('ownership: owned, maybe (counts as not owned), or none, for the counted characters', () => {
  const r = mk('Mock Shield', { owners: [owner('pilot_a')], maybe: [owner('alt_b')] });
  assert.equal(ownState(r, ANY), 'owned');
  assert.equal(ownState(r, { ownerChans: LIVE, chars: ['alt_b'] }), 'maybe');
  assert.equal(ownState(r, { ownerChans: LIVE, chars: ['alt_c'] }), 'none');
  assert.equal(ownState(r, { ownerChans: new Set(['PTU']), chars: [] }), 'none', 'another channel does not count');
  const o = ownersOf(r, { ...ANY, chars: ['pilot_a'], charName: (id) => id.toUpperCase() });
  assert.deepEqual(
    o.map((x) => [x.name, x.picked, x.maybe]),
    [
      ['PILOT_A', true, false],
      ['ALT_B', false, true],
    ],
  );
  // A character who surely owns it is not listed again as maybe.
  assert.equal(ownersOf(mk('X', { owners: [owner('pilot_a')], maybe: [owner('pilot_a')] }), { ...ANY, charName: (id) => id }).length, 1);
});

test('progress: owned / maybe / total, per category in the usual order', () => {
  const rows = [mk('A', { owners: [owner('p')] }), mk('B', { maybe: [owner('p')] }), mk('C'), mk('D', { kind: 'armor', owners: [owner('p')] })];
  const p = progress(rows, ANY);
  assert.deepEqual([p.total, p.owned, p.maybe], [4, 2, 1]);
  assert.deepEqual(
    p.kinds.map((k) => [k.label, k.owned, k.maybe, k.total]),
    [
      ['Ship component', 1, 1, 3],
      ['Armor', 1, 0, 1],
    ],
  );
  assert.equal(tallyText(p), '2 owned · 1 maybe');
  assert.equal(tallyText({ owned: 3, maybe: 0 }), '3 owned');
  assert.equal(pct(1, 3), 33);
  assert.equal(pct(1, 0), 0);
});

test('the chance per completion, and the best way to get it sorts surest first', () => {
  assert.equal(perRun({ award: 'guaranteed', odds: 'Guaranteed', pool: '1', pick: null }), 1);
  assert.equal(perRun({ award: 'guaranteed-pool', odds: 'Guaranteed', pool: '5', pick: '17%' }), 0.17);
  assert.equal(perRun({ award: 'guaranteed-pool', odds: 'Guaranteed', pool: '4', pick: null }), 0.25);
  assert.equal(perRun({ award: 'guaranteed-pool', odds: 'Guaranteed', pool: '4–6', pick: null }), null, 'a range without weights is not known');
  assert.equal(perRun({ award: 'chance', odds: '50%', pool: '2', pick: null }), 0.25);
  assert.equal(perRun({ award: 'chance', odds: 'Some variants only', pool: '2', pick: null }), null);
  assert.ok(earnScore([earn(0, { award: 'guaranteed' })]) > earnScore([earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '2' })]));
  assert.ok(earnScore([earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '20' })]) > earnScore([earn(0, { odds: '90%', pool: '1' })]));
  assert.ok(earnScore([]) > earnScore(null));

  const data = synth(
    [mk('Aa Sure', { earn: [earn(0, { award: 'guaranteed', odds: 'Guaranteed', pool: '1' })] }), mk('Bb Chance', { earn: [earn(1), earn(0, { odds: '10%' })] }), mk('Cc None'), mk('Dd Unknown', { earn_read: [] }), mk('Ee Pool', { earn: [earn(1, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '3' })] })],
    [mission('One'), mission('Two')],
  );
  const by = (over: Partial<FinderPrefs>) => names(query(data, P({ owned: 'all', ...over }), { channels: ['LIVE'], characterName: (id) => id }).rows);
  assert.deepEqual(by({ sort: 'best' }), ['Aa Sure', 'Ee Pool', 'Bb Chance', 'Cc None', 'Dd Unknown']);
  assert.deepEqual(by({ sort: 'best', desc: true }), ['Cc None', 'Bb Chance', 'Ee Pool', 'Aa Sure', 'Dd Unknown'], 'not known stays last');
  assert.deepEqual(by({ sort: 'missions' }).slice(0, 1), ['Bb Chance']);
});

test('the award badge: one wording in every view', () => {
  const data = synth([mk('X', { earn: [earn(0, { award: 'guaranteed-pool', odds: 'Guaranteed', pool: '5' }), earn(1, { odds: '25%' })] })], [mission('One'), mission('Two')]);
  const [pool, chance] = routes(data, data.rows[0]!, LIVE)!;
  assert.deepEqual([awardTag(pool!).tone, awardTag(pool!).label], ['pool', 'Pool · 1 of 5']);
  assert.deepEqual([awardTag(chance!).tone, awardTag(chance!).label], ['chance', 'Chance · 25%']);
  assert.equal(awardTag({ ...chance!, earn: { ...chance!.earn, odds: 'Some variants only' } }).label, 'Chance');
  assert.equal(awardTag(null).label, 'No known mission');
  assert.equal(awardTag(null, false).tone, 'unknown');
  assert.equal(chanceText(0.17), '17%');
  assert.equal(chanceText(0.001), '<1%');
  assert.equal(chanceText(null), null);
});

test('the shown way: the best bet, or while searching the mission the search found', () => {
  const data = synth([mk('Zulu Shield', { earn: [earn(0, { award: 'guaranteed', odds: 'Guaranteed', pool: '1' }), earn(1)] })], [mission('Sure Thing'), mission('Falcon Hunt', { systems: ['Nyx'] })]);
  const r = data.rows[0]!;
  assert.equal(shownRoute(data, r, '', LIVE).route?.mission?.title, 'Sure Thing');
  const via = shownRoute(data, r, 'falcon', LIVE);
  assert.deepEqual([via.route?.mission?.title, via.via], ['Falcon Hunt', true]);
  assert.equal(shownRoute(data, r, 'nyx', LIVE).route?.mission?.title, 'Falcon Hunt', 'a system finds the mission too');
  assert.equal(shownRoute(data, r, 'zulu', LIVE).via, false, 'its own name needs no mission');
  assert.deepEqual(shownRoute(data, mk('Q', { earn_read: [] }), '', LIVE), { route: null, known: false, via: false });
});

test('one selection for every view: kept while listed, cleared when a filter hides it', () => {
  const rows = [{ key: 'a' }, { key: 'b' }, { key: 'c' }];
  assert.equal(keepSelection(new Set(rows.map((r) => r.key)), 'b'), 'b');
  assert.equal(keepSelection(new Set(rows.slice(0, 1).map((r) => r.key)), 'b'), null);
  assert.equal(keepSelection(new Set(rows.map((r) => r.key)), null), null);
  assert.equal(stepKey(rows, 'b', 1), 'c');
  assert.equal(stepKey(rows, 'c', 1), 'c');
  assert.equal(stepKey(rows, 'a', -1), 'a');
  assert.equal(stepKey(rows, null, 1), 'a');
  assert.equal(stepKey(rows, null, -1), 'c');
  assert.equal(stepKey(rows, 'gone', 5), 'a');
  assert.equal(stepKey([], 'a', 1), null);
});

test('table columns sort as the Sort control says, with aria-sort', () => {
  for (const c of COLUMNS) assert.ok(SORTS.some((s) => s.id === c.sort), `${c.id} sorts by a Sort option`);
  assert.deepEqual(
    COLUMNS.map((c) => sortLabel(c.sort)),
    ['Blueprint', 'Type', 'Owned by', 'Best way to get it', 'Missions'],
  );
  assert.equal(ariaSort({ sort: 'best', desc: false }, 'best'), 'ascending');
  assert.equal(ariaSort({ sort: 'best', desc: true }, 'best'), 'descending');
  assert.equal(ariaSort({ sort: 'best', desc: true }, 'name'), 'none');
  assert.deepEqual(sortBy({ sort: 'name', desc: false }, 'name'), { sort: 'name', desc: true });
  assert.deepEqual(sortBy({ sort: 'name', desc: true }, 'best'), { sort: 'best', desc: false });
  // Owned by and Acquired start with the most / newest.
  assert.deepEqual(sortBy({ sort: 'name', desc: false }, 'owners'), { sort: 'owners', desc: true });
  assert.deepEqual(sortBy({ sort: 'owners', desc: true }, 'owners'), { sort: 'owners', desc: false });
  assert.deepEqual(sortBy({ sort: 'name', desc: false }, 'acquired'), { sort: 'acquired', desc: true });
});

test('table windowing: the expanded row adds its height after it', () => {
  // 1000 rows of 44 px, no expansion: the rows around the scroll position.
  assert.deepEqual(gapWindow(0, 440, 44, 1000, -1, 0), { first: 0, end: 17 });
  assert.deepEqual(gapWindow(4400, 440, 44, 1000, -1, 0), { first: 94, end: 117 });
  // Row 10 expanded by 300 px: below it everything moves down 300 px.
  assert.equal(gapTop(10, 44, 10, 300), 440);
  assert.equal(gapTop(11, 44, 10, 300), 44 * 11 + 300);
  assert.deepEqual(gapWindow(44 * 11 + 100, 100, 44, 1000, 10, 300), { first: 4, end: 17 }, 'inside the detail: row 10 is drawn');
  assert.deepEqual(gapWindow(44 * 20 + 300, 44, 44, 1000, 10, 300), { first: 14, end: 28 });
  assert.deepEqual(gapWindow(0, 400, 44, 0, -1, 0), { first: 0, end: 0 });
  // Reveal: start puts the row at the top; nearest moves only when it is out of view.
  assert.equal(gapReveal(30, 44, 10, 300, 0, 500, 34, 'start'), 44 * 30 + 300);
  assert.equal(gapReveal(2, 44, -1, 0, 0, 500, 34, 'nearest'), null);
  assert.equal(gapReveal(20, 44, -1, 0, 0, 500, 34, 'nearest'), 44 * 21 - 466);
  assert.equal(gapReveal(2, 44, -1, 0, 400, 500, 34, 'nearest'), 88);
  assert.equal(gapReveal(-1, 44, -1, 0, 0, 500, 34, 'start'), null);
});

test('Plan: the rest of its type, still to get first; the summary with nothing selected', () => {
  const data = synth(
    [mk('Shield A'), mk('Shield B', { owners: [owner('p')] }), mk('Shield C', { maybe: [owner('p')] }), mk('Shield D', { earn: [earn(0, { award: 'guaranteed', odds: 'Guaranteed', pool: '1' })] }), mk('Cooler A', { type_label: 'Cooler' }), mk('Plate', { kind: 'armor', type_label: null })],
    [mission('One')],
  );
  const a = data.rows[0]!;
  assert.deepEqual(names(relatives(data.rows, a, ANY, LIVE)), ['Shield D', 'Shield C', 'Shield B']);
  assert.equal(relativesLabel(a), 'Shield');
  assert.equal(relativesLabel(data.rows.at(-1)!), 'Armor');
  const s = listSummary(data.rows, ANY, LIVE);
  assert.deepEqual([s.total, s.owned, s.maybe, s.from.guaranteed, s.from.none], [6, 1, 1, 1, 5]);
});

test('search highlight: every word, case-insensitive, overlaps merged', () => {
  assert.deepEqual(highlight('Eliminate the Sample Warlord', 'warlord'), [
    { t: 'Eliminate the Sample ', hit: false },
    { t: 'Warlord', hit: true },
  ]);
  assert.deepEqual(
    highlight('Mock Rifle Mk2', 'rif mk'),
    [
      { t: 'Mock ', hit: false },
      { t: 'Rif', hit: true },
      { t: 'le ', hit: false },
      { t: 'Mk', hit: true },
      { t: '2', hit: false },
    ],
  );
  assert.deepEqual(highlight('aaa', 'aa a'), [{ t: 'aaa', hit: true }]);
  assert.deepEqual(highlight('Nothing', ''), [{ t: 'Nothing', hit: false }]);
  assert.deepEqual(highlight('Nothing', 'zz'), [{ t: 'Nothing', hit: false }]);
  // Accents fold both ways, as the search folds them.
  assert.deepEqual(highlight('Sève Rifle', 'seve'), [
    { t: 'Sève', hit: true },
    { t: ' Rifle', hit: false },
  ]);
  assert.deepEqual(highlight('Seve Rifle', 'sève'), [
    { t: 'Seve', hit: true },
    { t: ' Rifle', hit: false },
  ]);
  // Text whose lower case changes length still marks the right letters.
  assert.deepEqual(highlight('İx Mark', 'mark'), [
    { t: 'İx ', hit: false },
    { t: 'Mark', hit: true },
  ]);
});

test('"I own this": who can be marked, or why nobody can', () => {
  const who = (id: string, ...channels: string[]) => ({ id, name: id, last_seen: null, channels });
  const data = { characters: [who('pilot_a', 'LIVE'), who('alt_b', 'LIVE', 'PTU'), who('ptu_c', 'PTU'), who('unattributed', 'LIVE')] };
  const r = mk('Mock Shield', { owners: [owner('alt_b', 'PTU')], maybe: [owner('pilot_a')] });
  // Known on this channel only, never "unattributed"; maybe owned, or owned on another channel, can be marked.
  assert.deepEqual(markable(data, r, 'LIVE', []), { who: ['pilot_a', 'alt_b'], why: null });
  assert.deepEqual(markable(data, r, 'LIVE', ['alt_b']).who, ['alt_b']);
  const had = mk('Mock Shield', { owners: [owner('pilot_a')] });
  assert.deepEqual(markable(data, had, 'LIVE', []).who, ['alt_b']);
  assert.deepEqual(markable(data, had, 'LIVE', ['pilot_a']), { who: [], why: null }, 'owned already: no button');
  assert.match(markable(data, r, 'PTU', []).why!, /not in PTU's build \(only LIVE\)/);
  assert.match(markable({ characters: [data.characters[3]!] }, r, 'LIVE', []).why!, /No character is known on LIVE yet/);
  assert.match(markable(data, r, 'LIVE', ['ptu_c']).why!, /not known on LIVE/);
  // An owned name that is no single blueprint: open the exact one instead.
  assert.deepEqual(markable(data, mk('Twin', { record: null, channels: [] }), 'LIVE', []), { who: [], why: null });
});

test('a mark by hand names its channels and its own date, apart from the received one', () => {
  const by = (channel: string, over: Partial<BlueprintOwner>) => ({ ...owner('pilot_a', channel), ...over });
  const r = mk('Mock Shield', { owners: [by('LIVE', { sources: ['log'] }), by('PTU', { sources: ['manual'], acquired: null, marked: '2026-12-02T00:00:00Z' })] });
  const o = ownersOf(r, { ownerChans: new Set(['LIVE', 'PTU']), chars: [], charName: (x) => x })[0]!;
  assert.deepEqual([o.sources, o.markedOn, o.acquired, o.marked], [['log', 'manual'], ['PTU'], '2026-01-01T00:00:00Z', '2026-12-02T00:00:00Z']);
});
