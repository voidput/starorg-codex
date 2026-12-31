<script lang="ts">
  /**
   * A segmented gauge (graphic look): hull as a bar with damage ticks (quarters under the bar,
   * and a red notch at the low mark only while the hull is near it), hydrogen and quantum fuel
   * as tanks of ten cells. The fill moves by `transform` only; under the low mark it turns red
   * and says LOW (a solid tag), and the fill pulses a few times (opacity, finite; off with
   * anim=off and reduced motion); the LOW tag fades in and out (lib/overlay/motion.ts). Off the pilot seat fuel reads "unknown" with an empty tank.
   */
  import { pctText, showLowMark } from '@/lib/overlay/graphic';
  import { clamp01, levelTone } from '@/lib/overlay/arcs';
  import { part } from '@/lib/overlay/motion';
  import { isLow } from '@/lib/telemetryFormat';

  let { label, value, low, kind, known = true }: { label: string; value: number | null; low: number; kind: 'hull' | 'tank'; known?: boolean } = $props();

  const isLowNow = $derived(known && isLow(value, low));
  const tone = $derived(known ? levelTone(value, low) : 'off');
</script>

<div class="ovg-meter" data-kind={kind} data-tone={tone} data-low={isLowNow ? '' : undefined}>
  <div class="ovg-mhead">
    <span class="ov-label">{label}</span>
    <span class="ovg-mval">{pctText(value, known)}{#if isLowNow}<b class="ovg-lowtag" transition:part={{ y: 0 }}>LOW</b>{/if}</span>
  </div>
  <div class="ovg-mwrap">
    <div class="ovg-mbar">
      <div class="ovg-mfill" style:transform="scaleX({known ? clamp01(value) : 0})"></div>
    </div>
    <!-- The fill's leading cap: a layer of its own moved to the level (the fill is scaled, the cap never stretches). At 0 it waits out of sight past the start, so a fill rising from empty takes it along. -->
    {#if known}<div class="ovg-mclip" aria-hidden="true"><div class="ovg-mcap" style:transform="translateX({((clamp01(value) - 1) * 100).toFixed(2)}%)"></div></div>{/if}
    {#if kind === 'hull'}
      {#each [0.25, 0.5, 0.75] as t (t)}<span class="ovg-tick" style:left="{t * 100}%"></span>{/each}
      {#if showLowMark(value, low)}<span class="ovg-tick ovg-tick-low" style:left="{low * 100}%"></span>{/if}
    {/if}
  </div>
</div>
