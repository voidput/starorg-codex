/**
 * Blueprints page, the Plan view's "List: Missions": the finder turned around, one entry per
 * mission with the blueprints it awards on the channels in view and how many of them the counted
 * characters own, so "which mission still gives me the most I lack" is the top of the list.
 * Maybe owned counts as not owned (missing), as everywhere on the page. Pure, so `npm test`
 * covers it (tests/bpmissions.test.ts).
 */
import type { BlueprintEarn, BlueprintFinder, BlueprintMission, BlueprintRow } from './contract/types.ts';
import { earnFor, earnRank, fold, matchScore, missionFold, missionGroupId, missionOf, missionTitle, perRun, type OwnedFilter } from './bpfinder.ts';
import { ownState, type OwnCtx, type OwnState } from './bpviews.ts';

/** One blueprint a mission awards: its surest entry there, how sure, and whether it is owned. */
export interface MissionAward {
  row: BlueprintRow;
  earn: BlueprintEarn;
  /** Chance per completion, 0..1; null when not known. */
  chance: number | null;
  state: OwnState;
}

export interface MissionEntry {
  /** `missionGroupId`: what the mission is, not its index (a selection outlives a reload). */
  id: string;
  mission: BlueprintMission;
  /** The blueprints it awards (that the filters and the search keep): still missing first, surest first. */
  awards: MissionAward[];
  total: number;
  owned: number;
  /** Not owned, maybe owned included. */
  missing: number;
  /** Of the missing ones: maybe owned. */
  maybe: number;
}

const cmp = (a: string, b: string) => a.localeCompare(b, 'en', { sensitivity: 'base', numeric: true });
const lacking = (s: OwnState) => s !== 'owned';

/**
 * The missions that award these rows (the rows passing every filter but the mode and the
 * search) on `earnChans`. With a search, a mission keeps the blueprints whose own text or the
 * mission's (title, factions, systems) has every word, so a mission's name lists all it awards
 * and a blueprint's name lists the missions that award it. The mode keeps every mission (All),
 * those with something owned (Owned) or something still to get (Not owned); the counts are
 * always over all its blueprints. Most missing first, then most blueprints, then by title.
 */
export function missionList(data: Pick<BlueprintFinder, 'missions'>, rows: readonly BlueprintRow[], c: OwnCtx, earnChans: ReadonlySet<string>, search: string, mode: OwnedFilter): MissionEntry[] {
  const words = fold(search).split(' ').filter(Boolean);
  const by = new Map<string, { mission: BlueprintMission; awards: Map<string, MissionAward> }>();
  for (const row of rows) {
    let state: OwnState | null = null;
    for (const earn of earnFor(row, earnChans) ?? []) {
      const mission = missionOf(data, earn);
      if (!mission) continue;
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
    const owned = list.filter((a) => a.state === 'owned').length;
    const maybe = list.filter((a) => a.state === 'maybe').length;
    const e: MissionEntry = { id, mission, awards: list, total: list.length, owned, missing: list.length - owned, maybe };
    if (mode === 'owned' ? e.owned > 0 : mode === 'missing' ? e.missing > 0 : e.total > 0) out.push(e);
  }
  return out.sort((a, b) => b.missing - a.missing || b.total - a.total || cmp(missionTitle(a.mission), missionTitle(b.mission)) || cmp(a.id, b.id));
}

/** The blueprints of these missions (keys): what the Plan can select while it lists missions. */
export const missionKeys = (list: readonly MissionEntry[]): Set<string> => new Set(list.flatMap((m) => m.awards.map((a) => a.row.key)));

/** "faction · system" of a mission's list row (what it has of the two). */
export const missionWhere = (m: BlueprintMission): string => [m.reputation[0], m.systems.length ? m.systems.join(', ') : null].filter(Boolean).join(' · ');

/** The Missions list's summary with nothing selected. */
export function missionSummary(list: readonly MissionEntry[]): { missions: number; withMissing: number; missing: number } {
  return { missions: list.length, withMissing: list.filter((m) => m.missing > 0).length, missing: missionKeys(list.map((m) => ({ ...m, awards: m.awards.filter((a) => lacking(a.state)) }))).size };
}
