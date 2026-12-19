/**
 * Settings page navigation state: the open category and the "Find a setting" query, kept while
 * the app runs (coming back to Settings opens the category you left), and `revealSetting`, which
 * opens a category, scrolls a setting into view, highlights it briefly and focuses its control.
 */
import { tick } from 'svelte';
import { SETTINGS_INDEX, type SettingsCat } from '@/lib/settings';
import type { Settings } from '@/lib/contract/types';
import { app } from '@/lib/stores/app.svelte';

class SettingsNav {
  cat = $state<SettingsCat>('game');
  query = $state('');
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

/** Opens `cat`, clears the search, then scrolls to `anchor` (an element id or an index entry id) and flashes it. */
export async function revealSetting(cat: SettingsCat, anchor?: string | null): Promise<void> {
  settingsNav.cat = cat;
  settingsNav.query = '';
  await tick();
  const main = document.getElementById('main');
  if (!anchor) {
    main?.scrollTo({ top: 0 });
    return;
  }
  const entry = SETTINGS_INDEX.find((e) => e.id === anchor || e.anchor === anchor);
  const ids = [anchor, entry?.anchor, entry?.fallback].filter((x): x is string => !!x);
  let el: HTMLElement | null = null;
  for (const id of ids) {
    el = document.getElementById(id);
    if (el) break;
  }
  if (!el) return;
  const row = (el.closest('[data-setting-row]') as HTMLElement | null) ?? el;
  row.scrollIntoView({ block: 'center' });
  row.classList.remove('setting-flash');
  void row.offsetWidth;
  row.classList.add('setting-flash');
  setTimeout(() => row.classList.remove('setting-flash'), 1700);
  const target = el.matches(FOCUSABLE) ? el : (el.querySelector<HTMLElement>(FOCUSABLE) ?? null);
  target?.focus({ preventScroll: true });
}
