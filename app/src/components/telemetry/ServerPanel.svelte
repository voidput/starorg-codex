<script lang="ts">
  /**
   * Live telemetry -> Session -> Server (package C; docs/telemetry-missions.md): the health
   * badge and its reasons, the game's debug ping, packet loss and server fps (each only when a
   * frame carried it in the last 30 s; unconfirmed), how long you have been on this shard,
   * which visit it is and whether it is the same server as last time (only when the log named
   * the node both times), the last disconnect, the last place an inventory was opened,
   * jurisdiction when the frame gives no place, inventory totals and ships destroyed nearby.
   * Moved here from the Missions panel's "Server and session" block. "This PC": the player's
   * own fps, frame and GPU time (and the shard when Game.log names none) from the frame's
   * game.debug, which the displayinfo line in USER.cfg turns on (unconfirmed). This card shows
   * only with Game.log events and Missions on; otherwise the Now tab's ThisPcLine carries them.
   */
  import Server from '@lucide/svelte/icons/server';
  import * as Card from '@/components/ui/card';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { GameLogView, MissionsView, TelemetryPerf, TelemetryStint } from '@/lib/contract/telemetry';
  import { clock } from '@/lib/telemetry';
  import { HEALTH_VIEW } from '@/lib/missions';
  import { agoText, lastDisconnect, NET_NOTE, netItems, perfItems, shardVisits, shardVisitText } from '@/lib/session';

  let {
    view,
    log,
    stints,
    framePlace,
    now,
    perf = null,
    perfNote = null,
  }: { view: MissionsView | null; log: GameLogView | null; stints: readonly TelemetryStint[] | null; framePlace: boolean; now: number; perf?: TelemetryPerf | null; perfNote?: string | null } = $props();

  const health = $derived(view?.health ?? null);
  const hv = $derived(health ? HEALTH_VIEW[health.level] : null);
  const net = $derived(netItems(view?.net));
  const pc = $derived(perfItems(perf, log?.session.shard));
  const current = $derived(log?.stint ?? null);
  const visits = $derived(shardVisitText(shardVisits(stints, current), now));
  const dropped = $derived(lastDisconnect(log?.session, now));
  const counts = $derived(view?.session.counts ?? null);
  const placeText = $derived(view ? (view.place === 'pu' ? 'On a Persistent Universe server' : view.place === 'arena' ? 'In an Arena Commander or Star Marine match (no contracts)' : 'At the main menu, or not joined yet') : '');
  const jurisdiction = $derived(!framePlace ? (log?.signals.jurisdiction ?? null) : null);
  const destroyed = $derived(log?.signals.vehicles_destroyed ?? 0);
</script>

<Card.Root aria-labelledby="tele-server">
  <Card.Header>
    <Card.Title id="tele-server" class="flex flex-wrap items-center gap-2">
      <Server class="size-4" aria-hidden="true" /> Server
      {#if hv && health}<ToneBadge tone={hv.tone} label={health.level === 'unknown' ? hv.label : `${hv.label} · ${health.score}`} hint={hv.hint} />{/if}
    </Card.Title>
    <Card.Description class="text-[12px]">How the server looks from Game.log (and the game's debug values when it sends them). It describes now; it predicts nothing.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3 text-[12px]">
    {#if pc.length}
      <section class="grid gap-1" aria-labelledby="tele-server-pc">
        <h3 id="tele-server-pc" class="text-muted-foreground">This PC, {NET_NOTE.toLowerCase()}</h3>
        <dl class="flex flex-wrap gap-x-5 gap-y-1">
          {#each pc as n (n.id)}<div><dt class="text-muted-foreground">{n.label}</dt><dd class="mono">{n.text}</dd></div>{/each}
        </dl>
      </section>
    {:else if perfNote}
      <p class="text-muted-foreground">{perfNote}</p>
    {/if}
    {#if !view}
      <p class="text-muted-foreground">Server health starts with the Game.log reader and "Missions" on.</p>
    {:else}
      <p>{placeText}{#if view.session.start_ms !== null}<span class="text-muted-foreground">{' '}· session since {clock(view.session.start_ms)}</span>{/if}</p>
      {#if health && health.reasons.length}
        <ul class="text-warning grid list-disc gap-0.5 pl-5" aria-label="Why the health is lower">
          {#each health.reasons as r (r)}<li>{r}</li>{/each}
        </ul>
      {/if}

      {#if net.length}
        <section class="grid gap-1" aria-labelledby="tele-server-net">
          <h3 id="tele-server-net" class="text-muted-foreground">{NET_NOTE}</h3>
          <dl class="flex flex-wrap gap-x-5 gap-y-1">
            {#each net as n (n.id)}<div><dt class="text-muted-foreground">{n.label}</dt><dd class="mono">{n.text}</dd></div>{/each}
          </dl>
        </section>
      {/if}

      <dl class="grid grid-cols-2 gap-x-4 gap-y-2 @min-[520px]/tele:grid-cols-3 [&_dd]:[overflow-wrap:anywhere]">
        {#if current && current.left_ms === null}
          <div><dt class="text-muted-foreground">Here for</dt><dd class="mono">{agoText(now - current.joined_ms)}</dd></div>
        {/if}
        {#if visits}
          <div>
            <dt class="text-muted-foreground">This shard</dt>
            <dd>{visits.visit}{#if visits.last}<span class="text-muted-foreground">{' '}· {visits.last}</span>{/if}</dd>
            {#if visits.instance}<dd class="text-muted-foreground">{visits.instance}</dd>{/if}
          </div>
        {/if}
        {#if view.summary.last_place}
          <div><dt class="text-muted-foreground">Last place</dt><dd>{view.summary.last_place}</dd></div>
        {/if}
        {#if jurisdiction}
          <div><dt class="text-muted-foreground">Jurisdiction</dt><dd>{jurisdiction}</dd></div>
        {/if}
        {#if counts}
          <div>
            <dt class="text-muted-foreground">Inventory requests</dt>
            <dd class="mono">{counts.inventory_ok} ok · {counts.inventory_failed} failed</dd>
            {#if health}<dd class="text-muted-foreground">last 5 min: {health.inventory_requests}{#if health.inventory_requests}, {health.inventory_fail_pct}% failed{/if}</dd>{/if}
          </div>
        {/if}
        {#if destroyed > 0}
          <div><dt class="text-muted-foreground">Ships destroyed nearby</dt><dd class="mono">{destroyed}</dd></div>
        {/if}
        {#if health}
          <div><dt class="text-muted-foreground">Hub link</dt><dd>{health.hub_down ? 'down' : 'no problem logged'}<span class="text-muted-foreground">{' '}· dropped (1 h) {health.disconnects_1h}</span></dd></div>
        {/if}
      </dl>
      {#if dropped}<p><span class="text-muted-foreground">Last disconnect:</span>{' '}{dropped}</p>{/if}
      {#if counts}
        <p class="flex flex-wrap gap-x-3 gap-y-0.5">
          <span>Accepted {counts.accepted}</span>
          <span class="text-success">Complete {counts.complete}</span>
          {#if counts.fail}<span class="text-destructive">Failed {counts.fail}</span>{/if}
          {#if counts.abandon}<span class="text-warning">Abandoned {counts.abandon}</span>{/if}
          {#if counts.withdrawn}<span>Withdrawn {counts.withdrawn}</span>{/if}
          {#if counts.expired}<span>Expired {counts.expired}</span>{/if}
          {#if counts.dropped}<span class="text-destructive">Dropped {counts.dropped}</span>{/if}
        </p>
      {/if}
      <p class="text-muted-foreground">When Game.log has been quiet for 5 minutes and no live frame comes, the game counts as closed: the badge reads not on a server. "Same server" needs the log to name the server node on both visits; that line is not yet confirmed on 5.0 builds, so often nothing is said.</p>
    {/if}
  </Card.Content>
</Card.Root>
