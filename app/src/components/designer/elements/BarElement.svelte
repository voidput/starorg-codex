<script lang="ts">
  /** `bar`: a level filling right or up; variants solid and segments (the look). The value is also words. */
  import type { BarEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { TONE_WORD, isMissing, levelOf, readingText, type Reading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, tone, wrong = false }: { el: BarEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean } = $props();
  const level = $derived(wrong ? null : levelOf(r, def));
  const text = $derived(readingText(r, def));
</script>

<div class="cp-bar" data-dir={el.dir ?? 'right'} data-tone={tone ?? undefined}>
  <span class="cp-bar-head">
    {#if el.label}<span class="cp-label">{el.label}</span>{/if}
    {#if wrong || isMissing(r) || level === null}
      <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || (!isMissing(r) && level === null)} compact />
    {:else}
      <span class="cp-value cp-value-sm">{text}{#if tone && tone !== 'dim'} <span class="cp-tone-word">{TONE_WORD[tone]}</span>{/if}</span>
    {/if}
  </span>
  <span class="cp-track" role="meter" aria-label={el.label ?? def?.id ?? 'Level'} aria-valuemin={0} aria-valuemax={100} aria-valuenow={level === null ? undefined : Math.round(level * 100)} aria-valuetext={text}>
    {#if level !== null}<span class="cp-fill" style:--cp-level={level}></span>{/if}
  </span>
</div>
