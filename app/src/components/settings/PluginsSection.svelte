<script lang="ts">
  /**
   * Settings > Add-ons > Plugins (docs/plans/specs/v2-plugin-host.md, section 10): every plugin
   * with its switch and one line, in two groups (the app's own, then the ones that work with
   * someone else's service or hardware: the host's `party`), each under the one it needs in its
   * group (from the host's own `requires`).
   * Its settings are on its own page (plugins/PluginPage.svelte), a branch in the rail. Hidden
   * when there is no plugin and no error. "Show activity" opens the audit list (ids and counts only).
   */
  import * as Card from '@/components/ui/card';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import PluginHead from '@/components/settings/plugins/PluginHead.svelte';
  import { pluginsApi, type PluginAudit } from '@/lib/contract/plugins';
  import { auditKindText, cardShown, pluginGroups, pluginsSummary, type PluginNode } from '@/lib/plugins';
  import { Button } from '@/components/ui/button';
  import { PACKAGE_ACTION, packageView } from '@/lib/pluginpackage';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  void plugins.ensure();
  let activityOpen = $state(false);
  let audit = $state<PluginAudit | null>(null);

  async function loadAudit() {
    try {
      audit = await pluginsApi.audit();
    } catch {
      audit = null;
    }
  }
  // Read when it is opened, and again with each list change while open.
  $effect(() => {
    void plugins.list;
    if (activityOpen) void loadAudit();
  });

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  const groups = $derived(pluginGroups(plugins.rows));
  const packages = $derived(plugins.list?.packages);
  /** The repair is on each stopped row too; here for when no row shows it. */
  const repair = $derived(!!packages?.stop_list_damaged && !plugins.rows.some((p) => p.package && packageView(p.package, packages).actions.includes('repair_list')));
  const error = $derived(pluginSwitch.error ?? (plugins.list ? null : plugins.error));
</script>

{#snippet rows(nodes: PluginNode[], label: string)}
  <ul class="grid gap-2" aria-label={label}>
    {#each nodes as n (n.plugin.id)}
      <li class="grid gap-2">
        <div class="grid gap-1 rounded-md border px-3 py-1.5" data-plugin={n.plugin.id}><PluginHead p={n.plugin} /></div>
        {#if n.kids.length}<div class="border-l pl-3 sm:ml-3">{@render rows(n.kids, `Plugins that need ${n.plugin.name}`)}</div>{/if}
      </li>
    {/each}
  </ul>
{/snippet}

{#if cardShown(plugins.list) || error}
  <Card.Root id="plugins">
    <Card.Header>
      <Card.Title tabindex={-1} class={titleCls}>Plugins</Card.Title>
      <Card.Description>What runs inside the app. A plugin that is off leaves nothing in the rest of the app but a way back here.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3">
      {#if plugins.list?.error}
        <p class="text-destructive text-[12px]" role="alert">Plugins are off: {plugins.list.error}</p>
      {:else}
        {#each groups as g (g.party)}
          <section class="grid gap-2" aria-labelledby="plugins-group-{g.party}" data-plugin-group={g.party}>
            <h3 id="plugins-group-{g.party}" class="flex flex-wrap items-baseline gap-x-2 text-[13px] font-medium">
              {g.title}
              <span class="text-muted-foreground text-[12px] font-normal">{pluginsSummary(g.rows)}</span>
            </h3>
            {@render rows(g.tree, g.title)}
          </section>
        {/each}
      {/if}
      {#if packages && (packages.from_file || repair)}
        <div class="flex flex-wrap items-center gap-2" data-plugin-files>
          {#if packages.from_file}<Button size="sm" variant="outline" class="min-h-11" disabled={pluginPackages.busy} onclick={() => void pluginPackages.fromFile()}>Install from a file…</Button>{/if}
          {#if repair}<Button size="sm" variant="outline" class="min-h-11" disabled={pluginPackages.busy} onclick={() => void pluginPackages.repairStopList()}>{PACKAGE_ACTION.repair_list}</Button>{/if}
        </div>
        {#if pluginPackages.error}<p class="text-destructive text-[12px]" role="alert">{pluginPackages.error}</p>{/if}
      {/if}
      {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
      <DetailsToggle controls="plugins-activity" label="Show activity" class="min-h-11" bind:open={activityOpen} />
      <DetailsPanel id="plugins-activity" open={activityOpen}>
        {#if audit && audit.entries.length}
          <table class="w-full text-left text-[12px]">
            <caption class="sr-only">Plugin activity in this run of the app, oldest first</caption>
            <thead><tr><th scope="col">Time (UTC)</th><th scope="col">Plugin</th><th scope="col">What happened</th><th scope="col">Count</th></tr></thead>
            <tbody>
              {#each audit.entries as e, i (i)}
                <tr><td class="mono">{e.at}</td><td class="mono">{e.plugin}</td><td>{auditKindText(e.kind)} <span class="mono">{e.what}</span></td><td>{e.count}</td></tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p>Nothing yet in this run of the app.</p>
        {/if}
      </DetailsPanel>
    </Card.Content>
  </Card.Root>
{/if}
