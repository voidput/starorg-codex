<script lang="ts">
  /** A wheel menu to try in the editor, in the look the editor shows: its groups open and close, nothing is sent (WheelMenuElement `cockpit-wheel-try`). */
  import { getContext, setContext } from 'svelte';
  import CustomPanel from './CustomPanel.svelte';
  import { BUILTIN_LOOKS, type Look } from '@/lib/designer/look';
  import { PANEL_FORMAT, PANEL_VERSION, type Panel, type WheelMenuEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { el, values }: { el: WheelMenuEl; values: TelemetrySignals | null } = $props();
  setContext('cockpit-wheel-try', true);
  const look = getContext<(() => Look) | undefined>('dz-look');
  const panel = $derived<Panel>({ format: PANEL_FORMAT, version: PANEL_VERSION, name: 'Try', size: { default: [6, 6], min: [4, 4], max: [12, 12] }, elements: [{ ...el, show: undefined, at: [0, 0, 24, 24] }] });
</script>

<div class="h-[280px] w-full max-w-[320px]"><CustomPanel {panel} look={look?.() ?? BUILTIN_LOOKS.hud} sample={values ?? undefined} input="pointer" preview /></div>
