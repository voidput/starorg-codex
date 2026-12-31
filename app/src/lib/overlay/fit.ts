/**
 * Fit to the box: OBS gives the page a fixed Width and Height, so a scale too large for them
 * (for example `scale=200` on the 320 x 200 ship card) would clip widgets or run their values
 * into each other. The page then lowers its own scale until every widget fits, never below half
 * the asked scale and never above it (docs/plans/specs/obs-overlay.md, decided by default).
 *
 * `overflowing` is also what the render script checks (scripts/render-overlay.cjs keeps a copy).
 */

import { LOW } from './low.ts';
import type { BarData, Cosmetics, MissionData } from './types';
import { isLow } from '../telemetryFormat.ts';

/** What the page measures the fit for (OverlayApp). */
export interface ShapeInput {
  cosmetics: Cosmetics | null;
  shape: string;
  many: boolean;
  drawn: boolean;
  border: string | null;
  bar: BarData | null;
  mission: MissionData | null;
  session: boolean;
  cards: number;
}

/**
 * One string of everything that changes what the widgets' boxes need: the cosmetics, which parts
 * are drawn, the LOW tags, the number of shield faces and lamps, and the speed's digit count.
 * Values that only move a fill or change a digit of the same width leave it as it is, so the
 * page measures again only when the shape changes, never on every `bar` (up to 4 Hz).
 */
export function overlayShapeKey(s: ShapeInput): string {
  const c = s.cosmetics;
  const b = s.bar;
  const m = s.mission;
  const low = (k: keyof typeof LOW, v: number | null | undefined) => (isLow(v, LOW[k]) ? 1 : 0);
  const digits = (v: number | null | undefined) => (v === null || v === undefined || !Number.isFinite(v) ? 0 : String(Math.round(Math.abs(v))).length);
  return JSON.stringify([
    c ? [c.w, c.h, c.scale, c.theme, c.corner, c.foot, c.empty, c.style, c.accent] : null,
    s.shape,
    s.many,
    s.drawn,
    s.border,
    b
      ? [
          b.mode,
          b.seat_pilot,
          b.qt_state,
          b.qt_eta_s === null || b.qt_eta_s === undefined,
          !!b.ship_name,
          !!b.place,
          !!b.qt_destination,
          b.crime_stat !== undefined,
          b.shield_off,
          Array.isArray(b.shield_faces) ? b.shield_faces.length : 0,
          Object.keys(b.systems ?? {}).length,
          [low('hull', b.hull), low('shield', b.shield), low('hydrogen', b.hydrogen), low('quantum_fuel', b.quantum_fuel), low('health', b.health), low('oxygen', b.oxygen)].join(''),
          digits(b.speed),
        ]
      : null,
    m ? [m.tracked, !!m.objective, !!m.title, m.total ?? null, m.reward_auec !== undefined, m.blueprint_count ?? null] : null,
    s.session,
    s.cards,
  ]);
}

/** The widgets' own boxes (alerts have no plate class). */
const WIDGETS = '.ov-w, .ov-alerts';

/** A clipping box shorter than its text needs: all of it, or its clamped lines (`-webkit-line-clamp`). Text cut along its line (an ellipsis) is meant. */
function squeezed(el: HTMLElement, cs: CSSStyleDeclaration): boolean {
  if (cs.overflowY === 'visible' || cs.display === 'inline') return false;
  const lines = parseInt(cs.getPropertyValue('-webkit-line-clamp'), 10) || 0;
  const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2;
  const need = lines > 0 ? Math.min(el.scrollHeight, lines * lh) : el.scrollHeight;
  return el.clientHeight + 1 < need;
}

/** Whether any widget spills out of the root, or any of its parts spills out of its own box or a part is squeezed shorter than its text (text cut along its line on purpose, with an ellipsis, does not count). */
export function overflowing(root: HTMLElement): boolean {
  const r = root.getBoundingClientRect();
  for (const w of root.querySelectorAll<HTMLElement>(WIDGETS)) {
    const b = w.getBoundingClientRect();
    if (b.left < r.left - 1 || b.top < r.top - 1 || b.right > r.right + 1 || b.bottom > r.bottom + 1) return true;
    for (const el of [w, ...w.querySelectorAll<HTMLElement>('*')]) {
      if (!(el instanceof HTMLElement) || el.clientWidth === 0) continue;
      const cs = getComputedStyle(el);
      if (cs.overflowX === 'visible' && el.scrollWidth > el.clientWidth + 1) return true;
      if (cs.overflowY === 'visible' && el.scrollHeight > el.clientHeight + 1 && cs.display !== 'inline') return true;
      // A clipping box squeezed shorter than its text (a grid row shrunk to fit).
      if (squeezed(el, cs)) return true;
    }
  }
  return false;
}

/** Sets `--ov-k` on `root` to the largest scale in [asked / 2, asked] that fits; returns it. */
export function fitScale(root: HTMLElement, asked: number, fits: (root: HTMLElement) => boolean = (x) => !overflowing(x)): number {
  const set = (k: number) => root.style.setProperty('--ov-k', String(k));
  set(asked);
  if (fits(root)) return asked;
  let lo = asked / 2;
  let hi = asked;
  set(lo);
  if (!fits(root)) return lo;
  for (let i = 0; i < 7; i++) {
    const mid = (lo + hi) / 2;
    set(mid);
    if (fits(root)) lo = mid;
    else hi = mid;
  }
  const k = Math.floor(lo * 100) / 100;
  set(k);
  return k;
}
