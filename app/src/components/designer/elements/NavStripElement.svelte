<script lang="ts">
  /**
   * `nav_strip`: the way to the destination (lib/designer/nav.ts). A compass scale that moves under a
   * fixed mark, the destination on it, then the turn in words, how far, how long and the height.
   * Without a heading (no Live telemetry) the scale is left out and the bearing stands in words.
   * "≈" marks what was worked out since the last /showlocation. `plain`: words only, never the scale
   * (the compact "way to a place").
   */
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { textWidth } from '@/lib/designer/fit';
  import { missingWords, navGone, spokenStrip, stripOf, stripPlace, stripTicks, type NavWhere } from '@/lib/designer/nav';

  /** `where`: whose switch a hidden position names; `live`: over the live game, where it draws nothing without a destination (nav.ts `navGone`). */
  let { values, plain = false, labelPx = 14, valuePx = 18, wide = 1, where = 'own', live = false }: { values: TelemetrySignals | null; plain?: boolean; labelPx?: number; valuePx?: number; wide?: number; where?: NavWhere; live?: boolean } = $props();
  let w = $state(0);
  let h = $state(0);
  const v = $derived(stripOf(values));
  const words = $derived(v.t === 'missing' ? missingWords(v.r, where) : { head: v.head, note: v.t === 'words' ? v.note : v.dest });
  const fit = (chars: number, px: number) => Math.max(11, Math.min(px, w / wide / textWidth(Math.max(1, chars), 1)));
  const scale = $derived(!plain && v.t === 'way' && v.heading !== null && v.turn !== null && h >= 88 && w >= 150);
  /** The words grow with the room they have, as the head does. */
  const small = $derived(Math.max(11, Math.min(labelPx, h / 5), Math.min(labelPx * 1.8, h / 9, w / wide / 24)));
  const scaleH = $derived(scale ? Math.min(h * 0.3, 120) : 0);
  const head = $derived(fit(words.head.length + 1, Math.min(valuePx * 3, (h - scaleH) * (h < 60 ? 0.5 : 0.4))));
  const ticks = $derived(v.t === 'way' && v.heading !== null ? stripTicks(v.heading) : []);
  const mark = $derived(v.t === 'way' && v.turn !== null ? stripPlace(v.turn) : null);
  /** The figures that fit on one line: the distance always, then the time, then the height. */
  const facts = $derived.by(() => {
    if (v.t !== 'way') return [];
    const all = [v.distance, v.eta, v.climb].filter((x): x is string => x !== null);
    while (all.length > 1 && textWidth(all.join('   ').length, small * 1.1) * wide > w) all.pop();
    return all;
  });
  const destRow = $derived(v.t === 'way' && h - scaleH >= head * 1.2 + small * 2.7);
</script>

{#if !navGone('nav_strip', values, live)}
<div class="cp-nav-strip" data-state={v.t} bind:clientWidth={w} bind:clientHeight={h} style:font-size="{small}px">
  {#if v.t === 'missing'}
    <span class="cp-nav-words"><b class="cp-nav-head" data-tone="none" style:font-size="{Math.min(head, small * 1.3)}px">{words.head}</b><span class="cp-nav-note">{words.note}</span></span>
  {:else}
    <span class="cp-sr">{spokenStrip(v)}</span>
    {#if scale && v.t === 'way'}
      <span class="cp-nav-scale" style:height="{scaleH}px" aria-hidden="true">
        {#each ticks as t (t.deg)}
          <span class="cp-nav-tick" data-point={t.label ? '' : undefined} style:left="{t.at * 100}%"></span>
          {#if t.label && t.at > 0.04 && t.at < 0.96}<span class="cp-nav-point" style:left="{t.at * 100}%">{t.label}</span>{/if}
        {/each}
        <span class="cp-nav-own"></span>
        {#if mark}<span class="cp-nav-dest" data-end={mark.end ?? undefined} style:left="{mark.at * 100}%"></span>{/if}
      </span>
    {/if}
    <span class="cp-nav-words" aria-hidden="true">
      <b class="cp-nav-head" data-tone={v.t === 'words' ? v.tone : undefined} style:font-size="{head}px">{v.head}</b>
      {#if v.t === 'words'}
        <span class="cp-nav-note">{v.note}</span>
      {:else}
        {#if destRow}<span class="cp-nav-note">{v.dest}</span>{/if}
        <span class="cp-nav-facts">{#each facts as f (f)}<span>{f}</span>{/each}</span>
      {/if}
    </span>
  {/if}
</div>
{/if}
