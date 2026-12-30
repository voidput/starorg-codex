<script lang="ts">
  /** HitMark on an arc: `start` and `sweep` in degrees, the track's own circle and width. */
  import { arcPath } from '@/lib/overlay/graphic';
  import { hitShown } from '@/lib/designer/hitShown.svelte';
  import type { DamageView } from '@/lib/cockpit/damageFlash';
  let { hit, c, r, start, sweep, width }: { hit: DamageView; c: number; r: number; start: number; sweep: number; width: number } = $props();
  /** Never so short that it is not seen. */
  const least = $derived(Math.min(0.5, 360 / (2 * Math.PI * r * sweep) * 5));
  const shown = hitShown(() => hit.n);
</script>

{#if hit.loss && shown.on}
  {const lost = $derived(Math.max(hit.loss.from - hit.loss.to, least))}
  {const to = $derived(Math.min(hit.loss.to, 1 - lost))}
  {#key hit.n}
    <path class="cp-lost-arc" d={arcPath(c, c, r, start + to * sweep, start + (to + lost) * sweep)} stroke-width={width} />
    <path class="cp-lost-arc" data-glow d={arcPath(c, c, r, start, start + sweep)} stroke-width={width * 1.3} />
  {/key}
{/if}
