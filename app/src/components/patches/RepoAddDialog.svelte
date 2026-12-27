<script lang="ts">
  /**
   * Patches -> Repositories -> Add (spec patch-repos, Screens), in this order: the address (a
   * bad one is refused here), the notice with the address in full and Fetch (pressing Fetch is
   * what allows the request; with the master switch off it says to turn that on first), the
   * review of what was fetched, then Add (accepts that commit as the first pin, switched off)
   * or Cancel (deletes what was fetched). A listed repo that was never reviewed (added from the
   * command line: `repo` set) starts at the notice, and its Fetch is `review_patch_repo`.
   * Closing the dialog cancels like Cancel, also while Fetch still runs (what it brings is then
   * deleted). When the repository was fetched again before Add, nothing is added and its new
   * review is shown in place. The steps are in patchrepos.ts.
   */
  import * as Dialog from '@/components/ui/dialog';
  import * as Alert from '@/components/ui/alert';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import RepoTokenHelp from './RepoTokenHelp.svelte';
  import RepoReviewBody from './RepoReviewBody.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { PatchReposView } from '@/lib/contract/types';
  import { addCancel, addConfirm, addFetch, addFlow, addNext, addressProblem, canonicalAddress } from '@/lib/patchrepos';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let {
    open = $bindable(false),
    download,
    repo = null,
    ondone,
  }: {
    open?: boolean;
    /** The master switch. */
    download: boolean;
    /** A listed repo without a pin: review it instead of asking for an address. */
    repo?: { key: string; url: string } | null;
    ondone: (v: PatchReposView) => void;
  } = $props();

  let f = $state(addFlow(false));
  /** The problem shown is the token's (the address itself is fine): mark the token field, not the address. */
  const tokenAtFault = $derived(!!f.problem && f.private && f.step === 'address' && !addressProblem(f.url));
  const address = $derived(repo ? repo.url : canonicalAddress(f.url));

  $effect(() => {
    if (open) f = addFlow(!!repo);
  });

  async function add() {
    const key = f.review?.key;
    const v = await addConfirm(f, api);
    if (!v) return;
    open = false;
    toast('success', `Added ${key}`, 'It is off. Switch it on to apply its patches.');
    ondone(v);
  }

  function setOpen(v: boolean) {
    if (!v) void addCancel(f, api).catch((e) => toast('error', 'Could not delete what was fetched', toContractError(e).message));
    open = v;
  }

  function toSettings() {
    setOpen(false);
    app.settingsSection = 'network';
    app.go('settings');
  }
</script>

<Dialog.Root bind:open={() => open, setOpen}>
  <Dialog.Content class="sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>{repo ? `Review ${repo.key}` : 'Add a patch repository'}</Dialog.Title>
      <Dialog.Description>
        {#if f.step === 'address'}A GitHub repository with patches for the game's text.{:else if f.step === 'notice'}Nothing is downloaded until you press Fetch.{:else}Every patch and entry it brings. Nothing applies until you add it and switch it on.{/if}
      </Dialog.Description>
    </Dialog.Header>
    {#if f.step === 'address'}
      <form class="grid gap-3" onsubmit={(e) => { e.preventDefault(); addNext(f); }}>
        <div class="grid gap-1">
          <Label for="repo-url">Address</Label>
          <Input id="repo-url" class="mono" bind:value={f.url} required placeholder="https://github.com/owner/name" autocomplete="off" spellcheck={false} aria-invalid={!!f.problem && !tokenAtFault} aria-describedby={f.problem && !tokenAtFault ? 'repo-url-problem' : undefined} />
        </div>
        <Label class="flex items-center gap-2 font-normal">
          <Checkbox checked={f.private} onCheckedChange={(v) => { f.private = v === true; f.token = ''; f.problem = null; }} />
          This repository is private
        </Label>
        {#if f.private}
          <div class="grid gap-1">
            <Label for="repo-token">Access token</Label>
            <Input id="repo-token" type="password" class="mono" bind:value={f.token} placeholder="github_pat_…" autocomplete="off" spellcheck={false} aria-invalid={tokenAtFault} aria-describedby={tokenAtFault ? 'repo-token-hint repo-url-problem' : 'repo-token-hint'} />
            <RepoTokenHelp id="repo-token-hint" />
          </div>
        {/if}
        {#if f.problem}<p id="repo-url-problem" role="alert" class="text-destructive text-[12.5px]">{f.problem}</p>{/if}
        <Dialog.Footer>
          <Button variant="ghost" type="button" onclick={() => setOpen(false)}>Cancel</Button>
          <Button type="submit">Next</Button>
        </Dialog.Footer>
      </form>
    {:else if f.step === 'notice'}
      <div class="grid gap-3">
        <Alert.Root variant="warning">
          <TriangleAlert aria-hidden="true" />
          <Alert.Title>Its author can change the game's text</Alert.Title>
          <Alert.Description>The author of a patch repository can change the game's text. Add only one you trust. Every later update waits for your review.</Alert.Description>
        </Alert.Root>
        <div class="grid gap-1">
          <span class="text-muted-foreground text-[12px]">Address</span>
          <span class="mono break-all">{address}</span>
        </div>
        {#if f.private}<p class="text-[12.5px]">Private: it is read with your access token, which is sent to GitHub only.</p>{/if}
        {#if !download}
          <p class="text-[12.5px]">
            Turn on “Download text fixes from patch repositories” under
            <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={toSettings}>Settings > Online and privacy</button> first.
          </p>
        {/if}
        {#if f.problem}<p role="alert" class="text-destructive text-[12.5px]">{f.problem}</p>{/if}
        <Dialog.Footer>
          {#if !repo}<Button variant="ghost" type="button" onclick={() => { f.problem = null; f.step = 'address'; }}>Back</Button>{/if}
          <Button variant="ghost" type="button" onclick={() => setOpen(false)}>Cancel</Button>
          <Button type="button" disabled={!download || f.busy} onclick={() => addFetch(f, api, repo?.key ?? null)}>{f.busy ? 'Fetching…' : 'Fetch'}</Button>
        </Dialog.Footer>
      </div>
    {:else if f.review}
      <div class="grid gap-3">
        {#if f.note}<p role="status" class="text-warning text-[12.5px]">{f.note}</p>{/if}
        <RepoReviewBody review={f.review} />
        {#if f.problem}<p role="alert" class="text-destructive text-[12.5px]">{f.problem}</p>{/if}
        <Dialog.Footer>
          <Button variant="ghost" type="button" onclick={() => setOpen(false)}>Cancel</Button>
          <Button type="button" disabled={f.busy} onclick={add}>{f.busy ? 'Adding…' : 'Add'}</Button>
        </Dialog.Footer>
      </div>
    {/if}
  </Dialog.Content>
</Dialog.Root>
