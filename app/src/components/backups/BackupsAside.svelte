<script lang="ts">
  /**
   * Side column of the Backups page: what retention keeps, the backup folder (path only in
   * Developer mode; "Copy folder location" for everyone) and the other channels with their
   * backup counts (a click switches channel).
   */
  import Copy from '@lucide/svelte/icons/copy';
  import { Button } from '@/components/ui/button';
  import PathText from '@/components/common/PathText.svelte';
  import { api } from '@/lib/contract/client';
  import type { BackupList, ChannelSummary } from '@/lib/contract/types';
  import { retention } from '@/lib/backups';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let { list, channels, current, internal, oncopy }: { list: BackupList; channels: ChannelSummary[]; current: string; internal: boolean; oncopy: () => void } = $props();

  const r = $derived(retention(list));
  let counts = $state<Record<string, number | 'failed'>>({});
  const install = $derived(app.install?.id ?? '');
  const others = $derived(channels.filter((c) => c.set_up).map((c) => c.channel).join('|'));

  $effect(() => {
    void app.rev;
    void list.backups.length;
    if (!install) return;
    let stale = false;
    const names = others ? others.split('|') : [];
    Promise.all(
      names.map((channel) =>
        api.listBackups({ install, channel }).then(
          (l) => [channel, l.backups.length] as const,
          () => [channel, 'failed'] as const,
        ),
      ),
    ).then((rows) => {
      if (!stale) counts = Object.fromEntries(rows);
    });
    return () => (stale = true);
  });
  const countText = (c: ChannelSummary) => {
    if (!c.set_up) return 'not set up';
    const n = counts[c.channel];
    if (n === 'failed') return 'count not read';
    return n == null ? '…' : `${n} backup${n === 1 ? '' : 's'}`;
  };
</script>

<aside class="grid content-start gap-3 grid-cols-[repeat(auto-fit,minmax(15rem,1fr))] @5xl/bk:sticky @5xl/bk:top-0 @5xl/bk:grid-cols-1" aria-label="About backups">
  <section class="bg-card rounded-lg border px-3.5 py-3" aria-labelledby="keep-title">
    <h3 id="keep-title" class="eyebrow text-muted-foreground m-0 mb-2">Kept automatically</h3>
    <div class="grid grid-cols-[1fr_auto] gap-x-2.5 text-[12.5px]">
      <span>Newest backups</span><span class="mono text-foreground/80 text-[11.5px]">{r.newest} of {r.keepNewest}</span>
      <div class="col-span-2 mt-1 flex gap-[3px]" aria-hidden="true">
        {#each Array.from({ length: r.keepNewest }, (_, i) => i) as i (i)}<i class={cn('h-1 flex-1 rounded-sm', i < r.newest ? 'bg-info' : 'bg-secondary')}></i>{/each}
      </div>
    </div>
    <div class="mt-2 grid grid-cols-[1fr_auto] gap-x-2.5 border-t pt-2 text-[12.5px]">
      <span>Newest of each game version</span><span class="mono text-foreground/80 text-[11.5px]">{r.builds} of {r.keepBuilds}</span>
      <small class="text-muted-foreground col-span-2 text-[11.5px]">So you can go back after a game update.</small>
    </div>
    <div class="mt-2 grid grid-cols-[1fr_auto] gap-x-2.5 border-t pt-2 text-[12.5px]">
      <span>File from before StarOrg Codex</span><span class="mono text-foreground/80 text-[11.5px]">{r.pinned ? 'kept' : 'none'}</span>
      <small class="text-muted-foreground col-span-2 text-[11.5px]">Never deleted automatically.</small>
    </div>
    <p class="text-muted-foreground m-0 mt-2.5 text-[12px]">Older backups are deleted after an apply.</p>
  </section>

  <section class="bg-card rounded-lg border px-3.5 py-3" aria-labelledby="folder-title">
    <h3 id="folder-title" class="eyebrow text-muted-foreground m-0 mb-2">Backup folder</h3>
    {#if internal}<p class="text-muted-foreground m-0 mb-2.5 text-[11px] break-all"><PathText path={list.folder} /></p>{:else}<p class="text-muted-foreground m-0 mb-2.5 text-[12px]">Every backup is a copy of the game text file, kept in the app's data folder.</p>{/if}
    <Button variant="outline" size="sm" onclick={oncopy}><Copy aria-hidden="true" /> Copy folder location</Button>
  </section>

  {#if channels.length > 1}
    <nav class="bg-card rounded-lg border px-3.5 py-3" aria-labelledby="chans-title">
      <h3 id="chans-title" class="eyebrow text-muted-foreground m-0 mb-2">Channels</h3>
      <ul class="m-0 grid list-none gap-0.5 p-0">
        {#each channels as c (c.channel)}
          <li>
            <button
              type="button"
              class={cn(
                'hover:bg-accent focus-visible:ring-ring/50 flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-[12.5px] outline-none focus-visible:ring-2',
                c.channel === current && 'bg-primary/10 text-primary',
              )}
              aria-current={c.channel === current ? 'true' : undefined}
              onclick={() => app.selectChannel(c.channel)}
            >
              <span>{c.channel}</span><span class="mono text-muted-foreground text-[11.5px]">{countText(c)}</span>
            </button>
          </li>
        {/each}
      </ul>
    </nav>
  {/if}
</aside>
