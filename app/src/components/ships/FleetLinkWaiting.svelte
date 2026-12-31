<script lang="ts">
  /**
   * A ship list came by link (lib/fleetlink.ts), but the Ships screen cannot take it yet: no game
   * channel, not set up, no game data read, or the fleet could not be read. Says so, so the list
   * is not lost unseen, and lets the user drop it.
   */
  import Link from '@lucide/svelte/icons/link';
  import { Button } from '@/components/ui/button';
  import { app } from '@/lib/stores/app.svelte';
</script>

{#if app.fleetLink}
  {@const n = app.fleetLink.ships.length}
  <div class="bg-muted/40 mb-3 flex flex-wrap items-center gap-2 rounded-md border p-3 text-[12.5px]" role="status" data-fleet-link-waiting>
    <Link class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
    <span class="min-w-48 flex-1">A link sent a ship list with {n} {n === 1 ? 'entry' : 'entries'}. It waits here until this page shows your ships, then opens in the import box. Nothing has changed.</span>
    <Button size="sm" variant="outline" onclick={() => app.dropFleetLink()}>Discard list</Button>
  </div>
{/if}
