<script lang="ts">
  /**
   * Settings -> Add-ons -> Packs (docs/plans/specs/v2-content-packs.md section 5): the installed
   * packs with a switch per kind and Remove, the folders in `packs/dev/` marked "local" (read
   * again every 2 s while this is open) with the files that do not read, and Add from a file or a
   * folder, which opens a preview of exactly what the pack holds before anything is written. A
   * pack is data only: the section says so, and nothing in it runs. Its own section, so the
   * Plugins list can sit beside it on the Add-ons page.
   */
  import { onMount } from 'svelte';
  import FileArchive from '@lucide/svelte/icons/file-archive';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Play from '@lucide/svelte/icons/play';
  import Trash from '@lucide/svelte/icons/trash-2';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Switch } from '@/components/ui/switch';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import PackPreviewDialog from '@/components/settings/packs/PackPreviewDialog.svelte';
  import PackRemoveDialog from '@/components/settings/packs/PackRemoveDialog.svelte';
  import { KIND_ORDER, alertWords, kindHint, kindLabel, indexNote, packByline, packSummary } from '@/lib/packs';
  import { DESIGNS_REPO_URL, openLink } from '@/lib/links';
  import { playPack } from '@/lib/packPlay';
  import { packs } from '@/lib/stores/packs.svelte';
  import type { PackRemovePlan, PackView } from '@/lib/contract/packs';

  const BTN = 'pointer-coarse:h-11 pointer-coarse:min-w-11';
  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';

  let removing = $state<PackRemovePlan | null>(null);
  let playError = $state<string | null>(null);

  onMount(() => packs.watch());

  async function askRemove(id: string) {
    removing = await packs.removePlan(id);
  }

  async function play(p: PackView, alert: string, sha: string) {
    playError = null;
    try {
      await playPack(p.info.id, alert, sha, null);
    } catch (e) {
      playError = `${alertWords(alert)} did not play: ${e instanceof Error ? e.message : String(e)}`;
    }
  }

  const s = $derived(packs.status);
  const note = $derived(s ? indexNote(s.index) : null);
  let cleaning = $state(false);
</script>

{#snippet packCard(p: PackView)}
  <li class="grid gap-2 rounded-lg border px-3 py-2.5" data-pack={p.info.id}>
    <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
      <div class="grid min-w-0 gap-0.5">
        <span class="truncate font-semibold">{p.info.name}</span>
        <span class="text-muted-foreground text-[12px]">{packByline(p)} · {packSummary(p)}</span>
      </div>
      {#if !p.local}
        <Button variant="ghost" size="sm" class={BTN} disabled={packs.busy} onclick={() => void askRemove(p.info.id)}><Trash aria-hidden="true" /> Remove</Button>
      {/if}
    </div>
    {#if p.info.about}<p class="text-[12.5px]">{p.info.about}</p>{/if}
    {#if !p.local}
      <ul class="grid gap-1.5" aria-label="Kinds in {p.info.name}">
        {#each KIND_ORDER.filter((k) => p.kinds.includes(k)) as k (k)}
          <li class="flex items-center gap-2.5 pointer-coarse:min-h-11">
            <Switch id="pack-{p.info.id}-{k}" checked={p.kinds_on.includes(k)} disabled={packs.busy} onCheckedChange={(v) => void packs.setKind(p.info.id, k, v)} aria-describedby="pack-{p.info.id}-{k}-hint" />
            <label for="pack-{p.info.id}-{k}" class="text-[13px]">{kindLabel(k)}</label>
            <span id="pack-{p.info.id}-{k}-hint" class="text-muted-foreground text-[12px]">{p.kinds_on.includes(k) ? kindHint(k) : 'Off; not offered'}</span>
          </li>
        {/each}
      </ul>
    {/if}
    {#if p.sounds.length}
      <details class="text-[12.5px]">
        <summary class="text-muted-foreground cursor-pointer">Sounds ({p.sounds.length})</summary>
        <ul class="mt-1 grid gap-0.5">
          {#each p.sounds as snd (snd.alert)}
            <li class="flex items-center gap-2">
              <Button variant="ghost" size="icon-xs" class={BTN} aria-label="Play {alertWords(snd.alert)}" title="Play" onclick={() => void play(p, snd.alert, snd.sha256)}><Play aria-hidden="true" /></Button>
              <span>{alertWords(snd.alert)}</span>
              <span class="text-muted-foreground">{(snd.duration_ms / 1000).toFixed(1)} s</span>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
    {#if p.docs.length}
      <p class="text-muted-foreground text-[12px]">Screens, looks and panels: {p.docs.map((d) => d.name).join(', ')}. Screens are on the Screens page; looks and panels are in the Designer, under this pack's name.</p>
    {/if}
    {#if p.skipped.length}
      <ul class="text-warning grid gap-0.5 text-[12px]" aria-label="Skipped in {p.info.name}">
        {#each p.skipped as sk, i (i)}<li><span class="font-mono">{sk.file}</span>: {sk.reason}</li>{/each}
      </ul>
    {/if}
  </li>
{/snippet}

<Card.Root id="packs">
  <Card.Header>
    <Card.Title tabindex={-1} class={titleCls}>Packs</Card.Title>
    <Card.Description>Screens, sounds, looks and panels made by you or someone else. A pack is data only: nothing in it runs, reaches the network or changes a setting. Adding one shows what it holds first.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3">
    <div class="flex flex-wrap gap-2">
      <Button variant="outline" size="sm" class={BTN} disabled={packs.busy} onclick={() => void packs.pick(false)}><FileArchive aria-hidden="true" /> Add from a file</Button>
      <Button variant="outline" size="sm" class={BTN} disabled={packs.busy} onclick={() => void packs.pick(true)}><FolderOpen aria-hidden="true" /> Add from a folder</Button>
    </div>
    {#if DESIGNS_REPO_URL}
      <p class="text-muted-foreground text-[12.5px]" data-designs-link>Looking for designs? Players share screens, looks and panels in the <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => void openLink('designs')}>community repository on GitHub</button>: download a .codexpack there, then Add from a file.</p>
    {/if}
    {#if packs.error}<p role="alert" class="text-destructive text-[12.5px]">{packs.error}</p>{/if}
    {#if playError}<p role="status" class="text-warning text-[12.5px]">{playError}</p>{/if}
    {#if !s}
      <p class="text-muted-foreground text-[12.5px]">Reading the packs…</p>
    {:else}
      {#if note}
        <div class="border-warning/50 grid gap-2 rounded-lg border p-3 text-[12.5px]" role="status">
          <p>{note.text}</p>
          <div><Button variant="outline" size="sm" class={BTN} disabled={packs.busy} onclick={() => (cleaning = true)}>Start a clean list…</Button></div>
        </div>
      {/if}
      {#if s.packs.length}
        <ul class="grid gap-2" aria-label="Installed packs">
          {#each s.packs as p (p.info.id)}{@render packCard(p)}{/each}
        </ul>
      {:else if s.index.state === 'ok'}
        <p class="text-muted-foreground text-[12.5px]">No packs yet. Add a <span class="font-mono">.codexpack</span> file or a pack folder.</p>
      {/if}
      {#if s.index.copies.length}<p class="text-muted-foreground text-[12px]">Kept from a list that could not be read, in packs/: <span class="font-mono">{s.index.copies.join(', ')}</span>. Delete it when you no longer need it.</p>{/if}
      {#if s.dev.length || s.dev_errors.length}
        <section class="grid gap-2" aria-label="Local packs">
          <h3 class="eyebrow text-muted-foreground">Local (packs/dev)</h3>
          {#if s.dev.length}
            <ul class="grid gap-2">{#each s.dev as p, i (`${p.info.id} ${i}`)}{@render packCard(p)}{/each}</ul>
          {/if}
          {#if s.dev_errors.length}
            <ul class="text-destructive grid gap-0.5 text-[12px]" aria-label="Local packs that do not read">
              {#each s.dev_errors as e, i (i)}<li><span class="font-mono">{e.file}</span>: {e.reason}</li>{/each}
            </ul>
          {/if}
        </section>
      {/if}
    {/if}
  </Card.Content>
</Card.Root>

<PackPreviewDialog />
<PackRemoveDialog bind:plan={removing} />
{#if note}
  <ActionDialog
    bind:open={cleaning}
    title="Start a clean list of packs?"
    description="The file is kept as packs/installed.damaged-<time>.json and a new list starts. No pack folder is deleted."
    confirmLabel="Start a clean list"
    busyLabel="Starting…"
    onconfirm={() => packs.startClean()}
  >
    <p class="text-[12.5px]">{note.kept}</p>
  </ActionDialog>
{/if}
