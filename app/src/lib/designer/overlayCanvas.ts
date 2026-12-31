/**
 * An overlay design's canvas and its parts' places, sizes and effects: what drawing one needs of
 * overlayDesigns.ts (the document, its parser and its edits). Pure; node tests
 * (tests/overlaydesigns.test.ts).
 */
import type { OverlayDesign, PartyOpts } from './overlayDesigns.ts';

export const OVERLAY_SLOTS = ['overlay-1', 'overlay-2', 'overlay-3', 'overlay-4', 'overlay-5', 'overlay-6', 'overlay-7', 'overlay-8'] as const;

export const MAX_OVERLAY_PAGES = 8;
export const MAX_PARTS = 12;
export const CANVAS_W = [320, 7680] as const;
export const CANVAS_H = [180, 7680] as const;
/** The smallest part, as a fraction of the canvas either way. */
export const MIN_PART = 0.01;
/** A part's own size, times the canvas's type size (`overlayScale`): its panel drawn smaller or larger with its box. */
export const PART_SCALE = [0.4, 3] as const;

/** How long a part or page takes to come and go (none with reduced motion). */
export const EFFECT_MS = 200;
export const EFFECTS = ['none', 'fade', 'slide'] as const;

export interface PartRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const PARTY_KEYS = ['hide_me', 'squads', 'my_squad_first', 'my_squad_only'] as const;

export type Raw = Record<string, unknown>;

export const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
export const own = (o: Raw, k: string): unknown => (Object.hasOwn(o, k) ? o[k] : undefined);

/** Party options read by allowlist: an object; a key that is not a boolean takes the panel's default. Null: none. */
export function partyOf(v: unknown): PartyOpts | null {
  const o = obj(v);
  if (!o) return null;
  const b = (k: (typeof PARTY_KEYS)[number], d: boolean) => (typeof own(o, k) === 'boolean' ? (own(o, k) as boolean) : d);
  return { hide_me: b('hide_me', false), squads: b('squads', true), my_squad_first: b('my_squad_first', true), my_squad_only: b('my_squad_only', false) };
}

/** Five decimals: under a pixel's twentieth on the widest canvas. */
export const r5 = (n: number) => Math.round(n * 1e5) / 1e5 + 0;
export const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
const r3 = (n: number) => Math.round(n * 1e3) / 1e3 + 0;

/** A part's size read: a number, kept within `PART_SCALE`, three decimals; anything else 1. */
export const partScaleOf = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? r3(clamp(v, ...PART_SCALE)) : 1);

/** A rectangle inside the canvas: its size first, then its place. */
export function fitRect(r: PartRect): PartRect {
  const w = r5(clamp(r.w, MIN_PART, 1));
  const h = r5(clamp(r.h, MIN_PART, 1));
  return { x: r5(clamp(r.x, 0, 1 - w)), y: r5(clamp(r.y, 0, 1 - h)), w, h };
}

/** How much larger a look's type is drawn: 1 on a canvas 1080 px on its shorter side, 2 at 4K, 4 at 8K. */
export const overlayScale = (d: Pick<OverlayDesign, 'w' | 'h'>): number => Math.round(clamp(Math.min(d.w, d.h) / 1080, 1, 4) * 100) / 100;

/** How much larger a part's panel is drawn: the canvas's type size times the part's own size. */
export const partScale = (d: Pick<OverlayDesign, 'w' | 'h'>, p: { scale?: number }): number => overlayScale(d) * (p.scale ?? 1);

/** Where a sliding part comes from and goes to: its nearest edge of the canvas. */
export function slideFrom(r: PartRect): 'left' | 'right' | 'top' | 'bottom' {
  const d = { left: r.x, right: 1 - r.x - r.w, top: r.y, bottom: 1 - r.y - r.h } as const;
  return (Object.keys(d) as (keyof typeof d)[]).reduce((a, b) => (d[b] < d[a] - 1e-9 ? b : a));
}
