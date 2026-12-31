<script lang="ts">
  /**
   * Trade log (the plugin Trade log, experimental): the commodity trades of Game.log, newest first,
   * with the estimated trading result, the stock bought and not seen sold, "Read older game logs" and
   * Clear. Asks every 2 s while the window is visible; the answer has the trades only when they changed
   * (`stamp`). The words and filters are in lib/tradelog.ts.
   */
  import { untrack } from 'svelte';
  import ArrowDownToLine from '@lucide/svelte/icons/arrow-down-to-line';
  import ArrowUpFromLine from '@lucide/svelte/icons/arrow-up-from-line';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import History from '@lucide/svelte/icons/history';
  import Receipt from '@lucide/svelte/icons/receipt-text';
  import Trash from '@lucide/svelte/icons/trash-2';
  import * as Alert from '@/components/ui/alert';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Progress } from '@/components/ui/progress';
  import { Skeleton } from '@/components/ui/skeleton';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import Stat from '@/components/common/Stat.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { tradeLogApi, type TradeLogLedger, type TradeLogRow, type TradeLogStatus } from '@/lib/contract/tradelog';
  import { NO_FILTER, TEXT, amount, commoditiesOf, filterRows, money, oldLogsSpoken, oldLogsText, readerView, refusedText, resultOf, rowsOf, sessionsOf, unitPrice, validFilter, when, whenLines, whenShort, whereOf, type TradeFilter } from '@/lib/tradelog';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';
  import { windowRange } from '@/lib/virtual';

  const POLL_MS = 2000;
  const ALL = 'all';

  let status = $state.raw<TradeLogStatus | null>(null);
  let ledger = $state.raw<TradeLogLedger | null>(null);
  let error = $state.raw<{ message: string; detail: string | null } | null>(null);
  /** The channel picked here; null: the one the reader follows. */
  let picked = $state<string | null>(null);
  let filter = $state.raw<TradeFilter>(NO_FILTER);
  let shown = $state(document.visibilityState === 'visible');
  let again = $state(0);
  let asking = $state(false);
  let clearing = $state(false);

  /** The ledger on show, as the backend names it; not state: the page never draws it. */
  let stamp: string | null = null;

  // Every 2 s while the window is visible, and at once after a button. Primitive dependencies only.
  $effect(() => {
    void again;
    const channel = picked;
    if (!shown) return;
    let alive = true;
    let busy = false;
    const poll = async () => {
      if (busy) return;
      busy = true;
      try {
        const v = await tradeLogApi.view(channel, stamp);
        if (!alive) return;
        status = v.status;
        if (v.ledger) ledger = v.ledger;
        stamp = v.stamp;
        error = null;
      } catch (e) {
        if (alive) error = toContractError(e);
      } finally {
        busy = false;
      }
    };
    void untrack(poll);
    const t = setInterval(poll, POLL_MS);
    return () => {
      alive = false;
      clearInterval(t);
    };
  });

  const rows = $derived(rowsOf(ledger));
  const sessions = $derived(sessionsOf(ledger));
  const held = $derived(Array.isArray(ledger?.held) ? ledger.held : []);
  const channels = $derived(Array.isArray(ledger?.channels) ? ledger.channels : []);
  const f = $derived(validFilter(filter, rows));
  const list = $derived(filterRows(rows, f));
  const filtered = $derived(f.session !== null || f.commodity !== null || f.side !== null);
  const commodities = $derived([{ id: ALL, label: 'All commodities' }, ...commoditiesOf(rows).map((c) => ({ id: c.id, label: c.name }))]);
  const sessionOptions = $derived([{ id: ALL, label: 'All sessions' }, ...sessions.map((s) => ({ id: String(s.run_ms), label: `${when(s.run_ms)} (${s.sums.trades})` }))]);
  /** The session the first number is of: the one picked, else the newest with a trade. */
  const session = $derived(sessions.find((s) => s.run_ms === f.session) ?? sessions[0] ?? null);
  const sessionResult = $derived(session ? resultOf(rows, session.sums.result, session.run_ms) : null);
  const allResult = $derived(ledger ? resultOf(rows, ledger.sums.result) : null);
  const reader = $derived(status ? readerView(status) : null);
  const old = $derived(status?.old_logs ?? null);
  const oldText = $derived(old ? oldLogsText(old) : null);
  const reading = $derived(old?.state === 'reading');
  const nothingAtAll = $derived(rows.length === 0 && channels.length <= 1);

  async function readOld() {
    asking = true;
    try {
      status = await tradeLogApi.readOld();
      again++;
    } catch (e) {
      toast('error', 'The older game logs were not read', toContractError(e).message);
    } finally {
      asking = false;
    }
  }
  /** Throws to keep the dialog open with the reason. */
  async function clear() {
    status = await tradeLogApi.clear();
    filter = NO_FILTER;
    picked = null;
    again++;
    toast('success', 'Trade log cleared');
  }

  // ---- The table: only the rows in view are drawn ----
  let boxW = $state(0);
  let boxH = $state(480);
  let headH = $state(33);
  let top = $state(0);
  let scroller = $state<HTMLElement | null>(null);
  /** Three columns, the rest as lines under the commodity and the total. Below 900 px the eight leave the commodity no room. */
  const narrow = $derived(boxW > 0 && boxW < 900);
  const ROW = $derived(narrow ? 66 : 46);
  const range = $derived(windowRange(top - headH, boxH, ROW, list.length));
  const drawn = $derived(list.slice(range.first, range.end));
  const columns = $derived(narrow ? 3 : 8);
  const listKey = $derived(`${ledger?.channel}/${f.session}/${f.commodity}/${f.side}`);
  $effect(() => {
    void listKey;
    if (scroller) scroller.scrollTop = 0;
    top = 0;
  });
  const td = 'overflow-hidden border-b px-2.5 align-middle';
  const th = 'bg-card text-muted-foreground sticky top-0 z-[1] border-b px-2.5 py-2 text-[12px] font-medium';
</script>

<svelte:document onvisibilitychange={() => (shown = document.visibilityState === 'visible')} />

{#snippet side(r: TradeLogRow)}
  <span class="inline-flex items-center gap-1 whitespace-nowrap">
    {#if r.side === 'buy'}<ArrowDownToLine class="text-info size-3.5 shrink-0" aria-hidden="true" /> Bought{:else}<ArrowUpFromLine class="text-primary size-3.5 shrink-0" aria-hidden="true" /> Sold{/if}
  </span>
{/snippet}

{#snippet result(r: TradeLogRow)}
  {#if r.refused !== null}
    <div class="text-warning font-medium">Refused</div>
    <div class="text-muted-foreground truncate text-[11.5px]" title={`${refusedText(r.refused)} (${r.refused})`}>{refusedText(r.refused)}</div>
  {:else if r.result && r.result.result !== null}
    <div class={cn('mono font-semibold', r.result.result < 0 ? 'text-destructive' : r.result.result > 0 && 'text-success')}>{money(r.result.result, true)}</div>
    {#if r.result.other_sales > 0}<div class={cn('text-muted-foreground text-[11.5px]', narrow ? 'leading-tight' : 'truncate')} title={`${money(r.result.other_sales)} aUEC of this sale has no known purchase and is not in the result.`}>{money(r.result.other_sales)} unmatched</div>{/if}
  {:else if r.side === 'sell'}
    <div class={cn('text-muted-foreground text-[12px]', narrow ? 'leading-tight' : 'truncate')} title={TEXT.others}>No known purchase</div>
  {:else}
    <span class="text-muted-foreground" aria-hidden="true">—</span><span class="sr-only">None for a purchase</span>
  {/if}
{/snippet}

{#snippet oldButton()}
  <Button variant="outline" size="sm" class="pointer-coarse:min-h-11" disabled={asking || reading || !status?.channel} onclick={readOld}><History aria-hidden="true" /> {reading ? 'Reading older logs…' : 'Read older game logs'}</Button>
{/snippet}

{#if !ledger || !status}
  {#if error}
    <ErrorState title="The trade log could not be loaded" {error} onretry={() => again++} />
  {:else}
    <div class="grid gap-3" role="status" aria-label="Loading the trade log">
      <div class="grid grid-cols-2 gap-2 lg:grid-cols-4">{#each [0, 1, 2, 3] as i (i)}<Skeleton class="h-[86px] w-full" />{/each}</div>
      <Skeleton class="h-72 w-full" />
    </div>
  {/if}
{:else}
  <div class="grid grid-cols-1 gap-3">
    <div class="flex flex-wrap items-center gap-2">
      {#if reader}<ToneBadge tone={reader.tone} label={reader.label} hint={reader.hint} />{/if}
      {#if channels.length > 1}
        <SelectField ariaLabel="Channel" class="min-w-20 pointer-coarse:min-h-11" options={channels.map((c) => ({ id: c, label: `${c} trades` }))} value={ledger.channel} onchange={(c) => (picked = c)} />
      {/if}
      <div class="ml-auto flex flex-wrap gap-2">
        {@render oldButton()}
        <Button variant="ghost" size="sm" class="pointer-coarse:min-h-11" disabled={nothingAtAll && !status.error} onclick={() => (clearing = true)}><Trash aria-hidden="true" /> Clear…</Button>
      </div>
    </div>

    <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.note}</p>

    {#if error}
      <Alert.Root variant="warning" role="alert">
        <CircleAlert aria-hidden="true" />
        <Alert.Title>The list is not up to date</Alert.Title>
        <Alert.Description>{error.message}</Alert.Description>
      </Alert.Root>
    {/if}
    {#if status.error}
      <Alert.Root variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <Alert.Title>A file of the trade log could not be used</Alert.Title>
        <Alert.Description class="text-foreground! break-words">{status.error}</Alert.Description>
      </Alert.Root>
    {/if}
    <!-- Always there, so a screen reader hears it change: the start and the end, not every count. -->
    <p class="sr-only" role="status">{old ? oldLogsSpoken(old) : ''}</p>
    {#if old && oldText}
      <div class="bg-card grid gap-1.5 rounded-lg border px-3 py-2 text-[12.5px]">
        <p aria-hidden="true">{oldText}</p>
        {#if reading}<Progress value={old.files_read + old.files_failed} max={Math.max(1, old.files)} aria-label="Older game logs read" />{/if}
      </div>
    {/if}

    {#if rows.length === 0}
      <FullEmpty icon={Receipt} title={status.reader === 'no-channel' ? 'No game channel found' : status.error ? 'No trades to show' : 'No trades yet'}>
        {#if status.reader === 'no-channel'}
          The trade log follows the Game.log of an installed game channel. Set the game folder in Settings.
        {:else if status.error}
          The message above says which file and why.
        {:else}
          Buy or sell at a commodity terminal in the game and it shows here.{#if status.channel}{' '}Trades from earlier may be in the older logs the game keeps for {status.channel}.{/if}
        {/if}
      </FullEmpty>
    {:else}
      <div class="grid grid-cols-1 gap-2 min-[480px]:grid-cols-2 xl:grid-cols-4">
        <Stat label={f.session === null ? 'Estimated trading result, last session' : 'Estimated trading result, session'} value={sessionResult === null ? '—' : `${money(sessionResult, true)} aUEC`} hint={sessionResult === null ? 'No sale matched to a purchase' : session ? `Session of ${when(session.run_ms)}` : null} />
        <Stat label="Estimated trading result, all sessions" value={allResult === null ? '—' : `${money(allResult, true)} aUEC`} hint={allResult === null ? 'No sale matched to a purchase' : `${sessions.length} ${sessions.length === 1 ? 'session' : 'sessions'} with trades`} />
        <Stat label="Held stock, at cost" value={`${money(ledger.held_cost)} aUEC`} hint={ledger.stale_cost > 0 ? `And ${money(ledger.stale_cost)} aUEC older than 30 days` : 'Bought and not seen sold'} />
        <Stat label="Sales with no known purchase" value={`${money(ledger.sums.other_sales)} aUEC`} hint="Not in the result" />
      </div>

      <div class="grid grid-cols-1 gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <h2 id="trades-title" class="mr-auto text-[14px] font-semibold">Trades <span class="text-muted-foreground font-normal" role={reading ? undefined : 'status'}>{filtered ? `${list.length.toLocaleString('en-US')} of ${rows.length.toLocaleString('en-US')}` : rows.length.toLocaleString('en-US')}</span></h2>
          <SelectField ariaLabel="Session" class="max-w-full pointer-coarse:min-h-11" options={sessionOptions} value={f.session === null ? ALL : String(f.session)} onchange={(v) => (filter = { ...f, session: v === ALL ? null : Number(v) })} />
          <SelectField ariaLabel="Commodity" class="max-w-60 pointer-coarse:min-h-11" options={commodities} value={f.commodity ?? ALL} onchange={(v) => (filter = { ...f, commodity: v === ALL ? null : v })} />
          <Segmented ariaLabel="Bought or sold" size="sm" options={[{ id: ALL, label: 'All' }, { id: 'buy', label: 'Bought' }, { id: 'sell', label: 'Sold' }]} value={f.side ?? ALL} onchange={(v) => (filter = { ...f, side: v === 'buy' || v === 'sell' ? v : null })} />
        </div>
        <!-- Focusable: the arrow keys scroll it. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div bind:this={scroller} bind:clientWidth={boxW} bind:clientHeight={boxH} onscroll={() => (top = scroller?.scrollTop ?? 0)} role="region" aria-labelledby="trades-title" tabindex="0" class="bg-card focus-visible:ring-ring/60 max-h-[max(20rem,60vh)] overflow-auto rounded-lg border outline-none focus-visible:ring-2">
          <table class="w-full table-fixed border-separate border-spacing-0 text-[13px]" aria-rowcount={list.length + 1}>
            <thead bind:offsetHeight={headH}>
              {#if narrow}
                <tr aria-rowindex={1}>
                  <th scope="col" class={cn(th, 'text-left')}>Trade</th>
                  <th scope="col" class={cn(th, 'w-[27%] text-right')}>aUEC</th>
                  <th scope="col" class={cn(th, 'w-[31%] text-right')} title="Estimated trading result" aria-label="Estimated trading result">Est. result</th>
                </tr>
              {:else}
                <tr aria-rowindex={1}>
                  <th scope="col" class={cn(th, 'w-[118px] text-left')}>Time</th>
                  <th scope="col" class={cn(th, 'w-[84px] text-left')}>Type</th>
                  <th scope="col" class={cn(th, 'text-left')}>Commodity</th>
                  <th scope="col" class={cn(th, 'w-[92px] text-right')}>Amount</th>
                  <th scope="col" class={cn(th, 'w-[92px] text-right')}>aUEC</th>
                  <th scope="col" class={cn(th, 'w-[108px] text-right')}>Per SCU</th>
                  <th scope="col" class={cn(th, 'w-[17%] text-left')}>Place or shop</th>
                  <th scope="col" class={cn(th, 'w-[138px] text-right')} title="Estimated trading result" aria-label="Estimated trading result">Est. result</th>
                </tr>
              {/if}
            </thead>
            <tbody>
              {#if list.length === 0}
                <Empty colspan={columns}>No trade matches these filters.{#snippet action()}<Button variant="outline" size="sm" onclick={() => (filter = NO_FILTER)}>Clear filters</Button>{/snippet}</Empty>
              {/if}
              {#if range.first > 0}<tr aria-hidden="true"><td colspan={columns} class="p-0" style="height: {range.first * ROW}px"></td></tr>{/if}
              {#each drawn as r, i (`${r.t_ms}/${r.side}/${r.commodity}/${r.quantity}/${r.total}/${r.shop}`)}
                {const at = $derived(whereOf(r))}
                {const made = $derived(whenLines(r.t_ms))}
                {const price = $derived(unitPrice(r.total, r.quantity, r.unit))}
                <tr aria-rowindex={range.first + i + 2} data-trade={r.side} class={cn('hover:bg-accent/45', r.refused !== null && 'text-muted-foreground')} style="height: {ROW}px">
                  {#if narrow}
                    <td class={td}>
                      <div class="truncate font-medium" title={r.name}>{r.name}</div>
                      <div class="text-muted-foreground flex min-w-0 gap-1.5 text-[11.5px]">{@render side(r)}<span class="truncate" title={at.full}>{at.text}</span></div>
                      <div class="text-muted-foreground truncate text-[11.5px]" title={when(r.t_ms)}>{whenShort(r.t_ms)}</div>
                    </td>
                    <td class={cn(td, 'text-right')}>
                      <div class="mono">{money(r.total)}</div>
                      <div class="text-muted-foreground truncate text-[11.5px]">{amount(r.quantity, r.unit)}</div>
                      {#if price}<div class="text-muted-foreground truncate text-[11.5px]">{price}{r.unit === 'item' ? '' : '/SCU'}</div>{/if}
                    </td>
                  {:else}
                    <td class={cn(td, 'text-muted-foreground whitespace-nowrap')} title={when(r.t_ms)}>
                      <div>{made.date}</div>
                      <div class="text-[11.5px]">{made.time}</div>
                    </td>
                    <td class={td}>{@render side(r)}</td>
                    <td class={td}>
                      <div class="truncate font-medium" title={r.name}>{r.name}</div>
                      {#if r.auto_load}<div class="text-muted-foreground truncate text-[11.5px]" title="The log does not name the fee, so it is in no number here.">Auto-loading</div>{/if}
                    </td>
                    <td class={cn(td, 'mono text-right whitespace-nowrap')}>{amount(r.quantity, r.unit)}</td>
                    <td class={cn(td, 'mono text-right whitespace-nowrap')}>{money(r.total)}</td>
                    <td class={cn(td, 'mono text-muted-foreground text-right whitespace-nowrap')}>{price ?? '—'}</td>
                    <td class={td}><div class="truncate" title={at.full}>{at.text}</div></td>
                  {/if}
                  <td class={cn(td, 'text-right')}>{@render result(r)}</td>
                </tr>
              {/each}
              {#if range.end < list.length}<tr aria-hidden="true"><td colspan={columns} class="p-0" style="height: {(list.length - range.end) * ROW}px"></td></tr>{/if}
            </tbody>
          </table>
        </div>
      </div>

      {#if held.length}
        <Card.Root>
          <Card.Header>
            <Card.Title>Held stock</Card.Title>
            <Card.Description>{TEXT.held}</Card.Description>
          </Card.Header>
          <Card.Content>
            <table class="w-full border-separate border-spacing-0 text-[13px]" data-held>
              <thead>
                <tr class="text-muted-foreground text-[12px] [&>th]:border-b [&>th]:py-1.5 [&>th]:font-medium">
                  <th scope="col" class="text-left">Commodity</th>
                  <th scope="col" class="pl-3 text-right">Amount</th>
                  <th scope="col" class="pl-3 text-right">Cost, aUEC</th>
                  <th scope="col" class="pl-3 text-right max-sm:hidden">Per SCU</th>
                </tr>
              </thead>
              <tbody>
                {#each held as h (h.commodity)}
                  <tr class="[&>td]:border-b [&>td]:py-1.5 last:[&>td]:border-b-0">
                    <td class="min-w-0 break-words">{h.name}{#if h.stale_quantity > 0}<div class="text-muted-foreground text-[11.5px]">Older than 30 days: {amount(h.stale_quantity, 'centi_scu')}, {money(h.stale_cost)} aUEC</div>{/if}</td>
                    <td class="mono pl-3 text-right whitespace-nowrap">{amount(h.quantity, 'centi_scu')}</td>
                    <td class="mono pl-3 text-right whitespace-nowrap">{money(h.cost)}</td>
                    <td class="mono text-muted-foreground pl-3 text-right whitespace-nowrap max-sm:hidden">{unitPrice(h.cost, h.quantity, 'centi_scu') ?? '—'}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </Card.Content>
        </Card.Root>
      {/if}
    {/if}
  </div>
{/if}

<ActionDialog bind:open={clearing} title="Clear the trade log?" description={TEXT.clear} confirmLabel="Clear trades" busyLabel="Clearing…" destructive onconfirm={clear} />
