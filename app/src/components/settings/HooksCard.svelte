<script lang="ts">
  /** LUG Helper launch hooks (addendum §2, Linux only): status per script, install, update, remove. */
  import Plug from '@lucide/svelte/icons/plug';
  import Unplug from '@lucide/svelte/icons/unplug';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { HooksStatus } from '@/lib/contract/types';
  import { hookActions, hookView, hooksChanged, hooksFailure } from '@/lib/hooksview';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';

  /** Settings > Look > "Show internal names": the script paths, the command and PATH. */
  const internal = $derived(app.internalNames);
  let how = $state(false);

  let hs = $state<HooksStatus | null>(null);
  let busy = $state(false);

  $effect(() => {
    let stale = false;
    api
      .hooksStatus()
      .then((h) => !stale && (hs = h))
      .catch((e) => !stale && toast('error', 'Could not read the launch hooks', toContractError(e).message));
    return () => (stale = true);
  });

  const act = $derived(hookActions(hs));

  async function run(f: () => Promise<HooksStatus>, ok: string) {
    busy = true;
    const before = hs;
    try {
      hs = await f();
      toast('success', ok, 'A backup of each script was kept.');
    } catch (e) {
      // hooks_edit writes the scripts it can and fails for the rest: read the state again.
      const err = toContractError(e);
      const after = await api.hooksStatus().catch(() => null);
      if (after) hs = after;
      const t = hooksFailure(hooksChanged(before, after), err.message, err.detail);
      toast('error', t.title, t.detail);
    } finally {
      busy = false;
    }
  }
</script>

<Card.Root id="hooks">
  <Card.Header>
    <Card.Title tabindex={-1} class="focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2">Launch hooks</Card.Title>
    <Card.Description>Re-apply your text fixes after game updates, and pick up new blueprints after you quit.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3">
    {#if !hs}
      <Skeleton class="h-16 w-full" />
    {:else if !hs.supported}
      <p class="text-muted-foreground">Launch hooks are for the LUG Helper on Linux. On Windows, apply from Home after a game update{#if internal}, or schedule <span class="mono">starorg-codex apply --all --if-stale</span>{/if}.</p>
    {:else}
      <ul class="grid grid-cols-[max-content_max-content_minmax(0,1fr)] items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2">
        {#each hs.scripts as s (s.kind)}
          {@const v = hookView(s.status)}
          <li class="col-span-full grid grid-cols-subgrid items-center">
            <span class="font-medium">{s.kind === 'prelaunch' ? 'Before launch' : 'After exit'}</span>
            <span class="justify-self-start"><ToneBadge tone={v.tone} label={v.label} hint={v.hint} /></span>
            {#if internal}
              <span class="mono text-muted-foreground min-w-0 truncate text-[12px] [direction:rtl] text-left" title={s.path ?? ''}><bdi>{s.path ?? 'none yet; the LUG Helper makes this script'}{s.is_link ? ' (link)' : ''}</bdi></span>
            {:else}
              <span class="text-muted-foreground min-w-0 text-xs">{v.hint}</span>
            {/if}
          </li>
        {/each}
      </ul>
      {#if !hs.cli_on_path && internal}<p class="text-warning text-[12px]">The starorg-codex command is not on PATH; the hooks call it by full path.</p>{/if}
      <div class="flex flex-wrap items-center gap-2">
        {#if act.removeFirst}
          <span class="text-muted-foreground text-[12px]">These hooks are from an old version. Remove hooks, then install again.</span>
        {:else if act.primary}
          <Button variant={act.installed ? 'outline' : 'default'} size="sm" disabled={busy} onclick={() => run(() => api.hooksInstall(), act.installed ? 'Launch hooks updated' : 'Launch hooks installed')}><Plug aria-hidden="true" /> {act.primary === 'update' ? 'Update hooks' : 'Install hooks'}</Button>
        {:else}
          <span class="text-muted-foreground text-[12px]">The hooks are up to date.</span>
        {/if}
        {#if act.installed}
          <ConfirmButton variant="outline" size="sm" confirmLabel="Remove? Click again" onconfirm={() => run(() => api.hooksUninstall(), 'Launch hooks removed')}><Unplug aria-hidden="true" /> Remove hooks</ConfirmButton>
        {/if}
        <DetailsToggle controls="hooks-how" label="How hooks work" bind:open={how} />
      </div>
      <DetailsPanel id="hooks-how" open={how}>
        <p>Adds a marked block to the LUG Helper's sc-prelaunch.sh and sc-postexit.sh; the rest of each script is left alone, and a backup of each is kept.</p>
        <p>Before launch: re-applies your text fixes if the game was updated. After exit: imports new blueprints from Game.log (and syncs, if you turned that on under Online and privacy).</p>
      </DetailsPanel>
    {/if}
  </Card.Content>
</Card.Root>
