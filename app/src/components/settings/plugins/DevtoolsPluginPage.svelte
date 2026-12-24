<script lang="ts">
  /**
   * Developer tools' own settings (its switch is Developer mode's): the asset cache and the
   * memory limit its workers and the MCP server's are held to, then where its other settings
   * show while it is on. Its options (model and sound exports) are the Options section below.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import PluginSection from './PluginSection.svelte';
  import AssetCacheRow from '@/components/settings/AssetCacheRow.svelte';
  import MemoryLimitRow from '@/components/settings/MemoryLimitRow.svelte';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';

  /** Settings that stay where they belong and show only while it is on. */
  const ELSEWHERE = [
    { label: 'Download published LIVE builds for Diff', where: 'Online and privacy › Downloads', cat: 'online', anchor: 'net-dumps' },
    { label: 'StarOrg Tools environment', where: 'Online and privacy › StarOrg Tools', cat: 'online', anchor: 'starorg-env' },
    { label: 'Clear asset cache', where: 'Storage and help › Storage', cat: 'storage', anchor: 'set-clear-assets' },
    { label: 'Developer commands', where: 'Advanced › Command line', cat: 'advanced', anchor: 'cli' },
  ] as const;
</script>

<PluginSection id="devtools-workers" title="Workers" summary="Asset cache and memory limit" open>
  <div class="grid gap-2">
    <div id="asset-cache" class="scroll-mt-4" data-setting-row><AssetCacheRow /></div>
    <div id="memory-limit" class="scroll-mt-4" data-setting-row><MemoryLimitRow /></div>
  </div>
</PluginSection>
<PluginSection id="devtools-elsewhere" title="Elsewhere" summary="{ELSEWHERE.length} settings on other pages">
  <ul class="grid gap-1 text-[12.5px]">
    {#each ELSEWHERE as e (e.anchor)}
      <li>
        {e.label} <span class="text-muted-foreground">({e.where})</span>
        <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => void revealSetting(e.cat, e.anchor)} aria-label="Open {e.label}"><ArrowRight aria-hidden="true" /></Button>
      </li>
    {/each}
  </ul>
  {#if !app.settings}<p class="text-muted-foreground text-[12px]">Reading settings…</p>{/if}
</PluginSection>
