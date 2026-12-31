/**
 * Which ready-made cockpit setup suggests: one for the Live telemetry page from what the player
 * does most, and one for each other screen from its shape and that. Pure rules
 * (tests/setupsuggest.test.ts); every suggestion can be changed in the step.
 */
import { monitorPixels, type MonitorInfo } from '../../lib/display.ts';
import { shapeOf, type Shape } from '../../lib/designer/shapes.ts';
import { mainOf, screenOrder } from './monitorMap.ts';

export type Activity = 'all' | 'flying' | 'combat' | 'mining' | 'foot';
export const ACTIVITIES: readonly { id: Activity; label: string; words: string }[] = [
  { id: 'all', label: 'A bit of everything', words: 'a bit of everything' },
  { id: 'flying', label: 'Flying', words: 'flying' },
  { id: 'combat', label: 'Combat', words: 'combat' },
  { id: 'mining', label: 'Mining or hauling', words: 'mining or hauling' },
  { id: 'foot', label: 'On foot', words: 'being on foot' },
];

const LIST: Readonly<Record<Activity, readonly string[]>> = {
  all: ['dashboard', 'systems', 'missions', 'status'],
  flying: ['flight', 'systems', 'landing', 'missions'],
  combat: ['combat', 'pilot-essentials', 'systems', 'tactical-mfd'],
  mining: ['mining', 'systems', 'missions', 'status'],
  foot: ['on-foot', 'missions', 'status', 'systems'],
};

export const builtin = (short: string): string => `builtin-design-${short}`;

/** The cockpits for an activity, best first. */
export const cockpitsFor = (a: Activity): string[] => LIST[a].map(builtin);
/** The one for the Live telemetry page. */
export const mainCockpit = (a: Activity): string => builtin(LIST[a][0]!);

function shapeFirst(shape: Shape | null, a: Activity): { ids: string[]; why: string } {
  if (shape === 'strip') return { ids: [...(a === 'combat' ? ['combat'] : []), 'dashboard', 'controls-pad'], why: 'made for a wide strip' };
  if (shape === 'desk') return { ids: ['tactical-mfd'], why: 'made for a small 4:3 screen' };
  if (shape === 'tall' || shape === 'column') return { ids: ['dashboard-phone'], why: 'fits an upright screen' };
  return { ids: [], why: '' };
}

export interface ScreenSuggestion {
  monitor: MonitorInfo;
  /** A ready-made cockpit's id. */
  screen: string;
  why: string;
  /** Ticked at first ([`TICKED`]). */
  use: boolean;
  mode: 'fullscreen';
}

/** Screens ticked at first: each display costs memory, so more than three are the player's own choice. */
const TICKED = 3;

/** One for each screen but the main one, left to right, then top to bottom. */
export function screenSuggestions(monitors: readonly MonitorInfo[], a: Activity): ScreenSuggestion[] {
  const main = mainOf(monitors);
  const used = new Set<string>();
  const words = ACTIVITIES.find((x) => x.id === a)!.words;
  return screenOrder(monitors)
    .filter((m) => m !== main)
    .map((m, i) => {
      const { w, h } = monitorPixels(m);
      const first = shapeFirst(shapeOf(w, h), a);
      const pick = [...first.ids, ...LIST[a], 'dashboard'].find((id) => !used.has(id)) ?? 'dashboard';
      used.add(pick);
      return { monitor: m, screen: builtin(pick), why: first.ids.includes(pick) ? first.why : `for ${words}`, use: i < TICKED, mode: 'fullscreen' };
    });
}
