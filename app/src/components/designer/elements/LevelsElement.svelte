<script lang="ts">
  /**
   * `levels`: two to six levels in one instrument. Nested rings carry each name at its own ring's
   * start, in the open quarter (or in a list beside them); rings side by side; or upright bars. A
   * cell too small for any of them lists the names and values: no level is ever without its name. A
   * level in caution or warning carries a mark, not the colour alone.
   */
  import { arcPath } from '@/lib/overlay/arcs';
  import type { LevelsEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { levelsLayout } from '@/lib/designer/instruments';
  import { defOf } from '@/lib/designer/pluginValues';
  import { accepts } from '@/lib/designer/panel';
  import { TONE_WORD, isMissing, levelOf, neverShown, readSignal, readingText, toneFor } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/signalWords';
  import { Glide } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import { HitPart, NO_HIT, hitBlink, hitTone } from '@/lib/designer/hitPart';
  import { scalePart, type Instrument } from '@/lib/designer/instrumentStyle';
  import HitArc from './HitArc.svelte';
  import HitMark from './HitMark.svelte';
  import ToneMark from './ToneMark.svelte';
  import FigureText from './FigureText.svelte';
  import GaugeElement from './GaugeElement.svelte';

  let { el, values, variant, labelPx = 14, wide = 1, now = 0, stale = false, instrument = 'classic' }: { el: LevelsEl; values: TelemetrySignals | null; variant: string; labelPx?: number; wide?: number; now?: number; stale?: boolean; instrument?: Instrument } = $props();
  const utc = inUtc();
  let w = $state(0);
  let h = $state(0);
  const slides = new Glide();
  const hits = new HitPart();
  const items = $derived(
    el.items.map((it, i) => {
      const def = defOf(it.signal);
      const r = readSignal(values, it.signal);
      const wrong = !!def && !neverShown(def) && !accepts('level_item', def);
      const level = wrong ? null : levelOf(r, def);
      const missing = wrong || isMissing(r) || level === null;
      const hit = el.hit ? hits.of(i, { signal: it.signal, level, values, stale, now }) : NO_HIT;
      return { i, it, hit, def, r, wrong, level, missing, glide: slides.of(i, level), tone: hitTone(hit, toneFor(r, it.tones, def)), label: it.label ?? signalWords(it.signal), text: missing ? '\u2013' : readingText(r, def, { utc }) };
    }),
  );
  const longest = $derived(Math.max(...items.map((x) => x.label.length)));
  const lay = $derived(levelsLayout({ style: el.style ?? 'nested', w, h, n: items.length, name: longest, value: 4, px: labelPx, wide }));
  /** Rings from outside in; each a three-quarter turn from the top. */
  const ring = (i: number, d: number, stroke: number, gap: number) => d / 2 - 1 - stroke / 2 - i * (stroke + gap);
  const spoken = $derived(items.map((x) => `${x.label} ${x.missing ? 'not known' : x.text}${x.tone && x.tone !== 'dim' ? `, ${TONE_WORD[x.tone]}` : ''}`).join(', '));
</script>

<div class="cp-levels" data-mode={lay.mode} data-side={(lay.mode === 'legend' && lay.side) || undefined} bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-sr">{spoken}</span>
  {#if lay.mode === 'nested' || lay.mode === 'legend'}
    <span class="cp-rings" style:width="{lay.d}px" style:height="{lay.d}px" aria-hidden="true">
      <svg width={lay.d} height={lay.d}>
        {#each items as x (x.i)}
          {@const r = ring(x.i, lay.d, lay.stroke, lay.gap)}
          {@const path = arcPath(lay.d / 2, lay.d / 2, r, 0, 270)}
          {#if instrument !== 'classic'}
            {@const g = { cx: lay.d / 2, cy: lay.d / 2, r: r + lay.stroke / 2, t: lay.stroke, start: 0, sweep: 270 }}
            {@const track = scalePart(instrument, g, 0, 1)}
            {@const lit = scalePart(instrument, g, 0, x.level ?? 0)}
            <path class="cp-form" data-base={x.tone ?? undefined} data-line={track.w ? '' : undefined} data-round={track.round || undefined} d={track.d} stroke-width={track.w || undefined} />
            {#if lit.d}<path class="cp-form" data-lit data-tone={x.tone ?? undefined} data-line={lit.w ? '' : undefined} data-round={lit.round || undefined} d={lit.d} stroke-width={lit.w || undefined} data-blink={hitBlink(x.hit)} />{/if}
          {:else}
          <path class="cp-ring-track" d={path} stroke-width={lay.stroke} />
          <path class="cp-ring-start" d="M{lay.d / 2} {lay.d / 2 - r - lay.stroke / 2} V{lay.d / 2 - r + lay.stroke / 2}" />
          {#if x.level !== null}<path class="cp-ring-fill" data-glide={x.glide} data-tone={x.tone ?? undefined} data-depth={x.i} d={path} stroke-width={lay.stroke} pathLength="100" stroke-dasharray="100 100" stroke-dashoffset={(100 - x.level * 100).toFixed(1)} data-blink={hitBlink(x.hit)} />{/if}
          {/if}
          <HitArc hit={x.hit} c={lay.d / 2} {r} start={0} sweep={270} width={lay.stroke} />
          {#if variant === 'segments' && instrument === 'classic'}
            {#each Array.from({ length: 11 }, (_, k) => k + 1) as k (k)}
              {@const a = ((k * 270) / 12 - 90) * (Math.PI / 180)}
              <line class="cp-ring-cut" x1={lay.d / 2 + (r - lay.stroke / 2 - 0.5) * Math.cos(a)} y1={lay.d / 2 + (r - lay.stroke / 2 - 0.5) * Math.sin(a)} x2={lay.d / 2 + (r + lay.stroke / 2 + 0.5) * Math.cos(a)} y2={lay.d / 2 + (r + lay.stroke / 2 + 0.5) * Math.sin(a)} />
            {/each}
          {/if}
        {/each}
      </svg>
      {#if lay.mode === 'nested'}
        {#each items as x (x.i)}
          <span class="cp-ring-name" data-tone={x.tone ?? undefined} style:top="{x.i * (lay.stroke + lay.gap)}px" style:height="{lay.stroke}px" style:right="{lay.d / 2 + 7}px" style:font-size="{lay.px}px"><span class="cp-label">{x.label}</span><b class="cp-value"><FigureText text={x.text} /></b><ToneMark tone={x.tone} /></span>
        {/each}
      {/if}
    </span>
  {/if}
  {#if lay.mode === 'legend' || lay.mode === 'list'}
    <span class="cp-level-list" data-bars={(lay.mode === 'list' && lay.bars) || undefined} aria-hidden="true" style:font-size="{lay.px}px">
      {#each items as x (x.i)}
        <span class="cp-level-row" data-tone={x.tone ?? undefined}>{#if lay.mode === 'legend'}<span class="cp-swatch" data-tone={x.tone ?? undefined} data-depth={x.i}></span>{/if}<span class="cp-label">{x.label}</span><b class="cp-value"><ToneMark tone={x.tone} /><FigureText text={x.text} /></b>{#if lay.mode === 'list' && lay.bars}<span class="cp-row-track" data-blink={hitBlink(x.hit)}><span data-glide={x.glide} style:--cp-level={(x.level ?? 0).toFixed(3)}></span><HitMark hit={x.hit} /></span>{/if}</span>
      {/each}
    </span>
  {:else if lay.mode === 'row'}
    <span class="cp-level-gauges" aria-hidden="true" style:--cols={lay.cols} style:--rows={lay.rows}>
      {#each items as x (x.i)}
        <span class="cp-level-gauge"><GaugeElement el={{ kind: 'gauge', at: [0, 0, 1, 1], signal: x.it.signal, label: x.label, sweep: 270, hit: el.hit }} {values} {now} {stale} r={x.r} def={x.def} tone={x.tone} wrong={x.wrong} {variant} {instrument} /></span>
      {/each}
    </span>
  {:else if lay.mode === 'columns'}
    <span class="cp-level-cols" aria-hidden="true" style:--cols={items.length} style:font-size="{lay.px}px">
      {#each items as x (x.i)}
        <span class="cp-level-col" data-tone={x.tone ?? undefined}>
          <b class="cp-value"><ToneMark tone={x.tone} /><FigureText text={x.text} /></b>
          <span class="cp-col-track" data-blink={hitBlink(x.hit)}><span class="cp-col-fill" data-glide={x.glide} style:--cp-level={(x.level ?? 0).toFixed(3)}></span><HitMark hit={x.hit} /></span>
          <span class="cp-label">{x.label}</span>
        </span>
      {/each}
    </span>
  {/if}
</div>
