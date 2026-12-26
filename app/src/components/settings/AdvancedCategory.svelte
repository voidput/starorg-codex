<script lang="ts">
  /**
   * Settings > Advanced: the command line (its developer commands while Developer tools is on).
   * Developer tools (Developer mode in 1.x) and the local MCP server are plugins, under Add-ons.
   */
  import * as Card from '@/components/ui/card';
  import PluginPointer from '@/components/settings/plugins/PluginPointer.svelte';
  import { DEVTOOLS_PLUGIN, MCP_PLUGIN } from '@/lib/plugins';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import { app } from '@/lib/stores/app.svelte';

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  let cliOpen = $state(false);
</script>

{#if app.settings}
  {@const dev = app.settings.advanced.developer_mode}
  <div id="advanced" class="scroll-mt-4"><PluginPointer plugin={DEVTOOLS_PLUGIN} name="Developer tools" /></div>
  <PluginPointer plugin={MCP_PLUGIN} name="Local MCP server" />

  <Card.Root id="cli">
    <Card.Header>
      <Card.Title tabindex={-1} class={titleCls}>Command line</Card.Title>
      <Card.Description>Everything the app does is also a command; scripts and launch hooks use it.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-2">
      <DetailsToggle controls="cli-commands" label="Show commands" bind:open={cliOpen} />
      <DetailsPanel id="cli-commands" open={cliOpen} class="border-l-0 bg-transparent px-0 py-0">
        <pre class="mono bg-background/60 text-foreground overflow-x-auto rounded-md border p-3 text-[12px] leading-relaxed">starorg-codex status --json
starorg-codex apply --channel LIVE
starorg-codex apply --all --if-stale --timeout 20
starorg-codex remove --channel LIVE
starorg-codex blueprints import owned-blueprints.json --character NAME --dry-run
starorg-codex blueprints reimport --character NAME --replace --dry-run
starorg-codex blueprints rescan --channel LIVE --dry-run
{#if dev}starorg-codex dev types --channel LIVE
starorg-codex dev record &lt;guid|path|name&gt; --channel LIVE
starorg-codex dev extract "Data/Libs/Config/*.xml" --out DIR --convert
starorg-codex dev export-model AEGS_Javelin --preset print --out javelin.glb
starorg-codex dev export-sounds AEGS_Gladius --out DIR
{/if}starorg-codex sync status    # StarOrg environment and what to sync
starorg-codex sync set --import-game-log off
starorg-codex doctor
starorg-codex mcp            # experimental: MCP server on stdio</pre>
        <p>Exit codes: 0 done, 5 applied with warnings, other values an error named in the output. Before uninstalling, run <span class="mono">starorg-codex remove --all</span> to put stock text back.</p>
      </DetailsPanel>
    </Card.Content>
  </Card.Root>
{/if}
