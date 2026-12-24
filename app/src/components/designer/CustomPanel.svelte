<script lang="ts">
  /**
   * A user-made (or built-in) panel in the app (docs/plans/specs/v2-panel-designer.md 3, 4): the
   * shared drawing (PanelBody.svelte) over the window's one signal store
   * (lib/stores/signals.svelte.ts), held while this panel is mounted; `sample` (a fixed answer,
   * the designer's sample data) replaces it and polls nothing. Buttons are the app's ActionButton
   * behind its gate (ButtonElement), history lines the graphs' ring (SparkElement).
   */
  import type { FollowPage } from '@/lib/followPage';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import type { Panel } from '@/lib/designer/panel';
  import type { Look } from '@/lib/designer/look';
  import type { InputKind } from '@/lib/designer/shapes';
  import { isStale, toRuleValues } from '@/lib/designer/values';
  import { signals } from '@/lib/stores/signals.svelte';
  import PanelBody from './PanelBody.svelte';
  import ButtonElement from './elements/ButtonElement.svelte';
  import SparkElement from './elements/SparkElement.svelte';

  let {
    panel,
    look,
    sample = undefined,
    input = 'pointer',
    context = null,
    preview = false,
    scale = 1,
    class: klass = '',
  }: {
    panel: Panel;
    look: Look;
    /** A fixed answer instead of the live store (null: NO DATA everywhere). */
    sample?: TelemetrySignals | null;
    input?: InputKind;
    context?: FollowPage | null;
    /** The designer's drawings: buttons drawn in their look, never pressable, no control states read. */
    preview?: boolean;
    /** The screen's type scale (lib/designer/fit.ts `surfaceScale`); 1 for a panel on its own. */
    scale?: number;
    class?: string;
  } = $props();

  const live = $derived(sample === undefined);
  // A primitive dependency: mounting a live panel holds the poller, unmounting lets it go.
  $effect(() => {
    if (!live) return;
    return signals.hold();
  });

  const values = $derived(live ? signals.latest : (sample ?? null));
  const rule = $derived(live ? signals.rule : toRuleValues(sample ?? null));
  // The store's clock moves with every read (5 Hz); elements read it to the second only, so an
  // unchanged answer redraws a clock or a timer once a second and nothing else.
  const clock = $derived(live ? signals.now : (sample?.at_ms ?? Date.now()));
  const now = $derived(Math.floor(clock / 1000) * 1000);
  const stale = $derived(live ? signals.stale : isStale(sample ?? null, sample ? sample.at_ms : null, sample?.at_ms ?? 0));
</script>

{#snippet button(e: import('@/lib/designer/panel').ButtonEl, v: TelemetrySignals | null, pressable: boolean, isPreview: boolean)}
  <ButtonElement el={e} values={v} {pressable} preview={isPreview} />
{/snippet}

{#snippet spark(e: import('@/lib/designer/panel').SparkEl, wrong: boolean)}
  <SparkElement el={e} {wrong} />
{/snippet}

<PanelBody {panel} {look} {values} {rule} {now} {stale} {input} {context} {preview} {scale} {button} {spark} class={klass} />
