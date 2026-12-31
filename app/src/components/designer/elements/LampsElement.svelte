<script lang="ts">
  /** `lamps`: a grid of lamps, `columns` wide (default as many as fit, up to 4; fewer where the names need the room). */
  import type { Snippet } from 'svelte';
  import type { LampItem, LampsEl } from '@/lib/designer/panel';
  import { accepts } from '@/lib/designer/panel';
  import { defOf } from '@/lib/designer/pluginValues';
  import { readSignal, toneFor } from '@/lib/designer/values';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { lampColumns } from '@/lib/designer/fit';
  import LampFace from './LampFace.svelte';

  let { el, values, wide = 1, over = undefined }: { el: LampsEl; values: TelemetrySignals | null; wide?: number; /** A lamp's own press, laid over it (PanelBody). */ over?: Snippet<[LampItem]> } = $props();
  let w = $state(0);
  let h = $state(0);
  /** The longest name, in characters: it sets the columns, and one type size for every name (customPanel.css). */
  const longest = $derived(Math.max(...el.items.map((x) => (x.label ?? x.signal.split('.').at(-1) ?? '').length + (x.icon ? 2 : 0))));
  const columns = $derived(lampColumns({ w, h, n: el.items.length, name: longest, want: el.columns ?? Math.min(4, el.items.length), wide }));
  const items = $derived(
    el.items.map((it, i) => {
      const def = defOf(it.signal);
      const r = readSignal(values, it.signal);
      return { i, it, def, r, tone: toneFor(r, undefined, def), wrong: !!def && !accepts('lamp_item', def) };
    }),
  );
</script>

<ul class="cp-lamps" style:--cp-columns={columns} style:--nmax={longest} data-short={longest <= 7 || undefined} bind:clientWidth={w} bind:clientHeight={h}>
  {#each items as x (x.i)}
    <li data-press={(!!over && !!x.it.press) || undefined}><LampFace label={x.it.label ?? x.it.signal.split('.').at(-1) ?? ''} icon={x.it.icon} map={x.it.map} r={x.r} def={x.def} tone={x.tone} wrong={x.wrong} />{@render over?.(x.it)}</li>
  {/each}
</ul>
