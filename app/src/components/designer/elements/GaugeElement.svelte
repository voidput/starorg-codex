<script lang="ts">
  /** `gauge`: a level on an arc (`sweep` 180, 240, 270); variants arc, ring (full circle) and segments (12 separate arcs, the look). */
  import type { GaugeEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { arcPath, polar } from '@/lib/overlay/graphic';
  import { TONE_WORD, isMissing, levelOf, readingText, type Reading } from '@/lib/designer/values';
  import { Glide } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';

  let { el, r, def, tone, wrong = false, variant }: { el: GaugeEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; variant: string } = $props();
  const utc = inUtc();
  const SEGS = 12;
  const level = $derived(wrong ? null : levelOf(r, def));
  const slides = new Glide();
  const glide = $derived(slides.of(0, level));
  const sweep = $derived(variant === 'ring' ? 359.99 : (el.sweep ?? 240));
  const start = $derived(-sweep / 2);
  const track = $derived(arcPath(50, 50, 40, start, start + sweep));
  const notches = $derived(
    Array.from({ length: variant === 'ring' ? 10 : 11 }, (_, i) => start + (sweep * i) / 10).map((a, i) => ({ a, p: polar(50, 50, i === 0 ? 45 : 36, a), q: polar(50, 50, i === 0 ? 35 : i % 5 === 0 ? 31.5 : 33.5, a) })),
  );
  const segments = $derived.by(() => {
    if (variant !== 'segments') return [];
    const each = sweep / SEGS;
    const lit = level === null ? 0 : Math.round(level * SEGS);
    return Array.from({ length: SEGS }, (_, i) => ({ i, d: arcPath(50, 50, 40, start + i * each + 1.5, start + (i + 1) * each - 1.5), lit: i < lit }));
  });
</script>

<div class="cp-gauge" data-tone={tone ?? undefined}>
  <svg viewBox="0 0 100 100" aria-hidden="true">
    <!-- The face: a recessed well inside the arc, and a calibration hair-ring outside it. -->
    <circle class="cp-gauge-face" cx="50" cy="50" r="35.5" />
    <path class="cp-gauge-hair" d={arcPath(50, 50, 46.5, start, start + sweep)} />
    {#if segments.length}
      {#each segments as s (s.i)}
        <path class={s.lit ? 'cp-gauge-fill' : 'cp-gauge-track'} d={s.d} />
      {/each}
    {:else}
      <path class="cp-gauge-track" d={track} />
      <!-- Drawn at 0 too (an empty dash): a level falling to empty slides there instead of vanishing. -->
      {#if level !== null}
        <path class="cp-gauge-fill" data-glide={glide} d={track} pathLength="100" stroke-dasharray="100 100" stroke-dashoffset={(100 - level * 100).toFixed(1)} />
      {/if}
    {/if}
    <!-- The tip of the level: a bright pip over a static halo, turned to the level as one layer, stepping with the arc; at 0 it fades out on the start. -->
    {#if !segments.length && level !== null}
      <g class="cp-gauge-pip" data-glide={glide} data-empty={level <= 0 || undefined} style:transform="rotate({(start + sweep * Math.min(1, level)).toFixed(1)}deg)">
        <circle class="cp-gauge-halo" cx="50" cy="10" r="5.4" />
        <circle class="cp-gauge-tip" cx="50" cy="10" r="2.6" />
      </g>
    {/if}
    <!-- Its start while it is empty, and marks along the track: an empty gauge still reads as one. -->
    {#each notches as n (n.a)}{#if n.a !== start || !level}<line class={n.a === start ? 'cp-gauge-start' : 'cp-gauge-notch'} x1={n.p[0]} y1={n.p[1]} x2={n.q[0]} y2={n.q[1]} />{/if}{/each}
  </svg>
  <span class="cp-gauge-mid" style:--n={(el.label ?? '').length}>
    {#if wrong || isMissing(r) || level === null}
      <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || (!isMissing(r) && level === null)} compact />
    {:else}
      <span class="cp-value"><FigureText text={readingText(r, def, { utc })} /></span>
      {#if tone && tone !== 'dim'}<span class="cp-tone-word">{TONE_WORD[tone]}</span>{/if}
    {/if}
    {#if el.label}<span class="cp-label">{el.label}</span>{/if}
  </span>
</div>
