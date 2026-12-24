<script lang="ts">
  /**
   * `levels`: two to six levels in one instrument. Nested rings carry each name at its own ring's
   * start, in the open quarter (or in a list beside them); rings side by side; or upright bars. A
   * cell too small for any of them lists the names and values: no level is ever without its name.
   */
  import { arcPath } from '@/lib/overlay/graphic';
  import type { LevelsEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { levelsLayout } from '@/lib/designer/instruments';
  import { signalDef } from '@/lib/designer/signals';
  import { accepts } from '@/lib/designer/panel';
  import { TONE_WORD, isMissing, MISSING_WORD, levelOf, readSignal, readingText, toneFor } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/catalog';
  import MissingFace from './MissingFace.svelte';
  import GaugeElement from './GaugeElement.svelte';

  let { el, values, variant, labelPx = 14, wide = 1 }: { el: LevelsEl; values: TelemetrySignals | null; variant: string; labelPx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const items = $derived(
    el.items.map((it, i) => {
      const def = signalDef(it.signal);
      const r = readSignal(values, it.signal);
      const wrong = !!def && !def.identity && !accepts('level_item', def);
      const level = wrong ? null : levelOf(r, def);
      const missing = wrong || isMissing(r) || level === null;
      return { i, it, def, r, wrong, level, missing, tone: toneFor(r, it.tones, def), label: it.label ?? signalWords(it.signal), text: missing ? '\u2013' : readingText(r, def) };
    }),
  );
  /** None of them known: said once, large enough to read, over the empty scales. */
  const none = $derived(items.every((x) => x.missing) && !items.some((x) => x.wrong) && isMissing(items[0]!.r) ? items[0]!.r : null);
  const longest = $derived(Math.max(...items.map((x) => x.label.length)));
  const lay = $derived(levelsLayout({ style: el.style ?? 'nested', w, h, n: items.length, name: longest, value: 4, px: labelPx, wide }));
  /** Its values stand in rows: the word goes there. */
  const listed = $derived(lay.mode === 'list' || lay.mode === 'legend');
  /** Rings from outside in; each a three-quarter turn from the top. */
  const ring = (i: number, d: number, stroke: number, gap: number) => d / 2 - 1 - stroke / 2 - i * (stroke + gap);
  const spoken = $derived(items.map((x) => `${x.label} ${x.missing ? 'not known' : x.text}${x.tone && x.tone !== 'dim' ? `, ${TONE_WORD[x.tone]}` : ''}`).join(', '));
</script>

<div class="cp-levels" data-mode={lay.mode} data-none={none && !listed ? '' : undefined} data-side={(lay.mode === 'legend' && lay.side) || undefined} bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-sr">{spoken}</span>
  {#if none && isMissing(none) && !listed}<span class="cp-levels-none" aria-hidden="true"><MissingFace r={none} /></span>{/if}
  {#if lay.mode === 'nested' || lay.mode === 'legend'}
    <span class="cp-rings" style:width="{lay.d}px" style:height="{lay.d}px" aria-hidden="true">
      <svg width={lay.d} height={lay.d}>
        {#each items as x (x.i)}
          {@const r = ring(x.i, lay.d, lay.stroke, lay.gap)}
          {@const path = arcPath(lay.d / 2, lay.d / 2, r, 0, 270)}
          <path class="cp-ring-track" d={path} stroke-width={lay.stroke} />
          <path class="cp-ring-start" d="M{lay.d / 2} {lay.d / 2 - r - lay.stroke / 2} V{lay.d / 2 - r + lay.stroke / 2}" />
          {#if x.level}<path class="cp-ring-fill" data-tone={x.tone ?? undefined} data-depth={x.i} d={path} stroke-width={lay.stroke} pathLength="100" stroke-dasharray="{x.level * 100} 100" />{/if}
          {#if variant === 'segments'}
            {#each Array.from({ length: 11 }, (_, k) => k + 1) as k (k)}
              {@const a = ((k * 270) / 12 - 90) * (Math.PI / 180)}
              <line class="cp-ring-cut" x1={lay.d / 2 + (r - lay.stroke / 2 - 0.5) * Math.cos(a)} y1={lay.d / 2 + (r - lay.stroke / 2 - 0.5) * Math.sin(a)} x2={lay.d / 2 + (r + lay.stroke / 2 + 0.5) * Math.cos(a)} y2={lay.d / 2 + (r + lay.stroke / 2 + 0.5) * Math.sin(a)} />
            {/each}
          {/if}
        {/each}
      </svg>
      {#if lay.mode === 'nested'}
        {#each items as x (x.i)}
          <span class="cp-ring-name" data-tone={x.tone ?? undefined} style:top="{x.i * (lay.stroke + lay.gap)}px" style:height="{lay.stroke}px" style:right="{lay.d / 2 + 7}px" style:font-size="{lay.px}px"><span class="cp-label">{x.label}</span><b class="cp-value">{x.text}</b></span>
        {/each}
      {/if}
    </span>
  {/if}
  {#if lay.mode === 'legend' || lay.mode === 'list'}
    <span class="cp-level-list" data-bars={(lay.mode === 'list' && h / items.length >= 28) || undefined} aria-hidden="true" style:font-size="{none && listed ? Math.max(9, (lay.px * (longest + 5)) / (longest + 8)) : lay.px}px">
      {#each items as x (x.i)}
        <span class="cp-level-row" data-tone={x.tone ?? undefined}>{#if lay.mode === 'legend'}<span class="cp-swatch" data-tone={x.tone ?? undefined} data-depth={x.i}></span>{/if}<span class="cp-label">{x.label}</span><b class="cp-value">{none && isMissing(none) && listed ? MISSING_WORD[none.t] : x.text}</b>{#if lay.mode === 'list' && h / items.length >= 28}<span class="cp-row-track"><span style:width="{(x.level ?? 0) * 100}%"></span></span>{/if}</span>
      {/each}
    </span>
  {:else if lay.mode === 'row'}
    <span class="cp-level-gauges" aria-hidden="true" style:--cols={lay.cols} style:--rows={lay.rows}>
      {#each items as x (x.i)}
        <span class="cp-level-gauge"><GaugeElement el={{ kind: 'gauge', at: [0, 0, 1, 1], signal: x.it.signal, label: x.label, sweep: 270 }} r={x.r} def={x.def} tone={x.tone} wrong={x.wrong} {variant} /></span>
      {/each}
    </span>
  {:else if lay.mode === 'columns'}
    <span class="cp-level-cols" aria-hidden="true" style:--cols={items.length} style:font-size="{lay.px}px">
      {#each items as x (x.i)}
        <span class="cp-level-col" data-tone={x.tone ?? undefined}>
          <b class="cp-value">{x.text}</b>
          <span class="cp-col-track"><span class="cp-col-fill" style:height="{(x.level ?? 0) * 100}%"></span></span>
          <span class="cp-label">{x.label}</span>
        </span>
      {/each}
    </span>
  {/if}
</div>
