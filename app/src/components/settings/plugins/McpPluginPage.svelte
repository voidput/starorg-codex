<script lang="ts">
  /** The local MCP server's own settings, under its switch: its connection, token and client configs (McpPluginRow.svelte), at the anchor `mcp-server`. */
  import McpPluginRow from '@/components/settings/McpPluginRow.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { MCP_ROW } from '@/lib/plugins';

  let { p }: { p: PluginInfo } = $props();
</script>

<div id={MCP_ROW} class="scroll-mt-4 rounded-lg border px-3 py-3" data-setting-row>
  <McpPluginRow stamp={JSON.stringify([p.enabled, p.state])} />
</div>
