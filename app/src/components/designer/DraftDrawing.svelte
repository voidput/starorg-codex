<script lang="ts">
  /**
   * One version of a draft drawn with sample values, or the live ones (`sample` left out), as wide as its place: a page
   * of a design or a stream overlay, a panel or a look. Nothing presses: the drawing is inert, and
   * what lies over it (`layer`: the workspace's marks and picking) is not part of it.
   */
  import type { Snippet } from 'svelte';
  import CustomPanel from './CustomPanel.svelte';
  import DesignPage from './DesignPage.svelte';
  import PlacePicker from './PlacePicker.svelte';
  import OverlayFace from './OverlayFace.svelte';
  import './OverlayBackdrop.css';
  import LookPreview from './LookPreview.svelte';
  import { SHAPE_SIZE, type Design } from '@/lib/designer/designs';
  import type { OverlayDesign } from '@/lib/designer/overlayDesigns';
  import type { Look } from '@/lib/designer/look';
  import { missingLabel } from '@/lib/designer/packItems';
  import { withPcHidden } from '@/lib/designer/pcValues';
  import type { Panel } from '@/lib/designer/panel';
  import { PREVIEW_T, SAMPLE_MAKER, lookFor, pageLook, panelFor, sampleValues } from '@/lib/designer/viewer';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { signals } from '@/lib/stores/signals.svelte';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';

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
    large = false,
    frame = $bindable(null),
    layer = undefined,
    tabsOf = undefined,
  }: { design?: Design | null; overlay?: OverlayDesign | null; page?: number; panel?: Panel | null; look?: Look | null; panels: Readonly<Record<string, { panel: Panel }>>; looks: Readonly<Record<string, Look>>; /** Undefined: this window's live values (a look has none). */ sample: TelemetrySignals | undefined; /** Tallest it gets, in px. */ max?: number; /** A panel as large as its place allows, in its own proportions. */ large?: boolean; /** The box of the drawing. */ frame?: HTMLElement | null; layer?: Snippet; /** Where the open tabs are kept, before the page's id (openTabs.svelte.ts); left out: with this drawing. */ tabsOf?: string } = $props();

  const uid = $props.id();
  let w = $state(0);
  // A panel on its own: its default size in cells of a wide screen (picturePlan.ts).
  const size = $derived(design ? SHAPE_SIZE[design.hints.shape] : overlay ? ([overlay.w, overlay.h] as const) : panel && large ? ([panel.size.default[0] * 80, panel.size.default[1] * 90] as const) : ([1, 1] as const));
  const fit = $derived(Math.min((w || 1) / size[0], max / size[1]));
  const pg = $derived(design?.pages[page] ?? null);
  const tabs = $derived(`${tabsOf ?? uid}|${pg?.id ?? ''}`);

  // The overlay's drawing reads no store of its own.
  const live = $derived(sample === undefined && !!overlay);
  $effect(() => {
    if (live) return signals.hold();
  });
  const places = viewPlaces('main');
  const given = $derived(sample ?? (overlay ? (places.on ? signals.live : withPcHidden(signals.live)) : null));
</script>

<div class="min-w-0" bind:clientWidth={w}>
  {#if design && pg}
    <div bind:this={frame} class="relative mx-auto" style:width="{size[0] * fit}px" style:height="{size[1] * fit}px">
      <div class="dz-frame size-full">
        <div class="origin-top-left" inert style:width="{size[0]}px" style:height="{size[1]}px" style:transform="scale({fit})">
          <DesignPage page={pg} look={pageLook(design, page, looks, SAMPLE_MAKER)} panelOf={(ref) => panelFor(ref, panels)} {sample} shape={design.hints.shape} input="pointer" gap={8} preview missing={(r) => missingLabel(design, r)} tabsOf={tabs} />
        </div>
      </div>
      {@render layer?.()}
    </div>
    <div class="mt-1.5 grid gap-1 empty:hidden"><PlacePicker page={pg} tabsOf={tabs} panelOf={(ref) => panelFor(ref, panels)} missing={(r) => missingLabel(design, r)} /></div>
  {:else if overlay}
    <div bind:this={frame} class="relative mx-auto" style:width="{size[0] * fit}px" style:height="{size[1] * fit}px">
      <div class="dz-see-through size-full overflow-hidden rounded border"><OverlayFace design={overlay} {page} width={size[0] * fit} sample={given} hidden="faint" {panels} {looks} /></div>
      {@render layer?.()}
    </div>
  {:else if panel}
    <div bind:this={frame} class={['relative mx-auto', !large && 'max-w-[420px]']} style:width={large ? `${size[0] * fit}px` : undefined} style:height="{large ? size[1] * fit : Math.min(max, 240)}px">
      <div class="size-full" inert><CustomPanel {panel} look={lookFor('hud', looks)} {sample} input="pointer" preview class={large ? 'h-full' : ''} /></div>
      {@render layer?.()}
    </div>
  {:else if look}
    <div bind:this={frame} class="relative">
      <LookPreview {look} sample={sample ?? sampleValues('ship', PREVIEW_T)} height={large ? max : Math.min(max, 320)} />
      {@render layer?.()}
    </div>
  {/if}
</div>
