<script lang="ts">
  /**
   * Backups > Game settings (the plugin Settings backup): the copies of this channel's settings,
   * keybinds and characters, newest first, and what to do with one. Restores go through
   * SettingsRestoreDialog. Read when it opens, when the window comes back and after a change.
   */
  import { untrack } from 'svelte';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import HardDriveDownload from '@lucide/svelte/icons/hard-drive-download';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Alert from '@/components/ui/alert';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import { toContractError, type ContractError } from '@/lib/contract/client';
  import { settingsBackupApi, type SettingsBackupList, type SettingsCopy, type SettingsCopyRef, type SettingsSet } from '@/lib/contract/settingsbackup';
  import { buildText, fmtBytes, fmtDateTime } from '@/lib/format';
  import { guard } from '@/lib/loadstate';
  import { SETTINGS_BACKUP_PLUGIN } from '@/lib/plugins';
  import { REASON, TEXT, changedText, copyNotes, madeText } from '@/lib/settingsBackup';
  import { app } from '@/lib/stores/app.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { settingsBackup } from '@/lib/stores/settingsBackup.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const phase = $derived(plugins.phase(SETTINGS_BACKUP_PLUGIN));
  /** The Plugins list could not be read (`unknown`): ask anyway, the backend's answer says what is wrong. */
  const ask = $derived(phase === 'on' || phase === 'unknown');
  /** Its line changes when a copy was taken by itself. */
  const row = $derived(plugins.rows.find((p) => p.id === SETTINGS_BACKUP_PLUGIN)?.activity ?? '');
  const key = $derived(app.targetKey);
  let list = $state.raw<SettingsBackupList | null>(null);
  let error = $state.raw<ContractError | null>(null);
  let busy = $state(false);
  let heading = $state<HTMLElement | null>(null);
  const sets = $derived(Array.isArray(list?.sets) ? list.sets : []);
  const others = $derived(Array.isArray(list?.others) ? list.others : []);
  const runs = guard();

  async function load() {
    const t = app.target;
    if (!t || !ask) return;
    const mine = runs.next();
    try {
      const l = await settingsBackupApi.list({ install: t.install, channel: t.channel });
      if (!mine()) return;
      list = l;
      error = null;
    } catch (e) {
      if (mine()) error = toContractError(e);
    }
  }
  let shownKey = '';
  $effect(() => {
    void settingsBackup.rev;
    void row;
    void app.channel?.game_running;
    const k = key;
    const on = ask;
    untrack(() => {
      if (k !== shownKey) list = null;
      shownKey = k;
      if (k && on) void load();
    });
    return () => runs.drop();
  });
  function onShow() {
    if (document.visibilityState === 'visible') void load();
  }

  const ref = (s: SettingsSet, c: SettingsCopy): SettingsCopyRef => ({ channel: list!.channel, set: s.key, copy: c.id });

  async function now() {
    const t = app.target;
    if (!t || busy) return;
    busy = true;
    try {
      const m = madeText(await settingsBackupApi.now({ install: t.install, channel: t.channel }));
      toast(m.tone, m.title, m.detail);
      settingsBackup.changed();
    } catch (e) {
      toast('error', 'No copy was made', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function del(r: SettingsCopyRef, c: SettingsCopy) {
    try {
      const l = await settingsBackupApi.remove(r);
      runs.drop();
      list = l;
      toast('success', 'Copy deleted', `${REASON[c.reason]}, ${fmtDateTime(c.time)}`);
      heading?.focus();
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
      void load();
    }
  }
  async function openFolder(r: SettingsCopyRef) {
    try {
      await settingsBackupApi.open(r);
    } catch (e) {
      toast('error', 'The folder was not opened', toContractError(e).message);
    }
  }
</script>

<svelte:window onfocus={onShow} />

{#if phase === 'off' || phase === 'unavailable'}
  <PluginOff plugin={SETTINGS_BACKUP_PLUGIN} name="Settings backup" text={TEXT.off} />
{:else if !app.target}
  <p class="text-[13px]" role="status">Pick a game channel first.</p>
{:else if error && !list}
  <ErrorState title="Could not read the copies" {error} onretry={() => void load()} />
{:else if phase === 'loading' || !list}
  <Skeleton class="h-64 w-full" />
{:else}
  <div class="grid max-w-[1000px] gap-3.5" data-settings-copies>
    {#if list.game_running}
      <Alert.Root variant="warning"><TriangleAlert aria-hidden="true" /><Alert.Description>The game is running. Close it to put a copy back: it saves its settings when it closes and would undo that. You can still look and take a copy.</Alert.Description></Alert.Root>
    {/if}
    <div class="flex flex-wrap items-start gap-2">
      <p class="text-muted-foreground m-0 min-w-0 flex-1 basis-72 text-[12.5px]">{TEXT.about}</p>
      <Button variant="outline" disabled={busy} onclick={() => void now()}><HardDriveDownload aria-hidden="true" /> Back up now</Button>
    </div>
    <h2 bind:this={heading} tabindex="-1" class="sr-only">Copies of the game settings of {list.channel.channel}</h2>
    {#if !sets.length}
      <Empty class="bg-card rounded-lg border border-dashed py-8">{TEXT.empty}</Empty>
    {/if}
    {#each sets as s (s.key)}
      <section class="grid gap-2" aria-label={s.channels.length > 1 ? `Shared by ${s.channels.join(' and ')}` : `Copies of ${s.key}`}>
        {#if s.channels.length > 1}
          <h3 class="m-0 text-[13px] font-medium">Shared by {s.channels.join(' and ')}</h3>
        {:else if sets.length > 1}
          <h3 class="m-0 text-[13px] font-medium">Only {s.channels[0] ?? s.key}</h3>
        {/if}
        <ol class="m-0 grid list-none gap-2 p-0">
          {#each s.copies as c, i (c.id)}
            <li class="bg-card grid gap-2 rounded-lg border px-3.5 py-3" data-settings-copy={c.reason}>
              <div class="flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                <span class="text-[13.5px] font-medium">{fmtDateTime(c.time)}</span>
                <span class="text-[12.5px]">{REASON[c.reason]}</span>
                {#if i === 0}<span class="text-success text-[12px]">Newest</span>{/if}
                <span class="text-muted-foreground ml-auto text-[12px]">{c.build ? `${buildText(c.build)} · ` : ''}{c.files === 1 ? '1 file' : `${c.files} files`}, {fmtBytes(c.bytes)}</span>
              </div>
              <p class="text-muted-foreground m-0 text-[12.5px]">{#if c.changed.length}Changed since the copy before: {changedText(c.changed)}{:else if i === s.copies.length - 1}The oldest copy{:else}Nothing changed since the copy before{/if}</p>
              {#each copyNotes(c) as n (n)}<p class="text-warning m-0 text-[12.5px]">{n}</p>{/each}
              <div class="flex flex-wrap items-center gap-1.5">
                <Button size="sm" variant="outline" disabled={list.game_running} onclick={() => settingsBackup.restore(ref(s, c))}>Put this copy back</Button>
                <Button size="sm" variant="ghost" disabled={list.game_running} onclick={() => settingsBackup.restore(ref(s, c), { choose: true })}>Choose files…</Button>
                {#if others.length}
                  <SelectField options={others.map((o) => ({ id: o, label: o }))} value={null} placeholder="Put into another channel…" ariaLabel="Put the copy of {fmtDateTime(c.time)} into another channel" onchange={(o) => settingsBackup.restore(ref(s, c), { into: o })} />
                {/if}
                <span class="flex-1"></span>
                <Button size="sm" variant="ghost" onclick={() => void openFolder(ref(s, c))}><FolderOpen aria-hidden="true" /> Open folder</Button>
                <ConfirmButton size="sm" variant="ghost" confirmLabel="Delete this copy?" onconfirm={() => void del(ref(s, c), c)}>Delete</ConfirmButton>
              </div>
            </li>
          {/each}
        </ol>
      </section>
    {/each}
    {#if sets.length}<p class="text-muted-foreground m-0 text-[12px]">Kept: the newest {list.keep_newest}, the newest of each of the last {list.keep_days} days, and for {list.keep_before_restore_days} days every copy taken before a restore. Older ones are deleted after a new copy is written.</p>{/if}
  </div>
{/if}
