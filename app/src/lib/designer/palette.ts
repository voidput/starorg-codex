/**
 * Which accent of a look's `palette` goes where (docs/plans/specs/v2-panel-designer.md 5.2). Fixed
 * by place, never by chance, so a cockpit looks the same each time it opens:
 *
 * - A panel's frame, title and rail take the accents in turn, by the panel's place in its page's own
 *   list (`turn`): the same in every arrangement of the page. A panel on its own takes the first.
 * - `spread` `parts`: the instruments in the panel go on from there, by their place in it.
 * - Keys go by what they work on (`keyGroup`): flying, weapons, power, sensors, the body. The same
 *   kind of key has the same colour on every panel.
 *
 * Every colour that says something (`ok`, `warn`, `danger`) stays the look's own, and `checkLook`
 * keeps the accents apart from them. Worked out once per look and turn: nothing here runs with the
 * values. Pure; node tests (tests/designerpalette.test.ts).
 */
import { MIN_TEXT_CONTRAST, contrastRatio, inkOn, type Look } from './look.ts';
import type { DrawElement } from './panel.ts';

const at = <T>(list: readonly T[], i: number): T => list[((i % list.length) + list.length) % list.length]!;
const alphaOf = (hex: string) => hex.slice(7);

/** The most a track may have of its accent: more, and a bar that is nearly empty looks full. */
const MAX_TRACK = 0x4c;
/** An accent's own track: as strong as the look's, up to `MAX_TRACK` (a look may have a solid one). */
const trackOf = (look: Look, accent: string): string => accent + Math.min(MAX_TRACK, parseInt(alphaOf(look.colour.track) || 'ff', 16)).toString(16).padStart(2, '0');

const seen = new WeakMap<Look, Look[]>();
/** The look a panel is drawn in at `turn`: its accent and what follows from it. Without a palette, the look itself. */
export function turnLook(look: Look, turn = 0): Look {
  const p = look.palette;
  if (!p?.accents?.length) return look;
  const n = ((turn % p.accents.length) + p.accents.length) % p.accents.length;
  const made = seen.get(look) ?? [];
  seen.set(look, made);
  return (made[n] ??= {
    ...look,
    colour: {
      ...look.colour,
      accent: p.accents[n]!,
      on_accent: inkOn(p.accents[n]!, look),
      // As strong as the look's own edge, in this accent.
      edge: p.accents[n]! + alphaOf(look.colour.edge),
      track: trackOf(look, p.accents[n]!),
      // A title is read: an accent too dark for that keeps the look's heading.
      heading: contrastRatio(p.accents[n]!, look.colour.surface, look.colour.bg.slice(0, 7)) >= MIN_TEXT_CONTRAST ? p.accents[n]! : look.colour.heading,
    },
    // The rail's blocks start at the panel's own accent, unless the look names them.
    frame: { ...look.frame, rail_colors: look.frame.rail_colors.length ? look.frame.rail_colors : p.accents.map((_, i) => at(p.accents, n + i)) },
  });
}

const KEYS: readonly (readonly [RegExp, number])[] = [
  [/^_emote_|^_pc_|_(flashlight|visor|helmet|mobiglas|stance|inventory)_/, 4],
  [/_(weapon|gun|missile|gimbal|counter|countermeasure|target|decoy|noise|pip)s?_/, 1],
  [/_(power|shield|cooler|engine|flightready|thrust|thruster|capacitor)s?_/, 2],
  [/_(scan|scanning|ping|starmap|quantum|mining|salvage|tractor|light|headlight|hail|atc|esp|focus)s?_/, 3],
];
/** An action's words between underscores ("toggleEquipHelmet" too), so "light" is never found in "flight". */
const wordsOf = (action: string): string => `_${action.replace(/([a-z])([A-Z])/g, '$1_$2').toLowerCase()}_`;
/** What an action works on: 0 flying, landing and doors, 1 weapons, 2 power, 3 sensors and tools, 4 the body. */
export const keyGroup = (action: string): number => KEYS.find(([re]) => re.test(wordsOf(action)))?.[1] ?? 0;

function actionOf(e: DrawElement): string | null {
  if (e.kind === 'button') return e.action;
  if (e.kind === 'toggle') return e.on;
  if (e.kind === 'selector' || e.kind === 'wheel') return e.items[0]?.action ?? '';
  if (e.kind === 'stepper') return e.plus;
  if (e.kind === 'page' || e.kind === 'pages' || e.kind === 'sounds' || e.kind === 'app_switch' || e.kind === 'map' || e.kind === 'wheel_menu' || e.kind === 'logbook') return '';
  if (e.kind === 'emotes') return 'emote_wave';
  return null;
}

/**
 * The accent's place in the palette for an element of a panel at `turn`; null: the panel's own. By
 * the element's own place in the panel, so another one that comes or goes (a rule, a stack) never
 * changes its colour.
 */
export function elementTurn(look: Look, turn: number, e: DrawElement): number | null {
  const p = look.palette;
  if (!p?.accents?.length) return null;
  const action = actionOf(e);
  if (action !== null) return keyGroup(action) % p.accents.length;
  if (p.spread !== 'parts' || e.kind === 'text' || e.kind === 'frame' || e.kind === 'banner' || e.kind === 'party' || e.kind === 'fleet' || e.kind === 'target' || e.kind === 'help' || e.kind === 'squad') return null;
  return (turn + 1 + Math.round(e.at[0] / e.at[2]) + Math.round(e.at[1] / e.at[3])) % p.accents.length;
}

/** The custom properties one element is drawn with at `turn` ('' for the panel's own). */
export function elementVars(look: Look, turn: number | null): string {
  if (turn === null || !look.palette) return '';
  const c = turnLook(look, turn).colour;
  return `; --look-accent: ${c.accent}; --look-on-accent: ${c.on_accent}; --look-track: ${c.track}`;
}

/** The properties the rows of one element (lamps, columns, lines) take turns in: six, so three, four or five accents never meet themselves. */
export function rowVars(look: Look, turn: number): Record<string, string> {
  const p = look.palette;
  if (!p?.accents?.length) return {};
  const n = p.accents.length;
  const order = n === 5 ? [0, 1, 2, 3, 4, 2] : Array.from({ length: 6 }, (_, i) => i);
  return Object.fromEntries(order.map((k, i) => [`--look-p${i + 1}`, at(p.accents, turn + k)]));
}
