// Ore targets (docs/plans/specs/ore-targets.md): resources the player wants to mine, kept per
// install and channel on this PC. Added from the Blueprints plan's summed materials ("Mine
// these") or by hand on Mining; shown and filtered on Mining and marked in a scan's ores.
// A target is keyed by the resource's name, lowercased: the plan names a resource by its name,
// Mining by its record, so a target matches a mineral whose name or refined name is the same.
import type { TotalRow } from './wikelo.ts';

export interface MiningTarget {
  /** The resource's name, trimmed and lowercased. */
  key: string;
  /** As shown. */
  name: string;
  /** SCU the plan needs; null when added by hand. */
  scu: number | null;
  /** The highest lowest-quality the plan asks for, else null. */
  min_quality: number | null;
  from: 'plan' | 'hand';
}

export const TARGETS_PREFIX = 'starorg.mining.targets.v1:';
/** At most this many targets are kept (oldest go first). */
export const TARGETS_MAX = 100;

export interface TargetsStore {
  getItem(k: string): string | null;
  setItem(k: string, v: string): void;
  removeItem(k: string): void;
}

export const targetKey = (name: string): string => name.trim().toLowerCase();

/** The target a mineral (by its name and refined name) is, if any. */
export function targetFor(targets: readonly MiningTarget[], name: string, refined?: string | null): MiningTarget | null {
  const a = targetKey(name);
  const b = refined ? targetKey(refined) : null;
  return targets.find((t) => t.key === a || (b !== null && t.key === b)) ?? null;
}

const larger = (a: number | null, b: number | null) => (a === null ? b : b === null ? a : Math.max(a, b));

/**
 * Adds or updates targets (newest last). Adding one again moves it last; a plan amount replaces
 * the old amount (the plan was summed again), an entry by hand keeps it; the larger quality wins
 * and "from the plan" sticks. Past the cap the oldest go.
 */
export function addTargets(targets: readonly MiningTarget[], add: readonly Omit<MiningTarget, 'key'>[]): MiningTarget[] {
  let out = [...targets];
  for (const a of add) {
    const key = targetKey(a.name);
    if (!key) continue;
    const old = out.find((t) => t.key === key);
    out = out.filter((t) => t.key !== key);
    out.push({
      key,
      name: a.name.trim(),
      scu: a.from === 'plan' ? a.scu : (old?.scu ?? a.scu),
      min_quality: larger(old?.min_quality ?? null, a.min_quality),
      from: old?.from === 'plan' || a.from === 'plan' ? 'plan' : 'hand',
    });
  }
  return out.slice(-TARGETS_MAX);
}

export const removeTarget = (targets: readonly MiningTarget[], key: string): MiningTarget[] => targets.filter((t) => t.key !== key);

/** The plan's SCU rows not ticked as had: what "Mine these" adds. */
export function planTargets(rows: readonly TotalRow[], got: ReadonlySet<string>): Omit<MiningTarget, 'key'>[] {
  return rows
    .filter((r) => r.unit === 'SCU' && !got.has(r.id) && r.amount > 0)
    .map((r) => ({ name: r.name, scu: r.amount, min_quality: r.min_quality, from: 'plan' as const }));
}

const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : null);

/** Saved targets for `scope` (install/channel); anything unreadable reads as none. */
export function loadTargets(s: TargetsStore | null, scope: string): MiningTarget[] {
  try {
    const raw: unknown = JSON.parse(s?.getItem(TARGETS_PREFIX + scope) ?? 'null');
    if (!Array.isArray(raw)) return [];
    const ok: Omit<MiningTarget, 'key'>[] = [];
    for (const r of raw) {
      if (!r || typeof r !== 'object') continue;
      const o = r as Record<string, unknown>;
      if (typeof o.name !== 'string' || !o.name.trim()) continue;
      ok.push({ name: o.name, scu: num(o.scu), min_quality: num(o.min_quality), from: o.from === 'plan' ? 'plan' : 'hand' });
    }
    return addTargets([], ok);
  } catch {
    return [];
  }
}

/** Saves the targets (or forgets the scope when there are none); blocked storage is ignored. */
export function saveTargets(s: TargetsStore | null, scope: string, targets: readonly MiningTarget[]): void {
  try {
    if (!targets.length) s?.removeItem(TARGETS_PREFIX + scope);
    else s?.setItem(TARGETS_PREFIX + scope, JSON.stringify(targets.slice(-TARGETS_MAX).map(({ name, scu, min_quality, from }) => ({ name, scu, min_quality, from }))));
  } catch {
    /* storage blocked */
  }
}
