<script lang="ts">
  /** `lamps`: a grid of lamps, `columns` wide (default as many as fit, up to 4; fewer where the names need the room). */
  import type { LampsEl } from '@/lib/designer/panel';
  import { accepts } from '@/lib/designer/panel';
  import { signalDef } from '@/lib/designer/signals';
  import { readSignal, toneFor } from '@/lib/designer/values';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { lampColumns } from '@/lib/designer/fit';
  import LampFace from './LampFace.svelte';

  let { el, values, wide = 1 }: { el: LampsEl; values: TelemetrySignals | null; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const columns = $derived(lampColumns({ w, h, n: el.items.length, name: Math.max(...el.items.map((x) => (x.label ?? x.signal.split('.').at(-1) ?? '').length + (x.icon ? 2 : 0))), want: el.columns ?? Math.min(4, el.items.length), wide }));
  const items = $derived(
    el.items.map((it, i) => {
      const def = signalDef(it.signal);
      const r = readSignal(values, it.signal);
      return { i, it, def, r, tone: toneFor(r, undefined, def), wrong: !!def && !accepts('lamp_item', def) };
    }),
  );
</script>

<ul class="cp-lamps" style:--cp-columns={columns} bind:clientWidth={w} bind:clientHeight={h}>
  {#each items as x (x.i)}
    <li><LampFace label={x.it.label ?? x.it.signal.split('.').at(-1) ?? ''} icon={x.it.icon} map={x.it.map} r={x.r} def={x.def} tone={x.tone} wrong={x.wrong} /></li>
  {/each}
</ul>
