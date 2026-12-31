<script lang="ts">
  /**
   * The two things that stop every sandboxed plugin at once, each with the one way out: a damaged
   * block list (Repair) and a list of installed plugins that does not read (Remove all). The
   * backend asks in a system dialog before either.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Button } from '@/components/ui/button';
  import { pluginsApi } from '@/lib/contract/plugins';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const p = $derived(plugins.list?.packages);
  async function repair() {
    if ((await pluginPackages.run('repair', () => pluginsApi.repairStopList(), 'The block list was not changed.')) === 'done') toast('success', 'The plugin block list is repaired');
  }
  async function removeAll() {
    if ((await pluginPackages.run('remove-all', () => pluginsApi.removeAll(), 'Nothing was removed.')) === 'done') toast('success', 'All sandboxed plugins are removed');
  }
</script>

{#snippet notice(about: string, title: string, text: string, button: string, busyText: string, go: () => void, destructive = false)}
  <div class="border-warning/40 bg-warning/10 grid gap-2 rounded-lg border px-3 py-2.5" role="group" aria-labelledby="{about}-t" data-package-notice={about}>
    <p id="{about}-t" class="flex items-start gap-2 text-[13px] font-medium"><TriangleAlert class="text-warning mt-0.5 size-4 shrink-0" aria-hidden="true" /> {title}</p>
    <p class="max-w-[90ch] text-[12.5px]">{text}</p>
    {#if pluginPackages.errorOf(about)}<p class="text-destructive text-[12.5px]" role="alert">{pluginPackages.errorOf(about)}</p>{/if}
    <div><Button size="sm" variant={destructive ? 'destructive' : 'outline'} class="pointer-coarse:min-h-11" disabled={pluginPackages.busy.has(about)} onclick={go}>{pluginPackages.busy.has(about) ? busyText : button}</Button></div>
  </div>
{/snippet}

{#if pluginPackages.here && p?.stop_list_damaged}
  {@render notice('repair', 'The plugin block list on this PC is damaged', 'It names the plugin versions StarOrg has stopped. Without it no sandboxed plugin runs. Repair downloads a fresh list and puts it in place of the damaged one. What you installed, allowed and saved stays.', 'Repair the block list…', 'Repairing…', () => void repair())}
{/if}
{#if pluginPackages.here && p?.list_unreadable}
  {@render notice('remove-all', 'The list of installed plugins does not read', 'StarOrg Codex cannot tell what you installed and allowed, so no sandboxed plugin runs. You can remove them all and install them again.', 'Remove all sandboxed plugins…', 'Removing…', () => void removeAll(), true)}
{/if}
