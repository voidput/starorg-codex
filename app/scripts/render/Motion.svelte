<script lang="ts">
  /** The stage scripts/render-motion.cjs films: one panel, or the stream overlay's parts, fed from motionStore. Dev only. */
  import PanelBody from '../../src/components/designer/PanelBody.svelte';
  import CustomPanel from '../../src/components/designer/CustomPanel.svelte';
  import OverlayMeter from '../../src/components/overlay/OverlayMeter.svelte';
  import OverlayAlerts from '../../src/components/overlay/OverlayAlerts.svelte';
  import OverlayShieldDiagram from '../../src/components/overlay/OverlayShieldDiagram.svelte';
  import { BUILTIN_PANELS } from '../../src/lib/designer/builtins/index';
  import { lookFor } from '../../src/lib/designer/viewer';
  import { toRuleValues } from '../../src/lib/designer/values';
  import type { Panel } from '../../src/lib/designer/panel';
  import type { Look } from '../../src/lib/designer/look';
  import { live, type Spec } from './motionStore.svelte';

  let { spec }: { spec: Spec } = $props();

  const panel = $derived<Panel | null>(typeof spec.panel === 'string' ? (BUILTIN_PANELS[spec.panel] ?? null) : (spec.panel ?? null));
  const look = $derived.by<Look>(() => {
    const l = lookFor(spec.look ?? 'hud', {});
    const motion = spec.lookStill ? 'none' : spec.lookMotion;
    return motion ? { ...l, effects: { ...l.effects, motion } } : l;
  });
  const rule = $derived(toRuleValues(live.values));
  const now = $derived(live.values?.at_ms ?? Date.now());
  const team = $derived(live.team ? { ...live.team, quiet: !!spec.quiet } : spec.quiet ? { state: 'ok' as const, team: null, at: 0, quiet: true } : undefined);
</script>

<div data-stage style="width: {spec.w}px; height: {spec.h}px; padding: 8px; box-sizing: content-box; background: #05070a">
  {#if spec.kind === 'panel' && panel && spec.controls}
    <!-- With its keys (the app's CustomPanel): pressable under a real pointer, the values pushed in as its sample. -->
    <div style="width: {spec.w}px; height: {spec.h}px">
      <CustomPanel {panel} {look} sample={live.values} input={spec.input ?? 'pointer'} scale={spec.scale ?? 1} />
    </div>
  {:else if spec.kind === 'panel' && panel}
    <div style="width: {spec.w}px; height: {spec.h}px">
      <PanelBody {panel} {look} values={live.values} {rule} now={Math.floor(now / 1000) * 1000} stale={false} input={spec.input ?? 'pointer'} scale={spec.scale ?? 1} performance={!!spec.performance} game={spec.game ?? null} {team} teamNow={live.team?.at} />
    </div>
  {:else if spec.kind === 'overlay'}
    <div class="ov-root" data-style="graphic" data-theme="hud" data-settled="" data-anim={spec.anim ?? 'on'} style="position: relative; width: {spec.w}px; height: {spec.h}px; --ov-bg: 0.7; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; align-content: start">
      <div class="ovg-meters" style="padding: 8px">
        {#each live.meters as m, i (i)}<OverlayMeter label={m.label} value={m.value} low={m.low} kind={m.kind} />{/each}
      </div>
      <div style="width: 150px; height: 150px"><OverlayShieldDiagram bar={live.bar} hits={live.hits} size="card" /></div>
      <div style="grid-column: 1 / -1; position: relative; height: 240px"><OverlayAlerts cards={live.cards} fromBottom={false} graphic side="right" motion={spec.anim !== 'off'} /></div>
    </div>
  {/if}
</div>
