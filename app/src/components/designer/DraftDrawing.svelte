<script lang="ts">
  /** One version of a draft drawn with sample values, as wide as its place: a page of a design or a stream overlay, a panel or a look. Nothing presses. */
  import CustomPanel from './CustomPanel.svelte';
  import DesignPage from './DesignPage.svelte';
  import OverlayFace from './OverlayFace.svelte';
  import './OverlayBackdrop.css';
  import LookPreview from './LookPreview.svelte';
  import { SHAPE_SIZE, type Design } from '@/lib/designer/designs';
  import type { OverlayDesign } from '@/lib/designer/overlayDesigns';
  import type { Look } from '@/lib/designer/look';
  import { missingLabel } from '@/lib/designer/packItems';
  import type { Panel } from '@/lib/designer/panel';
  import { SAMPLE_MAKER, lookFor, pageLook, panelFor } from '@/lib/designer/viewer';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let {
    design = null,
    overlay = null,
    page = 0,
    panel = null,
    look = null,
    panels,
    looks,
    sample,
    max = 340,
  }: { design?: Design | null; overlay?: OverlayDesign | null; page?: number; panel?: Panel | null; look?: Look | null; panels: Readonly<Record<string, { panel: Panel }>>; looks: Readonly<Record<string, Look>>; sample: TelemetrySignals; /** Tallest it gets, in px. */ max?: number } = $props();

  let w = $state(0);
  const size = $derived(design ? SHAPE_SIZE[design.hints.shape] : overlay ? ([overlay.w, overlay.h] as const) : ([1, 1] as const));
  const fit = $derived(Math.min((w || 1) / size[0], max / size[1]));
  const pg = $derived(design?.pages[page] ?? null);
</script>

<div class="min-w-0" bind:clientWidth={w}>
  {#if design && pg}
    <div class="dz-frame mx-auto" style:width="{size[0] * fit}px" style:height="{size[1] * fit}px">
      <div class="origin-top-left" inert style:width="{size[0]}px" style:height="{size[1]}px" style:transform="scale({fit})">
        <DesignPage page={pg} look={pageLook(design, page, looks, SAMPLE_MAKER)} panelOf={(ref) => panelFor(ref, panels)} {sample} shape={design.hints.shape} input="pointer" gap={8} preview missing={(r) => missingLabel(design, r)} />
      </div>
    </div>
  {:else if overlay}
    <div class="dz-see-through mx-auto overflow-hidden rounded border" style:width="{size[0] * fit}px" style:height="{size[1] * fit}px"><OverlayFace design={overlay} {page} width={size[0] * fit} {sample} hidden="faint" {panels} {looks} /></div>
  {:else if panel}
    <div class="mx-auto max-w-[420px]" inert style:height="{Math.min(max, 240)}px"><CustomPanel {panel} look={lookFor('hud', looks)} {sample} input="pointer" preview /></div>
  {:else if look}
    <LookPreview {look} {sample} height={Math.min(max, 320)} />
  {/if}
</div>
