/**
 * The game overlay page's model (docs/plans/specs/game-overlay.md): what the Rust host sends
 * (`game-overlay-page`, game_overlay/host.rs), read with the overlay design page's own code
 * (designOverlay.ts), plus where each part goes. Rust works out scale and place; here they are only
 * checked. Pure; node tests (tests/gameoverlaypage.test.ts).
 */
import type { GameOverlayPlace } from '../contract/gameOverlay.ts';
import type { Card } from '../overlay/cards.ts';
import type { AlertData } from '../overlay/types.ts';
import { EMPTY_DESIGN, designPage, type DesignPageDoc, type DesignPageView, type PagePart } from './designOverlay.ts';
import { hasTeamPart } from './panel.ts';
import { QUIET_MS } from './panelOverlay.ts';

export interface GameOverlayView extends DesignPageView {
  place: GameOverlayPlace | null;
}

export const EMPTY_GAME_OVERLAY: GameOverlayView = { ...EMPTY_DESIGN, place: null };

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** A `place` message, or null when it is not one. */
export function readPlace(v: unknown): GameOverlayPlace | null {
  const o = v && typeof v === 'object' ? (v as Record<string, unknown>) : null;
  if (!o || typeof o.page !== 'string' || !finite(o.w) || !finite(o.h) || !finite(o.k) || o.k <= 0 || !o.parts || typeof o.parts !== 'object') return null;
  const parts = Object.entries(o.parts).flatMap(([id, at]) => (Array.isArray(at) && at.length === 2 && at.every(finite) ? [[id, [at[0], at[1]] as [number, number]] as const] : []));
  return { page: o.page, w: o.w, h: o.h, k: o.k, opacity: finite(o.opacity) ? Math.min(1, Math.max(0, o.opacity)) : 1, parts: Object.fromEntries(parts) };
}

/** Takes each message of the host, in order. After `gone` nothing is drawn until the next `hello`. */
export function gameOverlayPage(set: (v: GameOverlayView) => void, clock: () => number, alert: (a: AlertData) => void): (message: unknown) => void {
  let v = EMPTY_GAME_OVERLAY;
  const page = designPage((d) => set((v = { ...v, ...d })), clock, { alert });
  return (m) => {
    const { kind, data } = (m && typeof m === 'object' ? m : {}) as { kind?: unknown; data?: unknown };
    if (kind === 'gone') {
      v = { ...v, place: null };
      page.gone();
      return;
    }
    if (kind === 'place') {
      const place = readPlace(data);
      if (place) set((v = { ...v, place }));
    } else if (kind === 'hello' || kind === 'config' || kind === 'view' || kind === 'values') page[kind](data);
    else if (kind === 'alert' && v.design) page.alert(data);
    page.alive();
  };
}

/** The parts that show, each with its corner; none while the place is another page's. */
export function placedParts(v: GameOverlayView): { p: PagePart; at: [number, number] }[] {
  const { design, place } = v;
  if (!design || !place || place.page !== v.page) return [];
  const parts = design.pages.find((p) => p.id === v.page)?.parts ?? [];
  return parts.flatMap((p) => (v.parts.includes(p.id) && Object.hasOwn(place.parts, p.id) ? [{ p, at: place.parts[p.id]! }] : []));
}

/** The design reads the teammates: a team part is on one of its pages. */
export const readsTeam = (d: DesignPageDoc | null): boolean => !!d?.pages.some((p) => p.parts.some((x) => x.panel && hasTeamPart(x.panel)));

/**
 * When the page has to look again by itself: the next card runs out, or the app goes quiet. Every
 * other change comes as a message, so nothing runs while nothing changes. Null: nothing to wait for.
 */
export function nextLook(at: number, cards: readonly Card[], now: number): number | null {
  const times = [...cards.map((c) => c.until), ...(at ? [at + QUIET_MS + 1] : [])].filter((t) => t > now);
  return times.length ? Math.min(...times) - now : null;
}
