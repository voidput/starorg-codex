<script lang="ts">
  /**
   * One plugin alone (Settings > Add-ons > Plugins > it): its switch and one line while it is off;
   * while it is on, its state and its own settings as closed sections, the one that needs something
   * open. A plugin with no settings of its own still shows what it may do.
   */
  import * as Card from '@/components/ui/card';
  import { Skeleton } from '@/components/ui/skeleton';
  import PluginHead from './PluginHead.svelte';
  import PluginSection from './PluginSection.svelte';
  import PluginOptions from './PluginOptions.svelte';
  import PackagePluginPage from './PackagePluginPage.svelte';
  import TelemetryPluginPage from './TelemetryPluginPage.svelte';
  import BridgePluginPage from './BridgePluginPage.svelte';
  import McpDesignDrafts from '@/components/settings/McpDesignDrafts.svelte';
  import McpPluginPage from './McpPluginPage.svelte';
  import RelayPluginPage from './RelayPluginPage.svelte';
  import VirpilPluginPage from './VirpilPluginPage.svelte';
  import DevtoolsPluginPage from './DevtoolsPluginPage.svelte';
  import JoysticksPluginPage from './JoysticksPluginPage.svelte';
  import NavPluginPage from './NavPluginPage.svelte';
  import TradeLogPluginPage from './TradeLogPluginPage.svelte';
  import DumpersPluginPage from './DumpersPluginPage.svelte';
  import SettingsBackupPluginPage from './SettingsBackupPluginPage.svelte';
  import { BRIDGE_PLUGIN, DEVTOOLS_PLUGIN, DUMPERS_PLUGIN, JOYSTICKS_PLUGIN, MCP_PLUGIN, NAV_PLUGIN, RELAY_PLUGIN, SETTINGS_BACKUP_PLUGIN, TELEMETRY_PLUGIN, TRADE_LOG_PLUGIN, VIRPIL_PLUGIN, grantText, holdsText, optionsSummary, refsText } from '@/lib/plugins';
  import { packageReady } from '@/lib/pluginPackages';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  let { id }: { id: string } = $props();

  const p = $derived(plugins.rows.find((x) => x.id === id));
  /** Until it is on: its Connection section turns it on, not the switch. */
  const settingUp = $derived(pluginSwitch.settingUp === id && !p?.enabled);
  const on = $derived(!!p && p.enabled && p.state.state !== 'unavailable' && packageReady(p));
  const refs = $derived(p ? [refsText('Needs', p.requires), refsText('Used by', p.used_by)].filter(Boolean).join(' · ') : '');
  const holds = $derived(p && plugins.list ? holdsText(p, plugins.list) : null);
</script>

{#if !p}
  {#if plugins.list || plugins.failed}<p class="text-muted-foreground text-[13px]" role="status">{plugins.error ?? 'This plugin is not in this version.'}</p>{:else}<Skeleton class="h-24 w-full" />{/if}
{:else}
  <Card.Root>
    <Card.Content class="grid gap-1" data-plugin={p.id}>
      <PluginHead {p} page />
      {#if pluginSwitch.error}<p class="text-destructive text-[12px]" role="alert">{pluginSwitch.error}</p>{/if}
      {#if settingUp && !p.enabled}<p class="text-[12.5px]" role="status">Choose below what it reads and the channel: that turns it on.</p>{/if}
    </Card.Content>
  </Card.Root>
  {#if id === MCP_PLUGIN && p.state.state !== 'unavailable'}<McpDesignDrafts />{/if}
  {#if p.package && p.state.state !== 'unavailable'}<PackagePluginPage {p} />
  {:else if on || settingUp}
    <div class="grid gap-2">
      {#if id === TELEMETRY_PLUGIN}<TelemetryPluginPage {p} {settingUp} />
      {:else if id === BRIDGE_PLUGIN}<BridgePluginPage />
      {:else if id === MCP_PLUGIN}<McpPluginPage {p} />
      {:else if id === RELAY_PLUGIN}<RelayPluginPage />
      {:else if id === VIRPIL_PLUGIN}<VirpilPluginPage />
      {:else if id === JOYSTICKS_PLUGIN}<JoysticksPluginPage />
      {:else if id === NAV_PLUGIN}<NavPluginPage />
      {:else if id === TRADE_LOG_PLUGIN}<TradeLogPluginPage />
      {:else if id === SETTINGS_BACKUP_PLUGIN}<SettingsBackupPluginPage />
      {:else if id === DEVTOOLS_PLUGIN}<DevtoolsPluginPage />
      {:else if id === DUMPERS_PLUGIN}<DumpersPluginPage />{/if}
      {#if on && Array.isArray(p.options) && p.options.length}
        <PluginSection title="Options" summary={optionsSummary(p.options)} open>
          <PluginOptions {p} />
        </PluginSection>
      {/if}
      {#if on}
        <PluginSection title="What it may do" summary="{p.tier} · version {p.version}">
          <div class="text-muted-foreground grid gap-1.5 text-[12px]">
            {#if refs}<p>{refs}</p>{/if}
            {#if holds}<p>{holds}</p>{/if}
            {#if p.grants.length}
              <p>While its switch is on, it may:</p>
              <ul class="list-disc pl-4">
                {#each p.grants as g (g.capability + g.scope)}<li>{grantText(g)}</li>{/each}
              </ul>
            {/if}
            <p>Id <span class="mono">{p.id}</span> · {p.tier} · version {p.version}</p>
          </div>
        </PluginSection>
      {/if}
    </div>
  {/if}
{/if}
