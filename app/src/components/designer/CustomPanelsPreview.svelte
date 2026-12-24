<script lang="ts">
  /**
   * Live telemetry -> Now: "Custom panels (preview)" (docs/plans/specs/v2-panel-designer.md 9,
   * step U1), a way to see custom panels before the designer exists: the built-in panels and the
   * user's own on the page grid (24 columns, 40 px rows), in the `hud` built-in look. Shown only
   * with at least one user panel saved or the developer flag set (lib/designer/preview.ts);
   * folded, it draws nothing and polls nothing.
   */
  import * as Card from '@/components/ui/card';
  import CollapsibleCard from '@/components/common/CollapsibleCard.svelte';
  import CustomPanelsGrid from './CustomPanelsGrid.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { previewShown, readPreviewFlag } from '@/lib/designer/preview';
  import { onMount } from 'svelte';

  const flag = readPreviewFlag();
  onMount(() => {
    if (!designer.loaded) void designer.load();
  });
  const shown = $derived(previewShown(designer.userPanels, flag));
</script>

{#if shown}
  <CollapsibleCard key="telemetry.custom-panels" aria-labelledby="tele-custom-panels" class="min-w-0">
    <Card.Header>
      <Card.Title id="tele-custom-panels">Custom panels (preview)</Card.Title>
      <Card.Description class="text-[12px]">Panels made of elements bound to live values, drawn in the HUD look. The designer to make your own comes next.</Card.Description>
    </Card.Header>
    <Card.Content>
      <CustomPanelsGrid />
    </Card.Content>
  </CollapsibleCard>
{/if}
