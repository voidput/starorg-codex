<script lang="ts">
  /**
   * Build on screen (docs/plans/specs/game-overlay.md; it was Arrange on screen): builds this
   * overlay over the game itself, its parts added, placed and set there; while that goes on, the
   * button that ends it. The way in, on the overlay's card, in its editor and on the Game overlay
   * page (with New overlay on screen there).
   */
  import Move from '@lucide/svelte/icons/move';
  import { Button } from '@/components/ui/button';
  import { arrangeButton } from '@/lib/gameOverlayCard';
  import { app } from '@/lib/stores/app.svelte';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let {
    slot,
    name,
    disabled = false,
    title = undefined,
    ready = undefined,
    class: klass = '',
  }: {
    /** Null: not saved yet (`ready` saves it). */
    slot: string | null;
    name: string;
    disabled?: boolean;
    title?: string;
    /** Saves what is unsaved first; answers the place, or null when that did not work. */
    ready?: () => Promise<string | null>;
    class?: string;
  } = $props();

  gameOverlay.ensure();
  let busy = $state(false);
  const b = $derived(arrangeButton(gameOverlay.status, slot));

  async function press() {
    busy = true;
    try {
      if (b.stops) return void (await gameOverlay.stopArranging());
      const to = ready ? await ready() : slot;
      if (to && !(await gameOverlay.arrange(to))) toast('error', 'Not built on screen', gameOverlay.error, { label: 'Game overlay', run: () => app.go('game-overlay') });
    } finally {
      busy = false;
    }
  }
</script>

<Button size="sm" variant={b.stops ? 'default' : 'outline'} class={klass} aria-label="{b.label}: {name}" title={b.off ?? title ?? (b.stops ? undefined : 'Add, move, size and set its parts over the game or the desktop')} disabled={busy || disabled || !!b.off} onclick={() => void press()}><Move aria-hidden="true" /> {b.label}</Button>
