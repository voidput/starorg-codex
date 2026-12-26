/**
 * The Shops screen's state that outlives the screen for the session: the mode (Items, the
 * search-first offer table, or Shops), the item search's text, and the command palette's
 * "Where to buy …" hand-off. Memory only: a restart starts on Items with an empty search.
 */
import type { ShopsMode } from '@/lib/shops';

class ShopsState {
  mode = $state<ShopsMode>('items');
  /** The item search box. */
  itemQuery = $state('');
  /** An item picked in Ctrl+K (`OfferRow.key`): its comparison opens once the rows are there. */
  itemKey = $state<string | null>(null);
  /**
   * Items -> Shops hand-off: the offer row it came from and the comparison open then, so "Back
   * to item results" reopens it and focuses that row. Cleared when the mode is switched by hand.
   */
  back: { row: string; open: string | null } | null = null;

  /** Palette "Where to buy …": the item search with that text, then the screen. */
  findItem(q: string, go: () => void): void {
    this.mode = 'items';
    this.itemQuery = q.trim();
    go();
  }
}

export const shopsState = new ShopsState();
