<script lang="ts">
  /**
   * `timers`: the executive hangars and the timers the player started, the first to change first,
   * with the state as the Timers page words it and the time left counting down
   * (lib/designer/timersPart.ts). Its source is fixed (`timers.*`, published with Live telemetry off
   * too); a panel file only says how many rows at most and whether the hangars are left out.
   * Drawn in the guns part's rows (customPanel.css `.cp-guns`): no style of its own.
   */
  import type { TimersEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { TIMERS_EMPTY, spokenTimers, timersFit, timersGone, timersMissingText, timersMore, timersOf } from '@/lib/designer/timersPart';

  /** `quiet`: over the live game (or a stream), where it draws nothing with nothing to show. */
  let { el, values, now, labelPx = 14, wide = 1, quiet = false }: { el: TimersEl; values: TelemetrySignals | null; now: number; labelPx?: number; wide?: number; quiet?: boolean } = $props();
  let w = $state(0);
  let h = $state(0);
  const v = $derived(timersOf(values, now, { started: el.started, rows: el.rows }));
  const fit = $derived(v.t === 'list' ? timersFit({ w, h, px: labelPx, rows: v.rows, wide }) : null);
  const more = $derived(v.t === 'list' && fit ? timersMore(values, fit.shown, !!el.started) : 0);
</script>

{#if !timersGone(values, now, !!el.started, quiet)}
  <div class="cp-guns" bind:clientWidth={w} bind:clientHeight={h}>
    {#if v.t === 'missing'}
      <span class="cp-list-empty">{timersMissingText(v.r)}</span>
    {:else if v.t === 'none' || !fit}
      <span class="cp-list-empty">{TIMERS_EMPTY}</span>
    {:else}
      <span class="cp-sr">{spokenTimers(v)}</span>
      <ul style:font-size="{fit.px}px" aria-hidden="true">
        {#each v.rows.slice(0, fit.shown) as r, i (i)}
          <li data-tone={r.tone}><span class="cp-gun-name">{r.name}</span><b>{r.word}</b></li>
        {/each}
        {#if more}<li class="cp-list-empty">+{more} more</li>{/if}
      </ul>
    {/if}
  </div>
{/if}
