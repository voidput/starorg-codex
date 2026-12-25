<script lang="ts">
  /** A screen design in a list: its first page drawn small with sample data, its name, shape, look and pages. */
  import DesignPage from './DesignPage.svelte';
  import { SHAPE_LABEL, SHAPE_SIZE, type Design } from '@/lib/designer/designs';
  import { lookThere, missingLabel } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import { SAMPLE_MAKER, lookFor, pageLook, panelFor, themeThere } from '@/lib/designer/viewer';
  import { themeName } from '@/lib/designer/themes';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { design: d, sample, theme = null }: { design: Design; sample: TelemetrySignals; /** Drawn in this theme (a look's id); null: its own look. */ theme?: string | null } = $props();
  const size = $derived(SHAPE_SIZE[d.hints.shape]);
  /** The shape's representative size into 260 by 160. */
  const fit = $derived(Math.min(260 / size[0], 160 / size[1]));
  const panelOf = (ref: string) => panelFor(ref, designer.panels);
</script>

<div class="dz-frame mx-auto" style:width="{size[0] * fit}px" style:height="{size[1] * fit}px">
  <div class="origin-top-left" inert style:width="{size[0]}px" style:height="{size[1]}px" style:transform="scale({fit})">
    <DesignPage page={d.pages[0]!} look={pageLook({ ...d, hints: { ...d.hints, follow_maker: false } }, 0, designer.looks, theme ? SAMPLE_MAKER : null, theme)} {panelOf} {sample} shape={d.hints.shape} input="pointer" gap={8} preview missing={(r) => missingLabel(d, r)} />
  </div>
</div>
<div class="min-w-0">
  <h3 class="truncate text-[13.5px] font-semibold">{d.name}</h3>
  <p class="text-muted-foreground text-[11.5px]">{SHAPE_LABEL[d.hints.shape]} · made for {d.made_for ?? 'pointer'} · {themeThere(theme, designer.looks) ? themeName(theme, designer.looks) : lookThere(d.hints.look, designer.looks) ? lookFor(d.hints.look, designer.looks).name : missingLabel(d, d.hints.look)} · {d.pages.length} {d.pages.length === 1 ? 'page' : 'pages'}</p>
</div>
