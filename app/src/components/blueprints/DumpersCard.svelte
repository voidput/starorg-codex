<script lang="ts">
  /**
   * Blueprints > Dumper's Repo, under StarOrg Tools, shown only while the Dumper's Repo plugin is
   * on (BlueprintsScreen): its status, Sync now and the last result, and the way to its page in
   * Settings, where the key is. The state is the plugin page's (lib/stores/dumpers.svelte.ts).
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Upload from '@lucide/svelte/icons/upload';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { DUMPERS_PRIVACY, dumpersReportText, dumpersStatusText } from '@/lib/dumpers';
  import { fmtDateTime } from '@/lib/format';
  import { DUMPERS_PLUGIN, pluginAnchor } from '@/lib/plugins';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { dumpers } from '@/lib/stores/dumpers.svelte';
  import { cn } from '@/lib/utils';

  void dumpers.load();
  const s = $derived(dumpers.status);
  const r = $derived(dumpers.report);
</script>

<Card.Header>
  <Card.Title>Dumper's Repo</Card.Title>
  <Card.Description>Marks the blueprints you own on LIVE as acquired on dumpers-repo.com, a community site not run by StarOrg.</Card.Description>
</Card.Header>
<Card.Content class="grid gap-3">
  <p class="text-muted-foreground text-[12px]" role="status">{dumpersStatusText(s, fmtDateTime)}.</p>
  <div class="flex flex-wrap items-center gap-2">
    <Button size="sm" variant="outline" disabled={dumpers.syncing || !s?.key_set} onclick={() => dumpers.syncNow()}><Upload class={cn(dumpers.syncing && 'animate-pulse')} aria-hidden="true" /> {dumpers.syncing ? 'Uploading…' : 'Sync now'}</Button>
    <Button size="sm" variant="link" class="h-auto p-0 pointer-coarse:min-h-11" onclick={() => void revealSetting('addons', pluginAnchor(DUMPERS_PLUGIN))}>{s?.key_set ? "Dumper's Repo settings" : 'Save your key in Settings'} <ArrowRight aria-hidden="true" /></Button>
  </div>
  {#if r}
    <div class="rounded-md border p-3 text-[12px]" aria-live="polite">
      Last result: {dumpersReportText(r)}.{#if r.ambiguous.length + r.unknown.length > 0}
        Mark these on the site yourself: <span class="select-all">{[...r.ambiguous, ...r.unknown].join(', ')}</span>.{/if}
    </div>
  {/if}
  <p class="text-muted-foreground text-[12px]">{DUMPERS_PRIVACY}</p>
</Card.Content>
