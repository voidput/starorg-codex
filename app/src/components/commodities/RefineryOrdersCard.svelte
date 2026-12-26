<script lang="ts">
  /**
   * Refinery orders (Mining tab): the player's own refinery work orders with a live countdown,
   * kept in a file of the app (lib/refinery.ts). The list and the Game.log watcher live in the
   * app-level store (stores/refinery.svelte.ts): while Live telemetry runs with "Read Game.log
   * events" on, a refinery notice marks that station's soonest unfinished orders READY whichever
   * screen is open. This card only shows and edits the list; no game file is touched.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Check from '@lucide/svelte/icons/check';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Eraser from '@lucide/svelte/icons/eraser';
  import Timer from '@lucide/svelte/icons/timer';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import CollapsibleCard from '@/components/common/CollapsibleCard.svelte';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { refinery } from '@/lib/stores/refinery.svelte';
  import {
    MAX_HOURS,
    MAX_ORDERS,
    addOrder,
    clearFinished,
    deleteOrder,
    editOrder,
    inputProblem,
    isFinished,
    markReady,
    orderLabel,
    orderStatus,
    sortOrders,
    stationNames,
    timeLeftMs,
    timeLeftText,
    type RefineryOrder,
  } from '@/lib/refinery';
  import { cn } from '@/lib/utils';

  const orders = $derived(refinery.orders);
  let now = $state(Date.now());
  /** The order being edited, or null (the form adds). */
  let editing = $state<string | null>(null);
  let station = $state('');
  let ores = $state('');
  let note = $state('');
  let hours = $state<number | null>(null);
  let minutes = $state<number | null>(null);
  /** Edit form: the time fields were touched (else the countdown is kept). */
  let timeTouched = $state(false);
  let problem = $state<string | null>(null);
  const save = (list: RefineryOrder[]) => refinery.save(list);

  // The countdown ticks once a second while an order is still running.
  const running = $derived(orders.some((o) => o.state !== 'ready' && o.readyAtMs > now));
  $effect(() => {
    if (!running) return;
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  const shown = $derived(sortOrders(orders, now));
  const finished = $derived(orders.filter((o) => isFinished(o, now)).length);
  const suggestions = $derived(stationNames(orders));
  const full = $derived(!editing && orders.length >= MAX_ORDERS);

  /** An empty number field is 0. */
  const num = (v: number | null | undefined) => (typeof v === 'number' && !Number.isNaN(v) ? v : 0);

  function reset() {
    editing = null;
    station = ores = note = '';
    hours = minutes = null;
    timeTouched = false;
    problem = null;
  }

  function startEdit(o: RefineryOrder) {
    editing = o.id;
    station = o.station;
    ores = o.ores;
    note = o.note;
    // The time left now, rounded up to the minute, as a starting point.
    const left = Math.ceil(timeLeftMs(o, Date.now()) / 60_000);
    hours = Math.min(MAX_HOURS, Math.floor(left / 60));
    minutes = left % 60;
    timeTouched = false;
    problem = null;
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const t = Date.now();
    const input = { station, ores, note, hours: num(hours), minutes: num(minutes) };
    if (editing) {
      const keepTime = !timeTouched;
      const p = keepTime ? (station.trim() ? null : 'Name the station.') : inputProblem(input);
      if (p) return void (problem = p);
      const next = editOrder(orders, editing, keepTime ? { station, ores, note } : { station, ores, note, hours: input.hours, minutes: input.minutes }, t);
      if (!next) return void (problem = 'This order is gone.');
      save(next);
    } else {
      const p = inputProblem(input);
      if (p) return void (problem = p);
      const next = addOrder(orders, input, t);
      if (!next) return void (problem = `At most ${MAX_ORDERS} orders: clear some first.`);
      save(next);
    }
    now = t;
    reset();
  }

  function remove(id: string) {
    if (editing === id) reset();
    save(deleteOrder(orders, id));
  }

  const dueText = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  const FIELD = 'grid gap-1 text-[12px] font-medium';
</script>

<CollapsibleCard key="mining.refinery" id="refinery-orders" class="min-w-0">
  <Card.Header>
    <Card.Title>Refinery orders</Card.Title>
    <Card.Description>
      Your work orders and when they are due, kept on this PC only.
      {#if refinery.watching}Live telemetry is reading Game.log: a refinery notice marks that station's soonest orders READY.{:else if telemetry.enabled}With Live telemetry running and "Read Game.log events" on, a refinery notice marks that station's soonest orders READY.{/if}
    </Card.Description>
    <Card.Action>
      <Button variant="outline" size="sm" disabled={!finished} onclick={() => save(clearFinished(orders, Date.now()))}>
        <Eraser aria-hidden="true" /> Clear finished{#if finished}{' '}({finished}){/if}
      </Button>
    </Card.Action>
  </Card.Header>
  <Card.Content class="grid gap-3">
    <form class="grid items-end gap-2 sm:grid-cols-[minmax(9rem,1.3fr)_minmax(8rem,1.2fr)_4.5rem_4.5rem_minmax(8rem,1fr)_auto]" onsubmit={submit} novalidate aria-label={editing ? 'Edit refinery order' : 'Add refinery order'}>
      <label class={FIELD}>
        Station
        <Input class="h-8" bind:value={station} list="refinery-stations" maxlength={80} placeholder="Refinery station" autocomplete="off" />
      </label>
      <label class={FIELD}>
        Ores
        <Input class="h-8" bind:value={ores} maxlength={200} placeholder="e.g. Gold 24 SCU" autocomplete="off" />
      </label>
      <label class={FIELD}>
        Hours
        <Input class="h-8 tabular-nums" type="number" min={0} max={MAX_HOURS} step={1} inputmode="numeric" bind:value={hours} oninput={() => (timeTouched = true)} placeholder="0" />
      </label>
      <label class={FIELD}>
        Minutes
        <Input class="h-8 tabular-nums" type="number" min={0} max={59} step={1} inputmode="numeric" bind:value={minutes} oninput={() => (timeTouched = true)} placeholder="0" />
      </label>
      <label class={FIELD}>
        Note
        <Input class="h-8" bind:value={note} maxlength={200} placeholder="Optional" autocomplete="off" />
      </label>
      <div class="flex gap-1.5">
        {#if editing}
          <Button type="submit" size="default"><Check aria-hidden="true" /> Save</Button>
          <Button type="button" variant="ghost" onclick={reset}>Cancel</Button>
        {:else}
          <Button type="submit" disabled={full || !refinery.loaded}><Plus aria-hidden="true" /> Add</Button>
        {/if}
      </div>
      <datalist id="refinery-stations">
        {#each suggestions as s (s)}<option value={s}></option>{/each}
      </datalist>
    </form>
    {#if problem}<p class="text-destructive text-[12px]" role="alert">{problem}</p>{/if}
    {#if refinery.problem}<p class="text-destructive text-[12px]" role="alert">{refinery.problem}</p>{/if}
    {#if editing}<p class="text-muted-foreground text-[11.5px]">Leave the time as it is to keep the countdown; change it to restart from now (a READY order runs again).</p>{/if}

    {#if !refinery.loaded}
      <p class="text-muted-foreground py-2 text-[12px]">Reading your orders…</p>
    {:else if !shown.length}
      <p class="text-muted-foreground flex items-center gap-2 py-2 text-[12px]"><Timer class="size-3.5" aria-hidden="true" /> No orders yet. Add one with the time left the refinery shows.</p>
    {:else}
      <ul class="divide-y rounded-md border" aria-label="Refinery orders">
        {#each shown as o (o.id)}
          {@const st = orderStatus(o, now)}
          {@const name = orderLabel(o, now)}
          <li class={cn('flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2', editing === o.id && 'bg-primary/10')}>
            <div class="min-w-0 flex-1">
              <div class="flex min-w-0 flex-wrap items-baseline gap-x-2">
                <span class="truncate text-[13px] font-medium" title={o.station}>{o.station}</span>
                {#if o.ores}<span class="text-muted-foreground truncate text-[12px]" title={o.ores}>{o.ores}</span>{/if}
              </div>
              {#if o.note}<div class="text-muted-foreground truncate text-[11.5px]" title={o.note}>{o.note}</div>{/if}
            </div>
            {#if st === 'ready'}
              <ToneBadge tone="success" label="READY" hint="Ready to collect" />
            {:else if st === 'due'}
              <ToneBadge tone="warning" label="Time up" hint="Its time is up; no refinery notice for it yet" />
            {:else}
              <span class="mono text-[12.5px] tabular-nums" title="Due at {dueText(o.readyAtMs)}"><span class="sr-only">Time left </span>{timeLeftText(timeLeftMs(o, now))}</span>
            {/if}
            <div class="flex items-center gap-1">
              {#if st !== 'ready'}
                <Button variant="ghost" size="icon-sm" aria-label="Mark ready: {name}" title="Mark ready" onclick={() => save(markReady(orders, o.id))}><Check aria-hidden="true" /></Button>
              {:else}
                <span class="size-7" aria-hidden="true"></span>
              {/if}
              <Button variant="ghost" size="icon-sm" aria-label="Edit: {name}" title="Edit" onclick={() => startEdit(o)}><Pencil aria-hidden="true" /></Button>
              <ConfirmButton size="xs" variant="ghost" class="h-7" confirmLabel="Delete?" aria-label="Delete: {name}" title="Delete" onconfirm={() => remove(o.id)}><Trash2 aria-hidden="true" /></ConfirmButton>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
    <span class="sr-only" role="status">{refinery.announce}</span>
  </Card.Content>
</CollapsibleCard>
