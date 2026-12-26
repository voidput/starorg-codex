<script lang="ts">
  /** "N developer settings hidden here. Developer tools": shown in a category while the Developer tools plugin is off. */
  import Wrench from '@lucide/svelte/icons/wrench';
  import { app } from '@/lib/stores/app.svelte';
  import { hiddenDevCount, hiddenDevText, type SettingsCat } from '@/lib/settings';
  import { settingsNav } from '@/lib/settingsNav.svelte';
  import { DEVTOOLS_PLUGIN } from '@/lib/plugins';
  import { cn } from '@/lib/utils';

  let { cat, class: className = '' }: { cat: SettingsCat; class?: string } = $props();
  const n = $derived(hiddenDevCount(cat, app.settings?.advanced.developer_mode ?? false));
</script>

{#if n > 0}
  <p class={cn('text-muted-foreground flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs', className)}>
    <Wrench class="size-3.5 shrink-0" aria-hidden="true" />
    <span>{hiddenDevText(n)}</span>
    <button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm underline underline-offset-2 outline-none focus-visible:ring-2" onclick={() => settingsNav.openPlugin(DEVTOOLS_PLUGIN)}>Developer tools</button>
  </p>
{/if}
