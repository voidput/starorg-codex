/**
 * Settings page navigation state: the open category and the "Find a setting" query, kept while
 * the app runs (coming back to Settings opens the category you left); the rail tree's expanded
 * categories, kept in localStorage (`TREE_KEY`, read at start so the first paint is right); the
 * section in view (scroll-spy, for the rail's highlight); and `revealSetting`, which opens a
 * category, scrolls a setting into view, highlights it briefly and focuses its control.
 */
import { tick } from 'svelte';
import { pluginOfAnchor } from '@/lib/plugins';
import { TREE_KEY, parseTreeState, revealChain, type SettingsCat } from '@/lib/settings';
import type { Settings } from '@/lib/contract/types';
import { app } from '@/lib/stores/app.svelte';

function readTree(): SettingsCat[] {
  try {
    return parseTreeState(globalThis.localStorage?.getItem(TREE_KEY), 'game');
  } catch {
    return ['game'];
  }
}

class SettingsNav {
  cat = $state<SettingsCat>('game');
  query = $state('');
  /** Categories whose sections show in the rail. Opening a category adds it; only its chevron removes it. */
  expanded = $state<SettingsCat[]>(readTree());
  /** The rail child in view on the open page (scroll-spy), e.g. "alerts"; null at the top. */
  section = $state<string | null>(null);

  isExpanded(c: SettingsCat): boolean {
    return this.expanded.includes(c);
  }

  setExpanded(c: SettingsCat, on: boolean): void {
    if (on === this.isExpanded(c)) return;
    this.expanded = on ? [...this.expanded, c] : this.expanded.filter((x) => x !== c);
    try {
      globalThis.localStorage?.setItem(TREE_KEY, JSON.stringify(this.expanded));
    } catch {
      /* storage blocked: remembered while the app runs */
    }
  }

  toggle(c: SettingsCat): void {
    this.setExpanded(c, !this.isExpanded(c));
  }

  /** Open a category's page (expanding it in the rail). */
  open(c: SettingsCat): void {
    if (this.cat !== c) this.section = null;
    this.cat = c;
    this.query = '';
    this.setExpanded(c, true);
  }
}

export const settingsNav = new SettingsNav();

/** Saves a change to Settings (a clone, changed by `f`); resolves once the save has landed (false if it failed). */
export function patchSettings(f: (s: Settings) => void): Promise<boolean> {
  if (!app.settings) return Promise.resolve(false);
  const s = structuredClone($state.snapshot(app.settings)) as Settings;
  f(s);
  return app.saveSettings(s);
}

const FOCUSABLE = 'button:not([disabled]), [role=switch]:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex="-1"], [data-slot=card-title]';

/** Focus the first of `el` and its matching descendants that takes focus (hidden or disabled ones do not); true when one did. */
function focusIn(el: HTMLElement, sel: string): boolean {
  const list = [...(el.matches(sel) ? [el] : []), ...el.querySelectorAll<HTMLElement>(sel)];
  for (const c of list) {
    c.focus({ preventScroll: true });
    if (document.activeElement === c) return true;
  }
  return false;
}

/** The event a closed section opens on when something in it is asked for (PluginSection.svelte). */
export const REVEAL_EVENT = 'reveal-section';

/** An element by id, waiting up to `ms` for a part of the page that is still being read. */
async function byIdSoon(id: string, ms: number): Promise<HTMLElement | null> {
  const end = performance.now() + ms;
  for (;;) {
    const el = document.getElementById(id);
    if (el || performance.now() > end) return el;
    await new Promise((r) => setTimeout(r, 30));
  }
}

/**
 * Opens `cat`, clears the search, then scrolls to `anchor` (an element id or an index entry id)
 * and flashes it. True when something was shown (the page top counts with no anchor).
 */
export async function revealSetting(cat: SettingsCat, anchor?: string | null): Promise<boolean> {
  settingsNav.open(cat);
  await tick();
  const main = document.getElementById('main');
  if (!anchor) {
    main?.scrollTo({ top: 0 });
    return true;
  }
  // A plugin's switch: its row may still be on its way.
  let el: HTMLElement | null = pluginOfAnchor(anchor) ? await byIdSoon(anchor, 3000) : null;
  for (const id of el ? [] : revealChain(anchor)) {
    el = document.getElementById(id);
    if (el) break;
  }
  if (!el) return false;
  // Closed sections around it open first, or it could be neither seen nor focused.
  el.dispatchEvent(new CustomEvent(REVEAL_EVENT, { bubbles: true }));
  await tick();
  const row = (el.closest('[data-setting-row], [data-plugin]') as HTMLElement | null) ?? el;
  // A tall card goes to the top (its title in view); a row to the middle.
  row.scrollIntoView({ block: main && row.offsetHeight > main.clientHeight * 0.5 ? 'start' : 'center' });
  row.classList.remove('setting-flash');
  void row.offsetWidth;
  row.classList.add('setting-flash');
  setTimeout(() => row.classList.remove('setting-flash'), 1700);
  if (focusIn(el, FOCUSABLE)) return true;
  // Nothing in it takes focus (all disabled or still loading): the setting itself does, so
  // focus never drops to the page.
  if (!row.hasAttribute('tabindex')) row.setAttribute('tabindex', '-1');
  row.focus({ preventScroll: true });
  return true;
}
