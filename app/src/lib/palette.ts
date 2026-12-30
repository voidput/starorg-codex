/**
 * Ctrl+K: what its search answers and where a pick opens. The backend searches cached data only
 * (`palette_search`); settings are searched here (lib/settings.ts). Pure, unit-tested.
 */
import type { HitKind, HitTarget, PaletteHit, PaletteSearch } from './contract/types.ts';
import type { OnlyId } from '../components/wizard/features.ts';
import type { ScreenId } from './nav.ts';

/** Rows per group, and the shortest text that is searched (`starorg_core::palette::MIN_QUERY`). */
export const PER_GROUP = 5;
export const MIN_QUERY = 2;
/** Pause after a key before the backend is asked, in ms. */
export const SEARCH_WAIT = 150;

export const GROUP_LABEL: Record<HitKind, string> = {
  ship: 'Ships',
  mission: 'Missions',
  blueprint: 'Blueprints',
  'shop-item': 'Items in shops',
  'loot-item': 'Items in loot',
  record: 'Game records',
};

/** The screen a hit opens. */
export function screenOf(t: HitTarget): ScreenId {
  switch (t.to) {
    case 'ship':
      return 'ships';
    case 'blueprint':
    case 'blueprint-mission':
      return 'blueprints';
    case 'mission-text':
      return 'strings';
    case 'shop-item':
      return 'shops';
    case 'loot-item':
      return 'loot';
    case 'record':
      return 'explorer';
  }
}

/** The ways into setup: all of it (`only` null), or one part. A part this build does not have is left out. */
export const SETUP_COMMANDS: readonly { id: string; label: string; only: OnlyId | null }[] = [
  { id: 'setup', label: 'Open setup', only: null },
  { id: 'setup-strings', label: 'Set up game text', only: 'strings' },
  { id: 'setup-telemetry', label: 'Set up Live telemetry', only: 'telemetry' },
  { id: 'setup-screens', label: 'Set up screens and MFDs', only: 'screens' },
  { id: 'setup-game-overlay', label: 'Set up overlays: over the game', only: 'gameOverlay' },
  { id: 'setup-stream-overlay', label: 'Set up overlays: streaming (OBS)', only: 'streamOverlay' },
  { id: 'setup-phone', label: 'Set up a phone or tablet', only: 'phone' },
  { id: 'setup-startup', label: 'Set up starting with the PC', only: 'startup' },
];

/** Something the search could not look in, and the way to fix it. */
export interface Unread {
  id: 'setup' | 'read' | 'shops';
  text: string;
  /** What the row's action does, in words. */
  action: string;
}

/** What is not read yet for this channel, most useful first. Never reads anything itself. */
export function unread(r: Pick<PaletteSearch, 'game_data' | 'shops' | 'loot'>, channel: string): Unread[] {
  if (r.game_data === 'not-set-up') return [{ id: 'setup', text: `Ships, missions, blueprints and loot of ${channel} need setup first`, action: 'Open setup' }];
  const out: Unread[] = [];
  const parts = [r.game_data === 'missing' ? 'Ships, missions and blueprints' : null, r.loot !== 'ready' ? 'loot' : null].filter((x) => x !== null);
  if (parts.length) {
    const what = parts.join(' and ').replace('missions and blueprints and loot', 'missions, blueprints and loot');
    out.push({ id: 'read', text: `${what[0]!.toUpperCase()}${what.slice(1)} of ${channel} not read yet`, action: 'Read game data' });
  }
  if (r.shops === 'missing') out.push({ id: 'shops', text: 'Shop prices are not downloaded', action: 'Open the setting' });
  return out;
}

/** Whether a hit of the last answer may stay while the next is on its way: it holds every word. */
export function stillMatches(h: Pick<PaletteHit, 'name'>, query: string): boolean {
  const name = h.name.toLowerCase();
  return query.toLowerCase().split(/\s+/).every((w) => name.includes(w));
}

/** The next row of `n`, kept inside the list; -1 for an empty list. */
export function step(sel: number, n: number, key: string): number | null {
  const last = n - 1;
  if (key === 'ArrowDown') return Math.min(last, sel + 1);
  if (key === 'ArrowUp') return Math.max(Math.min(0, last), sel - 1);
  if (key === 'PageDown') return Math.min(last, sel + 8);
  if (key === 'PageUp') return Math.max(Math.min(0, last), sel - 8);
  return null;
}
