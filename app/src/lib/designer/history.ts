/**
 * Undo and redo for the designer's editors (docs/plans/specs/v2-panel-designer.md 5.1, cockpit
 * 4.3: 50 steps an edit session). Immutable: every call returns a new history, so a Svelte
 * `$state.raw` holds it and nothing is shared between steps. Pure; node tests
 * (tests/designerhistory.test.ts).
 */

export const HISTORY_STEPS = 50;

export interface History<T> {
  /** Older states, oldest first; at most `cap`. */
  past: readonly T[];
  now: T;
  /** States undone, the next redo first. */
  future: readonly T[];
  cap: number;
  /** The key of the last step: a step with the same key (typing in one field) joins it. */
  key: string | null;
}

export function startHistory<T>(now: T, cap = HISTORY_STEPS): History<T> {
  return { past: [], now, future: [], cap: Math.max(1, Math.floor(cap)), key: null };
}

/**
 * A new state: the old one goes to `past` (the oldest falls off past `cap`), redo is cleared.
 * Same object: unchanged. With `key` equal to the last step's (typing on in one field), the last
 * step is replaced instead, so one field's typing is one undo step.
 */
export function record<T>(h: History<T>, next: T, key: string | null = null): History<T> {
  if (Object.is(next, h.now)) return h;
  if (key !== null && key === h.key && h.past.length) return { ...h, now: next, future: [] };
  const past = [...h.past, h.now];
  return { past: past.length > h.cap ? past.slice(past.length - h.cap) : past, now: next, future: [], cap: h.cap, key };
}

/** Close the current typing step: the next `record` with the same key makes a new step. */
export function seal<T>(h: History<T>): History<T> {
  return h.key === null ? h : { ...h, key: null };
}

export const canUndo = <T>(h: History<T>): boolean => h.past.length > 0;
export const canRedo = <T>(h: History<T>): boolean => h.future.length > 0;

export function undo<T>(h: History<T>): History<T> {
  if (!h.past.length) return h;
  return { past: h.past.slice(0, -1), now: h.past[h.past.length - 1]!, future: [h.now, ...h.future], cap: h.cap, key: null };
}

export function redo<T>(h: History<T>): History<T> {
  if (!h.future.length) return h;
  return { past: [...h.past, h.now], now: h.future[0]!, future: h.future.slice(1), cap: h.cap, key: null };
}
