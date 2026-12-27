<script lang="ts">
  /**
   * Dumper's Repo's own settings (Settings > Add-ons > Plugins > Dumper's Repo; spec
   * dumpers-repo-upload). Its switch is the consent (`network.dumpers`); with it on: the sync key
   * from the site (saved in the keyring or a private file, never shown again), the automatic
   * upload, Sync now with the last result, and what is sent. The state is shared with the card
   * on Blueprints (lib/stores/dumpers.svelte.ts).
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Upload from '@lucide/svelte/icons/upload';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import PluginSection from './PluginSection.svelte';
  import { DUMPERS_PRIVACY, dumpersKeyText, dumpersReportText, dumpersStatusText } from '@/lib/dumpers';
  import { fmtDateTime } from '@/lib/format';
  import { patchSettings } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { dumpers } from '@/lib/stores/dumpers.svelte';
  import { cn } from '@/lib/utils';

  let draft = $state('');
  void dumpers.load();

  const s = $derived(dumpers.status);
  const r = $derived(dumpers.report);
  const auto = $derived(app.settings?.network.dumpers_auto ?? false);

  async function save(value: string | null) {
    if (await dumpers.saveKey(value)) draft = '';
  }
</script>

<PluginSection id="dumpers-key" title="Sync key" summary={dumpersKeyText(s)} attention={!!s && !s.key_set} open>
  <div class="grid gap-1">
    <label for="net-dumpers-key" class="sr-only">Sync key</label>
    <form
      class="flex max-w-md gap-1.5"
      onsubmit={(e) => {
        e.preventDefault();
        if (draft.trim()) void save(draft);
      }}
    >
      <Input id="net-dumpers-key" type="password" class="mono h-7 text-[12px]" bind:value={draft} placeholder={s?.key_set ? 'Saved; type a new one to replace it' : 'tp_…'} spellcheck={false} autocomplete="off" aria-describedby="net-dumpers-key-hint" />
      <Button type="submit" variant="outline" size="sm" disabled={dumpers.saving || !draft.trim()}>Save</Button>
      {#if s?.key_set}<Button type="button" variant="ghost" size="sm" disabled={dumpers.saving} onclick={() => save(null)}>Remove</Button>{/if}
    </form>
    <p id="net-dumpers-key-hint" class="text-muted-foreground text-[12px]">
      <span role="status">{dumpersKeyText(s)}.</span>
      Create one on dumpers-repo.com under Dumper Apps > StarOrg Codex; revoke it there to stop this app. Kept in the system keyring (or a private file when there is none).
    </p>
  </div>
</PluginSection>

<PluginSection id="dumpers-upload" title="Upload" summary={dumpersStatusText(s, fmtDateTime)} open={!!s?.key_set}>
  <p class="text-muted-foreground text-[12px]" role="status">{dumpersStatusText(s, fmtDateTime)}.</p>
  <SwitchRow id="net-dumpers-auto" label="Send new blueprints automatically" hint="Uploads each new unlock while the app runs, after sending the ones already owned." checked={auto} onchange={(v) => patchSettings((x) => (x.network.dumpers_auto = v))} />
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="outline" size="sm" disabled={dumpers.syncing || !s?.key_set} onclick={() => dumpers.syncNow()}><Upload class={cn(dumpers.syncing && 'animate-pulse')} aria-hidden="true" /> {dumpers.syncing ? 'Uploading…' : 'Sync now'}</Button>
    {#if r}<p class="text-muted-foreground text-[12px]" role="status">Last result: {dumpersReportText(r)}.</p>{/if}
  </div>
  {#if r && r.ambiguous.length + r.unknown.length > 0}
    <p class="text-muted-foreground text-[12px]">Mark these on the site yourself: <span class="select-all">{[...r.ambiguous, ...r.unknown].join(', ')}</span></p>
  {/if}
  <p class="text-muted-foreground text-[12px]">
    Sync now and the last result are on the Blueprints page too.
    <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => app.go('blueprints')}>Open Blueprints <ArrowRight aria-hidden="true" /></Button>
  </p>
</PluginSection>

<PluginSection id="dumpers-privacy" title="What is sent" summary="To dumpers-repo.com, only with your key">
  <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{DUMPERS_PRIVACY}</p>
</PluginSection>
