/**
 * Which of a part's states holds, and why none can be told: what a drawn part needs of keys.ts. Pure;
 * node tests (tests/designerkeys.test.ts).
 */
import { evalRule, ruleSignals } from './rules.ts';
import type { Rule, RuleValues } from './rules.ts';
import { isMissing, readSignal } from './values.ts';
import type { MissingReading } from './values.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';

/** The first state whose rule holds, or -1. */
export function stateIndex(states: readonly { when: Rule }[], rule: RuleValues): number {
  return states.findIndex((s) => evalRule(s.when, rule));
}

/**
 * Why nothing can be said: every signal the rules read is missing now. Null while at least one is
 * there (then "no rule holds" is an answer), and for rules over nothing.
 */
export function unreadable(rules: readonly Rule[], sig: TelemetrySignals | null): MissingReading | null {
  const ids = [...new Set(rules.flatMap((r) => ruleSignals(r)))];
  if (!ids.length) return null;
  let first: MissingReading | null = null;
  for (const id of ids) {
    const r = readSignal(sig, id);
    if (!isMissing(r)) return null;
    first ??= r;
  }
  return first;
}
