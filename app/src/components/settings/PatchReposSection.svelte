<script lang="ts">
  /**
   * Settings -> Network -> Download patches from patch repositories (spec patch-repos,
   * Settings and storage): the master switch, on by default, and the repositories it covers
   * (the official one and every added one), as plain text. Pinned patches keep applying with
   * it off; the Patches screen has each repository's own switch.
   */
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { api } from '@/lib/contract/client';
  import type { PatchRepoView } from '@/lib/contract/types';

  let { checked, onchange }: { checked: boolean; onchange: (v: boolean) => void } = $props();

  let repos = $state<PatchRepoView[] | null>(null);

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
  label="Download patches from patch repositories"
  hint="On by default. Asks github.com for new text fixes from the official repository and from repositories you added. The request names only the repository; it sends nothing about you or your game. Each file is checked and read as data only. Off: nothing is requested; patches already downloaded keep applying."
  {checked}
  {onchange}
/>
{#if repos?.length}
  <div class="text-muted-foreground mb-1 ml-[42px] grid gap-0.5 text-[12px]">
    <span>It covers:</span>
    <ul class="grid gap-0.5" aria-label="Patch repositories">
      {#each repos as r (r.key)}
        <li><span class="text-foreground">{r.heading}</span> · <span class="mono break-all">{r.url}</span>{#if !r.enabled} (switched off){/if}{#if !r.published} (not published yet){/if}</li>
      {/each}
    </ul>
  </div>
{/if}
