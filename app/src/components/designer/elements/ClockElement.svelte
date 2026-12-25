<script lang="ts">
  /** `clock`: this PC's time, UTC, or how long the play session has run (Game.log's session). */
  import type { ClockEl } from '@/lib/designer/panel';
  import { SESSION_SIGNAL } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { clockText, figurePx } from '@/lib/designer/instruments';
  import { wordPx } from '@/lib/designer/fit';
  import { formatNumber, isMissing, readSignal } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, values, now, labelPx = 14, wide = 1 }: { el: ClockEl; values: TelemetrySignals | null; now: number; labelPx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const zone = $derived(el.zone ?? 'local');
  const r = $derived(zone === 'session' ? readSignal(values, SESSION_SIGNAL) : null);
  const text = $derived(zone === 'session' ? (r?.t === 'number' ? formatNumber(r.v, undefined, 'duration') : '') : clockText(now, zone, el.seconds ?? false));
  const label = $derived(el.label ?? { local: 'Local time', utc: 'UTC', session: 'This session' }[zone]);
  const lp = $derived(h >= 40 ? wordPx(label.length, w / wide, Math.max(11, Math.min(labelPx * 1.2, h * 0.24))) : 0);
</script>

<div class="cp-clock" bind:clientWidth={w} bind:clientHeight={h}>
  <span class={lp ? 'cp-label' : 'cp-sr'} style:font-size="{lp}px">{label}</span>
  {#if r && isMissing(r)}<MissingFace {r} />{:else}<b class="cp-value" style:font-size="{figurePx(text.length, w, h - lp * 1.3, wide)}px">{text}</b>{/if}
</div>
