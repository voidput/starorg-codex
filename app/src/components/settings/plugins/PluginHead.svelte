<script lang="ts">
  /**
   * A plugin's name, switch and one line: the head of its row in the list and of its own page.
   * Off, that is all there is. On, its state and what it waits for come under it; with the
   * plugin it needs off it is dimmed and says so with a link, and its switch keeps its value.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { Switch } from '@/components/ui/switch';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import RelayPluginRow from '@/components/settings/RelayPluginRow.svelte';
  import { DEVTOOLS_PLUGIN, MCP_PLUGIN, RELAY_PLUGIN, SESSION_ONLY_TEXT, chipOf, missingProvider, pluginAnchor, stateLine } from '@/lib/plugins';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';
  import { cn } from '@/lib/utils';

  let { p, page = false }: { p: PluginInfo; /** On its own page: no link to that page. */ page?: boolean } = $props();

  const gone = $derived(p.state.state === 'unavailable');
  const on = $derived(p.enabled && !gone);
  const needs = $derived(gone ? null : missingProvider(p, plugins.rows));
  const chip = $derived(chipOf(p));
  const line = $derived(plugins.list ? stateLine(p, plugins.list) : null);
  const id = $derived(pluginAnchor(p.id));
</script>

<div class="flex flex-wrap items-center gap-x-3 gap-y-1">
  <label class={cn('flex min-h-11 items-center gap-2.5', needs && 'opacity-65')} for={id}>
    <Switch {id} bind:checked={() => p.enabled || (pluginSwitch.mcpAsk && p.id === MCP_PLUGIN) || (pluginSwitch.devAsk && p.id === DEVTOOLS_PLUGIN), (v) => void pluginSwitch.set(p, v)} disabled={gone || pluginSwitch.busy.has(p.id)} aria-describedby="{id}-about" />
    <span class="font-medium">{p.name}</span>
  </label>
  {#if p.experimental}<span class="text-muted-foreground rounded border px-1.5 text-[11px]">Experimental</span>{/if}
  {#if on && !needs}<ToneBadge tone={chip.tone} label={chip.label} class="ml-auto" />{/if}
  {#if !page && on}<Button size="sm" variant="link" class={cn('px-0 pointer-coarse:min-h-11', needs && 'ml-auto')} aria-label="Settings of {p.name}" onclick={() => void revealSetting('addons', pluginAnchor(p.id))}>Settings <ArrowRight aria-hidden="true" /></Button>{/if}
</div>
<div id="{id}-about" class="grid gap-0.5 text-[12px]">
  <p class="text-muted-foreground">{p.description}</p>
  {#if gone}<p>{line?.text}</p>
  {:else if needs}
    <p>Needs {needs.name}. <Button size="xs" variant="link" class="h-auto p-0 align-baseline" onclick={() => void revealSetting('addons', pluginAnchor(needs.id))}>Open {needs.name} <ArrowRight aria-hidden="true" /></Button></p>
  {:else if on}
    {#if line?.text}<p>{line.text}</p>{/if}
    {#if p.session_only}<p class="text-muted-foreground">{SESSION_ONLY_TEXT}</p>{/if}
  {/if}
</div>
{#if p.id === RELAY_PLUGIN && !gone && !p.enabled}
  <!-- Off, it has one thing to say: that sharing was on before an update. -->
  <RelayPluginRow stamp={JSON.stringify([p.enabled, p.state])} hidden busy={pluginSwitch.busy.has(p.id)} />
{/if}
{#if on && !needs && line?.retry}
  <div><Button size="sm" variant="outline" class="min-h-11" disabled={pluginSwitch.busy.has(p.id)} onclick={() => void pluginSwitch.retry(p)}>Try again</Button></div>
{/if}
