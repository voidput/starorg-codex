/** The overlay's alert cards: at most 3, a repeat of the same rule within 10 s folds into one ("x2"). */
import type { AlertData } from './types';

/** Shown alert cards at most. */
export const MAX_CARDS = 3;
/** A repeat of the same rule within this long folds into the shown card ("x2"). */
export const FOLD_MS = 10_000;
/** How long the page waits, disconnected, before it hides or dims every widget. */
export const STALE_GRACE_MS = 5000;

export interface Card extends AlertData {
  count: number;
  until: number;
  shownAt: number;
}

/**
 * A new alert added to the cards: folded into a same-rule card shown less than 10 s ago, else in
 * front; the list cut at 3. A folded card keeps its first `seq` (the list is keyed on it, so the
 * card updates in place instead of leaving and coming back).
 */
export function addCard(cards: readonly Card[], a: AlertData, now: number): Card[] {
  const same = cards.find((c) => c.rule === a.rule && now - c.shownAt < FOLD_MS);
  if (same) return cards.map((c) => (c === same ? { ...c, ...a, seq: c.seq, count: c.count + 1, until: now + a.ttl_ms, shownAt: now } : c));
  return [{ ...a, count: 1, until: now + a.ttl_ms, shownAt: now }, ...cards].slice(0, MAX_CARDS);
}

/** Cards still in time. */
export function liveCards(cards: readonly Card[], now: number): Card[] {
  return cards.filter((c) => c.until > now);
}
