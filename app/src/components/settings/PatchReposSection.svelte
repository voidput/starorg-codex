<script lang="ts">
  /**
   * Settings -> Online and privacy -> Download text fixes from patch repositories (spec patch-repos,
   * Settings and storage): the master switch, on by default, and the repositories it covers
   * (the official one and every added one), as plain text. Pinned patches keep applying with
   * it off; the Patches screen has each repository's own switch.
   */
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { api } from '@/lib/contract/client';
  import type { PatchRepoView } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';

  let { checked, onchange }: { checked: boolean; onchange: (v: boolean) => void } = $props();

  let repos = $state<PatchRepoView[] | null>(null);
  /** Settings > Look > "Show internal names": each repo's URL. */
  const internal = $derived(app.internalNames);

  $effect(() => {
    let alive = true;
    api
      .listPatchRepos()
      .then((v) => alive && (repos = Array.isArray(v.repos) ? v.repos.filter((r) => !r.config_error) : []))
      .catch(() => alive && (repos = null));
    return () => (alive = false);
  });
</script>

<SwitchRow
  id="net-patch-repos"
  label="Download text fixes from patch repositories"
  hint="Gets new text fixes from the official repository and any you added."
  {checked}
  {onchange}
>
  {#snippet details()}
    <p>On by default. Asks github.com for new text fixes. The request names only the repository; it sends nothing about you or your game. Each file is checked and read as data only.</p>
    <p>Off: nothing is requested; fixes already downloaded keep applying. Each repository has its own switch on the Patches screen.</p>
    {#if repos?.length}
      <p>It covers:</p>
      <ul class="grid list-disc gap-0.5 pl-4" aria-label="Patch repositories">
        {#each repos as r (r.key)}
          <li><span class="text-foreground">{r.heading}</span>{#if internal}{' · '}<span class="mono break-all">{r.url}</span>{/if}{#if !r.enabled}{' '}(switched off){/if}{#if !r.published}{' '}(not published yet){/if}</li>
        {/each}
      </ul>
    {/if}
  {/snippet}
</SwitchRow>
