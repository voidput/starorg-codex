<script lang="ts">
  /**
   * Review update (spec patch-repos, Download and integrity): the waiting candidate of an added
   * repo against its pin, then Accept update. Accept names the commit shown; when the candidate
   * changed meanwhile nothing is accepted and the new review is loaded and shown instead.
   * Closing keeps the update waiting; until Accept, apply uses the pinned version.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import RepoReviewBody from './RepoReviewBody.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { PatchReposView, RepoReview } from '@/lib/contract/types';
  import { toast } from '@/lib/stores/toast.svelte';

  let {
    repoKey = $bindable(null),
    ondone,
  }: {
    /** The repo to review; null closes the dialog. */
    repoKey?: string | null;
    ondone: (v: PatchReposView) => void;
  } = $props();

  let review = $state<RepoReview | null>(null);
  let problem = $state<string | null>(null);
  let note = $state<string | null>(null);
  let busy = $state(false);

  async function load(key: string, alive: () => boolean) {
    try {
      const r = await api.reviewPatchRepo({ key });
      if (alive()) review = r;
    } catch (e) {
      if (alive()) problem = toContractError(e).message;
    }
  }

  $effect(() => {
    const key = repoKey;
    review = null;
    problem = null;
    note = null;
    busy = false;
    if (!key) return;
    let live = true;
    void load(key, () => live && repoKey === key);
    return () => (live = false);
  });

  async function accept() {
    if (!review || !repoKey) return;
    const key = repoKey;
    busy = true;
    problem = null;
    try {
      const v = await api.acceptPatchRepo({ key, commit: review.commit });
      toast('success', `Accepted the update of ${key}`, 'Takes effect on the next apply.');
      repoKey = null;
      ondone(v);
    } catch (e) {
      const err = toContractError(e);
      if (err.code === 'invalid' && /changed since/i.test(err.message)) {
        note = 'The update changed since you looked at it. This is the new one; nothing was accepted.';
        review = null;
        await load(key, () => repoKey === key);
      } else {
        problem = err.message;
      }
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open={() => !!repoKey, (v) => { if (!v) repoKey = null; }}>
  <Dialog.Content class="sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>Review the update of {repoKey}</Dialog.Title>
      <Dialog.Description>Every change it brings. Until you accept it, apply keeps using the version you have.</Dialog.Description>
    </Dialog.Header>
    {#if note}<p role="status" class="text-warning text-[12.5px]">{note}</p>{/if}
    {#if review}
      <RepoReviewBody {review} />
    {:else if !problem}
      <Skeleton class="h-40 w-full" />
    {/if}
    {#if problem}<p role="alert" class="text-destructive text-[12.5px]">{problem}</p>{/if}
    <Dialog.Footer>
      <Button variant="ghost" type="button" onclick={() => (repoKey = null)}>Not now</Button>
      <Button type="button" disabled={!review || busy} onclick={accept}>{busy ? 'Accepting…' : 'Accept update'}</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
