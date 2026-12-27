<script lang="ts">
  /**
   * `banner`: one large message while its rule holds, the first of the list that does; otherwise its
   * calm words, or nothing. Values nobody has are not calm: they say so. A new message fades in over
   * the one before as that fades out (lib/designer/glide.ts `Swap`; not when the page opens). A
   * warning breathes slowly (never a blink; still under reduced motion, in looks without motion and
   * over the game).
   * In a replay (context `cockpit-replay`, set by the Live telemetry page) a value with no data is
   * one the recording lacks (alerts are never recorded), not a game that sends nothing.
   */
  import { getContext } from 'svelte';
  import Alert from '@lucide/svelte/icons/triangle-alert';
  import type { BannerEl } from '@/lib/designer/panel';
  import type { RuleValues } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { PARTLY_WORDS, bannerFit, bannerOf } from '@/lib/designer/instruments';
  import { TONE_WORD, whyMissing } from '@/lib/designer/values';
  import { Swap } from '@/lib/designer/glide';
  import MissingFace from './MissingFace.svelte';

  let { el, values, rule, wide = 1, goal = 0, caps = false }: { el: BannerEl; values: TelemetrySignals | null; rule: RuleValues; wide?: number; /** The size a one-row warning aims at, CSS px. */ goal?: number; caps?: boolean } = $props();
  let w = $state(0);
  let h = $state(0);
  const b = $derived(bannerOf(el.items, rule, values));
  /** Nothing read is said in the banner's own place: it has the room, and may have no title beside it. */
  const replaying = getContext<(() => boolean) | undefined>('cockpit-replay');
  const why = $derived(b.t === 'missing' && !['unknown_signal', 'identity', 'bad'].includes(b.r.t) ? (b.r.t === 'no_data' && replaying?.() ? 'Not in this recording' : whyMissing(b.r)) : null);
  const text = $derived(b.t === 'on' ? b.item.text : b.t === 'partly' && el.calm ? PARTLY_WORDS : (why ?? el.calm ?? ''));
  const tone = $derived(b.t === 'on' ? (b.item.tone ?? 'warn') : null);
  const icon = $derived(tone === 'danger' || tone === 'warn');
  const iconW = $derived(icon && h >= 34 && w >= 170 ? Math.min(h * 0.5, w * 0.16, 72) : 0);
  /** A row across a page: its words fill the height it has. */
  const line = $derived(b.t === 'on' && !b.item.note && h > 0 && w / h >= 9);
  const swaps = new Swap<{ text: string; px: number }>();
  const fit = $derived(bannerFit({ w: w - 24 - (iconW ? iconW + 10 : 0), h: line ? h : h < 44 ? h - 2 : h - 10, text, note: b.t === 'on' && !!b.item.note, wide, line: line ? { goal, caps } : undefined }));
  const px = $derived(b.t === 'on' ? fit.px : Math.min(fit.px, h < 60 ? Math.max(11, h * 0.42) : Math.max(26, h * 0.3)));
  /** The words changing: a key for the new one's fade in, and the old ones fading out under them. */
  const swap = $derived(swaps.of(`${b.t} ${text}`, { text, px }));
</script>

<div class="cp-banner" data-tone={tone ?? undefined} data-calm={b.t !== 'on' || undefined} bind:clientWidth={w} bind:clientHeight={h} role="status">
  {#if b.t === 'missing' && !why}
    <MissingFace r={b.r} compact />
  {:else}
    {#if iconW}<Alert aria-hidden="true" class="cp-banner-icon" style="width: {iconW}px; height: {iconW}px" />{/if}
    {#key swap.n}
      {#if swap.was?.text}<span class="cp-banner-was" aria-hidden="true"><span class="cp-banner-text" style:font-size="{swap.was.px}px">{swap.was.text}</span></span>{/if}
      <span class="cp-banner-words" data-in={swap.n > 0 || undefined}>
        {#if text}<span class="cp-banner-text" style:font-size="{px}px">{text}</span>{/if}
        {#if b.t === 'on' && b.item.note}<span class={fit.note ? 'cp-banner-note' : 'cp-sr'} style:font-size="{fit.note}px">{b.item.note}</span>{/if}
        {#if tone && tone !== 'dim'}<span class="cp-sr">, {TONE_WORD[tone]}</span>{/if}
      </span>
    {/key}
  {/if}
</div>
