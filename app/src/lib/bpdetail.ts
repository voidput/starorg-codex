/**
 * Blueprints page on top of the finder view (`bpfinder.ts`): the filter count, the text under a
 * blueprint, why a search lists it (the mission it matched), and the detail's "How to get it":
 * the missions that award a blueprint, surest first, with the other blueprints each awards.
 * Pure, so `npm test` covers it (tests/bpdetail.test.ts). The three views (Table, Collection,
 * Plan) and the shared selection are in `bpviews.ts`.
 */
import type { BlueprintAward, BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintRow } from './contract/types.ts';
import { FACETS, earnFor, fold, kindLabel, makerLabel, missionOf, missionTitle, missionWords, ownText, perRun, type FinderPrefs } from './bpfinder.ts';

// Filters ---------------------------------------------------------------------------------------

/**
 * Filters the More filters button counts: every facet value. Not the mode (All, Owned, Not
 * owned), not the search. Channel picks only count in the All channels view.
 */
export function filterCount(p: FinderPrefs, allChannels: boolean): number {
  return FACETS.reduce((n, f) => n + (f === 'channel' && !allChannels ? 0 : p[f].length), 0);
}

/** Every facet back to empty; the mode, the search, sort and scope stay. */
export function clearFacets(p: FinderPrefs): FinderPrefs {
  return { ...p, kind: [], type: [], manufacturer: [], size: [], source: [], character: [], missing: [], channel: [], earn: [], faction: [] };
}

/** "FPS weapon · Rifle · S2 · Mock Dynamics": what a list row says under the name. */
export function rowMeta(r: BlueprintRow): string {
  const size = [r.size !== null ? `S${r.size}` : r.class, r.grade].filter(Boolean).join(' ');
  return [kindLabel(r.kind), r.type_label, size || null, r.manufacturer ? makerLabel(r) : null].filter(Boolean).join(' · ');
}

/**
 * With a search: the mission entry whose text (title, factions, systems) supplied the words the
 * blueprint's own text lacks (the list says why it is there), the one with most of them. Null
 * without a search, when its own text has every word, or when no mission has any of the missing
 * ones.
 */
export function searchEntry(data: Pick<BlueprintFinder, 'missions'>, r: BlueprintRow, search: string, chans: ReadonlySet<string>): { earn: BlueprintEarn; mission: BlueprintMission } | null {
  const words = fold(search).split(' ').filter(Boolean);
  if (!words.length) return null;
  const { hay } = ownText(r);
  const lacking = words.filter((w) => !hay.includes(w));
  if (!lacking.length) return null;
  let best: { earn: BlueprintEarn; mission: BlueprintMission } | null = null;
  let most = 0;
  for (const e of earnFor(r, chans) ?? []) {
    const m = missionOf(data, e);
    if (!m) continue;
    const t = ` ${fold(missionWords(m))} `;
    const n = lacking.filter((w) => t.includes(w)).length;
    if (n > most) [best, most] = [{ earn: e, mission: m }, n];
  }
  return best;
}

/** The title of the mission `searchEntry` finds. */
export function missionHit(data: Pick<BlueprintFinder, 'missions'>, r: BlueprintRow, search: string, chans: ReadonlySet<string>): string | null {
  const hit = searchEntry(data, r, search, chans);
  return hit ? missionTitle(hit.mission) : null;
}

// Where to get it --------------------------------------------------------------------------------

export const AWARD_ORDER: BlueprintAward[] = ['guaranteed', 'guaranteed-pool', 'chance'];

/** Plain words for how sure a mission is; the section title, a short tag and the sentence under it. */
export const AWARD_TEXT: Record<BlueprintAward, { title: string; short: string; text: string; tone: 'success' | 'info' | 'warning' }> = {
  guaranteed: { title: 'Guaranteed', short: 'Guaranteed', text: 'Every completion awards this blueprint.', tone: 'success' },
  'guaranteed-pool': { title: 'Guaranteed from a pool', short: 'From a pool', text: 'Every completion awards one blueprint from a pool; this is one of them.', tone: 'info' },
  chance: { title: 'By chance', short: 'Chance', text: 'Only some completions (or some variants of the mission) award it.', tone: 'warning' },
};

export interface EarnEntry {
  earn: BlueprintEarn;
  mission: BlueprintMission | null;
}

export interface EarnSection {
  award: BlueprintAward;
  entries: EarnEntry[];
}

/**
 * The missions that award a blueprint on these channels, surest first, each section by mission
 * title. Null when none of the channels' builds had their contracts read (missions not known);
 * empty when they were and no mission awards it.
 */
export function earnSections(data: Pick<BlueprintFinder, 'missions'>, r: BlueprintRow, chans: ReadonlySet<string>): EarnSection[] | null {
  const list = earnFor(r, chans);
  if (list === null) return null;
  const title = (x: EarnEntry) => (x.mission ? missionTitle(x.mission) : '');
  const out: EarnSection[] = [];
  for (const award of AWARD_ORDER) {
    const entries = list
      .filter((e) => e.award === award)
      .map((earn) => ({ earn, mission: missionOf(data, earn) }))
      .sort((a, b) => title(a).localeCompare(title(b), 'en', { sensitivity: 'base', numeric: true }));
    if (entries.length) out.push({ award, entries });
  }
  return out;
}

/** One way to get a blueprint: a mission entry and its chance per completion (null = not known). */
export interface Route extends EarnEntry {
  chance: number | null;
}

/**
 * Every mission that awards a blueprint on these channels as one list, surest first: by kind of
 * award (guaranteed, from a guaranteed pool, by chance), then by the chance per completion (not
 * known last), then by title. The first is the best bet. Null when the missions are not known.
 */
export function routes(data: Pick<BlueprintFinder, 'missions'>, r: BlueprintRow, chans: ReadonlySet<string>): Route[] | null {
  const list = earnFor(r, chans);
  if (list === null) return null;
  const title = (x: Route) => (x.mission ? missionTitle(x.mission) : '');
  return list
    .map((earn) => ({ earn, mission: missionOf(data, earn), chance: perRun(earn) }))
    .sort((a, b) => AWARD_ORDER.indexOf(a.earn.award) - AWARD_ORDER.indexOf(b.earn.award) || (b.chance ?? -1) - (a.chance ?? -1) || title(a).localeCompare(title(b), 'en', { sensitivity: 'base', numeric: true }));
}

/** "3 missions: 1 guaranteed, 2 by chance". */
export function earnSummary(sections: readonly EarnSection[]): string {
  const n = sections.reduce((k, s) => k + s.entries.length, 0);
  const parts = sections.map((s) => `${s.entries.length} ${s.award === 'guaranteed' ? 'guaranteed' : s.award === 'guaranteed-pool' ? 'from a pool' : 'by chance'}`);
  return `${n} mission${n === 1 ? '' : 's'}: ${parts.join(', ')}`;
}

/** The odds line of one entry: the in-game MISSION DETAILS wording, variants, pool and share. */
export function oddsText(e: BlueprintEarn, contracts: number): string {
  return [
    `Blueprint reward: ${e.odds}`,
    e.variants < contracts ? `${e.variants} of ${contracts} variants` : null,
    `pool of ${e.pool}${e.pick ? `, ${e.pick} of the draws` : ''}`,
  ]
    .filter(Boolean)
    .join(' · ');
}

/** What the data says about a mission, as label / value pairs (only what it has). */
export function missionFacts(m: BlueprintMission): { label: string; value: string }[] {
  return [
    m.reputation.length ? { label: 'Faction', value: m.reputation.join(', ') } : null,
    { label: 'System', value: m.systems.length ? m.systems.join(', ') : 'not known' },
    m.kinds.length ? { label: 'Type', value: m.kinds.join(', ') } : null,
    m.requires ? { label: 'Requires', value: m.requires } : null,
  ].filter((x): x is { label: string; value: string } => x !== null);
}

/** Row keys per mission index, each mission's awards in the rows' order. Built once per payload. */
export function missionIndex(data: Pick<BlueprintFinder, 'rows'>): Map<number, string[]> {
  const m = new Map<number, string[]>();
  for (const r of Array.isArray(data.rows) ? data.rows : []) {
    for (const e of Array.isArray(r.earn) ? r.earn : []) {
      const list = m.get(e.mission);
      if (!list) m.set(e.mission, [r.key]);
      else if (!list.includes(r.key)) list.push(r.key);
    }
  }
  return m;
}

export interface Sibling {
  key: string;
  name: string;
  award: BlueprintAward;
}

/**
 * The other blueprints one mission awards on these channels, surest first then by name (the
 * detail lists them to jump to). `rowOf` looks a row up by key.
 */
export function siblings(index: ReadonlyMap<number, readonly string[]>, mission: number, self: string, chans: ReadonlySet<string>, rowOf: (key: string) => BlueprintRow | undefined): Sibling[] {
  const out: Sibling[] = [];
  for (const key of index.get(mission) ?? []) {
    if (key === self) continue;
    const r = rowOf(key);
    const e = r?.earn.find((x) => x.mission === mission && x.channels.some((c) => chans.has(c)));
    if (r && e) out.push({ key, name: r.name, award: e.award });
  }
  const rank = (a: BlueprintAward) => AWARD_ORDER.indexOf(a);
  return out.sort((a, b) => rank(a.award) - rank(b.award) || a.name.localeCompare(b.name, 'en', { sensitivity: 'base', numeric: true }));
}

/** Whether a row is owned by the picked characters (every character when none) on these channels. */
export function ownedIn(r: BlueprintRow, chans: ReadonlySet<string>, chars: readonly string[]): boolean {
  return r.owners.some((o) => chans.has(o.channel) && (!chars.length || chars.includes(o.character)));
}

/** Whether nothing narrows the list (no search, no facet). */
export const unfiltered = (p: FinderPrefs, allChannels: boolean) => !p.search.trim() && filterCount(p, allChannels) === 0;

