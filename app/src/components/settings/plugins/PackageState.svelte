<script lang="ts">
  /**
   * What a plugin's package is and what to do about it (lib/pluginpackage.ts): not installed,
   * stopped by StarOrg, held, an update, not published. Under its name in the Plugins list and on
   * its page (PluginHead.svelte), and in place of the relay's page while it cannot run
   * (RelayPanel.svelte): the same text and the same buttons everywhere. Its questions are in
   * PackageDialogs.svelte. A stopped plugin has no button that gets round the stop.
   */
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { Button } from '@/components/ui/button';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { openLink } from '@/lib/links';
  import { PACKAGE_ACTION, packageView, tierText, type PackageAction } from '@/lib/pluginpackage';
  import { RELAY_PLUGIN } from '@/lib/plugins';
  import { FORGET_SAVED_LABEL, LEFT_IN_KEYRING } from '@/lib/relayslot';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { relaySlot } from '@/lib/stores/relaySlot.svelte';

  /** `install`: its own Install button (the row has it in place of the switch). `brief`: a row of the list, without what belongs on its page. */
  let { p, install = false, brief = false }: { p: PluginInfo; install?: boolean; brief?: boolean } = $props();

  const v = $derived(p.package ? packageView(p.package, plugins.list?.packages) : null);
  const installed = $derived(!!p.package?.installed);
  const actions = $derived((v?.actions ?? []).filter((a) => (a !== 'install' || install) && !(brief && a === 'remove' && p.package?.state === 'ready')));
  const mine = $derived(p.id === RELAY_PLUGIN);
  const forget = $derived(mine && (relaySlot.leftInKeyring || (relaySlot.savedSignIn && !(brief && installed))));
  const tones = { muted: 'text-muted-foreground', warning: 'text-warning', destructive: 'text-destructive' } as const;

  const run: Record<PackageAction, () => void> = {
    install: () => void pluginPackages.start(p.id),
    update: () => void pluginPackages.start(p.id),
    remove: () => pluginPackages.askRemove(p),
    why_stopped: () => void openLink('plugin-blocks'),
    repair_list: () => void pluginPackages.repairStopList(),
    remove_all: () => void pluginPackages.removeAll(),
  };
</script>

{#if v}
  <div class="grid gap-1 text-[12px] [overflow-wrap:anywhere]" data-plugin-package={p.package?.state}>
    {#if installed}<p class="text-muted-foreground">{tierText(p)}</p>{/if}
    {#if v.text}<p class={tones[v.tone]} role="status">{v.text}</p>{/if}
    {#each v.notes as n (n.text)}<p class={tones[n.tone]}>{n.text}</p>{/each}
    {#if mine && relaySlot.leftInKeyring}<p class="text-warning">{LEFT_IN_KEYRING}</p>{/if}
    {#if actions.length || forget}
      <div class="flex flex-wrap gap-2 pt-0.5">
        {#each actions as a (a)}
          {#if a === 'why_stopped'}
            <Button size="sm" variant="link" class="min-h-11 px-0" onclick={run[a]}>{PACKAGE_ACTION[a]} <ExternalLink aria-hidden="true" /></Button>
          {:else}
            <Button size="sm" variant={a === 'install' || a === 'update' ? 'default' : 'outline'} class="min-h-11" disabled={pluginPackages.busy} aria-label={['install', 'update', 'remove'].includes(a) ? `${PACKAGE_ACTION[a]} ${p.name}` : undefined} onclick={run[a]}>{PACKAGE_ACTION[a]}</Button>
          {/if}
        {/each}
        {#if forget}<Button size="sm" variant="outline" class="min-h-11" disabled={relaySlot.busy} onclick={() => ((relaySlot.error = null), (relaySlot.forgetting = true))}>{FORGET_SAVED_LABEL}</Button>{/if}
      </div>
    {/if}
    {#if pluginPackages.error && !pluginPackages.removing}<p class="text-destructive" role="alert">{pluginPackages.error}</p>{/if}
  </div>
{/if}
