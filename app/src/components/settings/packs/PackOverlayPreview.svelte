<script lang="ts">
  /** One stream overlay of a pack in the preview: every page drawn small with made-up values, then what its panels hold (ImportItems.svelte). */
  import ImportItems from '@/components/designer/ImportItems.svelte';
  import OverlayFace from '@/components/designer/OverlayFace.svelte';
  import '@/components/designer/OverlayBackdrop.css';
  import type { PackOverlay } from '@/lib/designer/packItems';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { overlay: o, sample }: { overlay: PackOverlay; sample: TelemetrySignals } = $props();
  const d = $derived(o.design);
  const fit = $derived(Math.min(320 / d.w, 200 / d.h));
</script>

<div class="grid gap-2 border-t pt-2 first:border-t-0 first:pt-0" data-pack-overlay>
  <h4 class="text-[12.5px] font-semibold">Overlay: {d.name} <span class="text-muted-foreground font-normal">{d.w} x {d.h}, {d.pages.length} {d.pages.length === 1 ? 'page' : 'pages'}</span></h4>
  <ul class="flex flex-wrap gap-3">
    {#each d.pages as p, i (p.id)}
      <li class="grid gap-1">
        <div class="dz-see-through overflow-hidden rounded border" style:width="{d.w * fit}px" style:height="{d.h * fit}px"><OverlayFace design={d} page={i} width={d.w * fit} {sample} hidden="faint" panels={o.panels} looks={o.looks} /></div>
        <span class="text-muted-foreground text-[12px]">{p.name}</span>
      </li>
    {/each}
  </ul>
  {#if o.preview.overlay?.missing.length}<p class="text-warning text-[12.5px]">Needs a newer version: {o.preview.overlay.missing.join(', ')} (draws nothing).</p>{/if}
  <div class="grid gap-2 pl-3">
    <ImportItems panels={o.preview.panels} looks={o.preview.looks} lookNote="It can be used as it is; a copy cannot be saved from the look editor until these are fixed." />
  </div>
  {#if o.preview.unreadable.length}<p class="text-muted-foreground text-[12px]">Left out: {o.preview.unreadable.join('; ')}</p>{/if}
</div>
