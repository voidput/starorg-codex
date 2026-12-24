<script lang="ts">
  /**
   * `button`: the existing stateful ActionButton behind the existing gate (lib/stores/controls:
   * Allow game actions, the Rust gate behind `telemetry_trigger`, dangerous actions ask every
   * time). No new way to press. The label is the panel's words; the real action is the button's
   * tooltip and its caption says it when the label differs. On a view-only screen (an overlay, a
   * monitor out of reach, the designer's canvas) it is drawn as its state lamp and presses
   * nothing.
   */
  import type { ButtonEl } from '@/lib/designer/panel';
  import { signalDef } from '@/lib/designer/signals';
  import { readSignal, toneFor, type Reading } from '@/lib/designer/values';
  import { humanName } from '@/lib/telemetry';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { controls } from '@/lib/stores/controls.svelte';
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import LampFace from './LampFace.svelte';

  let { el, values, pressable }: { el: ButtonEl; values: TelemetrySignals | null; pressable: boolean } = $props();
  const def = $derived(el.state ? signalDef(el.state) : undefined);
  const r = $derived<Reading>(el.state ? readSignal(values, el.state) : { t: 'na' });
  const real = $derived(humanName(el.action));
  const label = $derived(el.label ?? real);
  const norm = (s: string) => s.toLowerCase().replace(/[\s_.\-·:]+/g, '');
  const relabelled = $derived(!!el.label && norm(el.label) !== norm(real) && norm(el.label) !== norm(el.action));
  // Hold the control states only while a pressable button is drawn.
  $effect(() => {
    if (!pressable) return;
    return controls.hold();
  });
</script>

<div class="cp-button" data-view={pressable ? undefined : ''}>
  {#if pressable}
    {#if relabelled}<span class="cp-label cp-button-real" title={el.action}>{label} → {real}</span>{/if}
    <ActionButton cell={{ kind: 'one', action: el.action }} size="bar" text={label} class="cp-ab" />
  {:else}
    <LampFace label={label} icon={el.icon} {r} {def} tone={toneFor(r, undefined, def)} />
    <span class="cp-sr">{real}, view only</span>
  {/if}
</div>
