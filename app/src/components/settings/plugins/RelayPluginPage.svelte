<script lang="ts">
  /**
   * The telemetry relay's own settings, under its switch (PluginPage.svelte). Its parts belong to
   * the relay: this only gives them their place and the anchor `tele-relay`.
   */
  import RelayPluginRow from '@/components/settings/RelayPluginRow.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  let { p }: { p: PluginInfo } = $props();
</script>

<div id="tele-relay" class="rounded-lg border px-3 py-3" data-setting-row>
  <RelayPluginRow stamp={JSON.stringify([p.enabled, p.state])} hidden={p.state.state === 'waiting' && p.state.cause.kind === 'provider'} busy={pluginSwitch.busy.has(p.id)} onswitch={(on) => void pluginSwitch.set(p, on)} />
</div>
