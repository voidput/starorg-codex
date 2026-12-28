<script lang="ts">
  /**
   * Settings backup's own page: the newest copy per channel, "Back up now", the space used, and the
   * folder of "Also copy to a folder" while that option is on. The switches of when to copy are the
   * plugin's options below; the copies themselves are on the Backups screen.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import HardDriveDownload from '@lucide/svelte/icons/hard-drive-download';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import PathText from '@/components/common/PathText.svelte';
  import PluginSection from './PluginSection.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { settingsBackupApi, type SettingsBackupOverview } from '@/lib/contract/settingsbackup';
  import { fmtBytes, fmtDateTime } from '@/lib/format';
  import { guard } from '@/lib/loadstate';
  import { SETTINGS_BACKUP_PLUGIN, TELEMETRY_PLUGIN } from '@/lib/plugins';
  import { TEXT, madeText } from '@/lib/settingsBackup';
  import { app } from '@/lib/stores/app.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { settingsBackup } from '@/lib/stores/settingsBackup.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let view = $state.raw<SettingsBackupOverview | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  const runs = guard();
  const row = $derived(plugins.rows.find((p) => p.id === SETTINGS_BACKUP_PLUGIN)?.activity ?? '');
  const toFolder = $derived(plugins.option(SETTINGS_BACKUP_PLUGIN, 'copy_to_folder'));
  const newest = $derived(Array.isArray(view?.newest) ? view.newest : []);
  const manyInstalls = $derived(new Set(newest.map((n) => n.install)).size > 1);

  async function take(ask: () => Promise<SettingsBackupOverview>, title: string | null) {
    const mine = runs.next();
    try {
      const v = await ask();
      if (!mine()) return;
      view = v;
      error = null;
    } catch (e) {
      const m = toContractError(e).message;
      if (title) toast('error', title, m);
      else if (mine()) error = m;
    }
  }
  $effect(() => {
    void settingsBackup.rev;
    void row;
    void take(() => settingsBackupApi.overview(), null);
    return () => runs.drop();
  });

  async function now() {
    if (busy) return;
    busy = true;
    try {
      const m = madeText(await settingsBackupApi.now(null));
      toast(m.tone, m.title, m.detail);
      settingsBackup.changed();
    } catch (e) {
      toast('error', 'No copy was made', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  function openCopies() {
    settingsBackup.view = 'settings';
    app.go('backups');
  }
</script>

<PluginSection title="Copies" summary={view ? fmtBytes(view.bytes) : ''} open>
  <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.about}</p>
  {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
  {#if view}
    {#if newest.length}
      <ul class="m-0 grid list-none gap-1 p-0 text-[13px]" aria-label="Newest copy per channel">
        {#each newest as n (n.install + n.set)}
          <li class="flex flex-wrap items-baseline gap-x-2">
            <span class="font-medium">{n.channels.join(' and ')}</span>
            <span>{fmtDateTime(n.time)}</span>
            <span class="text-muted-foreground text-[12px]">{n.copies === 1 ? '1 copy' : `${n.copies} copies`}</span>
            {#if manyInstalls}<span class="text-muted-foreground min-w-0 text-[12px] break-all"><PathText path={n.root} /></span>{/if}
          </li>
        {/each}
      </ul>
      <p class="text-muted-foreground text-[12px]">All copies take {fmtBytes(view.bytes)}.</p>
    {:else}
      <p class="text-[13px]">{TEXT.empty}</p>
    {/if}
  {:else if !error}
    <Skeleton class="h-16 w-full" />
  {/if}
  <div class="flex flex-wrap items-center gap-2">
    <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void now()}><HardDriveDownload aria-hidden="true" /> Back up now</Button>
    <Button size="sm" variant="link" class="px-0 pointer-coarse:min-h-11" onclick={openCopies}>See or put back a copy <ArrowRight aria-hidden="true" /></Button>
  </div>
  {#if plugins.phase(TELEMETRY_PLUGIN) !== 'on'}<p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.needsTelemetry}</p>{/if}
</PluginSection>

{#if toFolder && view}
  <PluginSection title="Second copy" summary={view.folder ? '' : 'No folder picked'} attention={!view.folder || !view.folder_there} open>
    <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.folder}</p>
    {#if view.folder}
      <p class="text-[13px] break-all"><PathText path={view.folder} /></p>
      {#if !view.folder_there}<p class="text-warning text-[12.5px]" role="status">{TEXT.folderGone}</p>{/if}
    {:else}
      <p class="text-[13px]" role="status">{TEXT.noFolder}</p>
    {/if}
    <div class="flex flex-wrap gap-2">
      <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void take(() => settingsBackupApi.pickFolder(), 'The folder was not set')}><FolderOpen aria-hidden="true" /> {view.folder ? 'Pick another folder…' : 'Pick a folder…'}</Button>
      {#if view.folder}<Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => void take(() => settingsBackupApi.forgetFolder(), 'The folder was not changed')}>Stop using this folder</Button>{/if}
    </div>
  </PluginSection>
{/if}
