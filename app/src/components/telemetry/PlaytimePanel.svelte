<script lang="ts">
  /**
   * Live telemetry -> Stats -> Play time (docs/plans/specs/telemetry-xeon-port.md, package D):
   * time in the PU from the shard history, time in Arena Commander and at the main menu and
   * launches from the long-term totals (`telemetry_usage`, kept with "Shard history"),
   * connections, shards, the typical stay and the servers with most time. The totals start when
   * they were first counted (or the last Clear), so they carry "since <date>". Pure numbers
   * from `playtime` (lib/usage.ts); the screen's store reads the files.
   */
  import Clock from '@lucide/svelte/icons/clock';
  import * as Card from '@/components/ui/card';
  import Stat from '@/components/common/Stat.svelte';
  import { durationText, whenText } from '@/lib/telemetry';
  import { playtime, UNKNOWN } from '@/lib/usage';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  let { rev = null }: { rev?: number | null } = $props();

  // On mount and when the totals' revision moves; a primitive, so no reload loop.
  $effect(() => {
    telemetry.usageChanged(rev);
  });

  const now = $derived.by(() => {
    void telemetry.usage;
    void telemetry.sessions;
    return Date.now();
  });
  const p = $derived(playtime(telemetry.sessions?.items, telemetry.usage?.usage, now));
  const dur = (s: number | null) => (s === null ? UNKNOWN : durationText(s));
  const num = (n: number | null) => (n === null ? UNKNOWN : String(n));
  const stays = $derived(Array.isArray(telemetry.sessions?.items) ? telemetry.sessions.items.length : 0);
</script>

<Card.Root aria-labelledby="tele-playtime">
  <Card.Header>
    <Card.Title id="tele-playtime" class="flex items-center gap-2"><Clock class="size-4" aria-hidden="true" /> Play time</Card.Title>
    <Card.Description class="text-[12px]">
      Time on shards from the shard history; Arena Commander, main menu and launches from the totals kept beside it. No server address or player name is kept. Clear on the Sessions card empties these with the history.
    </Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-4 text-[12px]">
    {#if telemetry.usage?.error}<p class="text-warning" role="alert">{telemetry.usage.error}</p>{/if}
    <div class="grid grid-cols-2 gap-2 @min-[520px]/tele:grid-cols-3">
      <Stat label="In the PU" value={stays ? durationText(p.pu_s) : UNKNOWN} hint={stays ? `${stays} ${stays === 1 ? 'stay' : 'stays'}` : null} />
      <Stat label="Arena Commander" value={dur(p.arena_s)} hint={p.arena_matches === null ? null : `${p.arena_matches} ${p.arena_matches === 1 ? 'match' : 'matches'}`} />
      <Stat label="Main menu" value={dur(p.menu_s)} />
      <Stat label="Launches" value={num(p.launches)} />
      <Stat label="Connections" value={stays ? String(p.connections) : UNKNOWN} hint={stays ? `${p.shards} ${p.shards === 1 ? 'shard' : 'shards'}` : null} />
      <Stat label="Typical stay" value={dur(p.typical_stay_s)} />
    </div>
    <p class="text-muted-foreground">
      {#if p.usage_since_ms !== null}
        Arena, menu and launches since {whenText(p.usage_since_ms)}: they count from when this was first kept, not from older logs.
      {:else}
        Arena, menu and launches are counted from now on while "Shard history" is on.
      {/if}
    </p>

    {#if p.servers.length}
      <section class="grid gap-1" aria-labelledby="tele-playtime-servers">
        <h3 id="tele-playtime-servers" class="text-[13px] font-medium">Servers with most time</h3>
        <ul class="grid grid-cols-[minmax(0,max-content)_max-content_minmax(0,1fr)] gap-x-3 gap-y-0.5">
          {#each p.servers as s (s.server)}
            <li class="contents">
              <span class="mono font-medium [overflow-wrap:anywhere]">{s.server}</span>
              <span class="mono text-right">{durationText(s.time_s)}</span>
              <span class="text-muted-foreground">{s.visits} {s.visits === 1 ? 'visit' : 'visits'}, {s.dropped} dropped</span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  </Card.Content>
</Card.Root>
