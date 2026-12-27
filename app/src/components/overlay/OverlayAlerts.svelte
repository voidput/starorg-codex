<script lang="ts">
  /**
   * Alert pop-ups: at most 3 cards from the anchored corner, newest nearest. Severity icon and
   * colour, title, one line of text. Each leaves after its time (6 s, critical 10 s). Words come
   * from the app's fixed table, never from game text. The graphic look frames each card and puts
   * the icon on a severity badge.
   *
   * Motion (lib/overlay/motion.ts; transform and opacity only, none with anim=off or reduced
   * motion): a new card slides in towards its corner and fades in, a card leaves with a shorter
   * fade back the way it came, and the cards that stay move to their new places (flip) instead of
   * jumping. A critical card's badge pulses slowly a few beats (overlay.css), never endlessly.
   */
  import { flip } from 'svelte/animate';
  import { ALERT_IN_MS, ALERT_OUT_MS, alertCard } from '@/lib/overlay/motion';
  import type { Card } from '@/lib/overlay/state.svelte';

  let { cards, fromBottom, graphic = false, side = 'right', motion = true }: { cards: Card[]; fromBottom: boolean; graphic?: boolean; side?: 'left' | 'center' | 'right'; motion?: boolean } = $props();

  const reduce = typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  const still = $derived(reduce || !motion);
  /** In from inside the box, towards its corner (never from outside it, which would be clipped). */
  const dx = $derived(side === 'left' ? 24 : side === 'right' ? -24 : 0);
  const dy = $derived(side === 'center' ? (fromBottom ? -14 : 14) : 0);
  const inn = $derived({ x: dx, y: dy, duration: ALERT_IN_MS });
  const out = $derived({ x: dx / 3, y: dy / 3, duration: ALERT_OUT_MS });
  const move = $derived({ duration: still ? 0 : ALERT_IN_MS });
</script>

{#if cards.length > 0}
  <div class="ov-alerts" data-from={fromBottom ? 'bottom' : 'top'} data-widget="alerts" data-graphic={graphic ? '' : undefined}>
    {#each cards as c (c.seq)}
      <div class={['ov-card', { 'ovg-frame': graphic }]} data-sev={c.severity} data-maker-pos={side} in:alertCard={inn} out:alertCard={out} animate:flip={move}>
        <span class="ov-badge">
          <svg class="ov-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            {#if c.severity === 'critical'}
              <path d="M12 3 2.5 20h19L12 3Z" /><path d="M12 10v4" /><path d="M12 17.5v.01" />
            {:else if c.severity === 'warn'}
              <circle cx="12" cy="12" r="9" /><path d="M12 7.5v5.5" /><path d="M12 16.5v.01" />
            {:else}
              <circle cx="12" cy="12" r="9" /><path d="M12 11v5.5" /><path d="M12 7.5v.01" />
            {/if}
          </svg>
        </span>
        <div style="min-width:0">
          <div class="ov-title">{c.title}</div>
          {#if c.text}<div class="ov-card-text">{c.text}</div>{/if}
        </div>
        {#if c.count > 1}<div class="ov-times">x{c.count}</div>{/if}
      </div>
    {/each}
  </div>
{/if}
