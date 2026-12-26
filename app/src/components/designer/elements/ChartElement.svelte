<script lang="ts">
  /**
   * `chart`: one to three lines over time on one scale, with a time axis, limits and the value now of
   * each line by its name. `history` is the app's ring; without one (the stream overlay) it keeps what
   * it sees while it is on screen. Lines differ by dash as well as colour.
   */
  import { untrack } from 'svelte';
  import { accepts, type ChartEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { agoText, chartRange, marksOn, ticksOf, type ChartHistory } from '@/lib/designer/instruments';
  import { textWidth } from '@/lib/designer/fit';
  import { signalDef } from '@/lib/designer/signals';
  import { isMissing, readSignal, readingText, type MissingReading } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/catalog';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';

  let { el, values, now, history = undefined, labelPx = 14, wide = 1 }: { el: ChartEl; values: TelemetrySignals | null; now: number; history?: ChartHistory | null; labelPx?: number; wide?: number } = $props();
  const utc = inUtc();
  let w = $state(0);
  let h = $state(0);
  const uid = $props.id();

  // What this element saw itself, a sample a second, an hour at most.
  let own = $state.raw<{ t: number[]; v: Record<string, (number | null)[]> }>({ t: [], v: {} });
  $effect(() => {
    if (history !== undefined) return;
    const t = now;
    untrack(() => {
      if (own.t.length && t <= own.t.at(-1)!) return;
      const from = Math.max(0, own.t.length - 3599);
      const v: Record<string, (number | null)[]> = {};
      for (const it of el.items) {
        const r = readSignal(values, it.signal);
        v[it.signal] = [...(own.v[it.signal] ?? own.t.map(() => null)).slice(from), r.t === 'number' ? r.v : null];
      }
      own = { t: [...own.t.slice(from), t], v };
    });
  });
  const data = $derived<ChartHistory | null>(history === undefined ? { t_ms: own.t, series: own.v, gap_ms: 5000 } : history);

  const first = $derived(signalDef(el.items[0]!.signal));
  const unitOfItem = (id: string) => {
    const k = signalDef(id)?.kind;
    return k?.t === 'number' ? k.unit : null;
  };
  /** The lines that can share the scale (one unit). */
  const lines = $derived(
    el.items.map((it, i) => {
      const def = signalDef(it.signal);
      const ok = !!def && accepts('chart_item', def) && unitOfItem(it.signal) === unitOfItem(el.items[0]!.signal);
      return { i, it, def, ok, name: it.label ?? signalWords(it.signal) };
    }),
  );
  /** Each line's value now: apart from the lines, which are drawn again only when the history grows. */
  const reads = $derived(
    lines.map((l) => {
      const r = readSignal(values, l.it.signal);
      return { r, text: l.ok && !isMissing(r) ? readingText(r, l.def, { utc }) : '\u2013' };
    }),
  );
  const span = $derived((el.window_s ?? 300) * 1000);
  const end = $derived(data?.t_ms.at(-1) ?? now);
  const start = $derived(end - span);
  const from = $derived.by(() => {
    const t = data?.t_ms ?? [];
    let i = 0;
    while (i < t.length && t[i]! < start) i++;
    return i;
  });
  const seen = $derived(lines.filter((l) => l.ok).flatMap((l) => (data?.series[l.it.signal] ?? []).slice(from)));
  /** A line needs a little past: with none yet it says so, and draws once there is some. */
  const any = $derived(seen.filter((v) => v !== null).length > 5 * lines.length);
  const waits = $derived(!any && reads.some((x) => !isMissing(x.r)));
  const range = $derived(chartRange(seen, first, el.limits));

  const px = $derived(Math.max(11, Math.min(labelPx * 0.92, 18)));
  const legendFits = $derived(lines.reduce((n, l, i) => n + textWidth(l.name.length + reads[i]!.text.length + 4, px, true) * wide, 0) <= w);
  /** Every line drawn is named: in a row, else one under the other. A cell too low for names draws the first line only. */
  const named = $derived(h >= 60 && (legendFits || h >= 60 + px * 1.5 * lines.length));
  const legend = $derived(named ? px * 1.5 * (legendFits ? 1 : lines.length) + (legendFits ? 0 : 6) : h >= 60 ? px * 1.5 : 0);
  const axisX = $derived(h >= 96 ? px * 1.5 : 2);
  const label = (v: number) => readingText({ t: 'number', v }, first, { utc });
  const ticks = $derived(ticksOf(range[0], range[1], Math.max(1, Math.min(4, Math.floor((h - legend - axisX) / (px * 2.4))))));
  const axisY = $derived(w >= 170 && h >= 70 ? Math.max(...ticks.major.map((t) => textWidth(label(t).length, px) * wide)) + 13 : 0);
  const box = $derived({ x: axisY, y: legend + 3, w: Math.max(1, w - axisY - 2), h: Math.max(1, h - legend - axisX - 6) });
  const X = (t: number) => box.x + ((t - start) / span) * box.w;
  const Y = (v: number) => box.y + box.h - ((Math.min(range[1], Math.max(range[0], v)) - range[0]) / (range[1] - range[0])) * box.h;
  const path = (id: string, close: boolean): string => {
    const t = data?.t_ms ?? [];
    const v = data?.series[id] ?? [];
    let d = '';
    let run: number[] = [];
    let last = -Infinity;
    const shut = () => {
      if (close && run.length) d += `L${X(run[1]!).toFixed(1)} ${box.y + box.h}L${X(run[0]!).toFixed(1)} ${box.y + box.h}Z`;
      run = [];
    };
    for (let i = from; i < t.length; i++) {
      const y = v[i];
      if (y === null || y === undefined || t[i]! - last > (data?.gap_ms ?? 3000)) shut();
      if (y === null || y === undefined) continue;
      d += `${run.length ? 'L' : 'M'}${X(t[i]!).toFixed(1)} ${Y(y).toFixed(1)}`;
      run = [run[0] ?? t[i]!, t[i]!];
      last = t[i]!;
    }
    shut();
    return d;
  };
  const times = $derived(axisX > 4 ? (w >= 320 ? [span, span / 2, 0] : [span, 0]) : []);
  const lost = $derived<MissingReading>(isMissing(reads[0]!.r) ? reads[0]!.r : { t: 'no_data' });
</script>

<div class="cp-chart" bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-sr">{lines.map((l, i) => `${l.name} ${reads[i]!.text}`).join(', ')}, the last {agoText(span / 1000).slice(1)}</span>
  {#if !any}
    <span class="cp-chart-none"><span class="cp-label" aria-hidden="true">{waits ? 'No history yet' : lines[0]!.name}</span>{#if !waits}<MissingFace r={lost} />{/if}</span>
  {:else}
    {#if legend}
      <span class="cp-chart-legend" data-stack={!legendFits || undefined} aria-hidden="true" style:height="{legend}px" style:font-size="{px}px">
        {#each named ? lines : lines.slice(0, 1) as l (l.i)}
          <span class="cp-chart-key"><svg width="18" height="8"><line class="cp-chart-line" data-line={l.i} x1="1" x2="17" y1="4" y2="4" /></svg><span class="cp-label">{l.name}</span><b class="cp-value">{reads[l.i]!.text}</b></span>
        {/each}
      </span>
    {/if}
    <svg class="cp-chart-plot" width={w} height={h} aria-hidden="true">
      <clipPath id="{uid}-c"><rect x={box.x} y={box.y - 2} width={box.w} height={box.h + 4} /></clipPath>
      {#each ticks.major as t (t)}
        <line class="cp-chart-grid" x1={box.x} x2={box.x + box.w} y1={Y(t)} y2={Y(t)} />
        {#if axisY}<text class="cp-chart-text" x={box.x - 6} y={Math.max(box.y + px * 0.45, Math.min(box.y + box.h - px * 0.2, Y(t)))} font-size={px} text-anchor="end" dominant-baseline="central">{label(t)}</text>{/if}
      {/each}
      {#each times as t, i (i)}
        <text class="cp-chart-text" x={X(end - t)} y={h - px * 0.62} font-size={px} text-anchor={t === 0 ? 'end' : t === span ? 'start' : 'middle'} dominant-baseline="central">{agoText(t / 1000)}</text>
      {/each}
      <g clip-path="url(#{uid}-c)">
        {#each [...lines.filter((l) => l.ok && (named || l.i === 0))].reverse() as l (l.i)}
          {#if el.area && l.i === 0}<path class="cp-chart-area" d={path(l.it.signal, true)} />{/if}
          <path class="cp-chart-line" data-line={l.i} d={path(l.it.signal, false)} />
        {/each}
        {#each marksOn(el.limits, range[0], range[1]) as m, i (i)}<line class="cp-chart-limit" data-tone={m.tone ?? undefined} x1={box.x} x2={box.x + box.w} y1={Y(m.at)} y2={Y(m.at)} />{/each}
      </g>
    </svg>
  {/if}
</div>
