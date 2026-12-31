/**
 * Which screen design a window shows (localStorage, per window: `VIEW_DESIGN_KEY`), written and
 * read back. Beside a pack's screen, or one a display set names, its name is kept, so the place
 * says what is missing once it is gone.
 */
import { builtinDesignOf } from '@/lib/designer/builtins/designs';
import { VIEW_CHOSEN_KEY, VIEW_DESIGN_KEY, VIEW_NAME_KEY } from './viewer';
import { designer } from './store.svelte';

/** Kept as a choice (`VIEW_CHOSEN_KEY`). `name`: used when it is no pack's screen. */
export function writeScreen(win: string, id: string, name: string | null = null): void {
  const it = designer.packItems.find((x) => x.ref === id && x.screen);
  const label = it ? `${it.packName}: ${it.name}` : name;
  try {
    if (label) localStorage.setItem(VIEW_NAME_KEY(win), label);
    else localStorage.removeItem(VIEW_NAME_KEY(win));
    localStorage.setItem(VIEW_DESIGN_KEY(win), id);
    localStorage.setItem(VIEW_CHOSEN_KEY(win), '1');
  } catch {
    /* storage blocked: the first design shows */
  }
}

/** The screen this window should show and cannot: "missing: <pack>: <screen>"; null when it is there. */
export function missingScreen(win: string, id: string | null): string | null {
  // A ready-made screen ships with the app: it is never missing.
  if (!id || !designer.loaded || builtinDesignOf(id) || designer.shown.some((d) => d.id === id)) return null;
  try {
    const name = localStorage.getItem(VIEW_NAME_KEY(win));
    return name ? `missing: ${name.slice(0, 120)}` : null;
  } catch {
    return null;
  }
}
