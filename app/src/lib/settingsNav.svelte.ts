/**
 * Settings page navigation state: the open category and the "Find a setting" query, kept while
 * the app runs (coming back to Settings opens the category you left), with the plugin whose own
 * page is open under Add-ons; the rail tree's expanded
 * categories, kept in localStorage (`TREE_KEY`, read at start so the first paint is right); the
 * section in view (scroll-spy, for the rail's highlight); and `revealSetting`, which opens a
 * category, scrolls a setting into view, highlights it briefly and focuses its control.
 */
import { tick } from 'svelte';
import { PLUGINS_KEY, TREE_KEY, parseTreeState, pluginKey, pluginOfSection, revealChain, type SettingsCat, type TreeKey } from '@/lib/settings';
import { groupedTree, pluginAnchor, pluginOfAnchor, pluginParents } from '@/lib/plugins';
import { plugins } from '@/lib/stores/plugins.svelte';
import type { Settings } from '@/lib/contract/types';
import { app } from '@/lib/stores/app.svelte';

function readTree(): TreeKey[] {
  try {
    return parseTreeState(globalThis.localStorage?.getItem(TREE_KEY), 'game');
  } catch {
    return ['game'];
  }
}

class SettingsNav {
  cat = $state<SettingsCat>('game');
  /** The plugin whose own page is open (Add-ons › Plugins › it); null: the category's page. */
  plugin = $state<string | null>(null);
  query = $state('');
  /** Branches that are open in the rail. Opening a page adds its own; only a chevron removes one. */
  expanded = $state<TreeKey[]>(readTree());
  /** The rail child in view on the open page (scroll-spy), e.g. "alerts"; null at the top. */
  section = $state<string | null>(null);

  isExpanded(c: TreeKey): boolean {
    return this.expanded.includes(c);
  }

  setExpanded(c: TreeKey, on: boolean): void {
    if (on === this.isExpanded(c)) return;
    this.expanded = on ? [...this.expanded, c] : this.expanded.filter((x) => x !== c);
    try {
      globalThis.localStorage?.setItem(TREE_KEY, JSON.stringify(this.expanded));
    } catch {
      /* storage blocked: remembered while the app runs */
    }
  }

  toggle(c: TreeKey): void {
    this.setExpanded(c, !this.isExpanded(c));
  }

  /** Open a category's page (expanding it in the rail). */
  open(c: SettingsCat): void {
    if (this.cat !== c || this.plugin) this.section = null;
    this.cat = c;
    this.plugin = null;
    this.query = '';
    this.setExpanded(c, true);
  }

  /** Open a plugin's own page, with every branch above it in the rail. */
  openPlugin(id: string): void {
    this.open('addons');
    this.section = null;
    this.plugin = id;
    this.setExpanded(PLUGINS_KEY, true);
    for (const p of pluginParents(groupedTree(plugins.rows), id)) this.setExpanded(pluginKey(p), true);
    if (plugins.rows.some((p) => p.requires.some((r) => r.id === id))) this.setExpanded(pluginKey(id), true);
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

/** The first of `ids` that is on the page, waiting up to `ms` for a part that is still being read. */
async function firstSoon(ids: readonly string[], ms: number): Promise<HTMLElement | null> {
  const end = performance.now() + ms;
  for (;;) {
    for (const id of ids) {
      const el = document.getElementById(id);
      if (el) return el;
    }
    if (performance.now() > end) return null;
    await new Promise((r) => setTimeout(r, 30));
  }
}

/**
 * Opens `cat`, clears the search, then scrolls to `anchor` (an element id or an index entry id)
 * and flashes it. A setting on a plugin's own page opens that page; with the plugin off the
 * setting is not there, and its row with the switch is what shows. True when something was shown
 * (the page top counts with no anchor).
 */
export async function revealSetting(cat: SettingsCat, anchor?: string | null): Promise<boolean> {
  const plugin = pluginOfSection(anchor);
  if (plugin) {
    await plugins.ensure();
    settingsNav.openPlugin(plugin);
  } else settingsNav.open(cat);
  await tick();
  const main = document.getElementById('main');
  if (!anchor) {
    main?.scrollTo({ top: 0 });
    return true;
  }
  let el: HTMLElement | null = null;
  if (plugin && !pluginOfAnchor(anchor)) {
    // Its settings load after the page: wait for them only while the plugin is on.
    const p = plugins.phase(plugin);
    el = await firstSoon(revealChain(anchor), p === 'on' || p === 'unknown' ? 1500 : 0);
  }
  el ??= await firstSoon(plugin ? [pluginAnchor(plugin), 'plugins'] : revealChain(anchor), plugin ? 1500 : 0);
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
