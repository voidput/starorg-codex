/**
 * Why a panel's keys cannot be pressed now, said once in the panel's head instead of on every key
 * ("Not available now" on four keys wrapped to five lines on a phone). Each key tells its panel its
 * reason (or none) while it is drawn; the key itself shows a dimmed face and carries the reason in
 * its tooltip and spoken name.
 */
import { getContext, setContext, untrack } from 'svelte';

const KEY = Symbol('cp-keys-off');
let next = 0;

export class KeysOff {
  reasons = $state<Record<string, string>>({});
  set(id: string, why: string): void {
    if (this.reasons[id] !== why) this.reasons[id] = why;
  }
  drop(id: string): void {
    if (id in this.reasons) delete this.reasons[id];
  }
  /** Each reason once, in the order the keys first gave them. */
  get words(): string[] {
    return [...new Set(Object.values(this.reasons))];
  }
}

/** The panel's list (PanelBody). */
export function provideKeysOff(): KeysOff {
  const k = new KeysOff();
  setContext(KEY, k);
  return k;
}

/** A key's reason for its panel, kept while the key is drawn (ControlKey, KeyStill). Outside a panel: nothing. */
export function reportKeyOff(why: () => string | null): void {
  const list = getContext<KeysOff | undefined>(KEY);
  if (!list) return;
  const id = `k${next++}`;
  // Only the reason is followed: the list is written untracked, or each write would run this again.
  $effect(() => {
    const w = why();
    untrack(() => (w ? list.set(id, w) : list.drop(id)));
    return () => untrack(() => list.drop(id));
  });
}
