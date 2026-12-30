<script lang="ts">
  /** The part a level just lost, red, with a short glow around its track: fades in half a second; without motion it stands there for a moment (hitPart.ts, instruments.css). */
  import { hitShown } from '@/lib/designer/hitShown.svelte';
  import type { DamageView } from '@/lib/cockpit/damageFlash';
  let { hit }: { hit: DamageView } = $props();
  const shown = hitShown(() => hit.n);
</script>

{#if hit.loss && shown.on}
  {#key hit.n}
    <span class="cp-lost" aria-hidden="true" style:--to={hit.loss.to.toFixed(3)} style:--lost={(hit.loss.from - hit.loss.to).toFixed(3)}></span>
    <span class="cp-lost-glow" aria-hidden="true"></span>
  {/key}
{/if}
