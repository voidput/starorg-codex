<script lang="ts">
  /**
   * Relay settings as a side drawer of the Live telemetry page (SideDrawer.svelte: docked beside
   * the page when wide, over it when narrow; Esc, focus return). Open while `relay.panelOpen`
   * (the "Relay settings" button, a join link accepted in the confirm dialog, Settings → Live
   * telemetry's relay link). On close focus goes back to the "Relay settings" button
   * (`returnTo`).
   */
  import Radio from '@lucide/svelte/icons/radio';
  import RelaySection from '@/components/settings/RelaySection.svelte';
  import SideDrawer from '@/components/telemetry/SideDrawer.svelte';
  import { relay } from '@/lib/stores/relay.svelte';

  let { id, returnTo, reserve = $bindable(0) }: { id: string; returnTo: string; reserve?: number } = $props();
</script>

<SideDrawer {id} title="Relay settings" icon={Radio} open={relay.panelOpen} onclose={() => (relay.panelOpen = false)} {returnTo} bind:reserve>
  <RelaySection />
</SideDrawer>
