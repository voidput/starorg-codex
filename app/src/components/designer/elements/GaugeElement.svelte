<script lang="ts">
  /** `gauge`: a level on an arc (`sweep` 180, 240, 270); variants arc, ring (full circle) and segments (12 separate arcs, the look). */
  import type { GaugeEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { arcPath } from '@/lib/overlay/graphic';
  import { TONE_WORD, isMissing, levelOf, readingText, type Reading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, tone, wrong = false, variant }: { el: GaugeEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; variant: string } = $props();
  const SEGS = 12;
  const level = $derived(wrong ? null : levelOf(r, def));
  const sweep = $derived(variant === 'ring' ? 359.99 : (el.sweep ?? 240));
  const start = $derived(-sweep / 2);
  const track = $derived(arcPath(50, 50, 40, start, start + sweep));
  const segments = $derived.by(() => {
    if (variant !== 'segments') return [];
    const each = sweep / SEGS;
    const lit = level === null ? 0 : Math.round(level * SEGS);
    return Array.from({ length: SEGS }, (_, i) => ({ i, d: arcPath(50, 50, 40, start + i * each + 1.5, start + (i + 1) * each - 1.5), lit: i < lit }));
  });
</script>

<div class="cp-gauge" data-tone={tone ?? undefined}>
  <svg viewBox="0 0 100 100" aria-hidden="true">
    {#if segments.length}
      {#each segments as s (s.i)}
        <path class={s.lit ? 'cp-gauge-fill' : 'cp-gauge-track'} d={s.d} />
      {/each}
    {:else}
      <path class="cp-gauge-track" d={track} />
      {#if level !== null && level > 0}
        <path class="cp-gauge-fill" d={track} pathLength="100" stroke-dasharray="{level * 100} 100" />
      {/if}
    {/if}
  </svg>
  <span class="cp-gauge-mid" style:--n={(el.label ?? '').length}>
    {#if wrong || isMissing(r) || level === null}
      <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || (!isMissing(r) && level === null)} compact />
    {:else}
      <span class="cp-value">{readingText(r, def)}</span>
      {#if tone && tone !== 'dim'}<span class="cp-tone-word">{TONE_WORD[tone]}</span>{/if}
    {/if}
    {#if el.label}<span class="cp-label">{el.label}</span>{/if}
  </span>
</div>
