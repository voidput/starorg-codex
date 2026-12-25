<script lang="ts">
  /**
   * The local MCP server's own settings, under its switch: its address, token and how to connect
   * (McpPluginRow.svelte, at the anchor `mcp-server`), then the memory limit of its workers as a
   * closed section (the same control as in Advanced, which shows it with Developer mode only).
   */
  import MemoryLimitRow from '@/components/settings/MemoryLimitRow.svelte';
  import PluginSection from './PluginSection.svelte';
  import { limitText } from '@/lib/memory';
  import { memory } from '@/lib/stores/memory.svelte';
  import McpPluginRow from '@/components/settings/McpPluginRow.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { MCP_ROW } from '@/lib/plugins';

  let { p }: { p: PluginInfo } = $props();
</script>

<div id={MCP_ROW} class="scroll-mt-4 rounded-lg border px-3 py-3" data-setting-row>
  <McpPluginRow stamp={JSON.stringify([p.enabled, p.state])} />
</div>
<PluginSection title="Memory limit" summary={memory.status ? `${limitText(memory.status.limit_gb)} for each job` : ''}><MemoryLimitRow bare /></PluginSection>
