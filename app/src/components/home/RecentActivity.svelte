<script lang="ts">
  /**
   * Home: the last few log entries (the Activity log, `api.activity`) as plain-word lines, for
   * this channel or all. A line opens to say more and offer the step that still helps.
   */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import Info from '@lucide/svelte/icons/info';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import Empty from '@/components/common/Empty.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { ChannelSummary, LogEntry } from '@/lib/contract/types';
  import { recentLines, whenText, type ActivityLine } from '@/lib/home';
  import { cn } from '@/lib/utils';

  let {
    channel,
    channels,
    rev,
    internal = false,
    onaction,
    onall,
  }: {
    channel: string;
    channels: ChannelSummary[];
    /** Reload when this changes (app.rev: after every apply, remove, refresh). */
    rev: number;
    internal?: boolean;
    onaction: (a: NonNullable<ActivityLine['action']>, channel: string | null) => void;
    onall: () => void;
  } = $props();

  /** Enough entries that the channel filter still finds five. */
  const FETCH = 200;
  const SHOW = 5;

  let entries = $state<LogEntry[] | null>(null);
  let error = $state<string | null>(null);
  let scope = $state<'this' | 'all'>('this');
  let open = $state<number | null>(null);
  let tick = $state(0);

  $effect(() => {
    void rev;
    void tick;
    let stale = false;
    api
      .activity(FETCH)
      .then((e) => {
        if (stale) return;
        entries = Array.isArray(e) ? e : [];
        error = null;
      })
      .catch((e) => !stale && (error = toContractError(e).message));
    return () => (stale = true);
  });

  const lines = $derived(entries ? recentLines(entries, scope === 'this' ? channel : null, SHOW, channels) : []);
  const ICON = { ok: CircleCheck, info: Info, warn: TriangleAlert, error: CircleX } as const;
  const TONE = { ok: 'text-success', info: 'text-muted-foreground', warn: 'text-warning', error: 'text-destructive' } as const;
  const LEVEL = { ok: 'Done', info: 'Info', warn: 'Warning', error: 'Error' } as const;
</script>

<section class="bg-card rounded-lg border" aria-labelledby="recent-title">
  <div class="flex flex-wrap items-center justify-between gap-2 px-4 pt-3 pb-2.5">
    <h2 id="recent-title" class="eyebrow text-muted-foreground">Recent activity</h2>
    <Segmented
      ariaLabel="Activity of"
      size="sm"
      options={[{ id: 'this', label: channel }, { id: 'all', label: 'All channels' }]}
      value={scope}
      onchange={(v) => ((scope = v as typeof scope), (open = null))}
    />
  </div>
  {#if error}
    <Empty class="border-t py-5">
      Could not read the log.
      {#snippet action()}<Button variant="outline" size="sm" onclick={() => tick++}>Try again</Button>{/snippet}
    </Empty>
  {:else if !entries}
    <div class="grid gap-2 border-t px-4 py-3" aria-hidden="true"><Skeleton class="h-9 w-full" /><Skeleton class="h-9 w-full" /><Skeleton class="h-9 w-full" /></div>
  {:else if !lines.length}
    {#if scope === 'this' && entries.length}
      <Empty class="border-t py-5">
        Nothing happened on {channel} yet.
        {#snippet action()}<Button variant="link" size="sm" onclick={() => (scope = 'all')}>Show all channels</Button>{/snippet}
      </Empty>
    {:else}
      <Empty class="border-t py-5">Nothing has happened yet. Applies and launch hooks show here.</Empty>
    {/if}
  {:else}
    <ul class="divide-y border-t" aria-label="Newest first">
      {#each lines as l (l.id)}
        {@const Icon = ICON[l.tone]}
        {@const more = !!(l.detail || l.action || (internal && l.raw))}
        {@const isOpen = open === l.id}
        <li>
          {#snippet row()}
            <Icon class={cn('mt-0.5 size-3.5 shrink-0', TONE[l.tone])} aria-hidden="true" />
            <span class="min-w-0">
              <span class="sr-only">{LEVEL[l.tone]}:</span>
              <span class="block text-[12.5px] break-words">{l.title}</span>
              <span class="text-muted-foreground block text-[11.5px]">{l.meta}</span>
            </span>
            <time class="mono text-muted-foreground pt-px text-[11px] whitespace-nowrap" datetime={l.time}>{whenText(l.time)}</time>
          {/snippet}
          {#if more}
            <button
              type="button"
              class="hover:bg-accent/40 focus-visible:ring-ring/50 grid w-full grid-cols-[14px_minmax(0,1fr)_auto] items-start gap-x-2.5 px-4 py-2.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset"
              aria-expanded={isOpen}
              aria-controls={`act-${l.id}`}
              onclick={() => (open = isOpen ? null : l.id)}
            >
              {@render row()}
            </button>
            {#if isOpen}
              <div id={`act-${l.id}`} class="px-4 pb-3 pl-[2.625rem] text-[12px]">
                {#if l.detail}<p>{l.detail}</p>{/if}
                {#if internal && l.raw}<p class="mono text-muted-foreground mt-1 text-[11px] break-all">{l.raw}</p>{/if}
                {#if l.action}
                  {@const a = l.action}
                  <Button variant="outline" size="sm" class="mt-2" onclick={() => onaction(a, l.channel)}>{a.label}</Button>
                {/if}
              </div>
            {/if}
          {:else}
            <div class="grid grid-cols-[14px_minmax(0,1fr)_auto] items-start gap-x-2.5 px-4 py-2.5">{@render row()}</div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <div class="flex items-center justify-between gap-2 border-t px-4 py-2.5 text-[12px]">
    <span class="text-muted-foreground">Applies, launch hooks and warnings</span>
    <Button variant="link" size="sm" class="h-auto px-0" onclick={onall}>All activity <ArrowRight aria-hidden="true" /></Button>
  </div>
</section>
