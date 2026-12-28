<script lang="ts">
  /**
   * Patches (spec 9.4, spec patch-repos Screens): fixes for known text bugs with their state for
   * this channel's build (applied / not needed / mismatch ...), an enabled switch, and a detail
   * sheet with before/after. Grouped by origin: Built-in, the official repository, each added
   * repository (its header has the switch, Check now, Review update and Remove), your own.
   * Your own patches: Add (a one-entry text patch), Import (.patch.toml), Export and Delete; a
   * repository's patch can be copied to your own. Opening the screen checks the repositories
   * that are due, after the list is shown; while it runs the headers say so and Check now
   * waits. A switch, a new or imported patch reads every row again: one patch can take a key
   * from another, so another row's "Overridden by" may change.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import FileUp from '@lucide/svelte/icons/file-up';
  import Copy from '@lucide/svelte/icons/copy';
  import FolderGit from '@lucide/svelte/icons/folder-git-2';
  import * as Dialog from '@/components/ui/dialog';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import SelectField from '@/components/common/SelectField.svelte';
  import type { LocOp, PatchExport, PatchRepoView, PatchReposView } from '@/lib/contract/types';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import * as Alert from '@/components/ui/alert';
  import Info from '@lucide/svelte/icons/info';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Sheet from '@/components/common/Sheet.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import StringDiff from '@/components/common/StringDiff.svelte';
  import InGamePreview from '@/components/common/InGamePreview.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import PatchTable from '@/components/patches/PatchTable.svelte';
  import RepoHeader from '@/components/patches/RepoHeader.svelte';
  import RepoAddDialog from '@/components/patches/RepoAddDialog.svelte';
  import RepoTokenDialog from '@/components/patches/RepoTokenDialog.svelte';
  import RepoReviewDialog from '@/components/patches/RepoReviewDialog.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { PatchDetail, PatchView } from '@/lib/contract/types';
  import { fmtDateTime, patchStateView } from '@/lib/format';
  import { fillStates, needsStates } from '@/lib/patchstates';
  import { domId, groupPatches } from '@/lib/patchrepos';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let patches = $state<PatchView[] | null>(null);
  let error = $state<ContractError | null>(null);
  let detail = $state<PatchDetail | null>(null);
  let sheet = $state(false);
  const key = $derived(app.target ? `${app.target.install}/${app.target.channel}/${app.rev}` : '');

  let repos = $state<PatchReposView | null>(null);
  /** Bumped to read the rows again (a repo switched, accepted, removed or newly pinned). */
  let reload = $state(0);

  $effect(() => {
    if (!key || !app.target) return;
    void reload;
    const t = $state.snapshot(app.target);
    let stale = false;
    // Rows first; the states (they need the channel's table) fill in after.
    api
      .listPatches(t)
      .then((p) => {
        if (stale) return;
        patches = p;
        error = null;
        if (!needsStates(p)) return;
        return api.patchStates(t).then((s) => {
          if (!stale && patches) patches = fillStates(patches, s);
        });
      })
      .catch((e) => !stale && (error = toContractError(e)));
    return () => (stale = true);
  });

  /** The pins of every repo, to see whether a check brought new content. */
  const pins = (v: PatchReposView | null) => (v?.repos ?? []).map((r) => `${r.key}:${r.enabled}:${r.pin?.commit ?? ''}`).join(',');
  function takeRepos(v: PatchReposView) {
    const changed = pins(repos) !== pins(v);
    const first = repos === null;
    repos = v;
    if (changed && !first) reload++;
  }

  /** The check that opening the screen runs (up to a minute per repository). */
  let checking = $state(false);

  // The repo list, then (once, after it is shown) a check of the repos that are due. Not
  // blocking the rows: the check may take a while.
  $effect(() => {
    let alive = true;
    api
      .listPatchRepos()
      .then((v) => {
        if (!alive) return;
        takeRepos(v);
        if (!v.download) return;
        checking = true;
        return api
          .checkPatchRepos({ key: null, reason: 'screen' })
          .then((c) => {
            if (alive) takeRepos(c);
          })
          .finally(() => (checking = false));
      })
      .catch((e) => {
        if (!alive) return;
        toast('error', 'Could not read the patch repositories', toContractError(e).message);
        // The rows still show; repo patches then sit under their repo key without a header.
        repos ??= { download: true, repos: [], rate_limited_until: null };
      });
    return () => (alive = false);
  });

  const groups = $derived(patches && repos ? groupPatches(patches, repos.repos) : null);
  const ignored = $derived((repos?.repos ?? []).filter((r) => r.config_error));
  let repoBusy = $state<string | null>(null);
  let addingRepo = $state(false);
  let reviewing = $state<{ key: string; url: string } | null>(null);
  let updateOf = $state<string | null>(null);
  let tokenOf = $state<PatchRepoView | null>(null);

  async function repoAction(r: PatchRepoView, run: () => Promise<PatchReposView>, done?: string) {
    repoBusy = r.key;
    try {
      takeRepos(await run());
      if (done) toast('success', done);
    } catch (e) {
      toast('error', r.heading, toContractError(e).message);
    } finally {
      repoBusy = null;
    }
  }
  const toggleRepo = (r: PatchRepoView, enabled: boolean) => repoAction(r, () => api.setPatchRepoEnabled({ key: r.key, enabled }), `${r.heading}: ${enabled ? 'on' : 'off'}. Takes effect on the next apply.`);
  const checkRepo = (r: PatchRepoView) => repoAction(r, () => api.checkPatchRepos({ key: r.key, reason: 'manual' }));
  const removeRepo = (r: PatchRepoView) => repoAction(r, () => api.removePatchRepo({ key: r.key }), `Removed ${r.heading}`);
  function reviewRepo(r: PatchRepoView) {
    if (r.candidate) updateOf = r.key;
    else reviewing = { key: r.key, url: r.url };
  }

  async function copyToOwn(p: PatchView) {
    if (!app.target) return;
    try {
      const v = await api.copyPatchToOwn({ target: app.target, id: p.id });
      toast('success', `Copied to ${v.title}`, `The repository's copy is off in ${app.target.channel}. Edit the copy by exporting it.`);
      reload++;
    } catch (e) {
      toast('error', 'Not copied', toContractError(e).message);
    }
  }

  async function toggle(p: PatchView, enabled: boolean) {
    if (!app.target || !patches) return;
    try {
      const np = await api.setPatchEnabled({ target: app.target, id: p.id, enabled });
      patches = patches.map((x) => (x.id === np.id ? np : x));
      // Other rows may take or give up a key: read them all again.
      reload++;
      toast('success', `${np.title}: ${enabled ? 'on' : 'off'}`, 'Takes effect on the next apply.');
    } catch (e) {
      toast('error', 'Could not change the patch', toContractError(e).message);
    }
  }

  async function toggleOption(p: PatchView, option: string, enabled: boolean) {
    if (!app.target || !patches) return;
    try {
      const np = await api.setPatchEnabled({ target: app.target, id: p.id, enabled, option });
      patches = patches.map((x) => (x.id === np.id ? np : x));
      reload++;
      const title = np.options?.find((o) => o.id === option)?.title ?? option;
      toast('success', `${np.title}: ${title} ${enabled ? 'on' : 'off'}`, 'Takes effect on the next apply.');
    } catch (e) {
      toast('error', 'Could not change the option', toContractError(e).message);
    }
  }

  async function open(p: PatchView) {
    if (!app.target) return;
    detail = null;
    sheet = true;
    try {
      detail = await api.patchDetail({ target: app.target, id: p.id });
    } catch (e) {
      sheet = false;
      toast('error', `Could not open ${p.title}`, toContractError(e).message);
    }
  }

  // Your own patches.
  let adding = $state(false);
  let form = $state({ title: '', description: '', key: '', op: 'set' as LocOp, find: '', value: '' });
  let formError = $state<string | null>(null);
  let exported = $state<PatchExport | null>(null);
  const ops: { id: LocOp; label: string }[] = [
    { id: 'set', label: 'Replace the whole text' },
    { id: 'replace', label: 'Replace part of the text' },
    { id: 'append', label: 'Add text at the end' },
    { id: 'prepend', label: 'Add text at the start' },
  ];

  async function addPatch() {
    if (!app.target) return;
    formError = null;
    try {
      const v = await api.addUserPatch({ target: app.target, title: form.title, description: form.description, key: form.key.trim(), op: form.op, find: form.op === 'replace' ? form.find : null, value: form.value });
      patches = [...(patches ?? []), v];
      reload++;
      adding = false;
      form = { title: '', description: '', key: '', op: 'set', find: '', value: '' };
      toast('success', `Added ${v.title}`, 'Written on the next apply.');
    } catch (e) {
      formError = toContractError(e).message;
    }
  }
  async function importPatch() {
    if (!app.target) return;
    try {
      const v = await api.importUserPatch(app.target);
      patches = [...(patches ?? []), v];
      reload++;
      toast('success', `Imported ${v.title}`, 'Written on the next apply.');
    } catch (e) {
      toast('error', 'Not imported', toContractError(e).message);
    }
  }
  async function exportPatch(p: PatchView) {
    if (!app.target) return;
    try {
      exported = await api.exportUserPatch({ target: app.target, id: p.id });
    } catch (e) {
      toast('error', 'Not exported', toContractError(e).message);
    }
  }
  async function deletePatch(p: PatchView) {
    if (!app.target) return;
    try {
      patches = await api.deleteUserPatch({ target: app.target, id: p.id });
      toast('success', `Deleted ${p.title}`, 'Export it first if you want to keep a copy; Import brings a file back.');
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
    }
  }
  async function copyText(t: string) {
    try {
      await navigator.clipboard.writeText(t);
      toast('success', 'Copied');
    } catch {
      toast('error', 'Could not copy', 'Select the text and copy it by hand.');
    }
  }

  /** Raw ids and file locations only with Developer mode on. */
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  /** The detail's reason without a leading "Not needed:" / "Target changed:" (state words the
   *  badge beside it says already). Only those exact words, so a name before a colon stays. */
  function plainReason(r: string | null): string {
    const t = (r ?? '').trim().replace(/^(?:Not needed|Target changed):\s+/, '');
    return t ? t[0]!.toUpperCase() + t.slice(1) : '';
  }

  const counts = $derived.by(() => {
    const c = { applies: 0, warn: 0, other: 0 };
    for (const p of patches ?? []) {
      const v = patchStateView(p.state, p.enabled);
      if (v.tone === 'success') c.applies++;
      else if (v.tone === 'warning' || v.tone === 'destructive') c.warn++;
      else c.other++;
    }
    return c;
  });
</script>

{#if error}
  <ErrorState title="Could not read the patches" {error} onretry={() => app.refresh()} />
{:else if !patches}
  <Skeleton class="h-48 w-full" />
{:else}
  <div class="grid gap-3">
    <p class="text-muted-foreground" aria-live="polite">
      {#if needsStates(patches)}
        Checking the patches against {app.channel?.channel} build {app.channel?.build.change ?? '—'}…
      {:else}
        {counts.applies} applied · {counts.warn} skipped with a warning · {counts.other} not needed or off, for {app.channel?.channel} build {app.channel?.build.change ?? '—'}.
      {/if}
    </p>
    {#if counts.warn}
      <Alert.Root variant="warning">
        <Info aria-hidden="true" />
        <Alert.Description>A patch in “Mismatch” is skipped: the game text changed, so applying it could break the new text. It is reported on every apply until updated.</Alert.Description>
      </Alert.Root>
    {/if}
    {#if repos && !repos.download}
      <p class="text-muted-foreground text-[12.5px]">
        Downloading from patch repositories is off; patches already downloaded keep applying.
        <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => ((app.settingsSection = 'network'), app.go('settings'))}>Settings > Online and privacy</button>
      </p>
    {/if}
    {#if repos?.rate_limited_until}
      <p class="text-warning text-[12.5px]">GitHub's request limit is used up until {fmtDateTime(repos.rate_limited_until)}. No repository is asked before then.</p>
    {/if}
    {#if !groups}
      <Skeleton class="h-48 w-full" />
    {:else}
      {#each groups as g (g.id)}
        <section class="grid gap-2" aria-labelledby={domId('group', g.id)}>
          {#if g.repo}
            {@const r = g.repo}
            <RepoHeader
              repo={r}
              download={repos?.download ?? true}
              rateLimitedUntil={repos?.rate_limited_until ?? null}
              busy={repoBusy === r.key}
              {checking}
              headingId={domId('group', g.id)}
              ontoggle={(on) => toggleRepo(r, on)}
              oncheck={() => checkRepo(r)}
              onreview={() => reviewRepo(r)}
              ontoken={() => (tokenOf = r)}
              onremove={() => removeRepo(r)}
            />
          {:else}
            <div class="flex flex-wrap items-center gap-2">
              <h2 id={domId('group', g.id)} class="text-[14px] font-semibold">{g.heading}</h2>
              {#if g.kind === 'own'}
                <div class="ml-auto flex flex-wrap items-center gap-2" role="toolbar" aria-label="Your patches">
                  {#if g.patches.length}<Button variant="outline" size="sm" onclick={() => { formError = null; adding = true; }}><Plus aria-hidden="true" /> Add patch</Button>{/if}
                  <Button variant="outline" size="sm" onclick={importPatch}><FileUp aria-hidden="true" /> Import patch file</Button>
                </div>
              {/if}
            </div>
          {/if}
          <PatchTable
            rows={g.patches}
            all={patches}
            caption={`${g.heading}: patches for ${app.channel?.channel ?? ''}`}
            empty={g.kind === 'own' ? 'No patches of your own yet. Add one to change the text of a single line.' : g.repo && !g.repo.enabled ? 'Switched off: its patches are not listed or applied.' : 'No patches from it for this build.'}
            emptyAction={g.kind === 'own' ? ownEmpty : undefined}
            ontoggle={toggle}
            onoption={toggleOption}
            onopen={open}
            onexport={exportPatch}
            ondelete={deletePatch}
            oncopy={copyToOwn}
          />
        </section>
      {/each}
      <div class="flex flex-wrap items-center gap-2" role="toolbar" aria-label="Patch repositories">
        <Button variant="outline" size="sm" onclick={() => (addingRepo = true)}><FolderGit aria-hidden="true" /> Add repository</Button>
        <span class="text-muted-foreground text-[12px]">Patches from a GitHub repository, public or private (with an access token). You review what it brings before it applies.</span>
      </div>
      {#if ignored.length}
        <Alert.Root variant="warning">
          <TriangleAlert aria-hidden="true" />
          <Alert.Title>Ignored in config.toml</Alert.Title>
          <Alert.Description>
            <ul class="grid gap-0.5">
              {#each ignored as r, i (i)}<li><span class="mono break-all">{r.url}</span>: {r.config_error}</li>{/each}
            </ul>
          </Alert.Description>
        </Alert.Root>
      {/if}
    {/if}
    {#if internal}<p class="text-muted-foreground text-[12px]">Your patches are kept per channel in the app's data folder; the command line reads the same files.</p>{/if}
  </div>
{/if}

<Sheet bind:open={sheet} title={detail?.patch.title ?? 'Patch'} code={detail && internal ? detail.patch.id : null} description={detail ? `${detail.kind === 'data' ? 'Game data patch' : 'Text patch'}${detail.range ? ` · game versions ${detail.range}` : ''}` : null}>
  {#if !detail}
    <Skeleton class="h-40 w-full" />
  {:else}
    {@const v = patchStateView(detail.patch.state, detail.patch.enabled)}
    {@const skip = !!v.skipped || !detail.patch.enabled}
    <div class="grid gap-4">
      <div class="flex flex-wrap items-center gap-2"><ToneBadge tone={v.tone} label={v.label} />{#if plainReason(detail.reason)}<span class="text-muted-foreground">{plainReason(detail.reason)}</span>{/if}</div>
      <p>{detail.patch.description}</p>
      {#each detail.examples as ex, i (i)}
        <section class="grid gap-1.5 rounded-lg border p-3" aria-label={ex.key}>
          <div class="mono text-[12px]">{ex.key}</div>
          <div class="text-muted-foreground text-[11px] font-medium uppercase">{skip ? 'Stock text now' : 'Stock'}</div>
          <InGamePreview text={ex.before} />
          <div class={skip ? 'text-muted-foreground text-[11px] font-medium uppercase' : 'text-primary text-[11px] font-medium uppercase'}>{skip ? 'What the patch would write (not written on this build)' : 'With the patch'}</div>
          <InGamePreview text={ex.after} class={skip ? 'opacity-70' : ''} />
          <div class="text-muted-foreground text-[11px] font-medium uppercase">{skip ? 'Difference (not applied)' : 'What changes'}</div>
          <StringDiff before={ex.before} after={ex.after} />
        </section>
      {/each}
    </div>
  {/if}
</Sheet>

{#snippet ownEmpty()}
  <Button variant="outline" size="sm" onclick={() => { formError = null; adding = true; }}><Plus aria-hidden="true" /> Add patch</Button>
{/snippet}

<Dialog.Root bind:open={adding}>
  <Dialog.Content class="sm:max-w-lg">
    <Dialog.Header>
      <Dialog.Title>Add a patch for {app.channel?.channel}</Dialog.Title>
      <Dialog.Description>A text patch changes one key's text on every apply, and is checked against the stock text of each new build.</Dialog.Description>
    </Dialog.Header>
    <form class="grid gap-3" onsubmit={(e) => { e.preventDefault(); void addPatch(); }}>
      <div class="grid gap-1"><Label for="np-title">Title</Label><Input id="np-title" bind:value={form.title} required placeholder="What it fixes" /></div>
      <div class="grid gap-1"><Label for="np-desc">Description (optional)</Label><Input id="np-desc" bind:value={form.description} /></div>
      <div class="grid gap-1">
        <Label for="np-key">Key</Label>
        <Input id="np-key" class="mono" bind:value={form.key} required placeholder="item_Name..." aria-describedby="np-key-hint" />
        <span id="np-key-hint" class="text-muted-foreground text-[12px]">
          Find the line on the Strings page and open it: its key is under the title.
          <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => ((adding = false), app.go('strings'))}>Open Strings</button>
        </span>
      </div>
      <div class="grid gap-1"><span class="text-[13px] font-medium" id="np-op">Change</span><SelectField ariaLabel="Change" options={ops} value={form.op} onchange={(v) => (form.op = v)} class="w-64" /></div>
      {#if form.op === 'replace'}
        <div class="grid gap-1"><Label for="np-find">Text to find (must appear once)</Label><Input id="np-find" class="mono" bind:value={form.find} required /></div>
      {/if}
      <div class="grid gap-1"><Label for="np-value">{form.op === 'set' ? 'New text' : form.op === 'replace' ? 'Replace with' : 'Text to add'}</Label><Input id="np-value" class="mono" bind:value={form.value} /></div>
      {#if formError}<p role="alert" class="text-destructive text-[12.5px]">{formError}</p>{/if}
      <Dialog.Footer>
        <Button variant="ghost" type="button" onclick={() => (adding = false)}>Cancel</Button>
        <Button type="submit">Add patch</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={() => !!exported, (v) => { if (!v) exported = null; }}>
  <Dialog.Content class="sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>Export {exported?.file_name}</Dialog.Title>
      <Dialog.Description>The app also offers to save this file. Import brings it back, here or on another computer.</Dialog.Description>
    </Dialog.Header>
    <pre class="bg-background mono max-h-72 overflow-auto rounded-md border p-2 text-[12px]">{exported?.text}</pre>
    <Dialog.Footer>
      <Button variant="outline" onclick={() => exported && copyText(exported.text)}><Copy aria-hidden="true" /> Copy</Button>
      <Button onclick={() => (exported = null)}>Done</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>

<RepoAddDialog bind:open={addingRepo} download={repos?.download ?? true} ondone={takeRepos} />
<RepoAddDialog bind:open={() => !!reviewing, (v) => { if (!v) reviewing = null; }} download={repos?.download ?? true} repo={reviewing} ondone={takeRepos} />
<RepoReviewDialog bind:repoKey={updateOf} ondone={takeRepos} />
<RepoTokenDialog bind:repo={tokenOf} ondone={takeRepos} />
