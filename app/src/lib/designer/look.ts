/**
 * Looks: how a display surface is drawn (docs/plans/specs/v2-panel-designer.md 5.2). A look never
 * restyles the main window's chrome; it is a flat token set a surface turns into CSS custom
 * properties (`lookToCssVars`).
 *
 * - `parseLook` rebuilds a look from named fields only: colours are `#rrggbb` (`#rrggbbaa` for
 *   the see-through tokens `bg`, `surface`, `edge`, `track`), numbers whole and in range, every
 *   other token from its fixed list. A token missing or refused takes the value of the base look
 *   (`hud`) and is reported.
 * - `checkLook` lists what fails: text, heading and muted on surface, on_accent on accent, each
 *   tone on surface below 4.5:1 (3:1 for tones when values are large, 24 px and up); tone colours
 *   closer than a set distance; a see-through surface under the 60 % floor (unless `floor: off`,
 *   the user's knowing choice).
 * - `palette` (optional): two to five accents that panels, instruments and keys take turns in
 *   (./palette.ts says which). A look without one draws as it always did; a build that does not know
 *   the group leaves it out and draws the look in its one accent. Every accent is checked on every
 *   ground it is drawn on, and kept apart from the tones.
 * - The built-in looks are one file each under ./builtins/looks; hud, dark and light carry the
 *   stream overlay's themes with its colour values, so a saved overlay looks the same.
 *
 * Pure; node tests only (tests/designerlook.test.ts).
 */

import { LOOK_FORMAT, LOOK_VERSION } from './builtins/_looks.ts';
import { LOOK_FILES } from './builtins/looks.gen.ts';
import { INSTRUMENTS } from './instrumentStyle.ts';
import { cleanText } from './text.ts';

export { LOOK_FORMAT, LOOK_VERSION };
export const MAX_LOOK_NAME = 40;

export const COLOUR_TOKENS = ['bg', 'surface', 'edge', 'heading', 'muted', 'text', 'accent', 'on_accent', 'track', 'ok', 'warn', 'danger'] as const;
export type ColourToken = (typeof COLOUR_TOKENS)[number];
/** The tokens that may be see-through (`#rrggbbaa`). Text colours never are. */
export const SEE_THROUGH: readonly ColourToken[] = ['bg', 'surface', 'edge', 'track'];

export const CORNERS = ['round', 'cut', 'square'] as const;
export const FACES = ['inter', 'jetbrains_mono', 'orbitron', 'barlow_condensed'] as const;
export const GLOW_ON = ['all', 'edges'] as const;
export const BACKDROPS = ['none', 'grid', 'dots'] as const;
export const MOTIONS = ['none', 'fade', 'slide'] as const;
export const FRAMES = ['box', 'cut', 'bracket', 'elbow', 'underline', 'none', 'tab', 'band'] as const;
export const TITLE_AT = ['inside', 'bar'] as const;
export const RAILS = ['off', 'left', 'right'] as const;
export const OFF_ON = ['off', 'on'] as const;
export const FRAME_MARKS = ['off', 'corners'] as const;
export const MAX_RAIL_COLORS = 6;
/** How the palette's accents spread: one to a panel, or the instruments in it take turns too. */
export const SPREADS = ['panels', 'parts'] as const;
/** A key's face at rest: the look's plain dark one, or a wash of its accent. */
export const KEY_FACES = ['plain', 'tint'] as const;
export const MIN_ACCENTS = 2;
export const MAX_ACCENTS = 5;

export const VARIANTS = {
  /** The form of every scale (./instrumentStyle.ts): gauges, dials, shield faces, rings, bars, tapes. */
  instrument: INSTRUMENTS,
  bar: ['solid', 'segments'],
  gauge: ['arc', 'ring', 'segments'],
  readout: ['plain', 'boxed', 'row'],
  lamp: ['dot', 'tile'],
  button: ['flat', 'legend', 'pill', 'keycap'],
  tape: ['ticks', 'ladder'],
} as const;
type AnyVariants = { [K in keyof typeof VARIANTS]: (typeof VARIANTS)[K][number] };
/** `instrument` absent: `classic`, the drawing of looks saved before there were styles. */
export type Variants = Omit<AnyVariants, 'instrument'> & Partial<Pick<AnyVariants, 'instrument'>>;

/** Whole-number tokens and their ranges (CSS px). */
export const RANGES = {
  radius: [0, 24],
  edge_width: [0, 6],
  pad: [0, 32],
  gap: [0, 32],
  label_size: [9, 32],
  value_size: [10, 96],
  rail_size: [4, 28],
} as const;

export interface LookPalette {
  /** `#rrggbb`, two to five; the first is `colour.accent` in every built-in look. */
  accents: string[];
  spread: (typeof SPREADS)[number];
  /** A block of the accent beside each readout, lamp and row. */
  rows: (typeof OFF_ON)[number];
  keys: (typeof KEY_FACES)[number];
}

export interface Look {
  format: typeof LOOK_FORMAT;
  version: typeof LOOK_VERSION;
  name: string;
  colour: Record<ColourToken, string>;
  shape: { corner: (typeof CORNERS)[number]; radius: number; edge_width: number; pad: number; gap: number };
  type: { face: (typeof FACES)[number]; /** Figures and state words, where they are plainer than the names; absent: `face`. */ value_face?: (typeof FACES)[number]; label_size: number; value_size: number; caps: boolean };
  effects: { glow: number; glow_on: (typeof GLOW_ON)[number]; scan: number; backdrop: (typeof BACKDROPS)[number]; motion: (typeof MOTIONS)[number] };
  frame: {
    frame: (typeof FRAMES)[number];
    title_at: (typeof TITLE_AT)[number];
    rail: (typeof RAILS)[number];
    rail_colors: string[];
    rail_marks: (typeof OFF_ON)[number];
    frame_marks: (typeof FRAME_MARKS)[number];
    edge_double: (typeof OFF_ON)[number];
    /** The rail's width, CSS px; absent: 10. */
    rail_size?: number;
  };
  variants: Variants;
  /** Several accents over one cockpit (./palette.ts); absent: the one `accent`. */
  palette?: LookPalette;
  /** `on`: a see-through surface keeps a 60 % floor; `off`: the user lowered it knowingly. */
  floor: (typeof OFF_ON)[number];
}

// ---- Colour maths -------------------------------------------------------------------------------

type Rgba = [number, number, number, number];

const HEX = /^#([0-9a-f]{6})([0-9a-f]{2})?$/;

/** `#rrggbb` or `#rrggbbaa` (any case) as 0-255 channels and alpha 0-1; null otherwise. */
export function parseColour(v: unknown): Rgba | null {
  if (typeof v !== 'string') return null;
  const m = HEX.exec(v.toLowerCase());
  if (!m) return null;
  const n = parseInt(m[1]!, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255, m[2] ? parseInt(m[2], 16) / 255 : 1];
}

/** `a` drawn over `b` (opaque result when `b` is opaque). */
function over(a: Rgba, b: Rgba): Rgba {
  const al = a[3] + b[3] * (1 - a[3]);
  if (al === 0) return [0, 0, 0, 0];
  const ch = (i: number) => (a[i]! * a[3] + b[i]! * b[3] * (1 - a[3])) / al;
  return [ch(0), ch(1), ch(2), al];
}

function luminance(c: Rgba): number {
  const l = (v: number) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2]);
}

/**
 * WCAG 2 contrast ratio of `fg` on `bg` (1 to 21). See-through colours are drawn over what is
 * under them: `fg` over `bg`, `bg` over `backdrop` (default: `bg` itself made opaque).
 */
export function contrastRatio(fg: string, bg: string, backdrop?: string): number {
  const f = parseColour(fg);
  const b = parseColour(bg);
  if (!f || !b) return 1;
  const under = parseColour(backdrop ?? '') ?? [b[0], b[1], b[2], 1];
  const base = over(b, [under[0], under[1], under[2], 1]);
  const top = over(f, base);
  const [x, y] = [luminance(top), luminance(base)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/**
 * Plate and ink for the one line of a panel that the app writes and no look may hide ("from Feed",
 * PanelBody.svelte): the look's own background made opaque, and black or white on it, whichever
 * reads better. That is at least 4.5 to 1 on any colour.
 */
export function sureColours(look: Look | undefined): { plate: string; ink: string } {
  const c = parseColour(look?.colour?.bg ?? '') ?? [0, 0, 0, 1];
  const plate = `#${c.slice(0, 3).map((n) => Math.round(n).toString(16).padStart(2, '0')).join('')}`;
  return { plate, ink: contrastRatio('#ffffff', plate) >= contrastRatio('#000000', plate) ? '#ffffff' : '#000000' };
}

function lab(c: Rgba): [number, number, number] {
  const lin = (v: number) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = [lin(c[0]), lin(c[1]), lin(c[2])];
  const x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
  const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  const z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
  const f = (t: number) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116);
  return [116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z))];
}

/** CIE76 colour difference of two opaque colours (about 2.3 is just noticeable). */
export function colourDistance(a: string, b: string): number {
  const x = parseColour(a);
  const y = parseColour(b);
  if (!x || !y) return 0;
  const [p, q] = [lab(x), lab(y)];
  return Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]);
}

// ---- Checks -------------------------------------------------------------------------------------

export const MIN_TEXT_CONTRAST = 4.5;
export const MIN_LARGE_CONTRAST = 3;
/** Values at or above this size count as large text (WCAG: 24 px regular). */
export const LARGE_PX = 24;
/** Smallest CIE76 distance between two tone colours. */
export const MIN_TONE_DISTANCE = 20;
/** How much of its accent a key at rest is washed with (`palette.keys` `tint`, customPanel.css). */
export const KEY_TINT = 0.22;
/** `t` of `a` mixed into `b`, both opaque (as CSS `color-mix(in srgb, ...)`). */
export function mixColours(a: string, b: string, t: number): string {
  const x = parseColour(a) ?? [0, 0, 0, 1];
  const y = parseColour(b) ?? [0, 0, 0, 1];
  return `#${[0, 1, 2].map((i) => Math.round(x[i]! * t + y[i]! * (1 - t)).toString(16).padStart(2, '0')).join('')}`;
}
/** The ink on a filled part of `accent`: the look's own, else the better of its ground and white. */
export function inkOn(accent: string, look: Pick<Look, 'colour'>): string {
  const c = look.colour;
  if (contrastRatio(c.on_accent, accent) >= MIN_TEXT_CONTRAST) return c.on_accent;
  const best = [c.bg.slice(0, 7), c.text, '#ffffff', '#000000'].map((ink) => ({ ink, r: contrastRatio(ink, accent) }));
  return (best.find((x) => x.r >= MIN_TEXT_CONTRAST) ?? best.sort((x, y) => y.r - x.r)[0]!).ink;
}
/** Least opacity of a see-through surface. */
export const SURFACE_FLOOR = 0.6;

/**
 * The depth of a plate, derived from the look (no token of its own, so every look, saved ones too,
 * gains it): `well`, the shade over the surface of a recessed instrument area (a track, a dial or
 * gauge face, the radar, a value box, a key's socket; customPanel.css `--cp-well`) and the shade a
 * recess casts. A dark plate is shaded toward black, a light one toward its text. The shade is as
 * deep as it can be while text, heading and muted on it keep the contrast they have on the surface
 * (4.5:1 at least where they had it), so a figure in a well always reads.
 */
export function depthOf(look: Pick<Look, 'colour'>): { well: string; wellAlpha: number } {
  const c = look.colour;
  const s = parseColour(c.surface) ?? [0, 0, 0, 1];
  const b = parseColour(c.bg) ?? [0, 0, 0, 1];
  const seen = over(s, over(b, [b[0], b[1], b[2], 1]));
  const plate = `#${seen.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
  const light = luminance(seen) > 0.4;
  const shade = light ? (parseColour(c.text) ?? [0, 0, 0, 1]) : ([0, 0, 0, 1] as Rgba);
  const shadeHex = `#${shade.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
  const inks = [c.text, c.heading, c.muted];
  const keeps = (a: number) => inks.every((ink) => contrastRatio(ink, mixColours(shadeHex, plate, a)) >= Math.min(MIN_TEXT_CONTRAST, contrastRatio(ink, plate)) - 0.01);
  let a = light ? 0.07 : 0.34;
  while (a > 0 && !keeps(a)) a = Math.round((a - 0.01) * 100) / 100;
  return { well: `rgba(${shade[0]}, ${shade[1]}, ${shade[2]}, ${a})`, wellAlpha: a };
}

export type LookFailure =
  | { kind: 'contrast'; fg: ColourToken; bg: ColourToken; ratio: number; need: number }
  | { kind: 'tones'; a: ColourToken; b: ColourToken; distance: number; need: number }
  /** An accent of the palette (`n` from 1) on or beside `on`: too little contrast, or too alike. */
  | { kind: 'palette'; n: number; on: ColourToken | 'key' | 'accent'; by: 'contrast' | 'distance'; figure: number; need: number }
  | { kind: 'floor'; token: 'surface'; alpha: number; need: number };

/**
 * What fails in a look, for the editor's marks and the name Save gives. `backdrop`: a colour
 * known to be under a see-through `bg` (a stream's typical frame); without it each pair is
 * measured on its background as drawn opaque, and the floor rule covers the unknown.
 */
export function checkLook(look: Look, opts: { backdrop?: string } = {}): LookFailure[] {
  const c = look.colour;
  const out: LookFailure[] = [];
  const bg = parseColour(c.bg) ?? [0, 0, 0, 1];
  const under = parseColour(opts.backdrop ?? '');
  const surf = parseColour(c.surface) ?? [0, 0, 0, 1];
  // The surface's alpha as lookToCssVars draws it: floored at 60 % over a see-through bg while
  // `floor` is on, with or without a known backdrop.
  const alpha = bg[3] < 1 && look.floor === 'on' ? Math.max(surf[3], SURFACE_FLOOR) : surf[3];
  const hex = (x: Rgba) => `#${x.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
  const surfaceOver = (base: Rgba) => hex(over([surf[0], surf[1], surf[2], alpha], over(bg, base)));
  // The surface as seen: over the bg actually seen (opaque bg, or a known backdrop under it); a
  // see-through bg over an unknown background is measured as the surface made opaque, and with
  // `floor` off a clear surface is measured over black and over white, the worse of the two.
  const bases: string[] = [];
  if (under) bases.push(surfaceOver([under[0], under[1], under[2], 1]));
  else if (bg[3] >= 1) bases.push(surfaceOver([bg[0], bg[1], bg[2], 1]));
  else if (look.floor === 'off' && surf[3] < 1) bases.push(surfaceOver([0, 0, 0, 1]), surfaceOver([255, 255, 255, 1]));
  else bases.push(hex([surf[0], surf[1], surf[2], 1]));
  const large = look.type.value_size >= LARGE_PX;
  const pair = (fg: ColourToken, on: ColourToken, need: number, against: string[]) => {
    const ratio = Math.min(...against.map((b) => contrastRatio(c[fg], b)));
    if (ratio < need) out.push({ kind: 'contrast', fg, bg: on, ratio: Math.round(ratio * 100) / 100, need });
  };
  pair('text', 'surface', MIN_TEXT_CONTRAST, bases);
  pair('heading', 'surface', MIN_TEXT_CONTRAST, bases);
  pair('muted', 'surface', MIN_TEXT_CONTRAST, bases);
  pair('on_accent', 'accent', MIN_TEXT_CONTRAST, [c.accent]);
  for (const t of ['ok', 'warn', 'danger'] as const) pair(t, 'surface', large ? MIN_LARGE_CONTRAST : MIN_TEXT_CONTRAST, bases);
  const tones = ['ok', 'warn', 'danger'] as const;
  for (let i = 0; i < tones.length; i++) {
    for (let j = i + 1; j < tones.length; j++) {
      const d = colourDistance(c[tones[i]!], c[tones[j]!]);
      if (d < MIN_TONE_DISTANCE) out.push({ kind: 'tones', a: tones[i]!, b: tones[j]!, distance: Math.round(d * 10) / 10, need: MIN_TONE_DISTANCE });
    }
  }
  const p = look.palette;
  if (p) {
    const round = (x: number, by: 'contrast' | 'distance') => Math.round(x * (by === 'contrast' ? 100 : 10)) / (by === 'contrast' ? 100 : 10);
    const fail = (n: number, on: ColourToken | 'key' | 'accent', by: 'contrast' | 'distance', figure: number, need: number) => figure < need && out.push({ kind: 'palette', n, on, by, figure: round(figure, by), need });
    const least = (fg: string, grounds: string[]) => Math.min(...grounds.map((g) => contrastRatio(fg, g)));
    p.accents.forEach((a, i) => {
      // Frames, rails, bars and icons: parts that are seen, not read. A title takes an accent only where it reads (palette.ts).
      fail(i + 1, 'surface', 'contrast', least(a, bases), MIN_LARGE_CONTRAST);
      fail(i + 1, 'on_accent', 'contrast', contrastRatio(inkOn(a, look), a), MIN_TEXT_CONTRAST);
      if (p.keys === 'tint') fail(i + 1, 'key', 'contrast', least(c.text, bases.map((g) => mixColours(a, g, KEY_TINT))), MIN_TEXT_CONTRAST);
      for (const t of tones) fail(i + 1, t, 'distance', colourDistance(a, c[t]), MIN_TONE_DISTANCE);
      for (let j = 0; j < i; j++) fail(i + 1, 'accent', 'distance', colourDistance(a, p.accents[j]!), MIN_TONE_DISTANCE);
    });
  }
  if (bg[3] < 1 && look.floor === 'on' && surf[3] < SURFACE_FLOOR) out.push({ kind: 'floor', token: 'surface', alpha: Math.round(surf[3] * 100) / 100, need: SURFACE_FLOOR });
  return out;
}

// ---- Built-in looks -----------------------------------------------------------------------------

const LOOKS = [...LOOK_FILES].sort((a, b) => a.order - b.order);

/** The looks every build has had, by name; the makers' are `maker-<id>` (lib/makerTheme.ts). */
export type CoreLookId = 'hud' | 'dark' | 'light' | 'phosphor' | 'ops' | 'bulkhead' | 'conduit';

/** The built-in looks' ids, in the order the designer lists them. Read-only; Duplicate to edit. */
export const BUILTIN_LOOK_IDS: readonly string[] = LOOKS.map((l) => l.id);

/** A few words about each, for the list of looks. */
export const LOOK_NOTES: Readonly<Record<string, string>> = Object.fromEntries(LOOKS.map((l) => [l.id, l.note]));

/** The looks made to dress a whole cockpit, in the order of the lists. */
export const THEME_IDS: readonly string[] = LOOKS.filter((l) => l.theme).map((l) => l.id);

export function isBuiltinLookId(v: unknown): v is string {
  return typeof v === 'string' && BUILTIN_LOOK_IDS.includes(v);
}

/**
 * The built-in looks (one file each under ./builtins/looks, found through ./builtins/looks.gen.ts):
 * the stream overlay's three themes, four of our own, and the ship makers'.
 */
export const BUILTIN_LOOKS = Object.fromEntries(LOOKS.map((l) => [l.id, l.look])) as Readonly<Record<CoreLookId, Look>> & Readonly<Record<string, Look>>;

// ---- Parsing ------------------------------------------------------------------------------------

export interface LookIssue {
  path: string;
  code: 'bad_value' | 'text_cut';
}

export type LookParse = { ok: true; look: Look; issues: LookIssue[] } | { ok: false; error: string; newer: boolean };

type Raw = Record<string, unknown>;

function obj(v: unknown): Raw {
  return v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : {};
}

function own(o: Raw, k: string): unknown {
  return Object.prototype.hasOwnProperty.call(o, k) ? o[k] : undefined;
}

/** A look rebuilt from untrusted input; missing or refused tokens take the `hud` look's values. */
/** Longest JSON text of one look (callers apply the file caps of cockpit 8.2 before parsing). */
export const LOOK_MAX_TEXT = 64 * 1024;

export function parseLook(v: unknown, opts: { textLength?: number } = {}): LookParse {
  if (typeof opts.textLength === 'number' && opts.textLength > LOOK_MAX_TEXT) return { ok: false, error: `larger than ${LOOK_MAX_TEXT / 1024} KB`, newer: false };
  const o = obj(v);
  if (own(o, 'format') !== LOOK_FORMAT) return { ok: false, error: 'not a look', newer: false };
  const version = own(o, 'version');
  if (typeof version !== 'number' || !Number.isInteger(version) || version < 1) return { ok: false, error: 'no version', newer: false };
  if (version > LOOK_VERSION) return { ok: false, error: 'made by a newer version', newer: true };
  const issues: LookIssue[] = [];
  const d = structuredClone(BUILTIN_LOOKS.hud);
  const look = structuredClone(d);
  // The shared cleaner (text.ts): no lone surrogate, never half a pair.
  const rawName = own(o, 'name');
  const name = cleanText(rawName, MAX_LOOK_NAME);
  if (name?.cut) issues.push({ path: 'name', code: 'text_cut' });
  if (!name && rawName !== undefined) issues.push({ path: 'name', code: 'bad_value' });
  look.name = name?.text ?? 'Look';

  const group = <G extends keyof Look>(g: G) => obj(own(o, g as string));
  const take = <T>(g: string, k: string, raw: Raw, ok: (x: unknown) => x is T, fallback: T): T => {
    const x = own(raw, k);
    if (x === undefined) return fallback;
    if (ok(x)) return x;
    issues.push({ path: g ? `${g}.${k}` : k, code: 'bad_value' });
    return fallback;
  };
  const inList = <T extends string>(list: readonly T[]) => (x: unknown): x is T => (list as readonly unknown[]).includes(x);
  const whole = (lo: number, hi: number) => (x: unknown): x is number => typeof x === 'number' && Number.isInteger(x) && x >= lo && x <= hi;
  const unit = (x: unknown): x is number => typeof x === 'number' && Number.isFinite(x) && x >= 0 && x <= 1;
  const bool = (x: unknown): x is boolean => typeof x === 'boolean';

  const col = group('colour');
  for (const t of COLOUR_TOKENS) {
    const seeThrough = SEE_THROUGH.includes(t);
    look.colour[t] = take('colour', t, col, (x): x is string => {
      const c = parseColour(x);
      return !!c && (seeThrough || c[3] === 1);
    }, d.colour[t]).toLowerCase();
    if (!seeThrough) look.colour[t] = look.colour[t].slice(0, 7);
  }
  const sh = group('shape');
  look.shape = {
    corner: take('shape', 'corner', sh, inList(CORNERS), d.shape.corner),
    radius: take('shape', 'radius', sh, whole(...RANGES.radius), d.shape.radius),
    edge_width: take('shape', 'edge_width', sh, whole(...RANGES.edge_width), d.shape.edge_width),
    pad: take('shape', 'pad', sh, whole(...RANGES.pad), d.shape.pad),
    gap: take('shape', 'gap', sh, whole(...RANGES.gap), d.shape.gap),
  };
  const ty = group('type');
  look.type = {
    face: take('type', 'face', ty, inList(FACES), d.type.face),
    ...(ty && Object.hasOwn(ty, 'value_face') && inList(FACES)(ty.value_face) !== undefined ? { value_face: ty.value_face as (typeof FACES)[number] } : {}),
    label_size: take('type', 'label_size', ty, whole(...RANGES.label_size), d.type.label_size),
    value_size: take('type', 'value_size', ty, whole(...RANGES.value_size), d.type.value_size),
    caps: take('type', 'caps', ty, bool, d.type.caps),
  };
  const ef = group('effects');
  look.effects = {
    glow: take('effects', 'glow', ef, unit, d.effects.glow),
    glow_on: take('effects', 'glow_on', ef, inList(GLOW_ON), d.effects.glow_on),
    scan: take('effects', 'scan', ef, unit, d.effects.scan),
    backdrop: take('effects', 'backdrop', ef, inList(BACKDROPS), d.effects.backdrop),
    motion: take('effects', 'motion', ef, inList(MOTIONS), d.effects.motion),
  };
  const fr = group('frame');
  const rails = own(fr, 'rail_colors');
  const railColors: string[] = [];
  if (Array.isArray(rails)) {
    for (const r of rails.slice(0, MAX_RAIL_COLORS)) {
      const c = parseColour(r);
      if (c && c[3] === 1) railColors.push((r as string).toLowerCase().slice(0, 7));
      else issues.push({ path: 'frame.rail_colors', code: 'bad_value' });
    }
    if (rails.length > MAX_RAIL_COLORS) issues.push({ path: 'frame.rail_colors', code: 'bad_value' });
  } else if (rails !== undefined) issues.push({ path: 'frame.rail_colors', code: 'bad_value' });
  look.frame = {
    frame: take('frame', 'frame', fr, inList(FRAMES), d.frame.frame),
    title_at: take('frame', 'title_at', fr, inList(TITLE_AT), d.frame.title_at),
    rail: take('frame', 'rail', fr, inList(RAILS), d.frame.rail),
    rail_colors: railColors,
    rail_marks: take('frame', 'rail_marks', fr, inList(OFF_ON), d.frame.rail_marks),
    frame_marks: take('frame', 'frame_marks', fr, inList(FRAME_MARKS), d.frame.frame_marks),
    edge_double: take('frame', 'edge_double', fr, inList(OFF_ON), d.frame.edge_double),
  };
  const size = take<number | undefined>('frame', 'rail_size', fr, whole(...RANGES.rail_size), undefined);
  if (size !== undefined) look.frame.rail_size = size;
  const va = group('variants');
  look.variants = {
    bar: take('variants', 'bar', va, inList(VARIANTS.bar), d.variants.bar),
    gauge: take('variants', 'gauge', va, inList(VARIANTS.gauge), d.variants.gauge),
    readout: take('variants', 'readout', va, inList(VARIANTS.readout), d.variants.readout),
    lamp: take('variants', 'lamp', va, inList(VARIANTS.lamp), d.variants.lamp),
    button: take('variants', 'button', va, inList(VARIANTS.button), d.variants.button),
    tape: take('variants', 'tape', va, inList(VARIANTS.tape), d.variants.tape),
  };
  const instrument = take<Variants['instrument']>('variants', 'instrument', va, inList(VARIANTS.instrument), undefined);
  if (instrument !== undefined) look.variants = { ...look.variants, instrument };
  if (own(o, 'palette') !== undefined) {
    const pa = group('palette');
    const list = own(pa, 'accents');
    const given = Array.isArray(list) ? list : [];
    const accents = given.slice(0, MAX_ACCENTS).filter((x): x is string => parseColour(x)?.[3] === 1).map((x) => x.toLowerCase().slice(0, 7));
    if (accents.length !== given.length || accents.length < MIN_ACCENTS) issues.push({ path: 'palette.accents', code: 'bad_value' });
    // Too few to take turns: the look draws in its one accent.
    if (accents.length >= MIN_ACCENTS)
      look.palette = {
        accents,
        spread: take('palette', 'spread', pa, inList(SPREADS), 'panels'),
        rows: take('palette', 'rows', pa, inList(OFF_ON), 'off'),
        keys: take('palette', 'keys', pa, inList(KEY_FACES), 'plain'),
      };
  }
  look.floor = take('', 'floor', o, inList(OFF_ON), d.floor);
  return { ok: true, look, issues };
}

// ---- CSS ----------------------------------------------------------------------------------------

export const FACE_STACK: Record<Look['type']['face'], string> = {
  inter: "'Inter Variable', system-ui, sans-serif",
  jetbrains_mono: "'JetBrains Mono Variable', ui-monospace, monospace",
  orbitron: "'Orbitron Variable', system-ui, sans-serif",
  barlow_condensed: "'Barlow Condensed', 'Arial Narrow', system-ui, sans-serif",
};

function cssColour(hex: string): string {
  const c = parseColour(hex);
  if (!c) return 'transparent';
  if (c[3] === 1) return hex.slice(0, 7);
  return `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${Math.round(c[3] * 1000) / 1000})`;
}

/**
 * The look as flat CSS custom properties (`--look-*`), every token. Effects go to none under
 * reduced motion and in performance mode, and on a paired device unless asked for
 * (`deviceEffects`); a see-through surface keeps its 60 % floor while `floor` is on.
 */
export function lookToCssVars(input: Look, env: { reducedMotion?: boolean; performance?: boolean; device?: boolean; deviceEffects?: boolean } = {}): Record<string, string> {
  // Safe on input that was never parsed: it is parsed here (each bad token takes hud's value).
  const parsed = parseLook({ ...obj(input), format: LOOK_FORMAT, version: LOOK_VERSION });
  const look = parsed.ok ? parsed.look : BUILTIN_LOOKS.hud;
  const v: Record<string, string> = {};
  const c = look.colour;
  for (const t of COLOUR_TOKENS) v[`--look-${t.replace('_', '-')}`] = cssColour(c[t]);
  const bg = parseColour(c.bg);
  const surf = parseColour(c.surface);
  if (bg && surf && bg[3] < 1 && look.floor === 'on' && surf[3] < SURFACE_FLOOR) v['--look-surface'] = cssColour(`${c.surface.slice(0, 7)}${Math.ceil(SURFACE_FLOOR * 255).toString(16)}`);
  v['--look-well'] = depthOf(look).well;
  v['--look-corner'] = look.shape.corner;
  v['--look-radius'] = `${look.shape.radius}px`;
  v['--look-edge-width'] = `${look.shape.edge_width}px`;
  v['--look-pad'] = `${look.shape.pad}px`;
  v['--look-gap'] = `${look.shape.gap}px`;
  v['--look-face'] = FACE_STACK[look.type.face];
  v['--look-value-face'] = FACE_STACK[look.type.value_face ?? look.type.face];
  v['--look-label-size'] = `${look.type.label_size}px`;
  v['--look-value-size'] = `${look.type.value_size}px`;
  v['--look-caps'] = look.type.caps ? 'uppercase' : 'none';
  const still = !!env.reducedMotion || !!env.performance || (!!env.device && !env.deviceEffects);
  v['--look-glow'] = String(still ? 0 : look.effects.glow);
  v['--look-glow-on'] = look.effects.glow_on;
  v['--look-scan'] = String(still ? 0 : look.effects.scan);
  v['--look-backdrop'] = env.performance ? 'none' : look.effects.backdrop;
  v['--look-motion'] = still ? 'none' : look.effects.motion;
  v['--look-frame'] = look.frame.frame;
  v['--look-title-at'] = look.frame.title_at;
  v['--look-rail'] = look.frame.rail;
  v['--look-rail-marks'] = look.frame.rail_marks;
  v['--look-frame-marks'] = look.frame.frame_marks;
  v['--look-edge-double'] = look.frame.edge_double;
  if (look.frame.rail_size !== undefined) v['--look-rail-size'] = `${look.frame.rail_size}px`;
  v['--look-rail-count'] = String(look.frame.rail_colors.length);
  look.frame.rail_colors.forEach((r, i) => (v[`--look-rail-${i + 1}`] = cssColour(r)));
  for (const k of Object.keys(VARIANTS) as (keyof typeof VARIANTS)[]) v[`--look-${k}-variant`] = look.variants[k] ?? 'classic';
  // The ink on a tile filled with a tone (a lit lamp): black or white, whichever reads better.
  for (const t of ['warn', 'danger'] as const) v[`--look-on-${t}`] = contrastRatio('#000000', c[t]) >= contrastRatio('#ffffff', c[t]) ? '#000000' : '#ffffff';
  if (look.palette) {
    v['--look-spread'] = look.palette.spread;
    v['--look-rows'] = look.palette.rows;
    v['--look-keys'] = look.palette.keys;
  }
  return v;
}
