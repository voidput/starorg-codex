<script lang="ts">
  /**
   * Live telemetry -> Stats -> Ships (docs/plans/specs/telemetry-xeon-port.md, package D): the
   * ships flown most (seat time over every seat, and flights: times you left the pilot seat)
   * and the seats with most time, from the long-term totals (`telemetry_usage`). Seat time
   * comes from the game's own live frames only, never a replay or the mock generator. Pure rows
   * from `shipRows` and `seatRows` (lib/usage.ts); the screen's store reads the file (the Play
   * time card asks for it again when its revision moves).
   */
  import Rocket from '@lucide/svelte/icons/rocket';
  import * as Card from '@/components/ui/card';
  import { durationText, whenText } from '@/lib/telemetry';
  import { seatRows, shipRows } from '@/lib/usage';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  const u = $derived(telemetry.usage?.usage ?? null);
  const ships = $derived(shipRows(u?.ships));
  const seats = $derived(seatRows(u?.ships));
</script>

<Card.Root aria-labelledby="tele-ships">
  <Card.Header>
    <Card.Title id="tele-ships" class="flex items-center gap-2"><Rocket class="size-4" aria-hidden="true" /> Ships</Card.Title>
    <Card.Description class="text-[12px]">
      Time in a ship's seat from the live data, and flights (times you left the pilot seat) from Game.log{#if u?.since_ms != null}, since {whenText(u.since_ms)}{/if}. Clear on the Sessions card empties them.
    </Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-4 text-[12px]">
    {#if ships.length === 0}
      <p class="text-muted-foreground">Nothing counted yet. With "Shard history" on, time in a pilot, gunner or crew seat is counted while the game runs.</p>
    {:else}
      <div class="grid gap-4 @min-[520px]/tele:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <section class="grid content-start gap-1" aria-labelledby="tele-ships-most">
          <h3 id="tele-ships-most" class="text-[13px] font-medium">Flown most</h3>
          <ul class="grid grid-cols-[minmax(0,max-content)_max-content_minmax(0,1fr)] gap-x-3 gap-y-0.5">
            {#each ships as s (s.class)}
              <li class="contents">
                <span class="font-medium [overflow-wrap:anywhere]">{s.name}</span>
                <span class="mono text-right">{s.seconds > 0 ? durationText(s.seconds) : '—'}</span>
                <span class="text-muted-foreground whitespace-nowrap">{s.flights} {s.flights === 1 ? 'flight' : 'flights'}</span>
              </li>
            {/each}
          </ul>
        </section>
        {#if seats.length}
          <section class="grid content-start gap-1" aria-labelledby="tele-ships-seats">
            <h3 id="tele-ships-seats" class="text-[13px] font-medium">Seats</h3>
            <ul class="grid grid-cols-[minmax(0,max-content)_max-content_minmax(0,1fr)] gap-x-3 gap-y-0.5">
              {#each seats as s (s.seat)}
                <li class="contents">
                  <span class="font-medium [overflow-wrap:anywhere]">{s.seat}</span>
                  <span class="mono text-right">{durationText(s.seconds)}</span>
                  <span class="text-muted-foreground whitespace-nowrap">{s.ships} {s.ships === 1 ? 'ship' : 'ships'}</span>
                </li>
              {/each}
            </ul>
          </section>
        {/if}
      </div>
    {/if}
  </Card.Content>
</Card.Root>
