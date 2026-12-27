<script lang="ts">
  /**
   * Mission tracker: title ("Player contract" / "Contract" when the app hides it), objective
   * (2 lines), progress, time left (updated once a second, only while shown) and rewards.
   * Nothing tracked: hidden, or "No tracked contract" with `empty=show`. The graphic look frames
   * it and draws the objectives as a segmented progress bar (no countdown bar: the projection
   * has the end time, not the start). A contract tracked while the overlay runs fades in
   * (lib/overlay/motion.ts); a step done lights its cell (overlay.css).
   */
  import { overlayMissionView } from '@/lib/overlay/items';
  import { part } from '@/lib/overlay/motion';
  import type { MissionData } from '@/lib/overlay/types';

  let { mission, showEmpty, plate, graphic = false, pos = 'left' }: { mission: MissionData | null; showEmpty: boolean; plate: boolean; graphic?: boolean; pos?: 'left' | 'center' | 'right' } = $props();

  let now = $state(Date.now());
  const ticking = $derived(!!mission?.tracked && mission.ends_at_ms !== undefined);
  $effect(() => {
    if (!ticking) return;
    now = Date.now();
    const t = window.setInterval(() => (now = Date.now()), 1000);
    return () => window.clearInterval(t);
  });
  const view = $derived(overlayMissionView(mission, now));
  /** Objective cells (at most 12; more shows as one bar). */
  const steps = $derived(mission?.total && mission.total > 0 ? { done: Math.min(mission.done ?? 0, mission.total), total: mission.total } : null);
</script>

{#if view && graphic}
  <div class="ov-w ovg-frame ovg-mission" data-maker-pos={pos} data-widget="mission" in:part>
    <div class="ovg-mission-head">
      <span class="ov-label">Contract</span>
      {#if view.left}<span class="ovg-mval">{view.left}</span>{/if}
    </div>
    <div class="ov-title">{view.title}</div>
    {#if view.objective}<div class="ov-objective">{view.objective}</div>{/if}
    {#if steps}
      <div class="ovg-steps">
        <div class="ovg-steps-bar" data-many={steps.total > 12 ? '' : undefined} style:--ovg-n={Math.min(steps.total, 12)}>
          {#if steps.total > 12}
            <span class="ovg-step-fill" style:transform="scaleX({steps.done / steps.total})"></span>
          {:else}
            {#each { length: steps.total } as _, i (i)}<span class="ovg-step" data-on={i < steps.done ? '' : undefined}></span>{/each}
          {/if}
        </div>
        <span class="ovg-mval">{view.progress}</span>
      </div>
    {/if}
    {#if view.rewards}<div class="ov-meta"><span>{view.rewards}</span></div>{/if}
  </div>
{:else if view}
  <div class="ov-w ov-block" data-plate={plate ? '' : undefined} data-widget="mission" in:part>
    <div class="ov-title">{view.title}</div>
    {#if view.objective}<div class="ov-objective">{view.objective}</div>{/if}
    {#if view.progress || view.left || view.rewards}
      <div class="ov-meta">
        {#if view.progress}<span><b>{view.progress}</b></span>{/if}
        {#if view.left}<span>Time left <b>{view.left}</b></span>{/if}
        {#if view.rewards}<span>{view.rewards}</span>{/if}
      </div>
    {/if}
  </div>
{:else if showEmpty && mission}
  <div class={['ov-w ov-block', { 'ovg-frame': graphic }]} data-plate={plate ? '' : undefined} data-maker-pos={pos} data-widget="mission">
    <div class="ov-title">No tracked contract</div>
  </div>
{/if}
