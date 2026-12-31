<script lang="ts">
  /** `gauge`: a level on an arc (`sweep` 180, 240, 270); variants arc, ring (full circle) and segments (12 separate arcs, the look). */
  import type { GaugeEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { arcPath, polar } from '@/lib/overlay/graphic';
  import { TONE_WORD, isMissing, levelOf, readingText, type Reading } from '@/lib/designer/values';
  import { Glide } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { HitPart, NO_HIT, hitBlink, hitTone } from '@/lib/designer/hitPart';
  import { scalePart, tipPart, type Instrument, type Round } from '@/lib/designer/instrumentStyle';
  import HitArc from './HitArc.svelte';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';

  let { el, r, def, tone: given, wrong = false, variant, values = null, now = 0, stale = false, instrument = 'classic' }: { el: GaugeEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; variant: string; values?: TelemetrySignals | null; now?: number; stale?: boolean; instrument?: Instrument } = $props();
  const utc = inUtc();
  const SEGS = 12;
  const level = $derived(wrong ? null : levelOf(r, def));
  const slides = new Glide();
  const glide = $derived(slides.of(0, level));
  const sweep = $derived(variant === 'ring' ? 359.99 : (el.sweep ?? 240));
  /** A full ring starts at the top, as `arcPath` draws it; an open arc is balanced about it. */
  const start = $derived(variant === 'ring' ? 0 : -sweep / 2);
  const bipolar = $derived(!!el.bipolar && variant !== 'ring');
  const hits = new HitPart();
  const hit = $derived(el.hit && !bipolar ? hits.of(0, { signal: el.signal, level, values, stale, now }) : NO_HIT);
  const tone = $derived(hitTone(hit, given));
  const track = $derived(arcPath(50, 50, 40, start, start + sweep));
  const calRing = $derived(arcPath(50, 50, 46.5, start, start + sweep));
  /** Active arc end angle: from start for unipolar, or outward from 0 deg (top center) for bipolar. */
  const tipAngle = $derived(level === null ? null : start + Math.min(1, Math.max(0, level)) * sweep);
  /** No level to point at: empty from the start, or at the middle of a bipolar one. */
  const tipEmpty = $derived(level === null || (bipolar ? Math.abs(level - 0.5) < 0.01 : level <= 0));
  const bipolarArc = $derived.by(() => {
    if (!bipolar || level === null || tipAngle === null || Math.abs(level - 0.5) < 0.005) return null;
    return tipAngle >= 0 ? arcPath(50, 50, 40, 0, tipAngle) : arcPath(50, 50, 40, tipAngle, 0);
  });
  const notches = $derived(
    Array.from({ length: variant === 'ring' ? 10 : 11 }, (_, i) => start + (sweep * i) / 10).map((a, i) => ({ a, p: polar(50, 50, i === 0 ? 45 : 36, a), q: polar(50, 50, i === 0 ? 35 : i % 5 === 0 ? 31.5 : 33.5, a) })),
  );
  /** The look's own form of the scale, in place of the arc or its segments. */
  const styled = $derived(instrument !== 'classic');
  const round = $derived<Round>({ cx: 50, cy: 50, r: 46, t: 11, start, sweep });
  const formTrack = $derived(styled ? scalePart(instrument, round, 0, 1) : null);
  const formLit = $derived.by(() => {
    if (!styled || level === null) return null;
    const v = Math.min(1, Math.max(0, level));
    const p = bipolar ? (Math.abs(v - 0.5) < 0.005 ? null : scalePart(instrument, round, Math.min(0.5, v), Math.max(0.5, v))) : scalePart(instrument, round, 0, v);
    return p?.d ? p : null;
  });
  const formTip = $derived(styled && level !== null && !tipEmpty ? tipPart(instrument, round, level) : null);
  const segments = $derived.by(() => {
    if (styled || variant !== 'segments') return [];
    const each = sweep / SEGS;
    if (bipolar) {
      const mid = SEGS / 2;
      const lit = level === null ? mid : Math.round(level * SEGS);
      const lo = Math.min(mid, lit);
      const hi = Math.max(mid, lit);
      return Array.from({ length: SEGS }, (_, i) => ({ i, d: arcPath(50, 50, 40, start + i * each + 1.5, start + (i + 1) * each - 1.5), lit: level !== null && i >= lo && i < hi }));
    }
    // Anything above empty lights one: 4 % is not nothing.
    const lit = level === null || level <= 0 ? 0 : Math.max(1, Math.round(level * SEGS));
    return Array.from({ length: SEGS }, (_, i) => ({ i, d: arcPath(50, 50, 40, start + i * each + 1.5, start + (i + 1) * each - 1.5), lit: i < lit }));
  });
</script>

<div class="cp-gauge" data-bipolar={bipolar || undefined} data-tone={tone ?? undefined}>
  <svg viewBox="0 0 100 100" aria-hidden="true" data-blink={hitBlink(hit)}>
    <!-- The face: a recessed well inside the arc (as the dial's), and the calibration hair-ring outside it. -->
    <circle class="cp-gauge-face" cx="50" cy="50" r="35.5" />
    <path class="cp-gauge-cal" d={calRing} />
    {#if formTrack}
      <path class="cp-form" data-line={formTrack.w ? '' : undefined} data-round={formTrack.round || undefined} d={formTrack.d} stroke-width={formTrack.w || undefined} />
      {#if formLit}<path class="cp-form" data-lit data-line={formLit.w ? '' : undefined} data-round={formLit.round || undefined} d={formLit.d} stroke-width={formLit.w || undefined} />{/if}
    {:else if segments.length}
      {#each segments as s (s.i)}
        <path class={s.lit ? 'cp-gauge-fill' : 'cp-gauge-track'} d={s.d} />
      {/each}
    {:else}
      <path class="cp-gauge-track" d={track} />
      {#if bipolar}
        {#if bipolarArc}<path class="cp-gauge-fill" d={bipolarArc} />{/if}
      {:else if level !== null}
        <!-- Drawn at 0 too (an empty dash): a level falling to empty slides there instead of vanishing. -->
        <path class="cp-gauge-fill" data-glide={glide} d={track} pathLength="100" stroke-dasharray="100 100" stroke-dashoffset={(100 - level * 100).toFixed(1)} />
      {/if}
    {/if}
    <HitArc {hit} c={50} r={styled ? 40.5 : 40} {start} {sweep} width={8} />
    {#if bipolar}<line class="cp-gauge-zero" x1="50" y1="3" x2="50" y2="17" />{/if}
    <!-- The tip of the level: turned to it as one layer, stepping with the arc; at empty (the start, or the middle when bipolar) it fades out there. -->
    {#if tipAngle !== null && !segments.length && !styled}
      <g class="cp-gauge-pip" data-glide={glide} data-empty={tipEmpty || undefined} style:transform="rotate({tipAngle.toFixed(1)}deg)">
        <circle class="cp-gauge-tip" cx="50" cy="10" r="2.8" />
      </g>
    {/if}
    <!-- Its start while it is empty, and marks along the track: an empty gauge still reads as one. -->
    {#if formTip?.d}<path class="cp-form-tip" data-line={formTip.w ? '' : undefined} d={formTip.d} stroke-width={formTip.w || undefined} />{/if}
    {#each styled ? [] : notches as n (n.a)}{#if n.a !== start || (level !== null && !level && !bipolar)}<line class={n.a === start ? 'cp-gauge-start' : 'cp-gauge-notch'} x1={n.p[0]} y1={n.p[1]} x2={n.q[0]} y2={n.q[1]} />{/if}{/each}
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
