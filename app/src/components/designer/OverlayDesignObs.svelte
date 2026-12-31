<script lang="ts">
  /**
   * An overlay design in OBS (docs/plans/specs/overlay-designer.md): the "Add to OBS" setup of the
   * preset overlays with the design's address, its canvas size and its sound switch. Pressed again
   * it updates the design's own source.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import OverlayObsSetup from '@/components/settings/OverlayObsSetup.svelte';
  import { hasAlerts, overlayDesignUrl, type OverlayDesign } from '@/lib/designer/overlayDesigns';
  import { TEAM_OFF_STREAM, hasTeamParts } from '@/lib/designer/overlayUse';
  import { designer } from '@/lib/designer/store.svelte';
  import { panelFor } from '@/lib/designer/viewer';
  import type { OverlayStatus } from '@/lib/contract/overlay';
  import { overlay } from '@/lib/stores/overlay.svelte';
  import { app } from '@/lib/stores/app.svelte';

  let { design = $bindable(null), status }: { design: OverlayDesign | null; status: OverlayStatus | null } = $props();
  const view = $derived(design ? { id: design.id, name: design.name, url: overlayDesignUrl(status?.port ?? 8768, design.id), cosmetics: { w: design.w, h: design.h }, sound: { play: design.sound }, widgets: { alerts: hasAlerts(design) } } : null);
  const team = $derived(!!design && hasTeamParts(design, (ref) => panelFor(ref, designer.panels)));
  // What the last Add to OBS said was about another overlay.
  const shown = $derived(design?.id ?? null);
  $effect(() => {
    if (shown) overlay.obsResult = null;
  });
</script>

<Dialog.Root bind:open={() => design !== null, (v) => !v && (design = null)}>
  <Dialog.Content class="sm:max-w-2xl">
    {#if view}
      <Dialog.Header>
        <Dialog.Title>{view.name} in OBS</Dialog.Title>
        <Dialog.Description>The whole overlay as one Browser Source on this PC. What you change on it and save shows in OBS within about two seconds. After you change the canvas size or the sound, press Add to OBS again: only that sets the source's size and its "Control audio via OBS" tick.</Dialog.Description>
      </Dialog.Header>
      {#if status && !status.available}
        <p class="text-warning text-[12.5px]" role="status">The stream overlay is not part of this build, so nothing serves this design.</p>
      {:else}
        {#if status && !status.enabled}
          <p class="text-warning text-[12.5px]" role="status">
            The stream overlay is off: nothing is served until you turn it on.
            <Button size="xs" variant="link" class="h-auto p-0" onclick={() => ((design = null), app.go('share-overlay'))}>Open Stream overlay</Button>
          </p>
        {/if}
        {#if team}<p class="text-warning text-[12.5px]" role="note" data-team-off>{TEAM_OFF_STREAM}</p>{/if}
        <div class="max-h-[60dvh] overflow-y-auto text-[12.5px]"><OverlayObsSetup {view} overlayOn={status?.enabled ?? false} where="in Overlays & screens > Stream overlay" /></div>
      {/if}
    {/if}
    <Dialog.Footer><Button variant="ghost" onclick={() => (design = null)}>Done</Button></Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
