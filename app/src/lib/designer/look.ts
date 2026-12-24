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
 * - Three built-in looks carry the stream overlay's themes (hud, dark, light) with its colour
 *   values (app/src/overlay.css, graphic style, the default), so a saved overlay looks the same.
 *
 * Pure; node tests only (tests/designerlook.test.ts).
 */

import { cleanText } from './text.ts';

export const LOOK_FORMAT = 'starorg-codex-look';
export const LOOK_VERSION = 1;
export const MAX_LOOK_NAME = 40;

export const COLOUR_TOKENS = ['bg', 'surface', 'edge', 'heading', 'muted', 'text', 'accent', 'on_accent', 'track', 'ok', 'warn', 'danger'] as const;
export type ColourToken = (typeof COLOUR_TOKENS)[number];
/** The tokens that may be see-through (`#rrggbbaa`). Text colours never are. */
export const SEE_THROUGH: readonly ColourToken[] = ['bg', 'surface', 'edge', 'track'];

export const CORNERS = ['round', 'cut', 'square'] as const;
export const FACES = ['inter', 'jetbrains_mono', 'orbitron'] as const;
export const GLOW_ON = ['all', 'edges'] as const;
export const BACKDROPS = ['none', 'grid', 'dots'] as const;
export const MOTIONS = ['none', 'fade', 'slide'] as const;
export const FRAMES = ['box', 'cut', 'bracket', 'elbow', 'none'] as const;
export const TITLE_AT = ['inside', 'bar'] as const;
export const RAILS = ['off', 'left', 'right'] as const;
export const OFF_ON = ['off', 'on'] as const;
export const FRAME_MARKS = ['off', 'corners'] as const;
export const MAX_RAIL_COLORS = 6;

export const VARIANTS = {
  bar: ['solid', 'segments'],
  gauge: ['arc', 'ring', 'segments'],
  readout: ['plain', 'boxed', 'row'],
  lamp: ['dot', 'tile'],
  button: ['flat', 'legend', 'pill'],
  tape: ['ticks', 'ladder'],
} as const;
export type Variants = { [K in keyof typeof VARIANTS]: (typeof VARIANTS)[K][number] };

/** Whole-number tokens and their ranges (CSS px). */
export const RANGES = {
  radius: [0, 24],
  edge_width: [0, 6],
  pad: [0, 32],
  gap: [0, 32],
  label_size: [9, 32],
  value_size: [10, 96],
} as const;

export interface Look {
  format: typeof LOOK_FORMAT;
  version: typeof LOOK_VERSION;
  name: string;
  colour: Record<ColourToken, string>;
  shape: { corner: (typeof CORNERS)[number]; radius: number; edge_width: number; pad: number; gap: number };
  type: { face: (typeof FACES)[number]; label_size: number; value_size: number; caps: boolean };
  effects: { glow: number; glow_on: (typeof GLOW_ON)[number]; scan: number; backdrop: (typeof BACKDROPS)[number]; motion: (typeof MOTIONS)[number] };
  frame: {
    frame: (typeof FRAMES)[number];
    title_at: (typeof TITLE_AT)[number];
    rail: (typeof RAILS)[number];
    rail_colors: string[];
    rail_marks: (typeof OFF_ON)[number];
    frame_marks: (typeof FRAME_MARKS)[number];
    edge_double: (typeof OFF_ON)[number];
  };
  variants: Variants;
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
/** Least opacity of a see-through surface. */
export const SURFACE_FLOOR = 0.6;

export type LookFailure =
  | { kind: 'contrast'; fg: ColourToken; bg: ColourToken; ratio: number; need: number }
  | { kind: 'tones'; a: ColourToken; b: ColourToken; distance: number; need: number }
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
  if (bg[3] < 1 && look.floor === 'on' && surf[3] < SURFACE_FLOOR) out.push({ kind: 'floor', token: 'surface', alpha: Math.round(surf[3] * 100) / 100, need: SURFACE_FLOOR });
  return out;
}

// ---- Built-in looks -----------------------------------------------------------------------------

/** The built-in looks' ids, in the order the designer lists them. Read-only; Duplicate to edit. */
export const BUILTIN_LOOK_IDS = ['hud', 'dark', 'light', 'phosphor', 'ops', 'bulkhead', 'conduit'] as const;
export type BuiltinLookId = (typeof BUILTIN_LOOK_IDS)[number];

export function isBuiltinLookId(v: unknown): v is BuiltinLookId {
  return typeof v === 'string' && (BUILTIN_LOOK_IDS as readonly string[]).includes(v);
}

function base(name: string, colour: Record<ColourToken, string>): Look {
  return {
    format: LOOK_FORMAT,
    version: LOOK_VERSION,
    name,
    colour,
    shape: { corner: 'round', radius: 3, edge_width: 1, pad: 8, gap: 8 },
    type: { face: 'inter', label_size: 14, value_size: 18, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'bracket', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
    floor: 'on',
  };
}

/**
 * The stream overlay's three themes as looks (app/src/overlay.css, graphic style): text, dim
 * (muted), accent, track, edge, the tones, the plate (surface, 65 % dark, 78 % light, over a
 * see-through bg) and the ink on filled parts (on_accent). Alphas are rounded to 8 bits.
 */
export const BUILTIN_LOOKS: Readonly<Record<BuiltinLookId, Look>> = {
  hud: base('HUD', {
    bg: '#060e1800',
    surface: '#060e18a6',
    edge: '#52d6ff47',
    heading: '#eef8ff',
    muted: '#c4d8e6',
    text: '#eef8ff',
    accent: '#52d6ff',
    on_accent: '#06101a',
    track: '#eaf6ff29',
    ok: '#5ee0a0',
    warn: '#ffc83d',
    danger: '#ff5a5f',
  }),
  dark: base('Dark', {
    bg: '#0e101400',
    surface: '#0e1014a6',
    edge: '#ffffff29',
    heading: '#eef8ff',
    muted: '#c9ced6',
    text: '#eef8ff',
    accent: '#dfe6ee',
    on_accent: '#06101a',
    track: '#f2f4f729',
    ok: '#5ee0a0',
    warn: '#ffc83d',
    danger: '#ff5a5f',
  }),
  light: base('Light', {
    bg: '#f8fafc00',
    surface: '#f8fafcc7',
    edge: '#10161d33',
    heading: '#10161d',
    muted: '#3a4550',
    text: '#10161d',
    accent: '#0a6c9c',
    on_accent: '#ffffff',
    track: '#10161d24',
    ok: '#0d7a46',
    warn: '#8a5a00',
    danger: '#b4121b',
  }),
  ...ownLooks(),
};

/**
 * Four looks of our own (5.2, decision 3), drawn here and named plainly; each covers a range of
 * the token table the overlay themes leave unused. tests/designerlook.test.ts checks every one
 * with `checkLook` and pins the ranges each covers.
 *
 * - `phosphor`: one green hue at several strengths on near-black; tones differ by strength and by
 *   their word, never by hue; mono face, grid backdrop, corner marks, a faint scan.
 * - `ops`: an operations board: near-black blue, thin cyan, orange kept for the one value that
 *   matters (`warn`); square boxes, boxed readouts, segmented bars, tile lamps.
 * - `bulkhead`: heavy industrial: cut corners, a double orange edge with glow on the edges only,
 *   ring gauges, legend buttons, wide face.
 * - `conduit`: slate and teal: a narrow band whose small rounded corner turns into a side rail of
 *   graduated teal and slate blocks in a long-short rhythm with one rust marker, the title in the
 *   band, pill buttons, segmented gauges and row readouts. It shows the elbow, rail and pill
 *   tokens in a palette and proportion of its own (not a copy of any screen style).
 */
function ownLooks(): Record<'phosphor' | 'ops' | 'bulkhead' | 'conduit', Look> {
  const look = (name: string, colour: Record<ColourToken, string>, parts: Omit<Look, 'format' | 'version' | 'name' | 'colour' | 'floor'>): Look => ({ format: LOOK_FORMAT, version: LOOK_VERSION, name, colour, ...parts, floor: 'on' });
  return {
    phosphor: look(
      'Phosphor',
      { bg: '#020904', surface: '#03110a', edge: '#4be08a73', heading: '#b4ffd0', muted: '#4fc983', text: '#7cf5ac', accent: '#7cf5ac', on_accent: '#021007', track: '#7cf5ac26', ok: '#3fb873', warn: '#a6ffc9', danger: '#f4fff8' },
      {
        shape: { corner: 'square', radius: 0, edge_width: 1, pad: 6, gap: 6 },
        type: { face: 'jetbrains_mono', label_size: 11, value_size: 22, caps: true },
        effects: { glow: 0.35, glow_on: 'all', scan: 0.25, backdrop: 'grid', motion: 'none' },
        frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'corners', edge_double: 'off' },
        variants: { bar: 'segments', gauge: 'ring', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ladder' },
      },
    ),
    ops: look(
      'Operations',
      { bg: '#04070c', surface: '#0a111b', edge: '#3cc8e04d', heading: '#e8f7ff', muted: '#8db2c6', text: '#e8f7ff', accent: '#3cc8e0', on_accent: '#02121a', track: '#3cc8e024', ok: '#56d6a8', warn: '#ff9b3d', danger: '#ff5470' },
      {
        shape: { corner: 'square', radius: 0, edge_width: 1, pad: 10, gap: 10 },
        type: { face: 'inter', label_size: 11, value_size: 20, caps: true },
        effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'dots', motion: 'fade' },
        frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
        variants: { bar: 'segments', gauge: 'arc', readout: 'boxed', lamp: 'tile', button: 'flat', tape: 'ticks' },
      },
    ),
    bulkhead: look(
      'Bulkhead',
      { bg: '#090c11', surface: '#121922', edge: '#ff9f40', heading: '#ffdcb4', muted: '#a7b6c6', text: '#f3f7fb', accent: '#55b4ff', on_accent: '#04111d', track: '#55b4ff2e', ok: '#5ad593', warn: '#ff9f40', danger: '#ff5656' },
      {
        shape: { corner: 'cut', radius: 10, edge_width: 2, pad: 10, gap: 8 },
        type: { face: 'orbitron', label_size: 12, value_size: 24, caps: true },
        effects: { glow: 0.6, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'slide' },
        frame: { frame: 'cut', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'on' },
        variants: { bar: 'segments', gauge: 'ring', readout: 'boxed', lamp: 'tile', button: 'legend', tape: 'ticks' },
      },
    ),
    conduit: look(
      'Conduit',
      { bg: '#06090c', surface: '#0b1116', edge: '#2f9e8f', heading: '#7fd8c8', muted: '#93a7b3', text: '#e6eef2', accent: '#2f9e8f', on_accent: '#03110e', track: '#2f9e8f33', ok: '#5fd39a', warn: '#f0c75e', danger: '#ff6b6b' },
      {
        shape: { corner: 'round', radius: 8, edge_width: 3, pad: 8, gap: 6 },
        type: { face: 'inter', label_size: 11, value_size: 22, caps: true },
        effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
        frame: { frame: 'elbow', title_at: 'bar', rail: 'left', rail_colors: ['#2f9e8f', '#24706a', '#3b5566', '#2f9e8f', '#c4553f'], rail_marks: 'on', frame_marks: 'off', edge_double: 'off' },
        variants: { bar: 'segments', gauge: 'segments', readout: 'row', lamp: 'dot', button: 'pill', tape: 'ladder' },
      },
    ),
  };
}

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
  const va = group('variants');
  look.variants = {
    bar: take('variants', 'bar', va, inList(VARIANTS.bar), d.variants.bar),
    gauge: take('variants', 'gauge', va, inList(VARIANTS.gauge), d.variants.gauge),
    readout: take('variants', 'readout', va, inList(VARIANTS.readout), d.variants.readout),
    lamp: take('variants', 'lamp', va, inList(VARIANTS.lamp), d.variants.lamp),
    button: take('variants', 'button', va, inList(VARIANTS.button), d.variants.button),
    tape: take('variants', 'tape', va, inList(VARIANTS.tape), d.variants.tape),
  };
  look.floor = take('', 'floor', o, inList(OFF_ON), d.floor);
  return { ok: true, look, issues };
}

// ---- CSS ----------------------------------------------------------------------------------------

const FACE_STACK: Record<Look['type']['face'], string> = {
  inter: "'Inter Variable', system-ui, sans-serif",
  jetbrains_mono: "'JetBrains Mono Variable', ui-monospace, monospace",
  orbitron: "'Orbitron Variable', system-ui, sans-serif",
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
  v['--look-corner'] = look.shape.corner;
  v['--look-radius'] = `${look.shape.radius}px`;
  v['--look-edge-width'] = `${look.shape.edge_width}px`;
  v['--look-pad'] = `${look.shape.pad}px`;
  v['--look-gap'] = `${look.shape.gap}px`;
  v['--look-face'] = FACE_STACK[look.type.face];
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
  v['--look-rail-count'] = String(look.frame.rail_colors.length);
  look.frame.rail_colors.forEach((r, i) => (v[`--look-rail-${i + 1}`] = cssColour(r)));
  for (const k of Object.keys(VARIANTS) as (keyof typeof VARIANTS)[]) v[`--look-${k}-variant`] = look.variants[k];
  return v;
}
