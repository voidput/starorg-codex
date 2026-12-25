/**
 * What a Theme picker lists (Cockpits, an open display, a paired device): the looks made to dress a
 * whole cockpit first, then the others, then the player's own and the packs'. The choice itself is
 * lib/designer/viewer.ts `pageLook`; it is kept here, per place, in localStorage; node tests (tests/designerthemes.test.ts).
 */
import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, LOOK_NOTES, THEME_IDS, isBuiltinLookId, type Look } from './look.ts';
import { THEME_MAKER, VIEW_THEME_KEY, parseTheme } from './viewer.ts';

export const OWN_NAME = "Each cockpit's own";
export const MAKER_NAME = "Ship maker's colours";

export interface ThemeItem {
  id: string;
  name: string;
  note: string;
  look: Look;
}
export interface ThemeGroup {
  key: string;
  label: string;
  items: ThemeItem[];
}

export function themeGroups(user: Readonly<Record<string, Look>>): ThemeGroup[] {
  const own = (id: string): ThemeItem => ({ id, name: BUILTIN_LOOKS[id]!.name, note: LOOK_NOTES[id] ?? '', look: BUILTIN_LOOKS[id]! });
  const groups = [
    { key: 'themes', label: 'Themes', items: THEME_IDS.map(own) },
    { key: 'looks', label: 'Plain looks', items: BUILTIN_LOOK_IDS.filter((id) => !THEME_IDS.includes(id) && !id.startsWith('maker-')).map(own) },
    { key: 'user', label: 'Yours and from packs', items: Object.entries(user).map(([id, look]) => ({ id, name: look.name, note: '', look })) },
  ];
  return groups.filter((g) => g.items.length);
}

/** What a choice is called; a look that is gone says so (its cockpit shows its own look). */
export function themeName(theme: string | null, user: Readonly<Record<string, Look>>): string {
  if (!theme) return OWN_NAME;
  if (theme === THEME_MAKER) return MAKER_NAME;
  if (Object.hasOwn(user, theme)) return user[theme]!.name;
  return isBuiltinLookId(theme) ? BUILTIN_LOOKS[theme]!.name : 'Missing look';
}

/** Its colours for a swatch: the ground, then its accents, or the one it has with its headings and figures. */
export function swatch(look: Look): { ground: string; colours: string[] } {
  const c = look.colour;
  const accents = look.palette?.accents ?? [c.accent, c.heading, c.muted];
  return { ground: c.surface.slice(0, 7), colours: [...new Set(accents)].slice(0, 5) };
}

/** The theme picked for a window; null: the cockpit's own look. */
export function readTheme(win: string, key: string = VIEW_THEME_KEY(win)): string | null {
  try {
    return parseTheme(localStorage.getItem(key));
  } catch {
    return null;
  }
}
export function writeTheme(win: string, theme: string | null, key: string = VIEW_THEME_KEY(win)): void {
  try {
    if (theme) localStorage.setItem(key, theme);
    else localStorage.removeItem(key);
  } catch {
    /* storage blocked: each cockpit in its own look */
  }
}
