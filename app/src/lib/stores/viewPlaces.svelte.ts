/**
 * "Place and destination" of one window of this PC (lib/designer/viewer.ts `VIEW_PLACES_KEY`): on by
 * default, kept per window in localStorage, followed when another window changes it (Cockpits >
 * Display settings switches an open display at once). With storage blocked it shows, and a change
 * here counts while the window is open.
 */
import { VIEW_PLACES_KEY, placesShown } from '@/lib/designer/viewer';

function read(key: string): boolean {
  try {
    return placesShown(localStorage.getItem(key));
  } catch {
    return true;
  }
}

class ViewPlaces {
  on = $state(true);
  readonly #key: string;
  constructor(key: string) {
    this.#key = key;
    this.on = read(key);
  }
  /** Read again: another window changed it. */
  follow() {
    this.on = read(this.#key);
  }
  /** False: not kept (storage blocked). */
  set(on: boolean): boolean {
    this.on = on;
    try {
      localStorage.setItem(this.#key, on ? '1' : '0');
      return true;
    } catch {
      return false;
    }
  }
}

const kept = new Map<string, ViewPlaces>();
let watching = false;

/** The switch of a window (`viewer.ts` `viewWin`, `main`, `live`); the same object for every reader in this window. */
export function viewPlaces(win: string): ViewPlaces {
  if (!watching && typeof window !== 'undefined') {
    watching = true;
    // `key` null: the whole storage was cleared.
    window.addEventListener('storage', (e) => {
      for (const [k, v] of kept) if (e.key === null || e.key === k) v.follow();
    });
  }
  const key = VIEW_PLACES_KEY(win);
  let v = kept.get(key);
  if (!v) kept.set(key, (v = new ViewPlaces(key)));
  return v;
}
