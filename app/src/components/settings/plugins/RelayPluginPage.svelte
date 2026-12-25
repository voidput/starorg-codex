<script lang="ts">
  /**
   * The telemetry relay's own settings, under its switch: the relay's one component, the same as on
   * Cockpit > Sharing > Team relay, at the anchor `tele-relay`.
   */
  import RelayPanel from '@/components/telemetry/RelayPanel.svelte';
</script>

<div id="tele-relay" class="rounded-lg border px-3 py-3" data-setting-row><RelayPanel /></div>
