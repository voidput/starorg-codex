<script lang="ts">
  /**
   * Settings > Storage and help: what the app keeps on this PC per area (game data cache, WHERE TO GET
   * datasets, UEX, asset exports, temporary folders, backups), the cache folder's cap
   * (least recently used goes first above it), "Clear asset cache" (refused while an asset
   * job runs), "Clean up old game data caches" (lists what would go, with sizes, before it
   * runs; the result goes to Activity) and the live telemetry session history's own Clear.
   * Sizes are measured on the Rust side, off the UI thread. A cache folder set by
   * STARORG_CACHE_DIR is always shown, with a note.
   */
  import { onMount } from 'svelte';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Eraser from '@lucide/svelte/icons/eraser';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import PathText from '@/components/common/PathText.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import type { OldCaches, StorageStatus } from '@/lib/contract/types';
  import { AREA_HINTS, areaText, backupRule, capPercent, capText, cleanedText, confirmedFolders, oldCachesText, sizeText } from '@/lib/storage';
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
  /** Developer tools is on: the asset cache's area, its busy line and Clear asset cache. */
  const dev = $derived(app.settings?.advanced.developer_mode ?? false);
  /** Settings > Look > "Show internal names": the cache path and its config.toml key. */
  const internal = $derived(app.internalNames);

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
  /** "Clean up old game data caches": what it would remove, shown before it runs; `null`: not asked. */
  let old = $state<OldCaches | null>(null);
  async function findOld() {
    busy = true;
    try {
      old = await api.storageOldCaches();
    } catch (e) {
      toast('error', 'Looking for old game data caches failed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function cleanOld() {
    if (!old) return;
    busy = true;
    try {
      // Only the folders listed (and confirmed) go; one that became old since stays.
      const c = await api.storageCleanOldCaches({ folders: confirmedFolders(old) });
      s = c.storage;
      old = null;
      toast('success', 'Old game data caches cleaned up', cleanedText(c));
    } catch (e) {
      toast('error', 'Cleaning up old game data caches failed', toContractError(e).message);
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
        {#if internal || s.cache_overridden}<PathText path={s.cache_path} class="text-[12px]" />{/if}
        {#if s.cache_overridden}<p class="text-muted-foreground text-xs" data-cache-overridden>Set at launch by <span class="mono">STARORG_CACHE_DIR</span>, not the default folder. Game data read here is not shared with a copy of the app started without it.</p>{/if}
        {#if s.cache_note}<p class="text-warning text-xs" role="status" data-cache-note>{s.cache_note}</p>{/if}
        <div class="bg-muted h-1.5 overflow-hidden rounded" role="meter" aria-label="Cache folder use of its cap" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><div class="bg-primary h-full" style="width: {pct}%"></div></div>
        <p class="text-muted-foreground text-xs">Over the cap, the least recently used goes first; never what is in use, never backups. <DetailsToggle controls="storage-more" bind:open={more} /></p>
        <DetailsPanel id="storage-more" open={more}>
          <p>Asset exports go first, then older builds. Live telemetry recordings and history live in the data folder and are not counted toward the cap. In all, with backups: {sizeText(s.total_bytes)}.</p>
          {#each areas as a (a.id)}
            <p><span class="text-foreground">{a.label}:</span>{' '}{AREA_HINTS[a.id as keyof typeof AREA_HINTS] ?? ''}{a.id === 'asset-exports' ? ` Up to ${sizeText(s.asset_cap_bytes)}.` : ''}</p>
          {/each}
          <p>{backupRule(s)}</p>
          {#if internal}<p>The cap is <span class="mono">[storage] cache_max_mb</span> in config.toml.</p>{/if}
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
      {#if old}
        <div class="grid gap-1.5 rounded-md border p-2" data-old-caches role="region" aria-label="Old game data caches">
          <p class="text-[13px] font-medium" role="status">{oldCachesText(old)}</p>
          {#if Array.isArray(old.rows) && old.rows.length > 0}
            <ul class="grid gap-0.5 text-xs" aria-label="Folders to remove">
              {#each old.rows as r (r.channel + '/' + r.folder)}
                <li class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-3"><span class="min-w-0 truncate"><span class="mono">{r.channel} {r.folder}</span> <span class="text-muted-foreground">({r.why})</span></span><span class="text-muted-foreground mono text-right whitespace-nowrap">{sizeText(r.bytes)}</span></li>
              {/each}
            </ul>
            <p class="text-muted-foreground text-xs">The current and previous build of each channel stay (Diff compares them), and so does anything another program is reading. Removed data is read again from the game if it is needed.</p>
          {/if}
          <div class="flex flex-wrap gap-2">
            {#if Array.isArray(old.rows) && old.rows.length > 0}
              <Button variant="destructive" size="sm" disabled={busy} onclick={() => void cleanOld()}><Trash aria-hidden="true" /> Remove {old.rows.length} {old.rows.length === 1 ? 'folder' : 'folders'} ({sizeText(old.bytes)})</Button>
            {/if}
            <Button variant="outline" size="sm" disabled={busy} onclick={() => (old = null)}>{Array.isArray(old.rows) && old.rows.length > 0 ? 'Cancel' : 'Close'}</Button>
          </div>
        </div>
      {/if}
    {/if}
    <div class="flex flex-wrap gap-2">
      <Button variant="outline" size="sm" disabled={busy} onclick={() => void load(true)}><RefreshCw aria-hidden="true" /> Measure again</Button>
      <Button variant="outline" size="sm" disabled={busy || !!old} onclick={() => void findOld()} data-clean-old><Eraser aria-hidden="true" /> Clean up old game data caches</Button>
      {#if s && assets && dev}
        <span id="set-clear-assets"><ConfirmButton variant="outline" size="sm" disabled={busy || assets.files === 0 || !!s.asset_busy} confirmLabel={`Delete ${sizeText(assets.bytes)}?`} onconfirm={() => void clearAssets()}><Trash aria-hidden="true" /> Clear asset cache</ConfirmButton></span>
      {/if}
    </div>
  </Card.Content>
</Card.Root>
