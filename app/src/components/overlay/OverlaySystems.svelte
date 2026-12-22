<script lang="ts">
  /**
   * The ship's system lamps as chips (graphic look): power, weapons, thrusters, shields, coolers
   * and quantum drive, each an icon in its state's colour (OK, caution, warning, off). Only the
   * lamps the frame has; none: no row.
   */
  import { systemChips } from '@/lib/overlay/graphic';
  import type { BarData } from '@/lib/overlay/types';

  let { bar }: { bar: BarData | null } = $props();
  const chips = $derived(systemChips(bar));
</script>

{#if chips.length}
  <div class="ovg-systems">
    {#each chips as c (c.key)}
      <span class="ovg-chip" data-tone={c.tone} data-key={c.key}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-label={c.label} role="img">
          {#if c.key === 'pwr'}
            <path d="M13 2 4.5 13.5H11L10 22l8.5-11.5H12L13 2Z" />
          {:else if c.key === 'wpn'}
            <circle cx="12" cy="12" r="7" /><path d="M12 2v5M12 17v5M2 12h5M17 12h5" />
          {:else if c.key === 'thr'}
            <path d="M12 2.5c3.2 3.8 5.5 6.8 5.5 10.5a5.5 5.5 0 0 1-11 0c0-3.7 2.3-6.7 5.5-10.5Z" /><path d="M12 12.5c1.3 1.5 2 2.6 2 3.8a2 2 0 0 1-4 0c0-1.2.7-2.3 2-3.8Z" />
          {:else if c.key === 'shld'}
            <path d="M12 3 5 6v5.5c0 4.5 3 7.8 7 9.5 4-1.7 7-5 7-9.5V6l-7-3Z" />
          {:else if c.key === 'cool'}
            <path d="M12 2.5v19M3.8 7.25l16.4 9.5M20.2 7.25l-16.4 9.5" /><path d="m9.5 4 2.5 2 2.5-2M9.5 20l2.5-2 2.5 2" />
          {:else}
            <path d="M9 12h12M16 6.5l5.5 5.5-5.5 5.5" /><path d="M2.5 8h5M2.5 16h5M4.5 12h1.5" />
          {/if}
        </svg>
      </span>
    {/each}
  </div>
{/if}
