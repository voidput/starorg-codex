/**
 * Blueprints page (list + detail) on top of the finder view (`bpfinder.ts`): the two modes (All
 * blueprints / Owned), the compact filter count, the list's tree lines, which blueprint the
 * detail shows, and the detail's "where to get it": the missions that award a blueprint grouped
 * by how sure they are, and the other blueprints each of those missions awards. Pure, so
 * `npm test` covers it (tests/bpdetail.test.ts).
 */
import type { BlueprintAward, BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintRow } from './contract/types.ts';
import { FACETS, earnFor, fold, kindLabel, makerLabel, missionOf, missionTitle, ownText, pageRows, type FinderPrefs, type FinderView } from './bpfinder.ts';

// Modes ---------------------------------------------------------------------------------------

/** The page's two modes. "Missing" (not owned only) is a filter inside All blueprints. */
export type FinderMode = 'all' | 'owned';

export const modeOf = (p: Pick<FinderPrefs, 'owned'>): FinderMode => (p.owned === 'owned' ? 'owned' : 'all');
export const withMode = (p: FinderPrefs, m: FinderMode): FinderPrefs => ({ ...p, owned: m === 'owned' ? 'owned' : 'all' });
/** All blueprints, only the ones not owned (on) or every one (off). */
export const withNotOwned = (p: FinderPrefs, on: boolean): FinderPrefs => ({ ...p, owned: on ? 'missing' : 'all' });

/** Filters the Filters button counts: every facet value, plus "Not owned only". Not the mode, not the search. */
export function filterCount(p: FinderPrefs, allChannels: boolean): number {
  return (p.owned === 'missing' ? 1 : 0) + FACETS.reduce((n, f) => n + (f === 'channel' && !allChannels ? 0 : p[f].length), 0);
}

/** Every facet back to empty and "Not owned only" off; the mode, the search, sort, group and scope stay. */
export function clearFacets(p: FinderPrefs): FinderPrefs {
  return { ...p, owned: p.owned === 'missing' ? 'all' : p.owned, kind: [], type: [], manufacturer: [], size: [], source: [], character: [], missing: [], channel: [], earn: [], faction: [] };
}

/** The compact Category select: one category, every one (`any`), or several picked in Filters (`*`). */
export const categoryValue = (p: Pick<FinderPrefs, 'kind'>): string => (p.kind.length === 0 ? 'any' : p.kind.length === 1 ? p.kind[0]! : '*');
export const withCategory = (p: FinderPrefs, id: string): FinderPrefs => (id === '*' ? p : { ...p, kind: id && id !== 'any' ? [id] : [] });

// The list ------------------------------------------------------------------------------------

/** A line of the list tree: a group (level 1, with groups) or a blueprint. */
export interface Line {
  /** Unique per line: a blueprint can sit in several groups. */
  id: string;
  kind: 'group' | 'row';
  level: 1 | 2;
  label: string;
  parent: string | null;
  hasChildren: boolean;
  expanded: boolean;
  /** Groups: blueprints in it. */
  count: number;
  /** Group id (groups and their rows). */
  group: string | null;
  row: BlueprintRow | null;
  have?: number;
  need?: number;
  /** Place among its siblings (1-based) and their number, for the tree's aria-posinset / setsize. */
  pos: number;
  size: number;
}

export const groupLineId = (g: string) => `g:${g}`;
export const rowLineId = (group: string | null, key: string) => `r:${group ?? ''}|${key}`;

/** Every line of the view (the list is windowed, so nothing is paged); collapsed groups keep only their header. */
export function treeLines(v: Pick<FinderView, 'rows' | 'groups'>, collapsed: ReadonlySet<string>): Line[] {
  const { lines } = pageRows(v, Number.MAX_SAFE_INTEGER, collapsed);
  const grouped = !!v.groups;
  const top = grouped ? v.groups!.length : v.rows.length;
  // Group sizes up front (a lookup per row line would be rows x groups).
  const sizes = new Map((v.groups ?? []).map((g) => [g.id, g.rows.length]));
  let gi = 0;
  let ri = 0;
  return lines.map((s): Line => {
    if (s.row === null) {
      gi++;
      ri = 0;
      return { id: groupLineId(s.group ?? ''), kind: 'group', level: 1, label: s.label ?? '', parent: null, hasChildren: s.count > 0, expanded: !s.collapsed, count: s.count, group: s.group, row: null, pos: gi, size: top, ...(s.have === undefined ? {} : { have: s.have, need: s.need ?? 0 }) };
    }
    ri++;
    const size = grouped ? (sizes.get(s.group ?? '') ?? 0) : top;
    return { id: rowLineId(s.group, s.row.key), kind: 'row', level: grouped ? 2 : 1, label: s.row.name, parent: grouped ? groupLineId(s.group ?? '') : null, hasChildren: false, expanded: false, count: 0, group: s.group, row: s.row, pos: ri, size };
  });
}

/**
 * The blueprint the detail shows: the one picked while the list looked like this (`at` is the
 * list's key: mode, search, filters), else the first one listed. A pick from another list (the
 * search changed) gives way to the new first hit, so typing shows the best match at once.
 */
export function shownKey(v: Pick<FinderView, 'rows'>, chosen: { key: string; at: string } | null, at: string, known: (key: string) => boolean): string | null {
  if (chosen && chosen.at === at && known(chosen.key)) return chosen.key;
  return v.rows[0]?.key ?? null;
}

/** The groups that hold a blueprint (to expand the collapsed ones before showing it). */
export const groupsOf = (v: Pick<FinderView, 'groups'>, key: string): string[] => (v.groups ?? []).filter((g) => g.rows.some((r) => r.key === key)).map((g) => g.id);

/** Index of the first line of a blueprint (to scroll the list to it), or -1. */
export const lineIndex = (lines: readonly Line[], key: string | null) => (key === null ? -1 : lines.findIndex((l) => l.row?.key === key));

/** "FPS weapon · Rifle · S2 · Mock Dynamics": what a list row says under the name. */
export function rowMeta(r: BlueprintRow): string {
  const size = [r.size !== null ? `S${r.size}` : r.class, r.grade].filter(Boolean).join(' ');
  return [kindLabel(r.kind), r.type_label, size || null, r.manufacturer ? makerLabel(r) : null].filter(Boolean).join(' · ');
}

/**
 * With a search: the title of the mission that supplied the words the blueprint's own text
 * lacks (the list says why it is there), the one with most of them. Null without a search,
 * when its own text has every word, or when no mission title has any of the missing ones.
 */
export function missionHit(data: Pick<BlueprintFinder, 'missions'>, r: BlueprintRow, search: string, chans: ReadonlySet<string>): string | null {
  const words = fold(search).split(' ').filter(Boolean);
  if (!words.length) return null;
  const { hay } = ownText(r);
  const lacking = words.filter((w) => !hay.includes(w));
  if (!lacking.length) return null;
  let best: string | null = null;
  let most = 0;
  for (const e of earnFor(r, chans) ?? []) {
    const m = missionOf(data, e);
    if (!m) continue;
    const t = ` ${fold(missionTitle(m))} `;
    const n = lacking.filter((w) => t.includes(w)).length;
    if (n > most) [best, most] = [missionTitle(m), n];
  }
  return best;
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
    m.reputation.length ? { label: 'Reputation', value: m.reputation.join(', ') } : null,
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

/** Whether nothing narrows the list (no search, no facet, not "Not owned only"). */
export const unfiltered = (p: FinderPrefs, allChannels: boolean) => !p.search.trim() && filterCount(p, allChannels) === 0;

