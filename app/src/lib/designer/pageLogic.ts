/**
 * Page logic (docs/plans/specs/v2-panel-designer.md 8): which page of a screen design shows,
 * from what the player is doing. A design holds an ordered list `{ when: Rule, page }`: the first
 * rule that holds picks its page, else the default page. A change waits `wait_ms` (default 1000)
 * so the page does not flicker; a page picked by hand pauses following until the context (which
 * rule holds) changes, or until "Follow again".
 *
 * The built-in list is today's Follow table (lib/followPage.ts) written as rules over signals:
 * quantum travel, a mining or salvage operator mode, a ground vehicle, a ship, on foot. A new
 * design starts with it, every rule showing its first page, so nothing changes until it is edited.
 *
 * Evaluated here for drawing (the Cockpit view and the display window). Wherever a rule decides
 * what is served to another device or an overlay, Rust must evaluate it too (not built yet).
 * Pure: the clock is passed in. Node tests (tests/designerpagelogic.test.ts).
 */
import { evalRule, validateRule, type Rule, type RuleValues } from './rules.ts';

export const MAX_LOGIC_RULES = 16;
export const WAIT_MS_DEFAULT = 1000;
export const WAIT_MS_MAX = 10_000;

export interface PageRule {
  when: Rule;
  /** A page id of the design. */
  page: string;
}

export interface PageLogic {
  /** Follow what I'm doing: off, the page stays where it is picked. */
  on: boolean;
  rules: PageRule[];
  /** The page when no rule holds; null: the first page. */
  default: string | null;
  wait_ms: number;
}

/** The Follow table's contexts in its order, each as a rule over signals. */
export const FOLLOW_RULES: readonly { context: string; label: string; when: Rule }[] = [
  { context: 'quantum', label: 'Quantum travel', when: { any: [{ signal: 'ship.quantum.state', is: 'aligning' }, { signal: 'ship.quantum.state', is: 'traveling' }] } },
  { context: 'mining', label: 'Mining', when: { signal: 'control.operator_mode', is: 'MINING' } },
  { context: 'salvage', label: 'Salvage', when: { signal: 'control.operator_mode', is: 'SALVAGE' } },
  { context: 'ground', label: 'Ground vehicle', when: { all: [{ signal: 'game.in_ship', is: true }, { any: [{ signal: 'ship.vehicle_type', is: 'ground' }, { signal: 'ship.vehicle_type', is: 'gravlev' }, { signal: 'ship.vehicle_type', is: 'boat' }] }] } },
  { context: 'ship', label: 'In a ship', when: { signal: 'game.in_ship', is: true } },
  { context: 'foot', label: 'On foot', when: { signal: 'game.on_foot', is: true } },
];

/** The built-in list a design starts with: every context showing `page`. */
export function builtinLogic(page: string): PageLogic {
  return { on: true, rules: FOLLOW_RULES.map((r) => ({ when: structuredClone(r.when) as Rule, page })), default: page, wait_ms: WAIT_MS_DEFAULT };
}

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const own = (o: Raw, k: string): unknown => (Object.hasOwn(o, k) ? o[k] : undefined);

/** Page logic rebuilt from untrusted input: rules valid and naming a page of `pages`, 16 at most; null when absent or unreadable. */
export function parseLogic(v: unknown, pages: readonly string[]): { logic: PageLogic; dropped: number } | null {
  const o = obj(v);
  if (!o) return null;
  let dropped = 0;
  const rules: PageRule[] = [];
  const raw = own(o, 'rules');
  if (Array.isArray(raw)) {
    for (const r of raw.slice(0, 1000)) {
      const ro = obj(r);
      const page = ro ? own(ro, 'page') : undefined;
      const when = ro ? validateRule(own(ro, 'when')) : null;
      if (rules.length >= MAX_LOGIC_RULES || !when || !when.ok || typeof page !== 'string' || !pages.includes(page)) {
        dropped++;
        continue;
      }
      rules.push({ when: when.rule, page });
    }
  }
  const def = own(o, 'default');
  const wait = own(o, 'wait_ms');
  return {
    logic: {
      on: own(o, 'on') !== false,
      rules,
      default: typeof def === 'string' && pages.includes(def) ? def : null,
      wait_ms: typeof wait === 'number' && Number.isInteger(wait) && wait >= 0 && wait <= WAIT_MS_MAX ? wait : WAIT_MS_DEFAULT,
    },
    dropped,
  };
}

/** The logic with references to a removed page fixed: its rules go, a default naming it falls back to the first page. */
export function dropPageRefs(l: PageLogic, pages: readonly string[]): PageLogic {
  return { ...l, rules: l.rules.filter((r) => pages.includes(r.page)), default: l.default && pages.includes(l.default) ? l.default : null };
}

/** Which rule holds now (its index), or -1 (the default). The "context" a manual pick waits on. */
export function matching(l: PageLogic, values: RuleValues): number {
  return l.rules.findIndex((r) => evalRule(r.when, values));
}

/** The page the rules want now. */
export function wantedPage(l: PageLogic, values: RuleValues, pages: readonly string[]): string {
  const i = matching(l, values);
  const first = pages[0] ?? '';
  if (i >= 0) return l.rules[i]!.page;
  return l.default ?? first;
}

export interface FollowState {
  /** The page shown. */
  shown: string;
  /** A change waiting for `wait_ms`: the page and when it was first wanted. */
  pending: { page: string; since: number } | null;
  /** A manual pick: following waits until the context (`matching`) is no longer this one. */
  paused: { context: number } | null;
  /** When the player was first seen in a vehicle ([`SEAT_SETTLE_MS`]); null on foot. Absent: not looked yet. */
  seated?: number | null;
}

/**
 * How long after taking a seat the operator mode is not believed. The game goes on sending the
 * mode of the last ship (MINING after a mining run) for a moment after the player sits down, so
 * the mining page showed and then gave way to the ship's (owner report, 2026-12-29). Nobody
 * sits down and is mining within this time, so a real mining mode only shows this much later.
 */
export const SEAT_SETTLE_MS = 4000;
const OPERATOR_MODE = 'control.operator_mode';

/** The values the rules read now: without the operator mode while the seat is new. */
function settled(values: RuleValues, seated: number | null, now: number): RuleValues {
  if (seated === null || now - seated >= SEAT_SETTLE_MS || now < seated || !(OPERATOR_MODE in values)) return values;
  const { [OPERATOR_MODE]: _, ...rest } = values;
  return rest;
}

export function startFollow(shown: string): FollowState {
  return { shown, pending: null, paused: null };
}

/**
 * One step: with following on and not paused, the wanted page shows once it has been wanted for
 * `wait_ms`; a pause ends when the context changes (and the new context's page then waits as any
 * change does).
 */
export function followStep(s: FollowState, l: PageLogic, values: RuleValues, pages: readonly string[], now: number): FollowState {
  if (!pages.includes(s.shown) && pages.length) s = { ...s, shown: pages[0]! };
  // Already seated when first looked at (the page opened in flight): nothing to wait for.
  const inShip = values['game.in_ship'] === true;
  const seated = !inShip ? null : s.seated === undefined ? now - SEAT_SETTLE_MS : (s.seated ?? now);
  if (seated !== s.seated) s = { ...s, seated };
  values = settled(values, seated, now);
  if (!l.on) return s.pending || s.paused ? { ...s, pending: null, paused: null } : s;
  if (s.paused) {
    if (matching(l, values) === s.paused.context) return s.pending ? { ...s, pending: null } : s;
    s = { ...s, paused: null };
  }
  const want = wantedPage(l, values, pages);
  if (want === s.shown) return s.pending ? { ...s, pending: null } : s;
  if (!s.pending || s.pending.page !== want) {
    if (l.wait_ms <= 0) return { ...s, shown: want, pending: null };
    return { ...s, pending: { page: want, since: now } };
  }
  // The clock stepped back (a system time change): the wait starts again from now.
  if (now < s.pending.since) return { ...s, pending: { page: want, since: now } };
  if (now - s.pending.since >= l.wait_ms) return { ...s, shown: want, pending: null };
  return s;
}

/** A page picked by hand: shown at once; following pauses until the context changes. */
export function pickPage(s: FollowState, page: string, l: PageLogic, values: RuleValues): FollowState {
  return { shown: page, pending: null, paused: l.on ? { context: matching(l, values) } : null };
}

/** "Follow again": the pause ends; the next step goes to the wanted page (after `wait_ms`). */
export function resumeFollow(s: FollowState): FollowState {
  return { ...s, paused: null };
}
