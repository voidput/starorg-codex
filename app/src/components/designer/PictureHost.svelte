<script lang="ts">
  /** What `design_picture` draws, off the screen (lib/designer/picture.ts): one page of a design or an overlay (the parts that show only at times faintly; team parts with made-up teammates, never the player's), a panel or a look, with sample values. */
  import CustomPanel from './CustomPanel.svelte';
  import DesignPage from './DesignPage.svelte';
  import LookPreview from './LookPreview.svelte';
  import OverlayFace from './OverlayFace.svelte';
  import './designer.css';
  import type { PicturePlan } from '@/lib/designer/picturePlan';
  import { drawInUtc } from '@/lib/designer/zone';
  import { SAMPLE_MAKER, pageLook } from '@/lib/designer/viewer';
  import { ARRANGE_TEAM } from '@/lib/designer/overlayArrange';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { plan, sample }: { plan: PicturePlan; sample: TelemetrySignals } = $props();
  // The time zone of this PC is nothing the assistant is told.
  drawInUtc();
</script>

<div class="dz" style:width="{plan.w}px" style:height="{plan.h}px" style:background="#05070a" style:overflow="hidden">
  {#if plan.what === 'design'}
    <DesignPage page={plan.design.pages[plan.page]!} look={pageLook(plan.design, plan.page, plan.looks, SAMPLE_MAKER)} panelOf={plan.panelOf} {sample} shape={plan.shape} input="pointer" gap={8} preview tab={plan.tab} />
  {:else if plan.what === 'overlay'}
    <OverlayFace design={plan.design} page={plan.page} width={plan.w} {sample} hidden="faint" panels={plan.panels} looks={plan.looks} team={ARRANGE_TEAM} />
  {:else if plan.what === 'panel'}
    <CustomPanel panel={plan.panel} look={plan.look} {sample} input="pointer" preview />
  {:else}
    <LookPreview look={plan.look} {sample} height={plan.h} />
  {/if}
</div>
