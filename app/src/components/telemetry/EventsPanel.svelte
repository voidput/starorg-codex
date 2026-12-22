<script lang="ts">
  /**
   * Live telemetry -> Session -> Events (Settings > Advanced > Experimental > "Read Game.log
   * events"): what the channel's own Game.log says that the telemetry API does not: session,
   * where you are, quantum travel, nearby ships, deaths and respawns. The view arrives at most
   * twice a second as one value. The timeline has two views: Highlights (the session timeline
   * of the missions fold, with Missions on) and All log events (the newest 100; the host keeps
   * 200). Without a summary only All shows.
   */
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import * as Card from '@/components/ui/card';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import type { GameLogView, SessionSummary } from '@/lib/contract/telemetry';
  import { auec } from '@/lib/missions';
  import { TIMELINE_MODES, timelineRows, type TimelineMode } from '@/lib/session';
  import { clock, durationText, gamelogNote, whereText } from '@/lib/telemetry';
  import { lan } from '@/lib/stores/lan.svelte';

  let { view, summary = null }: { view: GameLogView | null; summary?: SessionSummary | null } = $props();

  let picked = $state<TimelineMode>('highlights');
  /** Highlights only with a summary (Missions on). */
  const mode = $derived<TimelineMode>(summary ? picked : 'all');
  const rows = $derived(timelineRows(mode, summary, view));
  const s = $derived(view?.signals ?? null);
  const nearby = $derived(Array.isArray(s?.nearby) ? s.nearby.slice(0, 8) : []);
  const session = $derived(view?.session ?? null);
  const written = $derived(view?.log_written_ms ?? null);

  /** Wall clock for the log's age (Game.log's write time does not move while the game is quiet). */
  let now = $state(Date.now());
  $effect(() => {
    if (written === null) return;
    now = Date.now();
    const id = setInterval(() => (now = Date.now()), 5000);
    return () => clearInterval(id);
  });

  /** `3.2 s`; `—` without one. */
  const secs = (x: number | null | undefined) => (x === null || x === undefined || !Number.isFinite(x) ? '—' : `${x.toFixed(1)} s`);
  const OWN_SOURCE: Record<string, string> = { telemetry: 'telemetry', game_log: 'Game.log' };
</script>

<Card.Root aria-labelledby="tele-events">
  <Card.Header>
    <Card.Title id="tele-events" class="flex items-center gap-2"><ScrollText class="size-4" aria-hidden="true" /> Events</Card.Title>
    <Card.Description class="text-[12px]">From this channel's Game.log. {gamelogNote(lan.sharing)} Unofficial debug lines: a game patch can change or drop them.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3">
    {#if !view}
      <p class="text-muted-foreground text-[12px]">Waiting for Game.log…</p>
    {:else if !view.found}
      <p class="text-muted-foreground text-[12px]">No Game.log in this channel's folder yet. It appears when the game starts.</p>
    {:else}
      <dl class="grid grid-cols-2 gap-x-3 gap-y-1.5 text-[12px] @min-[520px]/tele:grid-cols-4 [&_dd]:[overflow-wrap:anywhere]">
        <div><dt class="text-muted-foreground">Where</dt><dd>{whereText(view)}</dd></div>
        <div>
          <dt class="text-muted-foreground">Shard</dt>
          <dd class="mono">{view.session.shard_short ?? '—'}{#if view.session.region_name}<span class="text-muted-foreground">{' '}{view.session.region_name}</span>{/if}</dd>
        </div>
        <div>
          <dt class="text-muted-foreground">Quantum</dt>
          <dd>
            {#if s?.qt.state === 'routed'}Route to <span class="mono">{s.qt.destination}</span>{#if s.qt.fuel_estimate !== null}<span class="text-muted-foreground">{' '}(fuel {Math.round(s.qt.fuel_estimate)})</span>{/if}
            {:else if s?.qt.last_arrival}Arrived at <span class="mono">{s.qt.last_arrival}</span>
            {:else}Idle{/if}
          </dd>
        </div>
        <div><dt class="text-muted-foreground">Deaths / respawns</dt><dd class="mono">{s?.deaths ?? 0} / {s?.respawns ?? 0}</dd></div>
        <div>
          <dt class="text-muted-foreground">Own ship</dt>
          <dd>{s?.own_ship?.display ?? '—'}{#if s?.own_ship}<span class="text-muted-foreground">{' '}from {OWN_SOURCE[s.own_ship.source] ?? s.own_ship.source}</span>{/if}</dd>
        </div>
        <div>
          <dt class="text-muted-foreground">Build</dt>
          <dd class="mono">{view.session.build ?? '—'}{#if view.session.channel}<span class="text-muted-foreground">{' '}{view.session.channel}</span>{/if}</dd>
        </div>
        {#if session && session.queue_position !== null}
          <div>
            <dt class="text-muted-foreground">Login queue</dt>
            <dd><span class="mono">#{session.queue_position}</span>{#if session.queue_eta_s !== null}<span class="text-muted-foreground">{' '}ETA {durationText(session.queue_eta_s)}</span>{/if}{#if session.queue_name}<span class="text-muted-foreground">{' '}· {session.queue_name}</span>{/if}</dd>
          </div>
        {/if}
        {#if session && session.hub !== null}
          <div>
            <dt class="text-muted-foreground">Login hub</dt>
            <dd>{session.hub === 'up' ? 'Connected' : 'Lost'}{#if session.hub_status !== null}<span class="mono text-muted-foreground">{' '}(status {session.hub_status})</span>{/if}</dd>
          </div>
        {/if}
        {#if session && session.disconnects > 0}
          <div>
            <dt class="text-muted-foreground">Disconnects</dt>
            <dd>{session.disconnects}{#if session.last_disconnect_reason}<span class="text-muted-foreground">{' '}· {session.last_disconnect_reason}</span>{/if}{#if session.last_disconnect_cause !== null}<span class="mono text-muted-foreground">{' '}(cause {session.last_disconnect_cause})</span>{/if}{#if session.last_disconnect_uptime_s !== null}<span class="text-muted-foreground">{' '}after {durationText(session.last_disconnect_uptime_s)}</span>{/if}</dd>
          </div>
        {/if}
        {#if session && (session.last_load_s !== null || session.login_s !== null)}
          <div>
            <dt class="text-muted-foreground">Last load / login</dt>
            <dd class="mono">{secs(session.last_load_s)} / {secs(session.login_s)}</dd>
          </div>
        {/if}
        {#if written !== null}
          <div>
            <dt class="text-muted-foreground">Log written</dt>
            <dd>{durationText(Math.max(0, (now - written) / 1000))} ago</dd>
          </div>
        {/if}
      </dl>

      {#if nearby.length}
        <div class="grid gap-1">
          <h3 class="eyebrow text-muted-foreground">Ships nearby <span class="font-normal normal-case">({s?.nearby_count ?? 0} seen this shard; parked and AI ships count too)</span></h3>
          <ul class="flex flex-wrap gap-1.5 text-[12px]">
            {#each nearby as n (n.class)}
              <li class="rounded-md border px-2 py-0.5">{n.display}{#if n.count > 1}<span class="text-muted-foreground">{' '}×{n.count}</span>{/if}</li>
            {/each}
          </ul>
        </div>
      {/if}

      <div class="flex flex-wrap items-center gap-2">
        <h3 class="text-[13px] font-medium">Timeline</h3>
        {#if summary}<Segmented size="sm" ariaLabel="Timeline view" options={[...TIMELINE_MODES]} value={picked} onchange={(v) => (picked = v)} />{/if}
      </div>
      {#if rows.length}
        <ol class="grid max-h-80 gap-1 overflow-auto text-[12px]" aria-label={mode === 'highlights' ? 'Session highlights, newest first' : 'Game.log events, newest first'}>
          {#each rows as r (r.key)}
            <li class="flex items-baseline gap-2">
              <span class="mono text-muted-foreground w-16 shrink-0">{clock(r.t_ms)}</span>
              <ToneBadge tone={r.tone} label={r.label} />
              <span class="min-w-0 flex-1 break-words">{r.text}</span>
              {#if r.auec !== null}<span class="mono shrink-0 {r.tone === 'success' ? 'text-success' : 'text-muted-foreground'}">{auec(r.auec, true)}</span>{/if}
            </li>
          {/each}
        </ol>
      {:else}
        <p class="text-muted-foreground text-[12px]">{mode === 'highlights' ? 'Nothing yet this session. Joins, contracts, money, blueprints, deaths and ships show here.' : 'No events yet.'}</p>
      {/if}
    {/if}
  </Card.Content>
</Card.Root>
