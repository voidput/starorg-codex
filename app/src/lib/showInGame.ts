/** "Show in game", from an overlay's card or its editor: a saved overlay over the game, in one press. */
import type { OverlayDesign } from '@/lib/designer/overlayDesigns';
import { gameOverlayLine } from '@/lib/gameOverlayCard';
import { app } from '@/lib/stores/app.svelte';
import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
import { toast } from '@/lib/stores/toast.svelte';

/** Chosen, switched on and previewed; or why it cannot show, with the way to its page. */
export async function showInGame(d: OverlayDesign): Promise<void> {
  const page = { label: 'Game overlay', run: () => app.go('game-overlay') };
  if (!(await gameOverlay.showInGame(d.id))) return void toast('error', 'Not shown over the game', gameOverlay.error, page);
  const s = gameOverlay.status;
  if (!s) return;
  const opens = s.state === 'preview' || s.reason === 'opening' || s.reason === 'nothing-to-show';
  if (opens) toast('success', `${d.name} shows over the game`, 'A preview for 20 seconds now, then whenever the game runs.', page);
  else toast('warning', `${d.name} cannot show yet`, gameOverlayLine(s, { design: d.name, monitor: null }).text, page);
}
