<script lang="ts">
  /**
   * `daylight` ("Light at a place"): light or night at the destination picked on the Navigation page,
   * how long it lasts, and the next hours as a bar, lit stretches filled (lib/designer/daylightPart.ts).
   * Needs no /showlocation. Hidden like the heading strip until the player shows Navigation here, and
   * over the live game it draws nothing without a destination. Drawn with the heading strip's words
   * and a bar's track (customPanel.css): no style of its own.
   */
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { textWidth } from '@/lib/designer/fit';
  import { missingWords, type NavWhere } from '@/lib/designer/nav';
  import { daylightGone, daylightOf, spokenDaylight } from '@/lib/designer/daylightPart';

  let { values, now, labelPx = 14, valuePx = 18, wide = 1, where = 'own', live = false }: { values: TelemetrySignals | null; now: number; labelPx?: number; valuePx?: number; wide?: number; where?: NavWhere; live?: boolean } = $props();
  let w = $state(0);
  let h = $state(0);
  const v = $derived(daylightOf(values, now));
  const words = $derived(v.t === 'missing' ? missingWords(v.r, where) : v.t === 'words' ? { head: v.head, note: v.note } : { head: v.head, note: v.place });
  const small = $derived(Math.max(11, Math.min(labelPx, h / 4.5), Math.min(labelPx * 1.6, h / 8, w / wide / 26)));
  const bar = $derived(v.t === 'light' && v.hours > 0 && h >= small * 4);
  const barH = $derived(bar ? Math.max(6, Math.min(h * 0.16, 18)) : 0);
  const head = $derived(Math.max(11, Math.min(valuePx * 2.4, (h - barH - small * 1.6) * 0.6, w / wide / textWidth(words.head.length + 1, 1))));
</script>

{#if !daylightGone(values, live)}
  <div class="cp-nav-strip" data-state={v.t} bind:clientWidth={w} bind:clientHeight={h} style:font-size="{small}px">
    <span class="cp-sr">{v.t === 'missing' ? `${words.head}. ${words.note}` : spokenDaylight(v)}</span>
    <span class="cp-nav-words" aria-hidden="true">
      <b class="cp-nav-head" data-tone={v.t === 'missing' || (v.t === 'light' && !v.light) ? 'none' : v.t === 'light' ? 'ok' : undefined} style:font-size="{v.t === 'missing' ? Math.min(head, small * 1.3) : head}px">{words.head}</b>
      <span class="cp-nav-note">{words.note}</span>
    </span>
    {#if bar && v.t === 'light'}
      <span class="cp-track" style:width="100%" style:height="{barH}px" aria-hidden="true">
        {#each v.lit as [from, to] (from)}
          <span class="cp-fill" style:left="{from * 100}%" style:width="{(to - from) * 100}%"></span>
        {/each}
      </span>
      <span class="cp-nav-note" aria-hidden="true">Next {v.hours} h</span>
    {/if}
  </div>
{/if}
