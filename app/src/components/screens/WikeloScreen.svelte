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
  import Empty from '@/components/common/Empty.svelte';
  import ReadProgress from '@/components/common/ReadProgress.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { WikeloDetail, WikeloList, WikeloNeed } from '@/lib/contract/types';
  import { amountText, durationText, filterTrades, groupTrades, limitText, repeatsName } from '@/lib/wikelo';
  import { guard } from '@/lib/loadstate';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let list = $state<WikeloList | null>(null);
  let listError = $state<ContractError | null>(null);
  let picked = $state<string | null>(null);
  let detail = $state<WikeloDetail | null>(null);
  /** The trade `detail` answers for: an older trade's answer never shows under another pick. */
  let detailFor = $state<string | null>(null);
  let detailError = $state<ContractError | null>(null);
  let detailRetry = $state(0);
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
    detailFor = null;
    void loadList();
  });

  $effect(() => {
    const id = picked;
    void detailRetry;
    const target = untrack(() => app.target);
    if (!id || !target) return;
    const current = detailGuard.next();
    detailLoading = true;
    detailError = null;
    api
      .wikeloDetail($state.snapshot(target), id)
      .then((d) => {
        if (!current()) return;
        detail = d;
        detailFor = id;
      })
      .catch((e) => {
        if (current()) detailError = toContractError(e);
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
  const trade = $derived(detailFor === picked ? (detail?.trade ?? null) : null);
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  const title = (t: { rewards: string[]; title: string }) => (t.rewards.length ? t.rewards.join(', ') : t.title);

  let listEl = $state<HTMLElement | null>(null);
  /** Arrow keys in the trade list: the next or previous trade, picked and focused. */
  function onListKey(e: KeyboardEvent) {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!by || !listEl) return;
    const buttons = [...listEl.querySelectorAll<HTMLButtonElement>('[data-trade-id]')];
    if (!buttons.length) return;
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const from = at >= 0 ? at : buttons.findIndex((b) => b.dataset.tradeId === picked);
    const next = buttons[Math.min(buttons.length - 1, Math.max(0, from + by))];
    if (!next) return;
    e.preventDefault();
    next.focus();
    next.scrollIntoView({ block: 'nearest' });
    picked = next.dataset.tradeId ?? picked;
  }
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
  <FullEmpty icon={Gift} title="No game channel yet">Set one up on Home first.</FullEmpty>
{:else if listError}
  <ErrorState title="Could not read Wikelo's trades" error={listError} onretry={loadList} />
{:else if !list}
  <div class="grid gap-3 md:grid-cols-[18rem_1fr]">
    <div class="grid content-start gap-2">{#each Array(10) as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
    <Skeleton class="h-80 w-full" />
  </div>
{:else if list.state === 'missing'}
  <FullEmpty icon={Gift} title="Game data of {app.target.channel} not read yet">
    Reading takes a minute or two and changes nothing in the game.{#if !app.channel?.set_up}{' '}Set up {app.target.channel} on Home first.{/if}
    {#snippet actions()}
      <Button disabled={reading || !app.channel?.set_up} onclick={readGameData}>
        <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
        {reading ? 'Reading game data…' : 'Read game data'}
      </Button>
      {#if reading}<ReadProgress class="basis-full" />{/if}
    {/snippet}
  </FullEmpty>
{:else}
  <div class="grid min-h-0 items-start gap-3 md:grid-cols-[18rem_minmax(0,1fr)]">
    <section class="bg-card flex min-h-0 flex-col rounded-lg border" aria-labelledby="wikelo-list-title">
      <h2 id="wikelo-list-title" class="sr-only">Wikelo trades</h2>
      <div class="grid gap-2 border-b p-2.5">
        <div class="relative">
          <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
          <Input
            type="search"
            class="h-8 pl-8"
            placeholder="Search trades, rewards, materials"
            aria-label="Search Wikelo trades"
            value={search}
            oninput={(e) => (search = (e.currentTarget as HTMLInputElement).value)}
            onkeydown={(e) => e.key === 'Escape' && search && (e.preventDefault(), (search = ''))}
          />
        </div>
        <p class="text-muted-foreground m-0 text-[12px]" aria-live="polite">{shown.length} of {list.trades.length} trades{list.build ? ` · ${list.build}` : ''}</p>
      </div>
      {#if !groups.length}
        <Empty class="px-3 text-[12px]">
          No trade matches.
          <Button variant="link" size="sm" class="h-auto p-0 text-[12px]" onclick={() => (search = '')}>Clear search</Button>
        </Empty>
      {:else}
        <!-- Arrow keys move between the trade buttons inside (handled once here). -->
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <nav bind:this={listEl} class="max-h-[calc(100vh-15rem)] overflow-y-auto py-1" aria-label="Wikelo trades by kind" onkeydown={onListKey}>
          {#each groups as g (g.kind)}
            <h3 class="eyebrow text-muted-foreground px-3 pt-2.5 pb-1">{g.label} <span class="mono font-normal">{g.trades.length}</span></h3>
            <ul class="m-0 list-none p-0">
              {#each g.trades as t (t.id)}
                {@const on = picked === t.id}
                <li>
                  <button
                    type="button"
                    data-trade-id={t.id}
                    class={cn(
                      'focus-visible:ring-ring/60 grid w-full px-3 py-1 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset',
                      on ? 'bg-primary/15 text-foreground' : 'hover:bg-muted',
                    )}
                    aria-current={on ? 'true' : undefined}
                    onclick={() => (picked = t.id)}
                  >
                    <span class={cn('truncate text-[13px]', on && 'font-medium')}>{title(t)}</span>
                    {#if !repeatsName(t.title, title(t))}<span class="text-muted-foreground truncate text-[11px]">{t.title}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/each}
        </nav>
      {/if}
    </section>

    <section class="bg-card grid min-w-0 content-start gap-4 rounded-lg border p-4" aria-busy={detailLoading}>
      {#if detailError}
        <ErrorState title="Could not read this trade" error={detailError} onretry={() => detailRetry++} />
      {:else if !trade}
        {#if detailLoading || (picked && detailFor !== picked)}
          <Skeleton class="h-60 w-full" />
        {:else if picked}
          <Empty>This trade has no details in this build.</Empty>
        {:else}
          <Empty>Pick a trade.</Empty>
        {/if}
      {:else}
        {@const heading = trade.rewards.length ? trade.rewards.map((r) => r.name).join(', ') : trade.summary.rewards.join(', ') || trade.summary.title}
        {@const limit = limitText(trade.summary.max_per_player)}
        <header class={cn('grid gap-1 transition-opacity', detailLoading && 'opacity-60')}>
          <h2 class="m-0 text-lg font-semibold">{heading}</h2>
          {#if !repeatsName(trade.summary.title, heading) || limit}
            <p class="text-muted-foreground m-0 text-[12px]">
              {#if !repeatsName(trade.summary.title, heading)}Wikelo's trade "{trade.summary.title}"{#if limit}{' · '}{/if}{/if}{limit}
            </p>
          {/if}
          {#if trade.summary.reward_guessed}
            <p class="text-warning m-0 text-[12px]">The game files name no reward for this trade; "{trade.summary.rewards.join(', ')}" is a guess from its name.</p>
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
          <p class="text-muted-foreground m-0 text-[12px]">The raw materials of every crafted hand-in, added up, as the blueprints ask for them.</p>
        </div>

        {#if trade.blueprints.length}
          <div class="grid gap-1 text-[13px]">
            <h3 class="m-0 text-sm font-semibold">Blueprints the trade awards</h3>
            <ul class="grid gap-0.5">
              {#each trade.blueprints as b (b.pool)}<li>{b.blueprints.length ? b.blueprints.join(', ') : b.pool}{b.chance !== null && b.chance < 1 ? ` (${Math.round(b.chance * 100)}% chance)` : ''}</li>{/each}
            </ul>
            <p class="text-muted-foreground m-0 text-[12px]">The game files do not say when in the trade you get them.</p>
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

        {#if devOn}
          <p class="text-muted-foreground m-0 text-[11px]">
            {trade.summary.source === 'contract' ? "Read from Wikelo's contract list" : "Read from the trade's template"}{trade.record ? ` (${trade.record})` : ''}.
          </p>
        {/if}
      {/if}
    </section>
  </div>
{/if}
