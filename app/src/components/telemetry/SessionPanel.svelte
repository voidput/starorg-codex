<script lang="ts">
  /**
   * Live telemetry -> Session -> This session (package C; docs/telemetry-missions.md): played,
   * money (from the live stream's wallet changes, memory only, never the balance), per hour,
   * missions done of accepted, shards, disconnects, deaths, blueprints, ships lost and
   * disabled, and the net trend line. An Arena Commander match shows its mode and map. Read
   * from the missions fold (the Session tab polls it); missing values read "unknown", never 0.
   */
  import Timer from '@lucide/svelte/icons/timer';
  import * as Card from '@/components/ui/card';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { MissionsView } from '@/lib/contract/telemetry';
  import { clock } from '@/lib/telemetry';
  import { PAYOUT_RULE, netPath } from '@/lib/missions';
  import { arenaText, sessionItems } from '@/lib/session';
  import { cn } from '@/lib/utils';

  let {
    view,
    loaded,
    wide = false,
  }: {
    view: MissionsView | null;
    loaded: boolean;
    /** Four columns of values from 1400 px of container (the telemetry display on the Edge, beside the Server card). */
    wide?: boolean;
  } = $props();

  const items = $derived(sessionItems(view));
  const path = $derived(netPath(view?.wallet.series, 200, 40));
  const arena = $derived(view?.summary.arena ?? null);
</script>

<Card.Root aria-labelledby="tele-session">
  <Card.Header>
    <Card.Title id="tele-session" class="flex flex-wrap items-center gap-2"><Timer class="size-4" aria-hidden="true" /> This session</Card.Title>
    <Card.Description class="text-[12px]">From Game.log and the live stream's wallet changes. Kept in memory only, for this session; the balance is never kept or shown.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3 text-[12px]">
    {#if !loaded}
      <p class="text-muted-foreground">Reading the session…</p>
    {:else if !view}
      <p class="text-muted-foreground">The session summary starts with the Game.log reader: start Live telemetry for a channel, with "Read Game.log events" and "Missions" on.</p>
    {:else}
      {#if arena}
        <div class="flex flex-wrap items-center gap-2" role="status">
          <ToneBadge tone="info" label="Arena Commander" hint="An Arena Commander or Star Marine match: no contracts here" />
          <span class="font-medium [overflow-wrap:anywhere]">{arenaText(arena)}</span>
          {#if arena.since_ms !== null}<span class="text-muted-foreground">since {clock(arena.since_ms)}</span>{/if}
          <span class="text-muted-foreground">· deaths {arena.deaths} · ships lost {arena.ships_lost}</span>
        </div>
        <p class="text-muted-foreground">The log has no score, kills or wave for you, so none is shown.</p>
      {/if}
      <dl class={cn('grid grid-cols-2 gap-x-4 gap-y-2 @min-[520px]/tele:grid-cols-3 [&_dd]:[overflow-wrap:anywhere]', wide && '@min-[1400px]/tele:grid-cols-4')}>
        {#each items as it (it.id)}
          <div>
            <dt class="text-muted-foreground">{it.label}</dt>
            <dd class={it.id === 'net' ? 'mono text-[15px] font-semibold' : 'mono'}>
              {it.text}{#if it.note}<span class="text-muted-foreground font-sans font-normal">{' '}({it.note})</span>{/if}
            </dd>
            {#if it.sub}<dd class="text-muted-foreground">{it.sub}</dd>{/if}
          </div>
        {/each}
      </dl>
      {#if path}
        <figure class="grid w-full max-w-[320px] gap-0.5">
          <figcaption class="text-muted-foreground">Net over this session</figcaption>
          <svg viewBox="0 0 200 40" class="text-primary h-10 w-full" role="img" aria-label="Net change over this session">
            <path d={path} fill="none" stroke="currentColor" stroke-width="1.5" vector-effect="non-scaling-stroke" />
          </svg>
        </figure>
      {/if}
      {#if view.wallet.net === null}<p class="text-muted-foreground">No wallet change yet: money comes from the live stream's wallet changes while the game streams.</p>{/if}
      {#if view.wallet.partial && view.wallet.net !== null}<p class="text-muted-foreground">Part of the session is missing (the stream started late), so the sums are partial.</p>{/if}
      <p class="text-muted-foreground">Per hour shows from 15 minutes of play. {PAYOUT_RULE}</p>
    {/if}
  </Card.Content>
</Card.Root>
