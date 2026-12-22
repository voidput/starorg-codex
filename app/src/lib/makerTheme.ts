/**
 * Ship maker theme (docs/plans/specs/maker-theme.md): with Settings > Look and window >
 * Appearance > "Ship maker" on Auto, the app's accent and the cockpit's borders follow the maker
 * of the ship you sit in, as that maker's own HUD draws them (colour, border shape and weight,
 * Drake's amber glass). Values pulled from the game by AdobeWan AVS.
 *
 * Pure: no DOM, no Svelte (lib/makerThemeApply.svelte.ts puts the result on <html>).
 *
 * - The maker comes from the ship's class name prefix (`AEGS_Gladius` -> Aegis), the game's own
 *   manufacturer codes (the same table as `starorg_core::fleet::MAKERS`). The telemetry pages
 *   have no game data loaded, so there is no manufacturer record to prefer; the prefix is what
 *   every ship class carries. The PC's LAN projection (app/src-tauri/src/lan/project.rs) has the
 *   same table; `tests/fixtures/maker-classes.json` keeps both in step.
 * - Only ten makers have a style; every other ship (Crusader, Argo, Aopoa, Banu, Consolidated
 *   Outland, Tumbril, Greycat, an unknown prefix) keeps the normal app theme, and so do on foot
 *   and no ship.
 * - Hysteresis (`keepMaker`): the last ship's maker stays while you are on foot, in a station or
 *   between seats, until a different ship is entered (another maker, or one without a style,
 *   which goes back to the normal theme). So the colours do not flash on every exit. It ends
 *   with the stream (`nextKept`): a new stream session (another channel, a restart) or no frame
 *   forgets it, even when the store swaps the frame within one event.
 * - Light theme: the HUD colours are made for a dark canopy and several are too pale on white
 *   (RSI #C3E4FF is 1.3:1). `lightAccent` lowers its HSL lightness (same hue and saturation,
 *   1% steps) until it reads at 4.5:1 on both light surfaces; dark keeps the HUD colour unless
 *   it fails 4.5:1 on the dark surfaces, where it is lightened the same way. The text on a filled accent
 *   (buttons) is the darker or white, whichever reads better.
 * - Glass (Drake): the 30% amber tint makes the card darker in light (white -> #EDD5B8) and
 *   lighter in dark, so the app's text colours on the card can fall under 4.5:1 (light warning
 *   3.97:1, dark destructive 3.86:1). `glassInk` moves each text token of that theme (`INK`, the
 *   app.css values) and the accent by lightness, the same way as the accent, until it reads on
 *   the tinted card and the plain one; maker-borders.css sets them on the glass card only.
 */

export const MAKER_IDS = ['aegis', 'anvil', 'drake', 'esperia', 'gatac', 'kruger', 'mirai', 'origin', 'rsi', 'misc'] as const;
export type MakerId = (typeof MAKER_IDS)[number];
/** A ship seen: one of the styled makers, or `other` (a ship whose maker has no style). */
export type MakerSeen = MakerId | 'other';

/** How a widget's frame is drawn (app/src/styles/maker-borders.css, `data-maker-border`). */
export type MakerBorder = 'rail' | 'brackets' | 'brackets-dots' | 'round' | 'hex-top' | 'rounded' | 'slant' | 'notched';

/** The Appearance setting: the normal accent, or the ship maker's while telemetry knows a ship. */
export type MakerAccentMode = 'default' | 'auto';

export interface MakerStyle {
  id: MakerId;
  name: string;
  border: MakerBorder;
  /** Line weight in CSS px. */
  weight: number;
  /** The HUD colour, `#RRGGBB`. */
  color: string;
  /** Drake's amber glass behind the cards, `#RRGGBB` at `glassAlpha`; null: none. */
  glass: string | null;
  glassAlpha: number;
  /** In words, for the guide and the setting's hint. */
  shape: string;
}

/** The reference sheet "Maker border styles, v2" (credit: AdobeWan AVS). Values exactly as given. */
export const MAKER_STYLES: Record<MakerId, MakerStyle> = {
  aegis: { id: 'aegis', name: 'Aegis', border: 'rail', weight: 1, color: '#6EDFF3', glass: null, glassAlpha: 0, shape: 'Rail; the thick side follows the position' },
  anvil: { id: 'anvil', name: 'Anvil', border: 'brackets', weight: 1.5, color: '#5FFAEE', glass: null, glassAlpha: 0, shape: 'Brackets' },
  drake: { id: 'drake', name: 'Drake', border: 'brackets-dots', weight: 2.5, color: '#E59A3C', glass: '#C47412', glassAlpha: 0.3, shape: 'Brackets with corner dots, amber glass' },
  esperia: { id: 'esperia', name: 'Esperia', border: 'round', weight: 2, color: '#FC7057', glass: null, glassAlpha: 0, shape: 'Round brackets' },
  gatac: { id: 'gatac', name: 'Gatac', border: 'hex-top', weight: 1, color: '#776EFF', glass: null, glassAlpha: 0, shape: 'Hexagon with a full top bar' },
  kruger: { id: 'kruger', name: 'Kruger', border: 'rounded', weight: 2, color: '#95FDDC', glass: null, glassAlpha: 0, shape: 'Rounded, all sides' },
  mirai: { id: 'mirai', name: 'Mirai', border: 'slant', weight: 1, color: '#3AC2EE', glass: null, glassAlpha: 0, shape: 'Slanted by position' },
  origin: { id: 'origin', name: 'Origin', border: 'round', weight: 1, color: '#92C7FB', glass: null, glassAlpha: 0, shape: 'Round brackets' },
  rsi: { id: 'rsi', name: 'RSI', border: 'notched', weight: 2, color: '#C3E4FF', glass: null, glassAlpha: 0, shape: 'Notched, left and right' },
  misc: { id: 'misc', name: 'MISC', border: 'round', weight: 3, color: '#F1D256', glass: null, glassAlpha: 0, shape: 'Round brackets' },
};

/** The game's manufacturer code at the start of a ship class -> maker. */
const PREFIX: Record<string, MakerId> = {
  AEGS: 'aegis',
  ANVL: 'anvil',
  DRAK: 'drake',
  ESPR: 'esperia',
  GAMA: 'gatac',
  KRIG: 'kruger',
  MRAI: 'mirai',
  ORIG: 'origin',
  RSI: 'rsi',
  MISC: 'misc',
};

export const isMakerId = (v: unknown): v is MakerId => typeof v === 'string' && (MAKER_IDS as readonly string[]).includes(v);

/** The maker of a ship class (`DRAK_Cutlass_Black` -> drake); `other` for a ship without a style; null: no ship. */
export function makerOfClass(cls: string | null | undefined): MakerSeen | null {
  const c = (cls ?? '').trim();
  if (!c) return null;
  const code = c.split('_', 1)[0]!.toUpperCase();
  return PREFIX[code] ?? 'other';
}

/**
 * The ship telemetry knows now: the frame's ship, else the context's while seated in a vehicle.
 * Null on foot, in EVA, at the menu or with no frame.
 */
export function seenShip(frameClass: string | null | undefined, context: { mode: string; ship: string | null } | null | undefined): MakerSeen | null {
  const f = makerOfClass(frameClass);
  if (f) return f;
  if (context && (context.mode === 'pilot' || context.mode === 'gunner' || context.mode === 'crew')) return makerOfClass(context.ship);
  return null;
}

/** Hysteresis: a ship seen replaces the kept maker; no ship keeps it (see the file comment). */
export function keepMaker(kept: MakerSeen | null, seen: MakerSeen | null): MakerSeen | null {
  return seen ?? kept;
}

/** The hysteresis with the stream it belongs to (`session`: the telemetry stream's number; null: none). */
export interface KeptMaker {
  kept: MakerSeen | null;
  session: number | null;
}

/**
 * One step of the hysteresis: no frame forgets the maker; a new stream session starts from
 * nothing (the store clears and sets the frame within one event, so `live` alone would miss it);
 * otherwise `keepMaker`.
 */
export function nextKept(prev: KeptMaker, seen: MakerSeen | null, live: boolean, session: number): KeptMaker {
  if (!live) return { kept: null, session: null };
  const base = prev.session === session ? prev.kept : null;
  return { kept: keepMaker(base, seen), session };
}

/**
 * The ship seen and the mode in force: LAN view's paired page takes both from the PC's word
 * (`remote`, `parseRemoteMaker`); a window of the app takes the setting and its own stream.
 */
export function resolveSeen(
  remote: boolean,
  word: unknown,
  mode: MakerAccentMode,
  frameClass: string | null | undefined,
  context: { mode: string; ship: string | null } | null | undefined,
): { mode: MakerAccentMode; seen: MakerSeen | null } {
  if (remote) return parseRemoteMaker(word);
  return { mode, seen: seenShip(frameClass, context) };
}

/** The maker whose theme shows: Auto and a kept maker with a style; else null (the normal theme). */
export function activeMaker(mode: MakerAccentMode | null | undefined, kept: MakerSeen | null): MakerId | null {
  return mode === 'auto' && kept && kept !== 'other' ? kept : null;
}

/**
 * The PC's word in a LAN event (`maker`, app/src-tauri/src/lan/project.rs): null or absent is the
 * normal theme (the setting is Default, or an event from before it); `none` is Auto with no ship
 * now (keep the last one); a maker id or `other` is the ship seen.
 */
export function parseRemoteMaker(v: unknown): { mode: MakerAccentMode; seen: MakerSeen | null } {
  if (typeof v !== 'string') return { mode: 'default', seen: null };
  if (v === 'other' || isMakerId(v)) return { mode: 'auto', seen: v };
  return { mode: 'auto', seen: null };
}

// ---- Colour -------------------------------------------------------------------------------

type Rgb = [number, number, number];

export function hexToRgb(hex: string): Rgb {
  const h = hex.replace('#', '');
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
}

export function rgbToHex([r, g, b]: Rgb): string {
  return '#' + [r, g, b].map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, '0')).join('').toUpperCase();
}

function luminance([r, g, b]: Rgb): number {
  const ch = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
}

/** WCAG contrast ratio of two `#RRGGBB` colours. */
export function contrast(a: string, b: string): number {
  const la = luminance(hexToRgb(a));
  const lb = luminance(hexToRgb(b));
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function toHsl([r, g, b]: Rgb): [number, number, number] {
  const [R, G, B] = [r / 255, g / 255, b / 255];
  const max = Math.max(R, G, B);
  const min = Math.min(R, G, B);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === R ? (G - B) / d + (G < B ? 6 : 0) : max === G ? (B - R) / d + 2 : (R - G) / d + 4;
  return [h / 6, s, l];
}

function fromHsl([h, s, l]: [number, number, number]): Rgb {
  if (s === 0) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const ch = (t: number) => {
    const u = t < 0 ? t + 1 : t > 1 ? t - 1 : t;
    if (u < 1 / 6) return p + (q - p) * 6 * u;
    if (u < 1 / 2) return q;
    if (u < 2 / 3) return p + (q - p) * (2 / 3 - u) * 6;
    return p;
  };
  return [ch(h + 1 / 3) * 255, ch(h) * 255, ch(h - 1 / 3) * 255];
}

/** Surfaces the accent is read on (app.css): page background and card, per theme (and the OLED palette). */
export const SURFACES = { dark: ['#020617', '#0F172A', '#000000', '#0A0A0C'], light: ['#EEF2F7', '#FFFFFF'] } as const;
export const MIN_CONTRAST = 4.5;

/** The same hue and saturation, its lightness moved in steps of 1% (`dir` -1 darker, +1 lighter) until it reads at 4.5:1 on every surface. */
function readable(color: string, surfaces: readonly string[], dir: 1 | -1): string {
  const [h, s, l] = toHsl(hexToRgb(color));
  for (let i = 0; i <= 100; i++) {
    const c = rgbToHex(fromHsl([h, s, Math.min(1, Math.max(0, l + dir * i * 0.01))]));
    if (surfaces.every((x) => contrast(c, x) >= MIN_CONTRAST)) return c;
  }
  return dir < 0 ? '#000000' : '#FFFFFF';
}

/** The accent on the dark theme: the HUD colour, lightened only if it fails 4.5:1. */
export const darkAccent = (color: string): string => readable(color, SURFACES.dark, 1);
/** The accent on the light theme: the same hue darkened until it reads at 4.5:1 on white and the page. */
export const lightAccent = (color: string): string => readable(color, SURFACES.light, -1);

/** Text on a filled accent: near-black or white, whichever reads better. */
export function onAccent(color: string): string {
  return contrast(color, '#020617') >= contrast(color, '#FFFFFF') ? '#020617' : '#FFFFFF';
}

// ---- Glass ink ----------------------------------------------------------------------------

export type ThemeName = 'light' | 'dark';

/**
 * The text tokens of app.css a card's content is written in, per theme (`--<name>`). Mirrors
 * app.css; tests/makertheme.test.ts reads app.css and fails when they part.
 */
export const INK: Record<ThemeName, Record<string, string>> = {
  light: { foreground: '#0F172A', 'card-foreground': '#0F172A', 'muted-foreground': '#526178', destructive: '#BE123C', success: '#15763A', warning: '#A84D08', info: '#7C3AED', guaranteed: '#3046C8', 'accent-2': '#925A06', em4: '#0A62AD' },
  dark: { foreground: '#F8FAFC', 'card-foreground': '#F8FAFC', 'muted-foreground': '#94A3B8', destructive: '#FF5470', success: '#3DDC97', warning: '#FFD166', info: '#C084FC', guaranteed: '#8AA4FF', 'accent-2': '#FFB547', em4: '#62B6FF' },
};
export const INK_TOKENS = Object.keys(INK.light);
/** The card backgrounds (`--card`) per theme: void and the OLED palette on dark. */
export const CARDS: Record<ThemeName, readonly string[]> = { light: ['#FFFFFF'], dark: ['#0F172A', '#0A0A0C'] };

/** `over` at `alpha` on `base`, as the browser composites it. */
export function mixHex(base: string, over: string, alpha: number): string {
  const a = hexToRgb(base);
  const b = hexToRgb(over);
  return rgbToHex([0, 1, 2].map((i) => a[i]! * (1 - alpha) + b[i]! * alpha) as Rgb);
}

/** The tinted cards of a glass maker, per theme (empty without glass). */
export function glassSurfaces(s: MakerStyle, theme: ThemeName): string[] {
  return s.glass ? CARDS[theme].map((c) => mixHex(c, s.glass!, s.glassAlpha)) : [];
}

/**
 * The text colours on a glass card (`--maker-ink-<theme>-<token>`): each `INK` token and the
 * accent (`primary`) moved by lightness (darker on light, lighter on dark) until it reads at
 * 4.5:1 on the tinted card and on the plain one, plus `primary-foreground` for a filled accent.
 * Empty without glass.
 */
export function glassInk(s: MakerStyle, theme: ThemeName): Record<string, string> {
  if (!s.glass) return {};
  const on = [...glassSurfaces(s, theme), ...CARDS[theme]];
  const dir = theme === 'light' ? -1 : 1;
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(INK[theme])) out[k] = readable(v, on, dir);
  const primary = readable(theme === 'light' ? lightAccent(s.color) : darkAccent(s.color), on, dir);
  out.primary = primary;
  out['primary-foreground'] = onAccent(primary);
  return out;
}

const INK_VARS = (['light', 'dark'] as const).flatMap((t) => [...INK_TOKENS, 'primary', 'primary-foreground'].map((k) => `--maker-ink-${t}-${k}`));

/**
 * The CSS custom properties for a maker on <html> (maker-borders.css maps them onto --primary
 * per theme). The raw HUD colour draws the borders on dark; the derived one on light.
 */
export function makerCssVars(s: MakerStyle): Record<string, string> {
  const dark = darkAccent(s.color);
  const light = lightAccent(s.color);
  const [r, g, b] = s.glass ? hexToRgb(s.glass) : [0, 0, 0];
  const vars: Record<string, string> = {
    '--maker-hud': s.color,
    '--maker-accent-dark': dark,
    '--maker-fg-dark': onAccent(dark),
    '--maker-accent-light': light,
    '--maker-fg-light': onAccent(light),
    '--maker-weight': `${s.weight}px`,
    '--maker-glass': s.glass ? `rgb(${r} ${g} ${b} / ${s.glassAlpha})` : 'transparent',
  };
  for (const t of ['light', 'dark'] as const) for (const [k, v] of Object.entries(glassInk(s, t))) vars[`--maker-ink-${t}-${k}`] = v;
  return vars;
}

/** Every custom property `makerCssVars` can set: cleared together when the theme goes. */
export const MAKER_CSS_VARS: readonly string[] = ['--maker-hud', '--maker-accent-dark', '--maker-fg-dark', '--maker-accent-light', '--maker-fg-light', '--maker-weight', '--maker-glass', ...INK_VARS];

/** The `data-*` attributes on <html> (dataset keys) the theme sets. */
export const MAKER_DATA_KEYS = ['maker', 'makerBorder', 'makerGlass'] as const;

/**
 * What <html> gets for a maker (null: the normal theme): each dataset key and custom property
 * with its value, or null to remove it. Every key and property is named either way, so a change
 * of maker or back to the normal theme leaves nothing of the last one behind.
 */
export function makerRootState(id: MakerId | null): { data: Record<(typeof MAKER_DATA_KEYS)[number], string | null>; vars: Record<string, string | null> } {
  const vars: Record<string, string | null> = Object.fromEntries(MAKER_CSS_VARS.map((k) => [k, null]));
  if (!id) return { data: { maker: null, makerBorder: null, makerGlass: null }, vars };
  const s = MAKER_STYLES[id];
  Object.assign(vars, makerCssVars(s));
  return { data: { maker: id, makerBorder: s.border, makerGlass: s.glass ? 'on' : null }, vars };
}

/** A ship class for each maker, for demos and renders (`?maker=<id>`; `other` and `unknown` too). */
export const DEMO_CLASS: Record<MakerId | 'other' | 'unknown', string> = {
  aegis: 'AEGS_Gladius',
  anvil: 'ANVL_Arrow',
  drake: 'DRAK_Cutlass_Black',
  esperia: 'ESPR_Talon',
  gatac: 'GAMA_Syulen',
  kruger: 'KRIG_P52_Merlin',
  mirai: 'MRAI_Fury',
  origin: 'ORIG_300i',
  rsi: 'RSI_Constellation_Andromeda',
  misc: 'MISC_Freelancer',
  other: 'CRUS_Starlifter_C2',
  unknown: 'ZZZZ_Mock_Ship',
};

/** The ship's name for each demo class (renders show it in the cockpit's title). */
export const DEMO_NAME: Record<MakerId | 'other' | 'unknown', string> = {
  aegis: 'Gladius',
  anvil: 'Arrow',
  drake: 'Cutlass Black',
  esperia: 'Talon',
  gatac: 'Syulen',
  kruger: 'P-52 Merlin',
  mirai: 'Fury',
  origin: '300i',
  rsi: 'Constellation Andromeda',
  misc: 'Freelancer',
  other: 'C2 Hercules Starlifter',
  unknown: 'Mock Ship',
};
