/**
 * Blueprints page, the Plan view's "List: Missions": the finder turned around, one entry per
 * mission with the blueprints it awards on the channels in view and how many of them the counted
 * characters own, so "which mission still gives me the most I lack" is the top of the list.
 * Maybe owned counts as not owned (missing), as everywhere on the page. Also what one mission
 * still holds for you (`missionLeft`, `leftText`), which a blueprint's detail shows on each
 * mission card: the same grouping and counting, but over everything the mission awards (the list
 * counts only what the filters and the search keep, so the two agree with neither on). Pure, so
 * `npm test` covers it
 * (tests/bpmissions.test.ts).
 */
import type { BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintRow } from './contract/types.ts';
import { earnFor, earnRank, fold, matchScore, missionFold, missionGroupId, missionOf, missionTitle, perRun, type OwnedFilter } from './bpfinder.ts';
import { ownState, type OwnCtx, type OwnState } from './bpviews.ts';
import { addedId } from './addedin.ts';

/** One blueprint a mission awards: its surest entry there, how sure, and whether it is owned. */
export interface MissionAward {
  row: BlueprintRow;
  earn: BlueprintEarn;
  /** Chance per completion, 0..1; null when not known. */
  chance: number | null;
  state: OwnState;
}

/** Counts (`Left`) over its `awards`, by `tally`. */
export interface MissionEntry extends Left {
  /** `missionGroupId`: what the mission is, not its index (a selection outlives a reload). */
  id: string;
  mission: BlueprintMission;
  /** The blueprints it awards (that the filters and the search keep): still missing first, surest first. */
  awards: MissionAward[];
}

const cmp = (a: string, b: string) => a.localeCompare(b, 'en', { sensitivity: 'base', numeric: true });
const lacking = (s: OwnState) => s !== 'owned';

/** How many of a mission's blueprints the counted characters own. */
export interface Left {
  total: number;
  owned: number;
  /** Not owned, maybe owned included: still new to you. */
  missing: number;
  /** Of the missing ones: maybe owned. */
  maybe: number;
}

/** Count owned / missing / maybe over some blueprints' states (maybe counts as missing). */
export function tally(states: readonly OwnState[]): Left {
  const owned = states.filter((s) => s === 'owned').length;
  return { total: states.length, owned, missing: states.length - owned, maybe: states.filter((s) => s === 'maybe').length };
}

/**
 * What mission `mission` (its index) still holds for the counted characters: every blueprint it
 * awards on `chans` (`index` from `missionIndex`, `rowOf` by key), the shown one included, over
 * every pool and award of the mission. A mission is what the Plan's Missions list groups by
 * (`missionGroupId`): the same title interned twice (facts that differ between builds) counts
 * once. Filters and the search do not narrow it; the Plan's list counts only the blueprints they
 * keep, so with one on it can show fewer.
 */
export function missionLeft(data: Pick<BlueprintFinder, 'missions'>, index: ReadonlyMap<number, readonly string[]>, mission: number, chans: ReadonlySet<string>, rowOf: (key: string) => BlueprintRow | undefined, c: OwnCtx): Left {
  const missions = Array.isArray(data.missions) ? data.missions : [];
  const m = missions[mission];
  const id = m ? missionGroupId(m) : null;
  const same = (i: number) => i === mission || (id !== null && !!missions[i] && missionGroupId(missions[i]) === id);
  const states: OwnState[] = [];
  const seen = new Set<string>();
  for (const i of id === null ? [mission] : [...index.keys()].filter(same)) {
    for (const key of index.get(i) ?? []) {
      if (seen.has(key)) continue;
      seen.add(key);
      const r = rowOf(key);
      if (r && (earnFor(r, chans) ?? []).some((e) => same(e.mission))) states.push(ownState(r, c));
    }
  }
  return tally(states);
}

/**
 * The plain line a mission card says about what is left for you there: "Nothing new for you
 * here: you own all 5", or "3 of the 5 blueprints this mission awards are still new to you". The
 * count is the whole mission (every pool and award of it), not the pool on the card, so it names
 * no pool. Maybe owned counts as new; the card marks those apart.
 */
export function leftText(l: Left): string {
  if (!l.missing) return l.total === 1 ? 'Nothing new for you here: you own it' : `Nothing new for you here: you own all ${l.total}`;
  if (l.total === 1) return 'The one blueprint this mission awards is still new to you';
  return `${l.missing} of the ${l.total} blueprints this mission awards ${l.missing === 1 ? 'is' : 'are'} still new to you`;
}

/**
 * The missions that award these rows (the rows passing every filter but the mode and the
 * search) on `earnChans`. With a search, a mission keeps the blueprints whose own text or the
 * mission's (title, factions, systems) has every word, so a mission's name lists all it awards
 * and a blueprint's name lists the missions that award it. The mode keeps every mission (All),
 * those with something owned (Owned) or something still to get (Not owned); the counts are
 * always over all its blueprints. With `newIn` ("Mission new in"), only the missions a game
 * version among them added. Most missing first, then most blueprints, then by title.
 */
export function missionList(data: Pick<BlueprintFinder, 'missions'>, rows: readonly BlueprintRow[], c: OwnCtx, earnChans: ReadonlySet<string>, search: string, mode: OwnedFilter, newIn: readonly string[] = []): MissionEntry[] {
  const words = fold(search).split(' ').filter(Boolean);
  const by = new Map<string, { mission: BlueprintMission; awards: Map<string, MissionAward> }>();
  for (const row of rows) {
    let state: OwnState | null = null;
    for (const earn of earnFor(row, earnChans) ?? []) {
      const mission = missionOf(data, earn);
      if (!mission) continue;
      if (newIn.length && !newIn.includes(addedId(mission.added) ?? '')) continue;
      if (words.length && !matchScore(row, words, missionFold(mission))) continue;
      const id = missionGroupId(mission);
      let m = by.get(id);
      if (!m) by.set(id, (m = { mission, awards: new Map() }));
      const had = m.awards.get(row.key);
      if (had && earnRank(had.earn) >= earnRank(earn)) continue;
      state ??= ownState(row, c);
      m.awards.set(row.key, { row, earn, chance: perRun(earn), state });
    }
  }
  const out: MissionEntry[] = [];
  for (const [id, { mission, awards }] of by) {
    const list = [...awards.values()].sort((a, b) => Number(lacking(b.state)) - Number(lacking(a.state)) || earnRank(b.earn) - earnRank(a.earn) || cmp(a.row.name, b.row.name));
    const e: MissionEntry = { id, mission, awards: list, ...tally(list.map((a) => a.state)) };
    if (mode === 'owned' ? e.owned > 0 : mode === 'missing' ? e.missing > 0 : e.total > 0) out.push(e);
  }
  return out.sort((a, b) => b.missing - a.missing || b.total - a.total || cmp(missionTitle(a.mission), missionTitle(b.mission)) || cmp(a.id, b.id));
}

/** The blueprints of these missions (keys): what the Plan can select while it lists missions. */
export const missionKeys = (list: readonly MissionEntry[]): Set<string> => new Set(list.flatMap((m) => m.awards.map((a) => a.row.key)));

/** "factions · systems" of a mission's list row (what it has of the two): every faction it pays, guild first. */
export const missionWhere = (m: BlueprintMission): string => [m.reputation.length ? m.reputation.join(', ') : null, m.systems.length ? m.systems.join(', ') : null].filter(Boolean).join(' · ');

/** The Missions list's summary with nothing selected. */
export function missionSummary(list: readonly MissionEntry[]): { missions: number; withMissing: number; missing: number } {
  return { missions: list.length, withMissing: list.filter((m) => m.missing > 0).length, missing: missionKeys(list.map((m) => ({ ...m, awards: m.awards.filter((a) => lacking(a.state)) }))).size };
}
