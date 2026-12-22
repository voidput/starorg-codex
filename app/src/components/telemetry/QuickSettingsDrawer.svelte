<script lang="ts">
  /**
   * Telemetry settings as a side drawer of the Live telemetry page (SideDrawer.svelte), with the
   * few settings people change while playing (QuickSettingsPanel.svelte). Open while
   * `telePanels.quickOpen` (the "Telemetry settings" button in the status strip).
   */
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import SideDrawer from '@/components/telemetry/SideDrawer.svelte';
  import QuickSettingsPanel from '@/components/telemetry/QuickSettingsPanel.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';

  let { id, returnTo, reserve = $bindable(0) }: { id: string; returnTo: string; reserve?: number } = $props();
</script>

<SideDrawer {id} title="Telemetry settings" icon={SlidersHorizontal} open={telePanels.quickOpen} onclose={() => (telePanels.quickOpen = false)} {returnTo} bind:reserve>
  <QuickSettingsPanel />
</SideDrawer>
