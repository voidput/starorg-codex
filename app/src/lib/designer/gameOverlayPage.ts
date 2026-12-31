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
import { QUIET_MS } from './streamValues.ts';

/** A save the app refused, as the bar shows it; a new object each time. */
export interface ArrangeRefused {
  why: 'conflict' | 'full' | 'error' | 'no-answer';
  message: string;
}

/** Arrange on screen is on: the message that started it, read by ArrangeLayer.svelte, and what came since. */
export interface ArrangeView {
  start: unknown;
  /** Seconds until it ends without input; null: input came. */
  idle: number | null;
  refused: ArrangeRefused | null;
}

export interface GameOverlayView extends DesignPageView {
  place: GameOverlayPlace | null;
  arrange: ArrangeView | null;
}

export const EMPTY_GAME_OVERLAY: GameOverlayView = { ...EMPTY_DESIGN, place: null, arrange: null };

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** A `place` message, or null when it is not one. */
export function readPlace(v: unknown): GameOverlayPlace | null {
  const o = v && typeof v === 'object' ? (v as Record<string, unknown>) : null;
  if (!o || typeof o.page !== 'string' || !finite(o.w) || !finite(o.h) || !finite(o.k) || o.k <= 0 || !o.parts || typeof o.parts !== 'object') return null;
  const parts = Object.entries(o.parts).flatMap(([id, at]) => (Array.isArray(at) && at.length === 2 && at.every(finite) ? [[id, [at[0], at[1]] as [number, number]] as const] : []));
  return { page: o.page, w: o.w, h: o.h, k: o.k, opacity: finite(o.opacity) ? Math.min(1, Math.max(0, o.opacity)) : 1, parts: Object.fromEntries(parts) };
}

const REFUSALS: readonly unknown[] = ['conflict', 'full', 'error', 'no-answer'];

/** What a message changes while arranging; null: it says nothing about that. */
function arranged(at: ArrangeView | null, kind: unknown, data: unknown): { arrange: ArrangeView | null } | null {
  const o = (data && typeof data === 'object' ? data : {}) as Record<string, unknown>;
  if (kind === 'arrange') return { arrange: { start: data, idle: null, refused: null } };
  if (kind === 'arrange-end') return { arrange: null };
  if (!at) return null;
  if (kind === 'arrange-idle') return { arrange: { ...at, idle: finite(o.left_s) ? Math.max(0, Math.round(o.left_s)) : null } };
  if (kind === 'arrange-saved') return { arrange: { ...at, refused: { why: REFUSALS.includes(o.why) ? (o.why as ArrangeRefused['why']) : 'error', message: typeof o.message === 'string' ? o.message : '' } } };
  return null;
}

/**
 * Takes each message of the host, in order. After `gone` nothing is drawn until the next `hello`.
 * While arranging the overlay itself is not drawn; `hello` and `gone` end that too, so a lost
 * `arrange-end` leaves no frames over the game.
 */
export function gameOverlayPage(set: (v: GameOverlayView) => void, clock: () => number, alert: (a: AlertData) => void): (message: unknown) => void {
  let v = EMPTY_GAME_OVERLAY;
  // The player's own screen: `nav.*` stays, as the app sends it only with "Show my position over
  // the game" on. Read as a stream page reads, it was dropped and every Navigation part said
  // "Position is hidden".
  const page = designPage((d) => set((v = { ...v, ...d })), clock, { alert, position: true });
  return (m) => {
    const { kind, data } = (m && typeof m === 'object' ? m : {}) as { kind?: unknown; data?: unknown };
    const a = arranged(v.arrange, kind, data);
    if (a) {
      const starts = kind === 'arrange';
      v = { ...v, ...a, ...(starts ? { place: null } : {}) };
      if (starts) page.gone();
      else set(v);
      return;
    }
    if (kind === 'gone' || kind === 'hello') v = { ...v, arrange: null };
    if (v.arrange) return;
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

/**
 * Whether the live overlay is drawn at all: never while arranging, whatever is still in the view.
 * GameOverlayApp.svelte takes its whole layer out of the picture then, also a part on its way out
 * (a hidden window's clock stands, so such a part would still be there when arranging shows).
 */
export const showsLive = (v: GameOverlayView): boolean => !v.arrange;

/** The parts that show, each with its corner; none while the place is another page's, or arranging. */
export function placedParts(v: GameOverlayView): { p: PagePart; at: [number, number] }[] {
  const { design, place } = v;
  if (!showsLive(v) || !design || !place || place.page !== v.page) return [];
  const parts = design.pages.find((p) => p.id === v.page)?.parts ?? [];
  return parts.flatMap((p) => (v.parts.includes(p.id) && Object.hasOwn(place.parts, p.id) ? [{ p, at: place.parts[p.id]! }] : []));
}

/** The design reads the teammates: a team part is on one of its pages. */
export const readsTeam = (d: DesignPageDoc | null): boolean => !!d?.pages.some((p) => p.parts.some((x) => x.panel && hasTeamPart(x.panel)));

/** The page holds the real team feed: a team part is on, not made-up values, and not arranging (made-up teammates then). */
export const holdsTeam = (v: GameOverlayView): boolean => showsLive(v) && v.link !== 'sample' && readsTeam(v.design);

/**
 * When the page has to look again by itself: the next card runs out, or the app goes quiet. Every
 * other change comes as a message, so nothing runs while nothing changes. Null: nothing to wait for.
 */
export function nextLook(at: number, cards: readonly Card[], now: number): number | null {
  const times = [...cards.map((c) => c.until), ...(at ? [at + QUIET_MS + 1] : [])].filter((t) => t > now);
  return times.length ? Math.min(...times) - now : null;
}
