<script lang="ts">
  /**
   * The header of one patch repository on the Patches screen (spec patch-repos, Screens): its
   * heading (`<owner>/<name>`, or the official repo's fixed one) and address, the name it gives
   * itself (added repos only), its switch, the pinned version's date, Check now, the last
   * check's error, why its downloaded files cannot be read (a separate line: that is not what a
   * check said), the files it skipped, and Review update / Review / Remove. While the screen's
   * check runs it says "Checking…". When Check now cannot be pressed the reason is a line of its
   * own, which the button names (`aria-describedby`). Plain text only: the app opens no link
   * from a repository.
   */
  import { Switch } from '@/components/ui/switch';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { PatchRepoView } from '@/lib/contract/types';
  import { fmtDate, fmtDateTime } from '@/lib/format';
  import { repoStatus, checkBlocked } from '@/lib/patchrepos';

  let {
    repo,
    download,
    rateLimitedUntil,
    busy,
    checking = false,
    headingId,
    ontoggle,
    oncheck,
    onreview,
    ontoken,
    onremove,
  }: {
    repo: PatchRepoView;
    /** The master switch. */
    download: boolean;
    rateLimitedUntil: string | null;
    /** A check, switch or remove of this repo is running. */
    busy: boolean;
    /** The check the screen runs when it opens is running. */
    checking?: boolean;
    headingId: string;
    ontoggle: (on: boolean) => void;
    oncheck: () => void;
    /** Review update (a candidate waits) or Review (added, nothing reviewed yet). */
    onreview: () => void;
    /** Access token: set, change or delete a private repo's (never shown). */
    ontoken: () => void;
    onremove: () => void;
  } = $props();

  const skipped = $derived(Array.isArray(repo.skipped) ? repo.skipped : []);
  const reviewed = $derived(!!repo.pin);
  const status = $derived(repoStatus(repo, fmtDate));
  const checkOff = $derived(checkBlocked(repo, { download, checking, rateLimitedUntil: rateLimitedUntil ? fmtDateTime(rateLimitedUntil) : null }));
  /** This repo is part of the screen's running check. */
  const inCheck = $derived(checking && download && repo.published && repo.enabled);
  const reasonId = $derived(`${headingId}-check-off`);
</script>

<div class="grid gap-1.5">
  <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
    <h2 id={headingId} class="text-[14px] font-semibold break-all">{repo.heading}</h2>
    {#if repo.private}<ToneBadge tone="muted" label="Private" />{/if}
    {#if repo.candidate}<ToneBadge tone="info" label="Update waiting" />{/if}
    <span class="text-muted-foreground text-[12px]">{status}</span>
    <div class="ml-auto flex flex-wrap items-center gap-1">
      <span class="flex items-center gap-2 pr-1">
        <Switch checked={repo.enabled} disabled={busy || (!repo.official && !reviewed)} aria-label={`${repo.heading} on`} onCheckedChange={ontoggle} />
        <span class="text-muted-foreground text-[12px]" aria-hidden="true">{repo.enabled ? 'On' : 'Off'}</span>
      </span>
      {#if repo.candidate}
        <Button size="sm" onclick={onreview}>Review update</Button>
      {:else if !repo.official && !reviewed}
        <Button size="sm" onclick={onreview}>Review</Button>
      {/if}
      <Button variant="ghost" size="sm" disabled={busy || !!checkOff} title={checkOff ?? undefined} aria-label={`Check ${repo.heading} now`} aria-describedby={checkOff ? reasonId : undefined} onclick={oncheck}><RefreshCw aria-hidden="true" class={busy || inCheck ? 'animate-spin' : ''} /> Check now</Button>
      {#if !repo.official}
        <Button variant="ghost" size="sm" disabled={busy} aria-label={`Access token of ${repo.heading}`} onclick={ontoken}>Access token</Button>
        <ConfirmButton variant="ghost" size="sm" confirmLabel="Remove? Press again" aria-label={`Remove ${repo.heading}`} disabled={busy} onconfirm={onremove}>Remove</ConfirmButton>
      {/if}
    </div>
  </div>
  <p class="mono text-muted-foreground text-[11.5px] break-all">{repo.url}</p>
  {#if !repo.official && repo.declared_name}<p class="text-muted-foreground text-[12px] break-words">Calls itself “{repo.declared_name}”</p>{/if}
  {#if repo.description && !repo.official}<p class="text-muted-foreground text-[12px] break-words">{repo.description}</p>{/if}
  {#if !repo.official && !reviewed}<p class="text-[12px]">Review its content before it can be switched on.</p>{/if}
  <p class="text-muted-foreground text-[11.5px]" aria-live="polite">{#if inCheck}Checking…{:else if repo.checked_at}Checked {fmtDateTime(repo.checked_at)}{/if}</p>
  {#if checkOff}<p id={reasonId} class="text-muted-foreground text-[11.5px]">Check now: {checkOff}</p>{/if}
  {#if repo.error}
    <p class="text-warning flex items-start gap-1.5 text-[12px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /><span class="break-words">Last check: {repo.error}</span></p>
  {/if}
  {#if repo.load_error}
    <p class="text-warning flex items-start gap-1.5 text-[12px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /><span class="break-words">Its patches are not applied: {repo.load_error}. The next check tries to download them again.</span></p>
  {/if}
  {#if skipped.length}
    <details class="text-[12px]">
      <summary class="text-muted-foreground cursor-pointer">Skipped files ({skipped.length})</summary>
      <ul class="mt-1 grid gap-0.5 pl-4">
        {#each skipped as s (s.name)}<li><span class="mono break-all">{s.name}</span>: <span class="break-words">{s.error}</span></li>{/each}
      </ul>
    </details>
  {/if}
</div>
