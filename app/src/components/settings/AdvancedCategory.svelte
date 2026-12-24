<script lang="ts">
  /**
   * Settings > Advanced: Developer mode (with it on: asset cache and memory limit), Plugins (the
   * list of built-in plugins, PluginsSection.svelte), Experimental
   * (local MCP server, Live telemetry, notifications, telemetry bridge) and the command line.
   */
  import * as Card from '@/components/ui/card';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import AssetCacheRow from '@/components/settings/AssetCacheRow.svelte';
  import MemoryLimitRow from '@/components/settings/MemoryLimitRow.svelte';
  import MemoryWarningDialog from '@/components/settings/MemoryWarningDialog.svelte';
  import McpCard from '@/components/settings/McpCard.svelte';
  import PluginsSection from '@/components/settings/PluginsSection.svelte';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import { patchSettings } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  /** Turning Developer mode on asks first: its workers can use several GB (addendum 7.18). */
  let devWarning = $state(false);
  let cliOpen = $state(false);
  async function devModeOn() {
    if (!(await patchSettings((x) => (x.advanced.developer_mode = true)))) throw new Error('Developer mode was not turned on; see the message above.');
  }
</script>

{#if app.settings}
  {@const dev = app.settings.advanced.developer_mode}
  <Card.Root id="advanced">
    <Card.Header><Card.Title tabindex={-1} class={titleCls}>Developer mode</Card.Title></Card.Header>
    <Card.Content class="grid gap-2">
      <SwitchRow
        id="dev-mode"
        label="Developer mode"
        hint="Adds Explorer, Datasets, Diff and Files to the sidebar, and shows developer settings."
        checked={dev || devWarning}
        onchange={(v) => (v ? (devWarning = true) : patchSettings((x) => (x.advanced.developer_mode = false)))}
      >
        {#snippet details()}
          <p>Tools to browse the game's data records and compare datasets. Read only. Its workers can use several GB of RAM (about 0.5 to 1 GB open, model exports up to 11 GB), each held to the memory limit.</p>
          <p>Explorer is Alt+9 and Settings moves to Alt+0; Ctrl+K has "Find record…".</p>
        {/snippet}
      </SwitchRow>
      <MemoryWarningDialog bind:open={devWarning} what="dev" onconfirm={devModeOn} />
      {#if dev}
        <div id="asset-cache" data-setting-row><AssetCacheRow /></div>
        <div id="memory-limit" data-setting-row><MemoryLimitRow /></div>
      {:else}
        <p class="text-muted-foreground text-xs">With Developer mode on, this page also shows the asset cache, the memory limit, published LIVE builds for Diff and the StarOrg Tools environment.</p>
      {/if}
    </Card.Content>
  </Card.Root>

  <PluginsSection />

  <McpCard />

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
