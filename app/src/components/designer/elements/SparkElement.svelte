<script lang="ts">
  /** `spark`: a short history line from the graphs' ring (the History panel's line, lib/telemetry `sparkPath`), `window_s` long. */
  import type { SparkEl } from '@/lib/designer/panel';
  import { SPARK_SERIES } from '@/lib/designer/panel';
  import { SERIES, seriesRange, sparkPath } from '@/lib/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import type { ChartHistory } from '@/lib/designer/instruments';
  import type { MissingReading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, wrong = false, sampled = undefined }: { el: SparkEl; wrong?: boolean; /** Made-up samples (the designer's); undefined: the ring. */ sampled?: ChartHistory | null } = $props();
  const key = $derived(Object.prototype.hasOwnProperty.call(SPARK_SERIES, el.signal) ? SPARK_SERIES[el.signal] : undefined);
  $effect(() => {
    if (!key || wrong || sampled !== undefined) return;
    return telemetry.watchHistory();
  });
  const W = 100;
  const H = 30;
  const path = $derived.by(() => {
    const h = sampled === undefined ? telemetry.history : sampled && { t_ms: [...sampled.t_ms], series: { [key ?? '']: sampled.series[el.signal] ?? [] }, interval_ms: sampled.gap_ms / 3 };
    const spec = SERIES.find((s) => s.key === key);
    if (!h || !spec || h.t_ms.length === 0) return null;
    const v = (h.series as Record<string, readonly (number | null)[]>)[spec.key] ?? [];
    const end = h.t_ms.at(-1)!;
    const span = (el.window_s ?? 300) * 1000;
    const r = seriesRange(v.filter((_, i) => h.t_ms[i]! >= end - span), spec);
    return sparkPath(h.t_ms, v, { w: W, h: H, end, span, min: r.min, max: r.max, gapMs: h.interval_ms * 3 });
  });
  const missing: MissingReading = { t: 'no_data' };
</script>

<div class="cp-spark">
  {#if wrong || !key}
    <MissingFace r={missing} wrong />
  {:else if !path}
    <MissingFace r={missing} />
  {:else}
    <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" aria-hidden="true"><path class="cp-spark-line" d={path} vector-effect="non-scaling-stroke" /></svg>
  {/if}
</div>
