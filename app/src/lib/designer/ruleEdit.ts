/**
 * The rule builder's model (docs/plans/specs/v2-panel-designer.md 3.2, 5.1 "Show when"): edits
 * of one rule as pure functions, addressed by a path of indexes through its groups. Every edit
 * that would pass the caps (depth 4 with a leaf as a level, 16 leaves) or make an invalid rule
 * returns null, so the builder can disable the control that would do it. Pure; node tests
 * (tests/designerruleedit.test.ts).
 */
import { RULE_MAX_DEPTH, RULE_MAX_LEAVES, validateRule, type Rule, type RuleLeaf, type RuleScalar } from './rules.ts';
import type { SignalDef } from './signals.ts';

export type RulePath = readonly number[];
export const LEAF_OPS = ['is', 'not', 'above', 'below', 'between'] as const;
export type LeafOp = (typeof LEAF_OPS)[number];
export const OP_WORDS: Readonly<Record<LeafOp, string>> = { is: 'is', not: 'is not', above: 'is above', below: 'is below', between: 'is between' };

export const isGroup = (r: Rule): r is { all: Rule[] } | { any: Rule[] } => 'all' in r || 'any' in r;
export const groupKind = (r: Rule): 'all' | 'any' | null => ('all' in r ? 'all' : 'any' in r ? 'any' : null);
export const childrenOf = (r: Rule): Rule[] => ('all' in r ? r.all : 'any' in r ? r.any : []);

/** Levels, a leaf counting as one (the format's depth). */
export function ruleDepth(r: Rule): number {
  return isGroup(r) ? 1 + Math.max(0, ...childrenOf(r).map(ruleDepth)) : 1;
}

export function ruleLeafCount(r: Rule): number {
  return isGroup(r) ? childrenOf(r).reduce((n, c) => n + ruleLeafCount(c), 0) : 1;
}

export function nodeAt(root: Rule | undefined, path: RulePath): Rule | null {
  let n: Rule | undefined = root;
  for (const i of path) {
    if (!n || !isGroup(n)) return null;
    n = childrenOf(n)[i];
  }
  return n ?? null;
}

function rebuild(r: Rule, path: RulePath, fn: (n: Rule) => Rule | null): Rule | null {
  if (!path.length) return fn(r);
  if (!isGroup(r)) return r;
  const kind = groupKind(r)!;
  const kids = childrenOf(r);
  const [i, ...rest] = path;
  if (i === undefined || !kids[i]) return r;
  const changed = rebuild(kids[i], rest, fn);
  const next = changed === null ? kids.filter((_, k) => k !== i) : kids.map((c, k) => (k === i ? changed : c));
  if (!next.length) return null;
  return kind === 'all' ? { all: next } : { any: next };
}

/** Within the caps and valid; else null. */
function checked(r: Rule | null): Rule | null {
  if (r === null) return null;
  if (ruleDepth(r) > RULE_MAX_DEPTH || ruleLeafCount(r) > RULE_MAX_LEAVES) return null;
  const v = validateRule(r);
  return v.ok ? v.rule : null;
}

/** The node at `path` replaced (a leaf edited, a group's kind changed). */
export function setNode(root: Rule, path: RulePath, node: Rule): Rule | null {
  return checked(rebuild(root, path, () => node));
}

/** The node at `path` removed; an emptied group goes too; the whole rule gone gives `undefined`. */
export function removeNode(root: Rule, path: RulePath): Rule | undefined {
  if (!path.length) return undefined;
  return rebuild(root, path, () => null) ?? undefined;
}

/**
 * A leaf (or a one-leaf group of `group` kind) added to the group at `path`. On a leaf root (or
 * no rule) the root becomes an `all` group of both. Null past the caps.
 */
export function addInto(root: Rule | undefined, path: RulePath, leaf: RuleLeaf, group?: 'all' | 'any'): Rule | null {
  const add: Rule = group ? (group === 'all' ? { all: [leaf] } : { any: [leaf] }) : leaf;
  if (!root) return checked(add);
  if (!path.length && !isGroup(root)) return checked({ all: [root, add] });
  return checked(
    rebuild(root, path, (n) => {
      if (!isGroup(n)) return n;
      const kids = [...childrenOf(n), add];
      return groupKind(n) === 'all' ? { all: kids } : { any: kids };
    }),
  );
}

/** Whether a leaf (`group` unset) or a group can be added at `path` without passing the caps. */
export function canAdd(root: Rule | undefined, path: RulePath, group = false): boolean {
  const probe: RuleLeaf = { signal: 'x.probe', is: true };
  return addInto(root, path, probe, group ? 'all' : undefined) !== null;
}

/** A group's kind switched between all and any. */
export function setGroupKind(root: Rule, path: RulePath, kind: 'all' | 'any'): Rule | null {
  return checked(rebuild(root, path, (n) => (isGroup(n) ? (kind === 'all' ? { all: childrenOf(n) } : { any: childrenOf(n) }) : n)));
}

export interface LeafParts {
  signal: string;
  op: LeafOp;
  /** `is` / `not`: a scalar; `above` / `below`: a number; `between`: two numbers. */
  value: RuleScalar | [number, number];
}

export function leafParts(l: RuleLeaf): LeafParts {
  if ('is' in l) return { signal: l.signal, op: 'is', value: l.is };
  if ('not' in l) return { signal: l.signal, op: 'not', value: l.not };
  if ('above' in l) return { signal: l.signal, op: 'above', value: l.above };
  if ('below' in l) return { signal: l.signal, op: 'below', value: l.below };
  return { signal: l.signal, op: 'between', value: l.between };
}

/** A leaf from its parts; the value is coerced to what the operator takes (null when it cannot be). */
export function makeLeaf(signal: string, op: LeafOp, value: unknown): RuleLeaf | null {
  const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : typeof v === 'string' && v.trim() !== '' && Number.isFinite(Number(v)) ? Number(v) : null);
  let leaf: RuleLeaf;
  if (op === 'is' || op === 'not') {
    const s: RuleScalar | null = typeof value === 'boolean' || typeof value === 'number' ? value : typeof value === 'string' ? value : null;
    if (s === null) return null;
    leaf = op === 'is' ? { signal, is: s } : { signal, not: s };
  } else if (op === 'between') {
    const pair = Array.isArray(value) ? value : [value, value];
    const a = num(pair[0]);
    const b = num(pair[1]);
    if (a === null || b === null) return null;
    leaf = { signal, between: [Math.min(a, b), Math.max(a, b)] };
  } else {
    const n = num(Array.isArray(value) ? value[0] : value);
    if (n === null) return null;
    leaf = op === 'above' ? { signal, above: n } : { signal, below: n };
  }
  const v = validateRule(leaf);
  return v.ok ? (v.rule as RuleLeaf) : null;
}

/** Operators that make sense for a signal's kind. */
export function opsFor(def: SignalDef | undefined): LeafOp[] {
  if (!def) return [...LEAF_OPS];
  const t = def.kind.t;
  if (t === 'number' || t === 'count' || t === 'time_ms' || t === 'pulse' || t === 'alert_pulse') return ['above', 'below', 'between', 'is', 'not'];
  return ['is', 'not'];
}

/** The values an `is` / `not` may pick from (a state's keys, yes and no), or null for typed values. */
export function choicesFor(def: SignalDef | undefined): RuleScalar[] | null {
  if (!def) return null;
  const k = def.kind;
  if (k.t === 'state') return [...k.keys];
  if (k.t === 'bool' || k.t === 'alert_level') return [true, false];
  return null;
}

/** A sensible first leaf for a signal: its first state, yes, or above the middle of its range. */
export function defaultLeaf(id: string, def: SignalDef | undefined): RuleLeaf {
  const k = def?.kind;
  if (k?.t === 'state' && k.keys.length) return { signal: id, is: k.keys[k.keys.length > 1 ? 1 : 0]! };
  if (k?.t === 'bool' || k?.t === 'alert_level') return { signal: id, is: true };
  if (k?.t === 'number' && k.min !== null && k.max !== null) return { signal: id, above: Math.round(((k.min + k.max) / 2) * 100) / 100 };
  if (k && k.t !== 'text') return { signal: id, above: 0 };
  return { signal: id, is: 'ON' };
}

const scalarWords = (v: RuleScalar | [number, number]) => (Array.isArray(v) ? `${v[0]} and ${v[1]}` : typeof v === 'boolean' ? (v ? 'yes' : 'no') : String(v));

/** The rule in plain words: "control.gear is DOWN and (ship.speed is below 40 or ...)". */
export function ruleWords(r: Rule | undefined, depth = 0): string {
  if (!r) return 'always';
  if (!isGroup(r)) {
    const p = leafParts(r);
    return `${p.signal} ${OP_WORDS[p.op]} ${scalarWords(p.value)}`;
  }
  const joined = childrenOf(r)
    .map((c) => ruleWords(c, depth + 1))
    .join(groupKind(r) === 'all' ? ' and ' : ' or ');
  return depth > 0 && childrenOf(r).length > 1 ? `(${joined})` : joined;
}
