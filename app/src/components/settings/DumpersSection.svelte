<script lang="ts">
  /**
   * Settings > Online and privacy > Upload blueprints to Dumper's Repo (spec
   * dumpers-repo-upload). The switch is the consent; with it on: the sync key from the site
   * (saved in the keyring or a private file, never shown again), the automatic switch and
   * "Sync now".
   */
  import Upload from '@lucide/svelte/icons/upload';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { DumpersStatus, DumpersSyncReport } from '@/lib/contract/types';
  import { dumpersKeyText, dumpersReportText } from '@/lib/dumpers';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';

  let {
    checked,
    auto,
    onchange,
    onauto,
  }: { checked: boolean; auto: boolean; onchange: (v: boolean) => void; onauto: (v: boolean) => void } = $props();

  let status = $state<DumpersStatus | null>(null);
  let report = $state<DumpersSyncReport | null>(null);
  let draft = $state('');
  let saving = $state(false);
  let syncing = $state(false);

  $effect(() => {
    if (!checked) return;
    let stale = false;
    api
      .dumpersStatus()
      .then((s) => !stale && (status = s))
      .catch(() => !stale && (status = null));
    return () => (stale = true);
  });

  async function saveKey(value: string | null) {
    saving = true;
    try {
      status = await api.setDumpersKey(value);
      report = null;
      draft = '';
      toast('success', value ? "Dumper's Repo key saved" : "Dumper's Repo key removed");
    } catch (e) {
      status = await api.dumpersStatus().catch(() => status);
      toast('error', value ? 'Key not saved' : 'Key not removed', toContractError(e).message);
    } finally {
      saving = false;
    }
  }

  async function syncNow() {
    syncing = true;
    try {
      report = await api.dumpersSync();
      status = report.status;
      toast('success', dumpersReportText(report));
    } catch (e) {
      status = await api.dumpersStatus().catch(() => status);
      toast('error', 'Upload stopped', toContractError(e).message);
    } finally {
      syncing = false;
    }
  }
</script>

<SwitchRow id="net-dumpers" label="Upload blueprints to Dumper's Repo" hint="Marks the blueprints you own as acquired on dumpers-repo.com." {checked} {onchange}>
  {#snippet details()}
    <p>Sends your LIVE blueprints (every character's) to Dumper's Repo, a community site not run by StarOrg Codex. It asks the site what your account already has and sends only the rest.</p>
    <p>Sends your sync key, the app's name and version, and blueprint names; never a character id, account id or handle.</p>
  {/snippet}
</SwitchRow>
{#if checked}
  <div class="mb-1 ml-[42px] grid gap-2.5 border-l pl-3">
    <div class="grid gap-1">
      <label for="net-dumpers-key" class="text-[13px]">Sync key</label>
      <form
        class="flex max-w-md gap-1.5"
        onsubmit={(e) => {
          e.preventDefault();
          if (draft.trim()) void saveKey(draft);
        }}
      >
        <Input id="net-dumpers-key" type="password" class="mono h-7 text-[12px]" bind:value={draft} placeholder={status?.key_set ? 'Saved; type a new one to replace it' : 'tp_…'} spellcheck={false} autocomplete="off" aria-describedby="net-dumpers-key-hint" />
        <Button type="submit" variant="outline" size="sm" disabled={saving || !draft.trim()}>Save</Button>
        {#if status?.key_set}<Button type="button" variant="ghost" size="sm" disabled={saving} onclick={() => saveKey(null)}>Remove</Button>{/if}
      </form>
      <p id="net-dumpers-key-hint" class="text-muted-foreground text-[12px]">
        <span role="status">{dumpersKeyText(status)}.</span>
        Create one on dumpers-repo.com under Dumper Apps > StarOrg Codex; revoke it there to stop this app. Kept in the system keyring (or a private file when there is none).
      </p>
    </div>
    <SwitchRow id="net-dumpers-auto" label="Send new blueprints automatically" hint="Uploads each new unlock while the app runs, after sending the ones already owned." checked={auto} onchange={onauto} />
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="outline" size="sm" disabled={syncing || !status?.key_set} onclick={syncNow}><Upload class={cn(syncing && 'animate-pulse')} aria-hidden="true" /> {syncing ? 'Uploading…' : 'Sync now'}</Button>
      {#if report}<p class="text-muted-foreground text-[12px]" role="status">{dumpersReportText(report)}</p>{/if}
    </div>
    {#if status?.last_error}<p class="text-warning text-[12px]" role="alert">{status.last_error}</p>{/if}
    {#if report && report.ambiguous.length + report.unknown.length > 0}
      <p class="text-muted-foreground text-[12px]">Mark these on the site yourself: <span class="select-all">{[...report.ambiguous, ...report.unknown].join(', ')}</span></p>
    {/if}
  </div>
{/if}
