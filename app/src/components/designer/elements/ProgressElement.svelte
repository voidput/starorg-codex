<script lang="ts">
  /**
   * `progress`: how much of a goal is done, with the time left: a ring or a thick bar. A small whole
   * goal (12 at most) is drawn in that many parts. Done is a word and the ok tone.
   */
  import type { ProgressEl, Tone } from '@/lib/designer/panel';
  import { defOf } from '@/lib/designer/pluginValues';
  import type { SignalDef } from '@/lib/designer/signals';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { arcPath } from '@/lib/overlay/arcs';
  import { progressOf } from '@/lib/designer/instruments';
  import { textWidth, wordPx } from '@/lib/designer/fit';
  import { TONE_WORD, formatNumber, isMissing, readSignal, readingText, type Reading } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/signalWords';
  import { Glide } from '@/lib/designer/glide';
  import ToneMark from './ToneMark.svelte';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';

  let { el, r, def, tone, wrong = false, values, now, labelPx = 14, valuePx = 18, wide = 1 }: { el: ProgressEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; values: TelemetrySignals | null; now: number; labelPx?: number; valuePx?: number; wide?: number } = $props();
  const utc = inUtc();
  let w = $state(0);
  let h = $state(0);
  const goalR = $derived(el.goal_signal ? readSignal(values, el.goal_signal) : null);
  const timeR = $derived(el.time ? readSignal(values, el.time) : null);
  const p = $derived(progressOf({ r: wrong ? { t: 'bad' } : r, def, goal: el.goal, goalReading: goalR, time: timeR, timeDef: el.time ? defOf(el.time) : undefined, now }));
  const slides = new Glide();
  const glide = $derived(slides.of(0, p.share));
  const name = $derived(el.label ?? signalWords(el.signal));
  const lost = $derived(wrong || isMissing(r) ? (isMissing(r) ? r : { t: 'bad' as const }) : goalR && isMissing(goalR) ? goalR : p.share === null ? { t: 'na' as const } : null);
  const counts = $derived(p.goal !== null && Number.isInteger(p.goal) && p.goal <= 12 && def?.kind.t === 'count' ? p.goal : 0);
  const text = $derived(lost ? '' : p.done && el.done_text ? el.done_text : p.goal !== null ? `${readingText(r, def, { utc })} of ${formatNumber(p.goal, def, undefined, now, utc)}` : `${Math.round((p.share ?? 0) * 100)}%`);
  const left = $derived(p.left === null || p.done ? '' : `${formatNumber(p.left, undefined, 'duration')} left`);
  const t = $derived<Tone | null>(p.done ? 'ok' : tone);

  const ring = $derived((el.style ?? 'ring') === 'ring' && Math.min(w, h) >= 62);
  const D = $derived(Math.min(w, h));
  const S = $derived(Math.max(5, D * 0.1));
  const rad = $derived(D / 2 - S / 2 - 1);
  const inner = $derived((D - 2 * S) * 0.82);
  const lines = $derived(1 + (left ? 1 : 0));
  const figPx = $derived(Math.max(11, Math.min(Math.max(valuePx * 1.3, D * 0.17), D * 0.24, inner / wide / textWidth(text.length || 7, 1) / 1.04)));
  const subPx = $derived(Math.min(Math.max(labelPx, D * 0.05), D * 0.1));
  const nameIn = $derived(wordPx(name.length, inner / wide, Math.max(11, Math.min(Math.max(labelPx, D * 0.06), D * 0.11))));
  // The bar: words over a thick track, the time under it with room.
  // The track is thin (instruments.css): the words may take more of a low cell, up to the sizes of the readouts beside it.
  const barFig = $derived(Math.max(11, Math.min(Math.max(valuePx, h * 0.13), h * 0.4, (w * 0.55) / wide / textWidth(text.length || 7, 1))));
  const barName = $derived(wordPx(name.length, (w - textWidth(text.length || 7, barFig) * wide - 10) / wide, Math.max(11, Math.min(Math.max(labelPx, h * 0.07), labelPx, h * 0.36))));
  const barLeft = $derived(!!left && h >= 58 + labelPx);
</script>

{#snippet value(px: number)}
  {#if lost}<MissingFace r={lost} wrong={wrong || lost.t === 'bad'} compact />{:else}<b class="cp-value" style:font-size="{px}px"><FigureText {text} /><ToneMark tone={t} /></b>{/if}
{/snippet}

<div class="cp-progress" style:--mid="{Math.min(labelPx, inner / 7.2)}px" data-tone={t ?? undefined} data-ring={ring || undefined} bind:clientWidth={w} bind:clientHeight={h} role="meter" aria-label={name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={p.share === null ? undefined : Math.round(p.share * 100)} aria-valuetext={lost ? 'not known' : `${text}${left ? `, ${left}` : ''}${t && t !== 'dim' && !p.done ? `, ${TONE_WORD[t]}` : ''}`}>
  {#if ring}
    <svg width={D} height={D} aria-hidden="true">
      {#if counts}
        {#each Array.from({ length: counts }, (_, i) => i) as i (i)}
          <path class={!lost && r.t === 'number' && i < r.v ? 'cp-ring-fill' : 'cp-ring-track'} data-tone={t ?? undefined} d={arcPath(D / 2, D / 2, rad, (i * 360) / counts + (counts > 1 ? 3 : 0), ((i + 1) * 360) / counts - (counts > 1 ? 3 : 0.01))} stroke-width={S} />
        {/each}
      {:else}
        <path class="cp-ring-track" d={arcPath(D / 2, D / 2, rad, 0, 359.99)} stroke-width={S} />
        <path class="cp-ring-start" d="M{D / 2} 1 V{S + 1}" />
        {#if p.share !== null}<path class="cp-ring-fill" data-glide={glide} data-tone={t ?? undefined} d={arcPath(D / 2, D / 2, rad, 0, 359.99)} stroke-width={S} pathLength="100" stroke-dasharray="100 100" stroke-dashoffset={(100 - p.share * 100).toFixed(1)} />{/if}
      {/if}
    </svg>
    <span class="cp-progress-mid" style:width="{inner}px" data-lines={lines} aria-hidden="true">
      {@render value(figPx)}
      <span class="cp-label" style:font-size="{nameIn}px">{name}</span>
      {#if left && D >= 120}<span class="cp-left" style:font-size="{Math.max(11, subPx)}px">{left}</span>{/if}
    </span>
  {:else}
    <span class="cp-progress-head" aria-hidden="true"><span class="cp-label" style:font-size="{barName}px">{name}</span>{@render value(barFig)}</span>
    <span class="cp-progress-track" data-parts={counts || undefined} style:--n={counts || 1} aria-hidden="true">
      {#if counts}
        {#each Array.from({ length: counts }, (_, i) => i) as i (i)}<span class="cp-part" data-on={(!lost && r.t === 'number' && i < r.v) || undefined}></span>{/each}
      {:else}<span class="cp-fill" data-glide={glide} style:--cp-level={(p.share ?? 0).toFixed(3)}></span>{/if}
    </span>
    {#if barLeft}<span class="cp-left" aria-hidden="true" style:font-size="{Math.max(11, labelPx * 0.9)}px">{left}</span>{/if}
  {/if}
</div>
