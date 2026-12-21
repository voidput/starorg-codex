<script lang="ts">
  /**
   * Settings -> Online and privacy -> Check for updates (docs/updates.md). The switch is the consent
   * (spec 11); with it on: pre-releases, the repo (a public mirror works), the last result and
   * "Check now". Requests and the 24 h throttle are decided in Rust. The Microsoft Store build
   * has the same switch but asks the Microsoft Store (through Windows), never GitHub: no
   * pre-releases, repository or skip, nothing to install; "Open Microsoft Store" when the
   * Store says an update is waiting.
   */
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { applyUpdateSwitch, checkLine, requestHint, STORE_REQUEST_HINT, storeManaged } from '@/lib/update';
  import { openLink } from '@/lib/links';
  import { fmtDateTime } from '@/lib/format';
  import { cn } from '@/lib/utils';

  /** `onchange` saves the switch and resolves once the save has landed (false on failure). */
  let { checked, onchange }: { checked: boolean; onchange: (v: boolean) => Promise<boolean> } = $props();

  const st = $derived(updates.status);
  const line = $derived(st ? checkLine({ ...st, enabled: checked }) : null);
  let repo = $state('');
  let editing = $state(false);
  $effect(() => {
    if (!editing) repo = st?.prefs.repo ?? 'voidput/starorg-codex';
  });
  const tone = { muted: 'text-muted-foreground', success: 'text-success', info: 'text-foreground', warning: 'text-foreground' } as const;

  function toggle(v: boolean) {
    void applyUpdateSwitch(v, { save: onchange, check: () => updates.enabled(), refresh: () => updates.refresh() });
  }
  async function saveRepo() {
    if (!st) return;
    if (await updates.setPrefs({ repo, include_prereleases: st.prefs.include_prereleases })) editing = false;
  }
</script>

{#if storeManaged(st)}
<SwitchRow id="net-updates" label="Check for updates" hint="Asks the Microsoft Store, through Windows, once a day whether an update is waiting." {checked} onchange={toggle}>
  {#snippet details()}<p>{STORE_REQUEST_HINT}</p>{/snippet}
</SwitchRow>
<div class="mb-1 ml-[42px] grid gap-2.5 border-l pl-3">
  {#if checked && st && line}
    <div class="flex flex-wrap items-center gap-2">
      <p class={cn('text-[13px]', tone[line.tone])} role="status">{line.text}</p>
      {#if st.check.state === 'store-update'}
        <Button size="sm" onclick={() => openLink('store-updates')}><ExternalLink aria-hidden="true" /> Open Microsoft Store</Button>
      {/if}
      <Button variant="outline" size="sm" disabled={updates.checking} onclick={() => updates.check(true)}><RefreshCw class={cn(updates.checking && 'animate-spin')} aria-hidden="true" /> {updates.checking ? 'Checking…' : 'Check now'}</Button>
    </div>
    <p class="text-muted-foreground text-[12px]">Last asked {st.last_checked ? fmtDateTime(st.last_checked) : 'never'}</p>
  {:else}
    <p class="text-[13px]" role="status">{st?.install_note || 'Updates come from the Microsoft Store.'}</p>
  {/if}
  <div class="flex items-start gap-2">
    <ToneBadge tone="muted" label="Microsoft Store" />
    <p class="text-muted-foreground text-[12px]">The Store downloads and installs updates; the app never does.</p>
  </div>
</div>
{:else}
<SwitchRow id="net-updates" label="Check for updates" hint="Asks GitHub once a day whether a new version is out." {checked} onchange={toggle}>
  {#snippet details()}<p>{requestHint(st?.prefs.repo ?? 'voidput/starorg-codex')}</p>{/snippet}
</SwitchRow>
{#if checked && st}
  <div class="mb-1 ml-[42px] grid gap-2.5 border-l pl-3">
    <div class="flex flex-wrap items-center gap-2">
      {#if line}<p class={cn('text-[13px]', tone[line.tone])} role="status">{line.text}</p>{/if}
      <Button variant="outline" size="sm" disabled={updates.checking} onclick={() => updates.check(true)}><RefreshCw class={cn(updates.checking && 'animate-spin')} aria-hidden="true" /> {updates.checking ? 'Checking…' : 'Check now'}</Button>
    </div>
    <p class="text-muted-foreground text-[12px]">Last checked {st.last_checked ? fmtDateTime(st.last_checked) : 'never'}{#if st.skipped_version}{' · '}skipping {st.skipped_version}{' '}<Button variant="link" size="xs" class="h-auto p-0 text-[12px]" onclick={() => updates.skip('')}>Undo</Button>{/if}</p>
    <SwitchRow id="net-prerelease" size="sm" label="Include pre-releases" hint="Also offer beta and release-candidate versions." checked={st.prefs.include_prereleases} onchange={(v) => updates.setPrefs({ repo: st.prefs.repo, include_prereleases: v })} />
    <div class="grid gap-1">
      <label for="net-repo" class="text-[13px]">Release repository</label>
      <div class="flex max-w-md gap-1.5">
        <Input id="net-repo" class="mono h-7 text-[12px]" bind:value={repo} oninput={() => (editing = true)} onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && saveRepo()} spellcheck={false} autocomplete="off" aria-describedby="net-repo-hint" />
        <Button variant="outline" size="sm" disabled={!editing || repo === st.prefs.repo} onclick={saveRepo}>Save</Button>
      </div>
      <p id="net-repo-hint" class="text-muted-foreground text-[12px]">owner/name on github.com. A private repository shows no releases; use a public mirror instead.</p>
    </div>
    <div class="flex items-start gap-2">
      <ToneBadge tone={st.install === 'in-app' ? 'success' : 'muted'} label={st.install === 'in-app' ? 'Installs in the app' : 'Download only'} />
      <p class="text-muted-foreground text-[12px]">{st.install_note}</p>
    </div>
  </div>
{/if}
{/if}
