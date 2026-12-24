<script lang="ts">
  /**
   * One screen of a pack in the preview: every page drawn small with sample data (nothing
   * presses), then what its panels' buttons really press, what was taken out and what needs a newer
   * version (ImportItems.svelte, as the Designer's Import).
   */
  import DesignPage from '@/components/designer/DesignPage.svelte';
  import ImportItems from '@/components/designer/ImportItems.svelte';
  import { SHAPE_LABEL, SHAPE_SIZE } from '@/lib/designer/designs';
  import { missingLabel, type PackScreen } from '@/lib/designer/packItems';
  import { pageLook, panelFor } from '@/lib/designer/viewer';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { screen: s, sample }: { screen: PackScreen; sample: TelemetrySignals } = $props();
  const d = $derived(s.design);
  const size = $derived(SHAPE_SIZE[d.hints.shape]);
  const fit = $derived(Math.min(320 / size[0], 200 / size[1]));
</script>

<div class="grid gap-2 border-t pt-2 first:border-t-0 first:pt-0" data-pack-screen>
  <h4 class="text-[12.5px] font-semibold">Screen: {d.name} <span class="text-muted-foreground font-normal">{SHAPE_LABEL[d.hints.shape]}, {d.pages.length} {d.pages.length === 1 ? 'page' : 'pages'}</span></h4>
  <ul class="flex flex-wrap gap-3">
    {#each d.pages as p, i (p.id)}
      <li class="grid gap-1">
        <div class="dz-frame" style:width="{size[0] * fit}px" style:height="{size[1] * fit}px">
          <div class="origin-top-left" inert style:width="{size[0]}px" style:height="{size[1]}px" style:transform="scale({fit})">
            <DesignPage page={p} look={pageLook(d, i, s.looks)} panelOf={(r) => panelFor(r, s.panels)} {sample} shape={d.hints.shape} input="pointer" gap={8} preview missing={(r) => missingLabel(d, r)} />
          </div>
        </div>
        <span class="text-muted-foreground text-[12px]">{p.name}</span>
      </li>
    {/each}
  </ul>
  {#if s.preview.design?.missing.length}<p class="text-warning text-[12.5px]">Needs a newer version: {s.preview.design.missing.join(', ')} (drawn as missing).</p>{/if}
  <div class="grid gap-2 pl-3">
    <ImportItems panels={s.preview.panels} looks={s.preview.looks} lookNote="It can be used as it is; a copy cannot be saved from the look editor until these are fixed." />
  </div>
  {#if s.preview.unreadable.length}<p class="text-muted-foreground text-[12px]">Left out: {s.preview.unreadable.join('; ')}</p>{/if}
</div>
