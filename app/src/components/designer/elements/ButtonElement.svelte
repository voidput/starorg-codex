<script lang="ts">
  /**
   * `button`: the existing stateful ActionButton behind the existing gate (lib/stores/controls:
   * Allow game actions, the Rust gate behind `telemetry_trigger`, dangerous actions ask every
   * time). No new way to press. The label is the panel's words; the real action is the button's
   * tooltip and its caption says it when the label differs. On a view-only screen (an overlay, a
   * monitor out of reach, the designer's canvas) it is drawn as its state lamp and presses
   * nothing.
   */
  import { isRelabelled, type ButtonEl } from '@/lib/designer/panel';
  import { signalDef } from '@/lib/designer/signals';
  import { readSignal, toneFor, type Reading } from '@/lib/designer/values';
  import { humanName } from '@/lib/telemetry';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { controls } from '@/lib/stores/controls.svelte';
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import LampFace from './LampFace.svelte';
  import PanelIcon, { iconOf } from './PanelIcon.svelte';

  let { el, values, pressable, preview = false }: { el: ButtonEl; values: TelemetrySignals | null; pressable: boolean; preview?: boolean } = $props();
  const def = $derived(el.state ? signalDef(el.state) : undefined);
  const r = $derived<Reading>(el.state ? readSignal(values, el.state) : { t: 'na' });
  const real = $derived(humanName(el.action));
  const label = $derived(el.label ?? real);
  const relabelled = $derived(isRelabelled(el.label, el.action));
  // Hold the control states only while a pressable button is drawn.
  $effect(() => {
    if (!pressable || preview) return;
    return controls.hold();
  });
</script>

<div class="cp-button" data-view={pressable ? undefined : ''} style:--n={label.length + (preview && r.t === 'state' ? r.key.length + 3 : 0)}>
  {#if preview}
    <!-- A drawing of the button (the designer's previews): its look, never pressable, no control states read. -->
    <span class="cp-ab relative inline-flex min-w-0 items-stretch" aria-hidden="true"><span class="ab-btn relative grid min-w-0 flex-1 content-center justify-items-center rounded-xl border text-center text-[14px] font-medium"><span class="ab-text flex items-center gap-1">{#if el.icon}<PanelIcon name={el.icon} class="cp-icon" />{/if}<span>{label}{r.t === 'state' ? ` · ${r.key}` : ''}</span></span></span></span>
    <span class="cp-sr">{label}: {real}, preview</span>
  {:else if pressable}
    {#if relabelled}<span class="cp-label cp-button-real" title={el.action}>{label} → {real}</span>{/if}
    <ActionButton cell={{ kind: 'one', action: el.action }} size="bar" text={label} icon={iconOf(el.icon)} class="cp-ab" />
  {:else}
    <LampFace label={label} icon={el.icon} {r} {def} tone={toneFor(r, undefined, def)} />
    <span class="cp-sr">{real}, view only</span>
  {/if}
</div>
