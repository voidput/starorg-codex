<script lang="ts">
  /**
   * A look's live preview (docs/plans/specs/v2-panel-designer.md 5.2): a fixed page of sample
   * panels covering every element kind and tone (lib/designer/lookEdit.ts), on the look's own
   * background; a see-through background shows a checkerboard under it, as over a stream.
   * Nothing presses.
   */
  import CustomPanel from './CustomPanel.svelte';
  import { LOOK_SAMPLE_PANELS, alphaOf } from '@/lib/designer/lookEdit';
  import type { Look } from '@/lib/designer/look';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { look, sample, height = 600, compact = false }: { look: Look; sample: TelemetrySignals; height?: number; compact?: boolean } = $props();
  const seeThrough = $derived(alphaOf(look.colour.bg) < 1);
  const shown = $derived(compact ? LOOK_SAMPLE_PANELS.slice(0, 1).map((p) => ({ ...p, at: [0, 0, 24, 1] as [number, number, number, number] })) : LOOK_SAMPLE_PANELS);
  /** Twelve rows in `height`; the panels under them keep the same row. */
  const rows = $derived(compact ? 1 : Math.max(12, ...shown.map((p) => p.at[1] + p.at[3])));
</script>

<div class="dz-stage min-w-0 overflow-hidden !p-0" data-frame={seeThrough ? 'overlay' : 'screen'} style:min-height="0" inert>
  <div class="grid w-full gap-2 p-2" style:background={look.colour.bg.length > 7 ? `${look.colour.bg}` : look.colour.bg} style:height="{compact ? height : (height * rows) / 12}px" style:grid-template-columns="repeat(24, minmax(0, 1fr))" style:grid-template-rows="repeat({rows}, minmax(0, 1fr))">
    {#each shown as s, i (s.panel.name)}
      <div class="min-h-0 min-w-0" style:grid-column="{s.at[0] + 1} / span {s.at[2]}" style:grid-row="{s.at[1] + 1} / span {s.at[3]}">
        <CustomPanel panel={s.panel} {look} {sample} input="pointer" preview turn={i} />
      </div>
    {/each}
  </div>
</div>
