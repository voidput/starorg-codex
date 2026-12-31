<script lang="ts">
  /**
   * `guns`: the guns this seat reports, by name with their state, equal ones as one
   * ("2× …"), as many as fit and "+3 more".
   * Its source is fixed (`ship.gun1` to `ship.gun8`, lib/designer/guns.ts); a panel file only says
   * how many rows at most.
   */
  import type { GunsEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { GUN_SLOTS, gunsFit, gunsOf } from '@/lib/designer/guns';
  import MissingFace from './MissingFace.svelte';

  let { el, values, labelPx = 14, wide = 1 }: { el: GunsEl; values: TelemetrySignals | null; labelPx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const guns = $derived(gunsOf(values));
  const fit = $derived(guns.t === 'list' ? gunsFit({ w, h, px: labelPx, rows: guns.rows, total: guns.total, max: Math.min(el.rows ?? GUN_SLOTS, GUN_SLOTS), large: el.size === 'xl', wide }) : null);
</script>

<div class="cp-guns" bind:clientWidth={w} bind:clientHeight={h}>
  {#if guns.t === 'missing'}
    <MissingFace r={guns.r} />
  {:else if guns.t === 'none' || !fit}
    <span class="cp-list-empty">No guns reported</span>
  {:else}
    <ul data-columns={fit.columns} data-spread={el.size === 'xl' || undefined} style:font-size="{fit.px}px">
      {#each guns.rows.slice(0, fit.shown) as g, i (i)}
        <li data-tone={g.tone}><span class="cp-gun-name">{g.n > 1 ? `${g.n}× ` : ''}{g.name}</span><b>{g.word}</b></li>
      {/each}
      {#if fit.more}<li class="cp-list-empty">+{fit.more} more</li>{/if}
    </ul>
  {/if}
</div>
