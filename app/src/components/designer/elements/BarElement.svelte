<script lang="ts">
  /** `bar`: a level filling right or up; variants solid and segments (the look). The value is also words. */
  import type { BarEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { TONE_WORD, isMissing, levelOf, readingText, type Reading } from '@/lib/designer/values';
  import { MIN_WORD_PX, barFit } from '@/lib/designer/fit';
  import { Glide } from '@/lib/designer/glide';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { HitPart, NO_HIT, hitBlink, hitTone } from '@/lib/designer/hitPart';
  import HitMark from './HitMark.svelte';
  import ToneMark from './ToneMark.svelte';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, tone: given, wrong = false, labelPx = 14, wide = 1, values = null, now = 0, stale = false }: { el: BarEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; labelPx?: number; wide?: number; values?: TelemetrySignals | null; now?: number; stale?: boolean } = $props();
  const utc = inUtc();
  const missing = $derived(wrong || isMissing(r));
  const level = $derived(wrong ? null : levelOf(r, def));
  const bipolar = $derived(!!el.bipolar);
  const hits = new HitPart();
  const hit = $derived(el.hit && !bipolar ? hits.of(0, { signal: el.signal, level, values, stale, now }) : NO_HIT);
  const tone = $derived(hitTone(hit, given));
  /** Signed deflection (-1..+1) from center 0.5 when bipolar is on. */
  const signed = $derived(level === null ? 0 : (level - 0.5) * 2);
  const posFill = $derived(Math.max(0, signed));
  const negFill = $derived(Math.max(0, -signed));
  const slides = new Glide();
  const glide = $derived(slides.of(0, level));
  const text = $derived(readingText(r, def, { utc }));
  const word = $derived(tone && tone !== 'dim' ? TONE_WORD[tone] : '');
  let w = $state(0);
  let h = $state(0);
  // Upright, the words sit beside the track, one under the other.
  const at = (big: number) => barFit({ w: el.dir === 'up' ? w - 28 : w, h, label: el.label ?? '', value: missing ? 'NO DATA' : text, toneWord: word, mark: tone === 'warn' || tone === 'danger', big, labelPx, stacked: el.dir === 'up', wide });
  /** Too low: the value large beside its name, where the name need not go to the smallest size for it. */
  const big = $derived(tone === 'danger' && w >= 142 && h >= 44 && at(1.6).px > MIN_WORD_PX);
  const fit = $derived(at(big ? 1.6 : 1));
</script>

<div class="cp-bar" data-dir={el.dir ?? 'right'} data-bipolar={bipolar || undefined} data-tone={tone ?? undefined} data-big={big || undefined} bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-bar-head" style:--look-label-size="{fit.px}px">
    {#if el.label}<span class="cp-label">{el.label}</span>{/if}
    {#if wrong || isMissing(r) || level === null}
      <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || (!isMissing(r) && level === null)} compact />
    {:else}
      <span class="cp-value cp-value-sm">{text}{#if word && fit.tone} <span class="cp-tone-word">{word}</span>{:else if word}<ToneMark {tone} /><span class="cp-sr"> {word}</span>{/if}</span>
    {/if}
  </span>
  <span class="cp-track" data-blink={hitBlink(hit)} role="meter" aria-label={el.label ?? def?.id ?? 'Level'} aria-valuemin={bipolar ? -100 : 0} aria-valuemax={100} aria-valuenow={level === null ? undefined : Math.round(bipolar ? signed * 100 : level * 100)} aria-valuetext={text}>
    {#if bipolar}
      <span class="cp-bar-zero" aria-hidden="true"></span>
      {#if level !== null}
        <span class="cp-fill-half" data-side="neg"><span class="cp-fill" data-glide={glide} style:--cp-level={negFill.toFixed(3)}></span></span>
        <span class="cp-fill-half" data-side="pos"><span class="cp-fill" data-glide={glide} style:--cp-level={posFill.toFixed(3)}></span></span>
      {/if}
    {:else if level !== null}
      <span class="cp-fill" data-glide={glide} style:--cp-level={level.toFixed(3)}></span>
      <HitMark {hit} />
    {/if}
  </span>
</div>
