<script lang="ts">
  /**
   * Settings > Storage and help: what the app keeps on this PC per area (game data cache, WHERE TO GET
   * datasets, UEX, asset exports, temporary folders, backups), the cache folder's cap
   * (least recently used goes first above it), "Clear asset cache" (refused while an asset
   * job runs) and the live telemetry session history's own Clear. Sizes are measured on the
   * Rust side, off the UI thread.
   */
  import { onMount } from 'svelte';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Trash from '@lucide/svelte/icons/trash-2';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import PathText from '@/components/common/PathText.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import type { StorageStatus } from '@/lib/contract/types';
  import { AREA_HINTS, areaText, backupRule, capPercent, capText, sizeText } from '@/lib/storage';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { AREA_ONE, DEV_AREAS } from '@/lib/settings';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import DevBadge from '@/components/settings/DevBadge.svelte';

  /** Bound by the screen, which shows the total in the category list. */
  let { s = $bindable(null) }: { s?: StorageStatus | null } = $props();
  let busy = $state(false);
  let more = $state(false);
  const dev = $derived(app.settings?.advanced.developer_mode ?? false);

  /** `again`: "Measure again" walks the folders now; otherwise sizes kept from earlier serve. */
  async function load(again = false) {
    busy = true;
    try {
      s = await (again ? api.storageMeasure() : api.storageStatus());
    } catch (e) {
      toast('error', 'Reading storage sizes failed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function clearAssets() {
    busy = true;
    try {
      s = await api.storageClearAssets();
      toast('success', 'Asset cache cleared', null);
    } catch (e) {
      toast('error', 'Clearing the asset cache failed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function clearSessions() {
    busy = true;
    try {
      // The Sessions panel shows the same list: it empties too.
      telemetry.takeSessions(await telemetryApi.clearSessions());
      s = await api.storageMeasure();
      toast('success', 'Session history cleared', null);
    } catch (e) {
      toast('error', 'Clearing the session history failed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function clearMissions() {
    busy = true;
    try {
      await telemetryApi.clearMissionHistory();
      s = await api.storageMeasure();
      toast('success', 'Mission history cleared', null);
    } catch (e) {
      toast('error', 'Clearing the mission history failed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  onMount(() => {
    if (!s) void load();
  });
  const assets = $derived(s?.areas.find((a) => a.id === 'asset-exports') ?? null);
  const pct = $derived(s ? capPercent(s) : 0);
  const areas = $derived((Array.isArray(s?.areas) ? s.areas : []).filter((a) => dev || !DEV_AREAS.includes(a.id)));
</script>

<Card.Root id="storage">
  <Card.Header>
    <Card.Title tabindex={-1} class="focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2">Storage</Card.Title>
    <Card.Description>What the app keeps on this PC.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3" data-storage>
    {#if s}
      <div class="grid gap-1.5">
        <div class="flex flex-wrap items-baseline gap-2">
          <span class="text-[13px] font-medium">Cache folder</span>
          <span class="text-muted-foreground text-[12px]">{capText(s)}</span>
        </div>
        {#if dev}<PathText path={s.cache_path} class="text-[12px]" />{/if}
        <div class="bg-muted h-1.5 overflow-hidden rounded" role="meter" aria-label="Cache folder use of its cap" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><div class="bg-primary h-full" style="width: {pct}%"></div></div>
        <p class="text-muted-foreground text-xs">Over the cap, the least recently used goes first; never what is in use, never backups. <DetailsToggle controls="storage-more" bind:open={more} /></p>
        <DetailsPanel id="storage-more" open={more}>
          <p>Asset exports go first, then older builds. Live telemetry recordings and history live in the data folder and are not counted toward the cap. In all, with backups: {sizeText(s.total_bytes)}.</p>
          {#each areas as a (a.id)}
            <p><span class="text-foreground">{a.label}:</span>{' '}{AREA_HINTS[a.id as keyof typeof AREA_HINTS] ?? ''}{a.id === 'asset-exports' ? ` Up to ${sizeText(s.asset_cap_bytes)}.` : ''}</p>
          {/each}
          <p>{backupRule(s)}</p>
          {#if dev}<p>The cap is <span class="mono">[storage] cache_max_mb</span> in config.toml.</p>{/if}
        </DetailsPanel>
      </div>
      <ul class="grid" aria-label="Storage by area">
        {#each areas as a (a.id)}
          <li class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-3 gap-y-0.5 border-t py-2" data-area={a.id}>
            <span class="flex items-center gap-2 text-[13px] font-medium">{a.label}{#if a.id === 'asset-exports'}<DevBadge />{/if}</span>
            <span class="text-muted-foreground mono text-right text-[12px] whitespace-nowrap">{areaText(a)}</span>
            <p class="text-muted-foreground col-span-full text-xs">
              {AREA_ONE[a.id] ?? ''}{a.id === 'asset-exports' ? ` Up to ${sizeText(s.asset_cap_bytes)}.` : ''}
              {#if a.id === 'backups'}{' '}<button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => app.go('backups')}>Open Backups</button>{/if}
            </p>
            {#if a.id === 'telemetry-sessions' && a.bytes > 0}
              <div class="col-span-full mt-1"><ConfirmButton variant="outline" size="sm" disabled={busy} confirmLabel="Clear the history?" onconfirm={() => void clearSessions()}><Trash aria-hidden="true" /> Clear shard history</ConfirmButton></div>
            {/if}
            {#if a.id === 'telemetry-missions' && a.bytes > 0}
              <div class="col-span-full mt-1"><ConfirmButton variant="outline" size="sm" disabled={busy} confirmLabel="Clear the history?" onconfirm={() => void clearMissions()}><Trash aria-hidden="true" /> Clear mission history</ConfirmButton></div>
            {/if}
          </li>
        {/each}
      </ul>
      {#if s.asset_busy && dev}<p class="text-muted-foreground text-[12px]" role="status">{s.asset_busy}</p>{/if}
    {/if}
    <div class="flex flex-wrap gap-2">
      <Button variant="outline" size="sm" disabled={busy} onclick={() => void load(true)}><RefreshCw aria-hidden="true" /> Measure again</Button>
      {#if s && assets && dev}
        <span id="set-clear-assets"><ConfirmButton variant="outline" size="sm" disabled={busy || assets.files === 0 || !!s.asset_busy} confirmLabel={`Delete ${sizeText(assets.bytes)}?`} onconfirm={() => void clearAssets()}><Trash aria-hidden="true" /> Clear asset cache</ConfirmButton></span>
      {/if}
    </div>
  </Card.Content>
</Card.Root>
