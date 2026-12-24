<script lang="ts">
  /**
   * Settings > LAN view and overlay: the two ways of showing the live data that are not plugins.
   * - LAN view (card `lan-view`): LanSection, in every shipped build (hidden in a build without
   *   LAN view: `lan_status` not available).
   * - Stream overlay (card `stream-overlay`): OverlaySection, in every shipped build ("Not part
   *   of this build" in one without it).
   * The same components as on Cockpit > Sharing (one card each, no copies). Live telemetry, the
   * bridge and the relay are plugins with pages of their own under Add-ons.
   */
  import LanSection from '@/components/settings/LanSection.svelte';
  import OverlaySection from '@/components/settings/OverlaySection.svelte';
  import PluginPointer from '@/components/settings/plugins/PluginPointer.svelte';
  import { TELEMETRY_PLUGIN } from '@/lib/plugins';
  import { lan } from '@/lib/stores/lan.svelte';

  lan.ensure();
</script>

{#if lan.available}
  <LanSection />
{/if}

<OverlaySection />
<PluginPointer plugin={TELEMETRY_PLUGIN} name="Live telemetry" />
