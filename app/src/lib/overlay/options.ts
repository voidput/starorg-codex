/**
 * The overlay URL's cosmetic options (docs/plans/specs/obs-overlay.md, "URL option grammar").
 * Mirrored by `views::parse_options` in Rust; both run fixtures/overlay-url-options.json.
 * Cosmetic only: no privacy switch, widget, port, host or token is read from a URL.
 */
import type { Accent, Corner, Cosmetics, HideShow, OnOff, OverlayTheme, Stale, Style } from './types';

export const CORNERS: readonly Corner[] = ['tl', 'tr', 'bl', 'br', 'top', 'bottom', 'left', 'right', 'center'];
export const THEMES: readonly OverlayTheme[] = ['hud', 'dark', 'light'];
const HIDE_SHOW: readonly HideShow[] = ['hide', 'show'];
export const STALE: readonly Stale[] = ['hide', 'dim'];
const STYLES: readonly Style[] = ['graphic', 'text'];
const ACCENTS: readonly Accent[] = ['default', 'maker'];
const ON_OFF: readonly OnOff[] = ['on', 'off'];

/**
 * The numeric cosmetics' ranges, inclusive (`Cosmetics::valid` and `views::parse_options` in
 * app/src-tauri/src/overlay/views.rs): the app refuses a saved value outside them, the page
 * ignores a URL value outside them.
 */
export const COSMETIC_RANGE = { w: [120, 3840], h: [40, 2160], bg: [0, 100], scale: [50, 300] } as const satisfies Record<string, readonly [number, number]>;
export type NumericCosmetic = keyof typeof COSMETIC_RANGE;

/** URLs longer than this set no option. */
export const MAX_URL = 512;

function num(v: string, lo: number, hi: number): number | null {
  if (!/^[0-9]{1,5}$/.test(v)) return null;
  const n = Number(v);
  return n >= lo && n <= hi ? n : null;
}

function one<T extends string>(v: string, all: readonly T[]): T | null {
  return (all as readonly string[]).includes(v) ? (v as T) : null;
}

/**
 * `saved` with the options of `url` applied: unknown keys ignored, a bad value keeps the saved
 * one, `v` other than 1 or a URL over 512 characters sets nothing. Raw `&`/`=` splitting, as in
 * Rust (no percent decoding: no valid value needs it).
 */
export function parseOptions(url: string, saved: Cosmetics): Cosmetics {
  const c: Cosmetics = { ...saved };
  if (url.length > MAX_URL) return c;
  const q = url.indexOf('?');
  if (q < 0) return c;
  const pairs: [string, string][] = [];
  for (const p of url.slice(q + 1).split('&')) {
    const i = p.indexOf('=');
    if (i >= 0) pairs.push([p.slice(0, i), p.slice(i + 1)]);
  }
  if (pairs.some(([k, v]) => k === 'v' && v !== '1')) return c;
  for (const [k, v] of pairs) {
    switch (k) {
      case 'w':
        c.w = num(v, ...COSMETIC_RANGE.w) ?? c.w;
        break;
      case 'h':
        c.h = num(v, ...COSMETIC_RANGE.h) ?? c.h;
        break;
      case 'bg':
        c.bg = num(v, ...COSMETIC_RANGE.bg) ?? c.bg;
        break;
      case 'scale':
        c.scale = num(v, ...COSMETIC_RANGE.scale) ?? c.scale;
        break;
      case 'corner':
        c.corner = one(v, CORNERS) ?? c.corner;
        break;
      case 'theme':
        c.theme = one(v, THEMES) ?? c.theme;
        break;
      case 'stale':
        c.stale = one(v, STALE) ?? c.stale;
        break;
      case 'foot':
        c.foot = one(v, HIDE_SHOW) ?? c.foot;
        break;
      case 'empty':
        c.empty = one(v, HIDE_SHOW) ?? c.empty;
        break;
      case 'style':
        c.style = one(v, STYLES) ?? c.style;
        break;
      // `maker` draws the maker's colours only where the app serves the maker id (its saved accent).
      case 'accent':
        c.accent = one(v, ACCENTS) ?? c.accent;
        break;
      case 'anim':
        c.anim = one(v, ON_OFF) ?? c.anim;
        break;
    }
  }
  return c;
}

/** The overlay id from the page's path (`/o/<id>`), or null. */
export function overlayIdOf(pathname: string): string | null {
  const m = /^\/o\/([a-z0-9-]{1,16})$/.exec(pathname);
  return m ? m[1]! : null;
}
