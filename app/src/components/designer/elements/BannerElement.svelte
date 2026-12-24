<script lang="ts">
  /**
   * `banner`: one large message while its rule holds, the first of the list that does; otherwise its
   * calm words, or nothing. Values nobody has are not calm: they say so. A warning breathes once a
   * second (never a blink; still under reduced motion and in looks without motion).
   */
  import Alert from '@lucide/svelte/icons/triangle-alert';
  import type { BannerEl } from '@/lib/designer/panel';
  import type { RuleValues } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { bannerFit, bannerOf } from '@/lib/designer/instruments';
  import { TONE_WORD } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, values, rule, wide = 1 }: { el: BannerEl; values: TelemetrySignals | null; rule: RuleValues; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const b = $derived(bannerOf(el.items, rule, values));
  /** Nothing read is said in the banner's own place: it has the room, and may have no title beside it. */
  const WHY: Record<string, string> = { no_data: 'No data from the game', no_ship: 'Not in a ship', na: 'Not on this ship' };
  const why = $derived(b.t === 'missing' ? (WHY[b.r.t] ?? null) : null);
  const text = $derived(b.t === 'on' ? b.item.text : (why ?? el.calm ?? ''));
  const tone = $derived(b.t === 'on' ? (b.item.tone ?? 'warn') : null);
  const icon = $derived(tone === 'danger' || tone === 'warn');
  const iconW = $derived(icon && h >= 34 && w >= 170 ? Math.min(h * 0.5, w * 0.16, 72) : 0);
  const fit = $derived(bannerFit({ w: w - 24 - (iconW ? iconW + 10 : 0), h: h < 44 ? h - 2 : h - 10, text, note: b.t === 'on' && !!b.item.note, wide }));
</script>

<div class="cp-banner" data-tone={tone ?? undefined} data-calm={b.t !== 'on' || undefined} bind:clientWidth={w} bind:clientHeight={h} role="status">
  {#if b.t === 'missing' && !why}
    <MissingFace r={b.r} compact />
  {:else}
    {#if iconW}<Alert aria-hidden="true" class="cp-banner-icon" style="width: {iconW}px; height: {iconW}px" />{/if}
    <span class="cp-banner-words">
      {#if text}<span class="cp-banner-text" style:font-size="{b.t === 'on' ? fit.px : Math.min(fit.px, h < 60 ? Math.max(11, h * 0.42) : Math.max(26, h * 0.3))}px">{text}</span>{/if}
      {#if b.t === 'on' && b.item.note}<span class={fit.note ? 'cp-banner-note' : 'cp-sr'} style:font-size="{fit.note}px">{b.item.note}</span>{/if}
      {#if tone && tone !== 'dim'}<span class="cp-sr">, {TONE_WORD[tone]}</span>{/if}
    </span>
  {/if}
</div>
