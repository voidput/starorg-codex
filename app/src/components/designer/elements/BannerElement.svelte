<script lang="ts">
  /**
   * `banner`: one large message while its rule holds, the first of the list that does; otherwise its
   * calm words, or nothing. Values nobody has are not calm: they say so. A new message fades in over
   * the one before as that fades out (lib/designer/glide.ts `Swap`; not when the page opens). A
   * danger message swells a ring over its edge three times and then holds still (never a blink; none
   * under reduced motion, in looks without motion and over the game). Calm words in a low line sit at
   * the start beside an "ok" dot, at least 14 px.
   * In a replay (context `cockpit-replay`, set by the Live telemetry page) a value with no data is
   * one the recording lacks (alerts are never recorded), not a game that sends nothing.
   */
  import { getContext } from 'svelte';
  import Alert from '@lucide/svelte/icons/triangle-alert';
  import type { BannerEl } from '@/lib/designer/panel';
  import type { RuleValues } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { PARTLY_WORDS, bannerFit, bannerOf } from '@/lib/designer/instruments';
  import { MIN_WORD_PX, textWidth } from '@/lib/designer/fit';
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
  const text = $derived(b.t === 'on' ? b.item.text : b.t === 'partly' ? PARTLY_WORDS : (why ?? el.calm ?? ''));
  const tone = $derived(b.t === 'on' ? (b.item.tone ?? 'warn') : null);
  const icon = $derived(tone === 'danger' || tone === 'warn');
  /** In a cell that is not wide the icon stands above the words, and they get its whole width. */
  const stack = $derived(icon && h >= 90 && w < h * 2.4);
  const iconW = $derived(stack ? Math.min(h * 0.24, w * 0.3, 72) : icon && h >= 34 && w >= 170 ? Math.min(h * 0.5, w * 0.16, 72) : 0);
  /** A row across a page: its words fill the height it has. */
  const line = $derived(b.t === 'on' && !b.item.note && h > 0 && w / h >= 9);
  const swaps = new Swap<{ text: string; px: number | undefined }>();
  const fit = $derived(bannerFit({ w: w - 24 - (iconW && !stack ? iconW + 10 : 0), h: line ? h : h < 44 ? h - 2 : h - 10 - (stack ? iconW + 6 : 0), text, note: b.t === 'on' && !!b.item.note, wide, line: line ? { goal, caps } : undefined }));
  /** Calm words in a low line are set by the stylesheet (at least 14 px, the look's label size), at the start with an "ok" dot. */
  const calmLine = $derived(b.t !== 'on' && h > 0 && h < 60);
  /**
   * Calm words too long for one row of a narrow line (a phone, a wide face): two rows, each no
   * larger than half the line and than its longest word allows, so no word is cut.
   */
  const calmWrap = $derived.by(() => {
    if (!calmLine || !text) return null;
    // The "ok" dot and its gap are about 1 em.
    const room = w - 8;
    const at = (chars: number, px: number) => textWidth(chars + 1, px, caps) * wide;
    if (at(text.length, 14) <= room) return null;
    const longest = Math.max(...text.split(/\s+/).map((x) => x.length));
    const px = Math.max(MIN_WORD_PX, Math.min(14, (h - 2) / 2.1, room / at(longest, 1)));
    return Math.floor(px * 10) / 10;
  });
  const px = $derived(b.t === 'on' ? fit.px : calmLine ? undefined : Math.min(fit.px, Math.max(26, h * 0.3)));
  /** The words changing: a key for the new one's fade in, and the old ones fading out under them. */
  const swap = $derived(swaps.of(`${b.t} ${text}`, { text, px }));
</script>

<div class="cp-banner" data-stack={stack || undefined} data-tone={tone ?? undefined} data-calm={b.t !== 'on' || undefined} data-line={calmLine || undefined} data-wrap={calmWrap !== null || undefined} data-ok={b.t === 'calm' || undefined} style:--cp-line-h={calmLine ? `${calmWrap ?? Math.max(11, h - 2)}px` : undefined} bind:clientWidth={w} bind:clientHeight={h} role="status">
  {#if b.t === 'missing' && !why}
    <MissingFace r={b.r} compact />
  {:else}
    {#if iconW}<Alert aria-hidden="true" class="cp-banner-icon" style="width: {iconW}px; height: {iconW}px" />{/if}
    {#key swap.n}
      {#if swap.was?.text}<span class="cp-banner-was" aria-hidden="true"><span class="cp-banner-text" style:font-size={swap.was.px === undefined ? undefined : `${swap.was.px}px`}>{swap.was.text}</span></span>{/if}
      <span class="cp-banner-words" data-in={swap.n > 0 || undefined}>
        {#if text}<span class="cp-banner-text" style:font-size={px === undefined ? undefined : `${px}px`}>{text}</span>{/if}
        {#if b.t === 'on' && b.item.note}<span class={fit.note ? 'cp-banner-note' : 'cp-sr'} style:font-size="{fit.note}px">{b.item.note}</span>{/if}
        {#if tone && tone !== 'dim'}<span class="cp-sr">, {TONE_WORD[tone]}</span>{/if}
      </span>
    {/key}
  {/if}
</div>
