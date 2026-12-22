// Materials for the Blueprints page's Plan list (components/blueprints/PlanMaterials.svelte):
// one craft of every listed blueprint you do not own, summed down to raw materials with the
// Wikelo trade sum (lib/wikelo.ts `tradePlan`). Amounts only: no prices.
import type { BlueprintCost, BlueprintRow } from './contract/types.ts';
import { choose, chosenOf, listText, tradePlan, type MarksStore, type Picks, type TotalRow, type TradeMarks, type TradePlan } from './wikelo.ts';

/**
 * The blueprints whose materials count: the list's rows you do not own (maybe owned counts as
 * not owned) that are one blueprint (a name row has no recipe), each once, in list order.
 */
export function materialKeys(rows: readonly BlueprintRow[], owned: (r: BlueprintRow) => boolean): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const r of rows) {
    if (r.record === null || owned(r) || seen.has(r.key)) continue;
    seen.add(r.key);
    out.push(r.key);
  }
  return out;
}

/** SCU resources first, then items, each by name. */
const byKind = (a: TotalRow, b: TotalRow) => Number(a.unit !== 'SCU') - Number(b.unit !== 'SCU') || a.name.localeCompare(b.name, 'en');

export interface PlanMaterials {
  plan: TradePlan;
  /** Blueprints in the sum. */
  counted: number;
  /** Keys asked for that this build has no recipe for. */
  noRecipe: string[];
}

/**
 * The listed blueprints' raw materials, summed: each blueprint's choice slots keyed by its key
 * (a pick follows the blueprint when the list changes), each material's "for" line naming the
 * blueprints by their full name.
 */
export function planMaterials(costs: readonly BlueprintCost[], picks: Picks): PlanMaterials {
  const have = costs.filter((c): c is BlueprintCost & { need: NonNullable<BlueprintCost['need']> } => c.need !== null && c.need.recipe !== null);
  const plan = tradePlan(
    have.map((c) => c.need),
    picks,
    { roots: have.map((c) => c.key), uses: have.map((c) => c.need.name) },
  );
  plan.rows.sort(byKind);
  return { plan, counted: have.length, noRecipe: costs.filter((c) => !c.need || !c.need.recipe).map((c) => c.key) };
}

/**
 * Where the Plan materials' loading stands. `want` is the request on screen (`<scope>\n<keys>`),
 * `dataFor` the one the last answer was for, `failedFor` the one the last error was for.
 * `keep`: the last answer is for this channel, so it stays (dimmed unless `fresh`) while the
 * next one loads or after a failed refresh. `failed`: the error is about the current request,
 * not an older list or another channel (that one is not shown). `busy`: still waiting.
 */
export function planLoad(s: { want: string; scope: string; dataFor: string; failedFor: string | null }): { keep: boolean; fresh: boolean; failed: boolean; busy: boolean } {
  const fresh = s.dataFor === s.want;
  const failed = !fresh && s.failedFor === s.want;
  return { keep: s.dataFor.startsWith(`${s.scope}\n`), fresh, failed, busy: !fresh && !failed };
}

/** The list to paste. */
export function materialsText(n: number, rows: TotalRow[]): string {
  return listText(`Blueprint plan: materials for ${n} blueprint${n === 1 ? '' : 's'}`, rows);
}

// Ticks and picks, kept per channel on this PC --------------------------------------------

export const PLAN_MARKS_PREFIX = 'starorg.bpplan.marks.v1:';
/** At most this many ticks and picks are kept (old ones go first). */
export const PLAN_MARKS_MAX = 400;
const none = (): TradeMarks => ({ picks: {}, got: [] });

/**
 * Saved marks for `scope` (install/channel), read against the build they were made for: another
 * build drops them all (a recipe may have changed). Picks of a slot not in this sum stay (the
 * blueprint may come back to the list); `tradePlan` ignores one that is out of range.
 */
export function loadPlanMarks(s: MarksStore | null, scope: string, build: string | null): TradeMarks {
  try {
    const raw: unknown = JSON.parse(s?.getItem(PLAN_MARKS_PREFIX + scope) ?? 'null');
    if (!raw || typeof raw !== 'object') return none();
    const r = raw as { build?: unknown; picks?: unknown; got?: unknown };
    if (r.build !== build) return none();
    const picks: Picks = {};
    if (r.picks && typeof r.picks === 'object' && !Array.isArray(r.picks))
      for (const [id, v] of Object.entries(r.picks as Record<string, unknown>))
        if (Array.isArray(v) && v.length && v.every((i) => Number.isInteger(i) && i >= 0)) picks[id] = v as number[];
    const got = Array.isArray(r.got) ? [...new Set(r.got.filter((g): g is string => typeof g === 'string'))] : [];
    return { picks, got };
  } catch {
    return none();
  }
}

/** Saves the marks (or forgets them when nothing is marked); blocked storage keeps them for this session only. */
export function savePlanMarks(s: MarksStore | null, scope: string, build: string | null, m: TradeMarks): void {
  const got = m.got.slice(-PLAN_MARKS_MAX);
  const picks = Object.fromEntries(Object.entries(m.picks).slice(-PLAN_MARKS_MAX));
  try {
    if (!got.length && !Object.keys(picks).length) s?.removeItem(PLAN_MARKS_PREFIX + scope);
    else s?.setItem(PLAN_MARKS_PREFIX + scope, JSON.stringify({ build, picks, got }));
  } catch {
    /* storage blocked */
  }
}

/** Picking option `i` of a slot in the sum (as on a trade): the new picks, or null for no such slot. */
export function planPick(plan: TradePlan, picks: Picks, slot: string, i: number): Picks | null {
  const c = plan.choices.find((x) => x.id === slot);
  if (!c) return null;
  // Re-picking moves the slot last, so the newest picks survive the cap.
  const next = choose(chosenOf(picks, slot, c.pick, c.options.length), c.pick, i);
  const rest = { ...picks };
  delete rest[slot];
  return { ...rest, [slot]: next };
}

/** Ticking a material row (newest last, so the newest ticks survive the cap). */
export function planTick(got: readonly string[], row: string, on: boolean): string[] {
  const rest = got.filter((g) => g !== row);
  return on ? [...rest, row] : rest;
}
