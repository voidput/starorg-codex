<script lang="ts">
  /**
   * One panel overlay source and OBS (docs/plans/specs/v2-panel-designer.md 7): the same
   * "Add to OBS" setup as the preset overlays (OverlayObsSetup.svelte: the app makes the Browser
   * Source over OBS's own WebSocket server, or the steps by hand), with this source's address
   * and size. A panel overlay plays no sound.
   */
  import { Button } from '@/components/ui/button';
  import OverlayObsSetup from '@/components/settings/OverlayObsSetup.svelte';
  import { panelOverlayUrl, type OverlaySource, type PanelSlot } from '@/lib/designer/overlaySources';
  import type { OverlayStatus } from '@/lib/contract/overlay';
  import { overlay } from '@/lib/stores/overlay.svelte';
  import { app } from '@/lib/stores/app.svelte';

  let { id, src, status, onleave }: { id: PanelSlot; src: OverlaySource; status: OverlayStatus | null; onleave: () => void } = $props();
  const view = $derived({ id, name: src.name, url: panelOverlayUrl(status?.port ?? 8768, id), cosmetics: { w: src.w, h: src.h }, sound: { play: false }, widgets: { alerts: false } });
  // What the last Add to OBS said was about another overlay.
  overlay.obsResult = null;
</script>

{#if status && !status.available}
  <p class="text-warning text-[12.5px]" role="status">The stream overlay is not part of this build, so nothing serves this source.</p>
{:else}
  {#if status && !status.enabled}
    <p class="text-warning text-[12.5px]" role="status">
      The stream overlay is off: nothing is served until you turn it on.
      <Button size="xs" variant="link" class="h-auto p-0" onclick={() => (onleave(), app.go('share-overlay'))}>Open Stream overlay</Button>
    </p>
  {/if}
  <div class="max-h-[60dvh] overflow-y-auto text-[12.5px]"><OverlayObsSetup {view} overlayOn={status?.enabled ?? false} where="in Overlays & screens > Stream overlay" /></div>
{/if}
