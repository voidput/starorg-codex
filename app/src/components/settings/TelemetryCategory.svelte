<script lang="ts">
  /**
   * Settings > LAN view: the one way of showing the live data that is not a plugin and is a
   * setting of this PC (card `lan-view`: LanSection, in every shipped build; hidden in a build
   * without it). The same component as on Cockpit > Sharing. The stream overlay has a page of its
   * own in the sidebar; Live telemetry, the bridge and the relay are plugins under Add-ons.
   */
  import LanSection from '@/components/settings/LanSection.svelte';
  import PluginPointer from '@/components/settings/plugins/PluginPointer.svelte';
  import { TELEMETRY_PLUGIN } from '@/lib/plugins';
  import { lan } from '@/lib/stores/lan.svelte';

  lan.ensure();
</script>

{#if lan.available}
  <LanSection />
{/if}

<PluginPointer plugin={TELEMETRY_PLUGIN} name="Live telemetry" />
