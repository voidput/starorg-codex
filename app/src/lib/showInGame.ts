/**
 * "Show in game", from an overlay's card or its editor: a saved overlay over the game, in one press.
 * `showInGameWith` is the press over a host and says what to toast (node tests:
 * tests/gameoverlaypage.test.ts); `showInGame` runs it on the app's own stores.
 */
import type { GameOverlayPatch, GameOverlayStatus } from './contract/gameOverlay.ts';
import type { OverlayDesign } from './designer/overlayDesigns.ts';
import { gameOverlayLine } from './gameOverlayCard.ts';

/** What the press needs of the game overlay's store (lib/stores/gameOverlay.svelte.ts). */
export interface ShowInGameHost {
  set(patch: GameOverlayPatch): Promise<boolean>;
  preview(): Promise<boolean>;
  readonly status: GameOverlayStatus | null;
  readonly error: string | null;
}
export interface ShowInGameNote {
  tone: 'success' | 'warning' | 'error';
  title: string;
  text: string | null;
}

/**
 * This overlay, the switch on, and a Preview so it is seen at once. Whether it will show with the
 * game is read from the status the switch got, before the preview: a preview shows whatever that
 * says (Live telemetry off, no game), so the status during it cannot tell.
 */
export async function showInGameWith(d: Pick<OverlayDesign, 'id' | 'name'>, g: ShowInGameHost): Promise<ShowInGameNote | null> {
  const fail = (): ShowInGameNote => ({ tone: 'error', title: 'Not shown over the game', text: g.error });
  if (!(await g.set({ design: d.id, enabled: true }))) return fail();
  const switched = g.status;
  if (!(await g.preview())) return fail();
  const s = g.status;
  if (!s) return null;
  const opens = s.state === 'preview' || s.reason === 'opening' || s.reason === 'nothing-to-show';
  if (opens && switched?.reason === 'telemetry-off') return { tone: 'warning', title: `${d.name} shows for 20 seconds only`, text: 'A preview now. Turn on Live telemetry for it to show with the game.' };
  if (opens) return { tone: 'success', title: `${d.name} shows over the game`, text: 'A preview for 20 seconds now, then whenever the game runs.' };
  return { tone: 'warning', title: `${d.name} cannot show yet`, text: gameOverlayLine(s, { design: d.name, monitor: null }).text };
}

/** Chosen, switched on and previewed; or why it cannot show, with the way to its page. */
export async function showInGame(d: OverlayDesign): Promise<void> {
  // Loaded here, not on top: the press above stays a plain module the node tests can load.
  const [{ app }, { gameOverlay }, { toast }] = await Promise.all([import('@/lib/stores/app.svelte'), import('@/lib/stores/gameOverlay.svelte'), import('@/lib/stores/toast.svelte')]);
  const n = await showInGameWith(d, gameOverlay);
  if (n) toast(n.tone, n.title, n.text, { label: 'Game overlay', run: () => app.go('game-overlay') });
}
