<script lang="ts">
  /**
   * Patches -> a repository -> Access token (spec private-patch-repos): save a new token for a
   * listed repo, which is then read as private, delete the saved one, or Test a token (the typed
   * one, else the saved one) with two requests to GitHub that save nothing. The saved token is
   * never shown.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import RepoTokenHelp from './RepoTokenHelp.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { PatchRepoView, PatchReposView } from '@/lib/contract/types';
  import { tokenProblem } from '@/lib/patchrepos';
  import { toast } from '@/lib/stores/toast.svelte';

  let { repo = $bindable(null), ondone }: { repo?: PatchRepoView | null; ondone: (v: PatchReposView) => void } = $props();

  let draft = $state('');
  let problem = $state<string | null>(null);
  let busy = $state(false);
  /** Test's answer, shown under the field until the next action. */
  let tested = $state<string | null>(null);

  function close() {
    draft = '';
    problem = null;
    tested = null;
    repo = null;
  }

  async function test() {
    if (!repo) return;
    const typed = draft.trim();
    tested = null;
    problem = typed ? tokenProblem(typed) : repo.private ? null : 'Paste the access token to test.';
    if (problem) return;
    busy = true;
    try {
      tested = await api.testPatchRepoToken({ key: repo.key, token: typed || null });
    } catch (e) {
      problem = toContractError(e).message;
    } finally {
      busy = false;
    }
  }

  async function set(token: string | null) {
    if (!repo) return;
    tested = null;
    problem = token === null ? null : tokenProblem(token);
    if (problem) return;
    busy = true;
    try {
      ondone(await api.setPatchRepoToken({ key: repo.key, token }));
      toast('success', token === null ? 'Access token deleted' : 'Access token saved', token === null ? `${repo.heading} is read as a public repository.` : 'Used at the next check.');
      close();
    } catch (e) {
      problem = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open={() => !!repo, (v) => { if (!v) close(); }}>
  <Dialog.Content class="sm:max-w-lg">
    <Dialog.Header>
      <Dialog.Title>Access token</Dialog.Title>
      <Dialog.Description>{repo?.private ? `A token is set for ${repo.heading}. Paste a new one to replace it.` : `Only needed when ${repo?.heading} is private.`}</Dialog.Description>
    </Dialog.Header>
    <form class="grid gap-3" onsubmit={(e) => { e.preventDefault(); void set(draft.trim()); }}>
      <div class="grid gap-1">
        <Label for="repo-new-token">New token</Label>
        <Input id="repo-new-token" type="password" class="mono" bind:value={draft} placeholder="github_pat_…" autocomplete="off" spellcheck={false} aria-invalid={!!problem} aria-describedby="repo-new-token-hint" />
        <RepoTokenHelp id="repo-new-token-hint" />
      </div>
      {#if problem}<p role="alert" class="text-destructive text-[12.5px]">{problem}</p>{/if}
      {#if tested}<p role="status" class="text-[12.5px]">{tested}</p>{/if}
      <Dialog.Footer>
        {#if repo?.private}<ConfirmButton variant="ghost" confirmLabel="Delete? Press again" disabled={busy} onconfirm={() => void set(null)}>Delete token</ConfirmButton>{/if}
        <Button variant="ghost" type="button" onclick={close}>Cancel</Button>
        <Button variant="outline" type="button" disabled={busy} title={draft.trim() ? 'Test the token typed above' : 'Test the saved token'} onclick={() => void test()}>Test</Button>
        <Button type="submit" disabled={busy}>Save</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
