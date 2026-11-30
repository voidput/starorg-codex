<script lang="ts">
  /**
   * Wikelo: every trade Wikelo offers, from the channel's cached data, and for one trade what
   * to bring: each hand-in, how it is crafted when a blueprint makes it (down to raw
   * materials), and the totals for the whole trade. A slot with a choice (any one of two
   * lattices) is listed apart from the fixed totals. What the files do not say is said: a
   * reward read from the trade's name is marked, and when a blueprint the trade awards is
   * granted is not stated. Nothing loads before the screen opens; stale answers are ignored.
   */
  import { untrack } from 'svelte';
  import Gift from '@lucide/svelte/icons/gift';
  import Search from '@lucide/svelte/icons/search';
  import DatabaseZap from '@lucide/svelte/icons/database-zap';
  import Hammer from '@lucide/svelte/icons/hammer';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import ReadProgress from '@/components/common/ReadProgress.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { WikeloDetail, WikeloList, WikeloNeed } from '@/lib/contract/types';
  import { amountText, durationText, filterTrades, groupTrades, limitText } from '@/lib/wikelo';
  import { guard } from '@/lib/loadstate';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let list = $state<WikeloList | null>(null);
  let listError = $state<ContractError | null>(null);
  let picked = $state<string | null>(null);
  let detail = $state<WikeloDetail | null>(null);
  let detailLoading = $state(false);
  let search = $state('');
  let reading = $state(false);
  const detailGuard = guard();

  async function loadList() {
    const target = untrack(() => app.target);
    listError = null;
    try {
      list = await api.wikeloList(target ? $state.snapshot(target) : null);
      if (list.trades.length && !list.trades.some((t) => t.id === picked)) picked = list.trades[0].id;
    } catch (e) {
      listError = toContractError(e);
    }
  }

  // Again when the channel changes (the key, not the object).
  $effect(() => {
    void app.targetKey;
    list = null;
    detail = null;
    void loadList();
  });

  $effect(() => {
    const id = picked;
    const target = untrack(() => app.target);
    if (!id || !target) return;
    const current = detailGuard.next();
    detailLoading = true;
    api
      .wikeloDetail($state.snapshot(target), id)
      .then((d) => {
        if (current()) detail = d;
      })
      .catch((e) => {
        if (current()) toast('error', 'Could not load the trade', toContractError(e).message);
      })
      .finally(() => {
        if (current()) detailLoading = false;
      });
  });

  async function readGameData() {
    if (!app.target) return;
    reading = true;
    try {
      await api.readGameData($state.snapshot(app.target));
      await app.refresh();
      await loadList();
    } catch (e) {
      toast('error', 'Could not read the game data', toContractError(e).message);
    } finally {
      reading = false;
    }
  }

  const shown = $derived(list ? filterTrades(list.trades, search) : []);
  const groups = $derived(groupTrades(shown));
  const trade = $derived(detail?.trade ?? null);
</script>

{#snippet need(n: WikeloNeed, depth: number)}
  <li class={cn('grid gap-1', depth > 0 && 'border-l pl-3')}>
    <span class="flex flex-wrap items-baseline gap-x-2">
      <span class={cn(depth === 0 && 'font-medium')}>{amountText(n)}</span>
      {#if n.recipe}
        <span class="text-muted-foreground inline-flex items-center gap-1 text-[12px]">
          <Hammer class="size-3" aria-hidden="true" /> crafted: {n.recipe.crafts === 1 ? '1 craft' : `${n.recipe.crafts} crafts`}{n.recipe.seconds ? `, ${durationText(n.recipe.seconds)}` : ''}
        </span>
      {/if}
    </span>
    {#if n.recipe}
      <ul class="grid gap-1.5">
        {#each n.recipe.parts as part, i (i)}
          {#if part.pick >= part.options.length}
            {#each part.options as o, j (j)}
              <li class="grid gap-0.5">
                {#if part.label}<span class="text-muted-foreground text-[11px] tracking-wide uppercase">{part.label}</span>{/if}
                <ul class="grid gap-1">{@render need(o, depth + 1)}</ul>
              </li>
            {/each}
          {:else}
            <li class="grid gap-0.5">
              <span class="text-muted-foreground text-[11px] tracking-wide uppercase">{part.label ?? 'Choose'} · any {part.pick} of</span>
              <ul class="grid gap-1">
                {#each part.options as o, j (j)}{@render need(o, depth + 1)}{/each}
              </ul>
            </li>
          {/if}
        {/each}
      </ul>
      {#if n.recipe.more_tiers || n.recipe.other_blueprints}
        <span class="text-muted-foreground text-[11px]">
          {n.recipe.more_tiers ? 'The blueprint has more tiers; the first is shown.' : ''}
          {n.recipe.other_blueprints ? `${n.recipe.other_blueprints} other blueprint${n.recipe.other_blueprints === 1 ? '' : 's'} also make it; the first is shown.` : ''}
        </span>
      {/if}
    {/if}
  </li>
{/snippet}

{#if !app.target}
  <FullEmpty icon={Gift} title="No game channel">Wikelo's trades come from a channel's game data. Set up an install on Home first.</FullEmpty>
{:else if listError}
  <ErrorState title="Could not read Wikelo's trades" error={listError} onretry={loadList} />
{:else if !list}
  <div class="grid gap-3 md:grid-cols-[18rem_1fr]">
    <div class="grid content-start gap-2">{#each Array(10) as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
    <Skeleton class="h-80 w-full" />
  </div>
{:else if list.state === 'missing'}
  <FullEmpty icon={Gift} title="Wikelo's trades not read yet">
    The trades, what each gives and what to bring come from the game data of {app.target.channel}. Nothing is written to the game; the first read of a build takes a minute or two.
    {#snippet actions()}
      <Button disabled={reading || !app.channel?.set_up} onclick={readGameData}>
        <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
        {reading ? 'Reading game data…' : 'Read game data'}
      </Button>
      {#if reading}<ReadProgress class="basis-full" />{/if}
    {/snippet}
  </FullEmpty>
{:else}
  <div class="grid min-h-0 gap-3 md:grid-cols-[18rem_minmax(0,1fr)]">
    <nav class="grid min-h-0 content-start gap-2" aria-label="Wikelo trades">
      <div class="relative">
        <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
        <Input class="pl-7" placeholder="Search trades, rewards, materials" bind:value={search} aria-label="Search Wikelo trades" />
      </div>
      <p class="text-muted-foreground m-0 text-[12px]">{shown.length} of {list.trades.length} trades{list.build ? ` · ${list.build}` : ''}</p>
      <div class="grid max-h-[70dvh] content-start gap-3 overflow-y-auto pr-1">
        {#each groups as g (g.kind)}
          <section class="grid gap-0.5" aria-label={g.label}>
            <h3 class="text-muted-foreground m-0 text-[11px] font-medium tracking-wide uppercase">{g.label} · {g.trades.length}</h3>
            {#each g.trades as t (t.id)}
              <button
                type="button"
                class={cn('hover:bg-accent focus-visible:ring-ring/60 grid rounded-md px-2 py-1 text-left outline-none focus-visible:ring-2', picked === t.id && 'bg-accent')}
                aria-current={picked === t.id ? 'true' : undefined}
                onclick={() => (picked = t.id)}
              >
                <span class="truncate text-[13px]">{t.rewards.length ? t.rewards.join(', ') : t.title}</span>
                <span class="text-muted-foreground truncate text-[11px]">{t.title}</span>
              </button>
            {/each}
          </section>
        {:else}
          <p class="text-muted-foreground text-[12px]">No trade holds every word of the search.</p>
        {/each}
      </div>
    </nav>

    <section class="bg-card grid min-w-0 content-start gap-4 rounded-lg border p-4" aria-busy={detailLoading} aria-live="polite">
      {#if !trade}
        {#if detailLoading}<Skeleton class="h-60 w-full" />{:else}<p class="text-muted-foreground">Pick a trade.</p>{/if}
      {:else}
        <header class="grid gap-1">
          <h2 class="m-0 text-lg font-semibold">{trade.rewards.length ? trade.rewards.map((r) => r.name).join(', ') : trade.summary.rewards.join(', ') || trade.summary.title}</h2>
          <p class="text-muted-foreground m-0 text-[12px]">
            Wikelo's trade "{trade.summary.title}"{limitText(trade.summary.max_per_player) ? ` · ${limitText(trade.summary.max_per_player)}` : ''}
          </p>
          {#if trade.summary.reward_guessed}
            <p class="text-warning m-0 text-[12px]">The files name no reward for this trade: "{trade.summary.rewards.join(', ')}" is read from its name.</p>
          {/if}
          {#if trade.description}<p class="m-0 text-[13px] whitespace-pre-line">{trade.description}</p>{/if}
        </header>

        <div class="grid gap-2">
          <h3 class="m-0 text-sm font-semibold">Hand in</h3>
          <ul class="grid gap-3 text-[13px]">
            {#each trade.hand_ins as n, i (i)}{@render need(n, 0)}{/each}
          </ul>
        </div>

        <div class="grid gap-2 rounded-md border p-3">
          <h3 class="m-0 text-sm font-semibold">Everything you need</h3>
          {#if trade.totals.fixed.length}
            <ul class="grid gap-0.5 text-[13px]">
              {#each trade.totals.fixed as a (a.key + a.unit)}<li>{amountText(a)}</li>{/each}
            </ul>
          {/if}
          {#each trade.totals.choices as c (c.label)}
            <div class="grid gap-0.5 text-[13px]">
              <span class="text-muted-foreground text-[12px]">{c.label}: any {c.pick} of</span>
              <ul class="grid gap-0.5 pl-3">
                {#each c.options as o (o.key + o.unit)}<li>{amountText(o)}</li>{/each}
              </ul>
            </div>
          {/each}
          {#if trade.totals.craft_seconds}
            <p class="text-muted-foreground m-0 text-[12px]">Crafting time, every craft: {durationText(trade.totals.craft_seconds)}.</p>
          {/if}
          <p class="text-muted-foreground m-0 text-[12px]">Raw materials of the crafted hand-ins, summed; amounts and qualities as the blueprints state them.</p>
        </div>

        {#if trade.blueprints.length}
          <div class="grid gap-1 text-[13px]">
            <h3 class="m-0 text-sm font-semibold">Blueprints the trade awards</h3>
            <ul class="grid gap-0.5">
              {#each trade.blueprints as b (b.pool)}<li>{b.blueprints.length ? b.blueprints.join(', ') : b.pool}{b.chance !== null && b.chance < 1 ? ` (${Math.round(b.chance * 100)}% chance)` : ''}</li>{/each}
            </ul>
            <p class="text-muted-foreground m-0 text-[12px]">When in the trade they are granted is not stated in the files.</p>
          </div>
        {/if}

        {#if trade.reputation.some((r) => r.amount)}
          <p class="m-0 text-[13px]">
            <span class="font-semibold">Reputation:</span>
            {trade.reputation
              .filter((r) => r.amount)
              .map((r) => `${r.amount} ${(r.faction ?? '').replace(/^FactionReputation_/, '')}`.trim())
              .join(', ')}
          </p>
        {/if}

        <p class="text-muted-foreground m-0 text-[11px]">
          {trade.summary.source === 'contract' ? "Read from Wikelo's contract list" : "Read from the trade's template"}{trade.record ? ` (${trade.record})` : ''}.
        </p>
      {/if}
    </section>
  </div>
{/if}
