/**
 * The one rule shape of the panel designer (docs/plans/specs/v2-panel-designer.md 3.2): used by
 * an element's `show`, a stack case's `when`, a panel's needs and page logic.
 *
 *   { "any": [ { "signal": "control.gear", "is": "DOWN" },
 *              { "all": [ { "signal": "ship.speed", "below": 40 } ] } ] }
 *
 * Leaves: `is`, `not`, `above`, `below`, `between`, exactly one per leaf. Groups: `all`, `any`,
 * never empty. At most 4 levels (a leaf counts as one) and 16 leaves. A pure function of the
 * current values: no memory, no timers.
 *
 * `validateRule` never trusts its input: it rebuilds the rule from named fields and refuses
 * anything else. `evalRule` treats a missing value (no data, no ship, N/A, or an id this build
 * does not know) as "does not hold" for every operator, `not` included.
 *
 * A plugin's live value (`plugin.*`) is in no rule: a plugin must not decide what another panel or
 * page shows (docs/plans/specs/plugin-sandbox.md 22.11). Nor is a value of this PC alone (`pc.*`,
 * pcValues.ts): what a rule shows or hides would tell elsewhere where the player is.
 *
 * Shared cases: fixtures/designer-rules.json (repo root), for the Rust twin to read too.
 */

import { isPcId } from './pcValues.ts';
import { isPluginId } from './pluginValues.ts';
import { isCleanText } from './text.ts';

export const RULE_MAX_DEPTH = 4;
export const RULE_MAX_LEAVES = 16;
/** Longest text an `is` / `not` may compare against (state keys are short). */
export const RULE_MAX_TEXT = 64;
/** Signal ids: dotted lower-case words, as the catalogue names them. */
export const SIGNAL_ID_MAX = 64;
const SIGNAL_ID_RE = /^[a-z][a-z0-9_]*(?:\.[a-z0-9_]+){1,5}$/;

export type RuleScalar = string | number | boolean;

export type RuleLeaf =
  | { signal: string; is: RuleScalar }
  | { signal: string; not: RuleScalar }
  | { signal: string; above: number }
  | { signal: string; below: number }
  | { signal: string; between: [number, number] };

export type RuleGroup = { all: Rule[] } | { any: Rule[] };

export type Rule = RuleLeaf | RuleGroup;

/** The values a rule reads: id to value; null or absent is "no value". */
export type RuleValues = Readonly<Record<string, unknown>>;

export type RuleCheck = { ok: true; rule: Rule } | { ok: false; error: string };

/** Whether a text looks like a catalogue id (known to this build or not). */
export function validSignalId(s: unknown): s is string {
  return typeof s === 'string' && s.length <= SIGNAL_ID_MAX && SIGNAL_ID_RE.test(s);
}

function scalar(v: unknown): RuleScalar | null {
  if (typeof v === 'boolean') return v;
  if (typeof v === 'number') return Number.isFinite(v) ? v + 0 : null;
  // The shared cleaner (text.ts) must give it back unchanged: no hidden or look-alike text.
  if (typeof v === 'string') return v.length <= RULE_MAX_TEXT && isCleanText(v, RULE_MAX_TEXT) ? v : null;
  return null;
}

/** A finite number, -0 read as 0. */
function finite(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? v + 0 : null;
}

const OPS = ['is', 'not', 'above', 'below', 'between'] as const;

class Refused extends Error {}

function build(v: unknown, depth: number, leaves: { n: number }): Rule {
  if (depth > RULE_MAX_DEPTH) throw new Refused(`deeper than ${RULE_MAX_DEPTH} levels`);
  if (!v || typeof v !== 'object' || Array.isArray(v)) throw new Refused('a rule is an object');
  const o = v as Record<string, unknown>;
  const has = (k: string) => Object.prototype.hasOwnProperty.call(o, k);
  if (has('all') || has('any')) {
    if (has('all') && has('any')) throw new Refused('a group is `all` or `any`, not both');
    if (has('signal') || OPS.some(has)) throw new Refused('a group has no signal or operator');
    const key = has('all') ? 'all' : 'any';
    const list = o[key];
    if (Array.isArray(list) && list.length > RULE_MAX_LEAVES) throw new Refused(`more than ${RULE_MAX_LEAVES} leaves`);
    if (!Array.isArray(list) || list.length === 0) throw new Refused(`\`${key}\` is a non-empty list`);
    if (list.length > RULE_MAX_LEAVES) throw new Refused(`more than ${RULE_MAX_LEAVES} leaves`);
    const out: Rule[] = [];
    for (const c of list) out.push(build(c, depth + 1, leaves));
    return key === 'all' ? { all: out } : { any: out };
  }
  // Each field is read once, from the object's own keys.
  const signal = has('signal') ? o.signal : undefined;
  if (!validSignalId(signal)) throw new Refused('a leaf names a signal id');
  if (isPluginId(signal)) throw new Refused('a live value of a plugin cannot be used in a rule');
  if (isPcId(signal)) throw new Refused('a value of this PC alone cannot be used in a rule');
  const ops = OPS.filter(has);
  if (ops.length !== 1) throw new Refused('a leaf has exactly one operator');
  leaves.n += 1;
  if (leaves.n > RULE_MAX_LEAVES) throw new Refused(`more than ${RULE_MAX_LEAVES} leaves`);
  const opv = o[ops[0]!];
  switch (ops[0]) {
    case 'is':
    case 'not': {
      const s = scalar(opv);
      if (s === null) throw new Refused(`\`${ops[0]}\` takes a short text, a number or true/false`);
      return ops[0] === 'is' ? { signal, is: s } : { signal, not: s };
    }
    case 'above':
    case 'below': {
      const n = finite(opv);
      if (n === null) throw new Refused(`\`${ops[0]}\` takes a number`);
      return ops[0] === 'above' ? { signal, above: n } : { signal, below: n };
    }
    default: {
      const b = opv;
      const lo = Array.isArray(b) && b.length === 2 ? finite(b[0]) : null;
      const hi = Array.isArray(b) && b.length === 2 ? finite(b[1]) : null;
      if (lo === null || hi === null || lo > hi) throw new Refused('`between` takes [low, high], low not above high');
      return { signal, between: [lo, hi] };
    }
  }
}

/** The rule rebuilt from named fields, or why it is refused. Never throws. */
export function validateRule(v: unknown): RuleCheck {
  try {
    return { ok: true, rule: build(v, 1, { n: 0 }) };
  } catch (e) {
    if (e instanceof Refused) return { ok: false, error: e.message };
    throw e;
  }
}

function value(values: RuleValues, id: string): RuleScalar | null {
  if (!Object.prototype.hasOwnProperty.call(values, id)) return null;
  const v = values[id];
  if (typeof v === 'boolean' || typeof v === 'string') return v;
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  return null;
}

/**
 * Whether a (validated) rule holds for these values. A leaf whose value is missing never holds;
 * `is` and `not` compare type and value exactly (`1` is not `"1"`); `between` is inclusive.
 */
export function evalRule(rule: Rule, values: RuleValues, depth = 0): boolean {
  // Safe on input that was never validated: a shape it does not know never holds, never throws.
  if (!rule || typeof rule !== 'object' || Array.isArray(rule) || depth > RULE_MAX_DEPTH || !values || typeof values !== 'object') return false;
  const r = rule as Record<string, unknown>;
  const has = (k: string) => Object.prototype.hasOwnProperty.call(r, k);
  if (has('all')) return Array.isArray(r.all) && r.all.length > 0 && r.all.every((x) => evalRule(x as Rule, values, depth + 1));
  if (has('any')) return Array.isArray(r.any) && r.any.some((x) => evalRule(x as Rule, values, depth + 1));
  if (typeof r.signal !== 'string') return false;
  const v = value(values, r.signal);
  if (v === null) return false;
  if (has('is')) return v === r.is;
  if (has('not')) return v !== r.not;
  if (typeof v !== 'number') return false;
  if (has('above')) return typeof r.above === 'number' && v > r.above;
  if (has('below')) return typeof r.below === 'number' && v < r.below;
  const b = r.between;
  return Array.isArray(b) && typeof b[0] === 'number' && typeof b[1] === 'number' && v >= b[0] && v <= b[1];
}

/** Every signal id a rule reads, in order of first use. */
export function ruleSignals(rule: Rule, out: string[] = []): string[] {
  if ('all' in rule) for (const r of rule.all) ruleSignals(r, out);
  else if ('any' in rule) for (const r of rule.any) ruleSignals(r, out);
  else if (!out.includes(rule.signal)) out.push(rule.signal);
  return out;
}
