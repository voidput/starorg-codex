<script lang="ts">
  /**
   * Blueprints (addendum §3-5, §7.19): the blueprint finder owns the page (All, Owned and Not
   * owned; search; Table, Collection and Plan views). Its "…" menu opens the Smart Citizen import
   * and the ownership sources, one section below the finder, closed unless this viewer opened it
   * (remembered): which character's set drives the [Owned] tags (auto / one character / any of
   * them), re-scan and re-import, StarOrg pull/push (disabled with the reason when StarOrg is off
   * or not signed in), Dumper's Repo's Sync now (only while its plugin is on) and the in-game
   * markers. The finder and the markers load on their own:
   * they need neither the characters nor the StarOrg status, so they do not wait for the log
   * scan. The finder reloads after an import, pull, rescan or a mark by hand (`tick`).
   */
  import Upload from '@lucide/svelte/icons/upload';
  import Download from '@lucide/svelte/icons/download';
  import CloudOff from '@lucide/svelte/icons/cloud-off';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import ImportDialog from '@/components/blueprints/ImportDialog.svelte';
  import BlueprintFinder from '@/components/blueprints/BlueprintFinder.svelte';
  import ReimportCard from '@/components/blueprints/ReimportCard.svelte';
  import DumpersCard from '@/components/blueprints/DumpersCard.svelte';
  import { DUMPERS_PLUGIN } from '@/lib/plugins';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { characterLabel, fallbackHint, largerHint, newestId } from '@/lib/characters';
  import * as Alert from '@/components/ui/alert';
  import Info from '@lucide/svelte/icons/info';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import MarkersCard from '@/components/blueprints/MarkersCard.svelte';
  import CollapsibleCard from '@/components/common/CollapsibleCard.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { CharacterMode, CharactersView, StarOrgStatus, SyncReport } from '@/lib/contract/types';
  import { loadOpen, saveOpen } from '@/lib/cardopen';
  import { fmtDateTime } from '@/lib/format';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';
  import { tick as nextTick } from 'svelte';

  /** The ownership sources section: closed unless this viewer opened it. */
  const SOURCES_KEY = 'starorg.blueprints.sources.open';
  const store = typeof localStorage === 'undefined' ? null : localStorage;
  let sourcesOpen = $state(loadOpen(store, SOURCES_KEY, false));
  let sourcesEl = $state<HTMLElement | null>(null);
  function setSources(open: boolean) {
    sourcesOpen = open;
    saveOpen(store, SOURCES_KEY, open);
  }
  /** Opens the section and brings it (or its character card) into view: the finder's "…" menu and empty Owned list point here. */
  async function showSources(at: 'top' | 'characters' = 'top') {
    setSources(true);
    await nextTick();
    const el = at === 'characters' ? (document.getElementById('bp-characters') ?? sourcesEl) : sourcesEl;
    el?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  }

  let view = $state<CharactersView | null>(null);
  let starorg = $state<StarOrgStatus | null>(null);
  let starorgError = $state<ContractError | null>(null);
  /** The finder's first picked character: the import dialog starts there. */
  let picked = $state<string | null>(null);
  let error = $state<ContractError | null>(null);
  let importing = $state(false);
  let pullInto = $state<string | null>(null);
  let syncing = $state(false);
  let lastReport = $state<SyncReport | null>(null);
  let tick = $state(0);

  const key = $derived(app.target ? `${app.target.install}/${app.target.channel}/${app.rev}/${tick}` : '');
  /** The finder's reload key: the channel plus `tick` (import, pull, rescan), not every `app.rev`. */
  const finderRev = $derived(app.targetKey ? `${app.targetKey}/${tick}` : '');
  $effect(() => {
    if (!key || !app.target) return;
    const t = $state.snapshot(app.target);
    let stale = false;
    api
      .listCharacters(t)
      .then((v) => {
        if (stale) return;
        view = v;
        error = null;
        // Same as the notice and the re-import: the current (newest) character when two share a name.
        pullInto ??= (v.notice ? newestId(v.characters) : null) ?? v.active.resolved ?? v.characters[0]?.id ?? null;
      })
      .catch((e) => !stale && (error = toContractError(e)));
    return () => (stale = true);
  });
  // Only the StarOrg card needs this; it loads beside the characters, not before them.
  $effect(() => {
    if (!key || !app.target) return;
    const channel = app.target.channel;
    let stale = false;
    api
      .starorgStatus(channel)
      .then((s) => {
        if (stale) return;
        starorg = s;
        starorgError = null;
      })
      .catch((e) => !stale && (starorgError = toContractError(e)));
    return () => (stale = true);
  });

  const name = (id: string | null | undefined) => view?.characters.find((c) => c.id === id)?.name ?? '—';
  const channelNames = $derived(app.channels.map((c) => c.channel));

  async function setMode(mode: CharacterMode, character: string | null = null) {
    if (!app.target || !view) return;
    try {
      view = await api.setActiveCharacter({ target: app.target, mode, character: mode === 'manual' ? (character ?? view.active.resolved ?? view.characters[0]?.id ?? null) : null });
      toast('success', 'Character for [Owned] tags saved', view.shared_with ? `Set on ${view.shared_with} too. Re-apply to update the tags in game.` : 'Re-apply to update the tags in game.');
    } catch (e) {
      toast('error', 'Not saved', toContractError(e).message);
    }
  }

  const syncBlocked = $derived(
    starorgError ? `Could not read the StarOrg Tools status: ${starorgError.message}` : !starorg ? 'Loading…' : starorg.unavailable ? `${starorg.unavailable}.` : !starorg.enabled ? 'StarOrg Tools is off. Turn on “Connect StarOrg Tools” under Settings > Online and privacy; until then nothing is sent or received.' : !starorg.connected ? 'Not signed in. Sign in under Settings > Online and privacy > StarOrg Tools.' : null,
  );

  const pullOff = $derived(app.settings?.starorg.pull_blueprints ? null : 'Pull is off under Settings > Online and privacy > StarOrg Tools > What to sync.');
  const pushOff = $derived(app.settings?.starorg.push_blueprints ? null : 'Push is off under Settings > Online and privacy > StarOrg Tools > What to sync.');

  async function pull() {
    if (!app.target || !pullInto) return;
    syncing = true;
    try {
      lastReport = await api.starorgPull({ channel: app.target.channel, character: pullInto });
      toast('success', `Pulled ${lastReport.added.length} new blueprints into ${name(pullInto)}`, `${lastReport.already} already known.`);
      tick++;
    } catch (e) {
      toast('error', 'Pull failed', toContractError(e).message);
    } finally {
      syncing = false;
    }
  }
  async function push() {
    if (!app.target) return;
    syncing = true;
    try {
      lastReport = await api.starorgPush(app.target.channel);
      toast('success', `Pushed ${lastReport.sent} blueprints to StarOrg`, 'Removals are never pushed.');
      tick++;
    } catch (e) {
      toast('error', 'Push failed', toContractError(e).message);
    } finally {
      syncing = false;
    }
  }
  void plugins.ensure();
</script>

{#if !app.target}
  <div class="grid gap-3"><Skeleton class="h-10 w-full" /><Skeleton class="h-96 w-full" /></div>
{:else}
  {@const v = view}
  {@const hint = v && v.active.mode === 'auto' ? (fallbackHint(v.characters, v.active.resolved, v.active.fallback_from) ?? largerHint(v.characters, v.active.resolved, v.active.larger)) : null}
  <div class="grid gap-3">
    {#if error}
      <ErrorState title="Could not read characters" {error} onretry={() => tick++} />
    {/if}
    <!-- Warnings sit above the finder: they stay in view whatever is open. -->
    {#if v?.notice}
      <Alert.Root variant="warning">
        <TriangleAlert aria-hidden="true" />
        <Alert.Title>Two characters, one name</Alert.Title>
        <Alert.Description>
          <p>{v.notice}</p>
          {#if v.active.mode !== 'union'}<div class="mt-2"><Button variant="outline" size="sm" onclick={() => setMode('union')}>Use Any of my characters</Button></div>{/if}
        </Alert.Description>
      </Alert.Root>
    {/if}
    {#if hint}
      <Alert.Root variant="warning">
        <Info aria-hidden="true" />
        <Alert.Title>Check whose blueprints are marked</Alert.Title>
        <Alert.Description>
          <p>{hint}</p>
          <div class="mt-2"><Button variant="outline" size="sm" onclick={() => setMode('union')}>Use Any of my characters</Button></div>
        </Alert.Description>
      </Alert.Root>
    {/if}
    {#if v?.shared_with}
      <p class="text-muted-foreground flex items-center gap-1.5 text-[12px]" data-testid="bp-shared-store">
        <Info class="size-3.5 shrink-0" aria-hidden="true" />
        <span><ChannelBadge channel={v.channel} /> shares <ChannelBadge channel={v.shared_with} />'s blueprints: it is a hotfix build of the same universe, so what you learn on either counts for both.</span>
      </p>
    {/if}

    <BlueprintFinder
      target={app.target}
      channels={channelNames}
      rev={finderRev}
      bind:picked
      tagsUse={v ? `${v.active.mode === 'union' ? `any of ${v.characters.length} characters` : name(v.active.resolved)} on ${v.channel}` : null}
      onimport={v ? () => (importing = true) : undefined}
      onsources={() => showSources()}
      oncharacters={() => showSources('characters')}
      onowned={() => tick++}
    />

    <section id="bp-sources" bind:this={sourcesEl} aria-label="Ownership sources" class={cn('grid scroll-mt-3 gap-3 xl:grid-cols-2', !sourcesOpen && 'hidden')}>
      <h2 class="text-muted-foreground flex items-center justify-between text-[11.5px] font-medium tracking-wide uppercase xl:col-span-2">
        Ownership sources
        <Button variant="ghost" size="sm" class="normal-case" onclick={() => setSources(false)}>Hide</Button>
      </h2>
      {#if v}<p class="text-muted-foreground text-[12px] xl:col-span-2">[Owned] tags on <ChannelBadge channel={v.channel} /> use <span class="text-foreground font-medium">{v.active.mode === 'union' ? `any of ${v.characters.length} characters` : name(v.active.resolved)}</span> · {#if v.shared_with}{v.channel} shares {v.shared_with}'s blueprints (same universe and account): what you learn on either counts for both.{:else}kept per character and channel; PTU progress is not LIVE progress.{/if}</p>{/if}
    {#if !v}
      {#if !error}<Skeleton class="h-28 w-full" /><Skeleton class="h-28 w-full" />{/if}
    {:else}
      <CollapsibleCard key="blueprints.character" class="min-w-0 scroll-mt-3" id="bp-characters">
        <Card.Header>
          <Card.Title class="flex items-center gap-2">Character for [Owned] tags <ChannelBadge channel={v.channel} /></Card.Title>
          <Card.Description>Which character's blueprints are marked as owned on {v.channel}. Characters come from the game logs{v.shared_with ? ` of ${v.channel} and ${v.shared_with}` : ''} (last scan {fmtDateTime(v.last_scan)}).{v.shared_with ? ` One setting for both: a choice here is set on ${v.shared_with} too.` : ''}</Card.Description>
          {#if v.setting_warning}<p class="text-warning text-[12px]" role="status" data-testid="bp-setting-warning">{v.setting_warning}</p>{/if}
        </Card.Header>
        <Card.Content class="grid gap-3">
          <Segmented
            ariaLabel="Character mode"
            options={[
              { id: 'auto', label: 'Newest session', hint: 'The character of the newest session in this channel\'s logs (or, if it owns none yet, the latest one that does)' },
              { id: 'manual', label: 'One character' },
              { id: 'union', label: 'Any of my characters' },
            ]}
            value={v.active.mode}
            onchange={(m) => setMode(m as CharacterMode)}
          />
          {#if v.active.mode === 'manual'}
            <SelectField ariaLabel="Character" options={v.characters.map((c) => ({ id: c.id, label: characterLabel(c, v.characters) }))} value={v.active.character} onchange={(c) => setMode('manual', c)} class="max-w-60" />
          {/if}
          <p class="text-muted-foreground text-[12px]" aria-live="polite">
            {#if v.active.mode === 'union'}Owned by any of {v.characters.length} characters counts.{:else}Now using <span class="text-foreground font-medium">{name(v.active.resolved)}</span>.{/if}
            {#if v.unattributed}{v.unattributed} blueprint{v.unattributed === 1 ? ' was' : 's were'} seen before any login in a log file and belong to no character.{/if}
          </p>
        </Card.Content>
      </CollapsibleCard>

      <CollapsibleCard key="blueprints.reimport" bare><ReimportCard target={app.target} view={v} shown={picked ?? v.active.resolved} ondone={() => tick++} /></CollapsibleCard>

      <CollapsibleCard key="blueprints.starorg">
        <Card.Header>
          <Card.Title>StarOrg Tools</Card.Title>
          <Card.Description>Pull your guild's owned list into one character; push the characters you ticked in Settings as one list.</Card.Description>
        </Card.Header>
        <Card.Content class="grid gap-3">
          {#if syncBlocked}
            <div class="bg-muted/40 flex items-start gap-2 rounded-md border p-3" role="status">
              <CloudOff class="text-muted-foreground mt-0.5 size-4 shrink-0" aria-hidden="true" />
              <div class="grid gap-2">
                <p>{syncBlocked}</p>
                {#if starorg && !starorg.unavailable}<div><Button variant="outline" size="sm" onclick={() => app.go('settings')}>Open Settings</Button></div>{/if}
              </div>
            </div>
          {:else if starorg}
            <p class="text-muted-foreground text-[12px]">Signed in as <span class="text-foreground">{starorg.user}</span> on {starorg.host}. Last sync {fmtDateTime(starorg.last_sync)}.</p>
          {/if}
          <div class="grid gap-1.5">
            <span class="text-muted-foreground text-[12px]" id="pull-into">Pull into</span>
            <div class="flex flex-wrap items-center gap-2">
              <SelectField ariaLabel="Pull into character" disabled={!!syncBlocked} options={v.characters.map((c) => ({ id: c.id, label: characterLabel(c, v.characters) }))} value={pullInto} onchange={(c) => (pullInto = c)} />
              <Button size="sm" variant="outline" disabled={!!syncBlocked || !!pullOff || syncing || !pullInto} aria-describedby={syncBlocked ? undefined : 'pull-into'} onclick={pull}><Download aria-hidden="true" /> Pull</Button>
            </div>
            {#if !syncBlocked && pullOff}<span class="text-muted-foreground text-[12px]">{pullOff}</span>{/if}
          </div>
          <div class="grid gap-1.5">
            <span class="text-muted-foreground text-[12px]">Push {starorg?.sync_characters.filter((c) => c.ticked).map((c) => c.name).join(', ') || 'no characters'}</span>
            <div class="flex flex-wrap items-center gap-2">
              <Button size="sm" variant="outline" disabled={!!syncBlocked || !!pushOff || syncing || !starorg?.push_count} onclick={push}><Upload aria-hidden="true" /> Push {starorg?.push_count ?? 0} blueprints</Button>
              <button type="button" class="text-primary text-[12px] underline-offset-2 hover:underline" onclick={() => app.go('settings')}>Change characters</button>
            </div>
            {#if !syncBlocked && pushOff}<span class="text-muted-foreground text-[12px]">{pushOff}</span>{/if}
          </div>
          {#if lastReport}
            <div class="rounded-md border p-3 text-[12px]" aria-live="polite">
              {#if lastReport.direction === 'pull'}
                Pulled into {name(lastReport.character)}: {lastReport.added.length} added ({lastReport.added.join(', ') || 'none'}), {lastReport.already} already known{lastReport.unmatched.length ? `, ${lastReport.unmatched.length} not in this build (${lastReport.unmatched.join(', ')})` : ''}.
              {:else}
                Pushed {lastReport.sent} blueprints to StarOrg Tools: {lastReport.added.length} new there, {lastReport.already} already listed{lastReport.unmatched.length ? `; ${lastReport.unmatched.length} not known to StarOrg Tools, not sent (${lastReport.unmatched.join(', ')})` : ''}.
              {/if}
            </div>
          {/if}
        </Card.Content>
      </CollapsibleCard>
      <!-- Only while its plugin is on: nothing of it shows otherwise (not even while the list loads). -->
      {#if plugins.phase(DUMPERS_PLUGIN) === 'on'}
        <CollapsibleCard key="blueprints.dumpers"><DumpersCard /></CollapsibleCard>
      {/if}
    {/if}

    <MarkersCard target={app.target} />
    </section>
  </div>
  {#if v}
    <ImportDialog bind:open={importing} target={app.target} characters={v.characters} initial={picked ?? v.active.resolved} ondone={() => tick++} />
  {/if}
{/if}
