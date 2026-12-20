<script lang="ts">
  /**
   * Live telemetry -> Mission stats (docs/telemetry-missions.md): long-term figures computed in
   * the window from the two capped history files on this computer, the shard history
   * (`telemetry_sessions`, "Shard history") and the mission run history
   * (`telemetry_mission_history`, "Missions"). No database. Shown while "Missions" is on or
   * either file holds rows. Arena Commander, menu and seat time are on the Play time and Ships
   * cards beside it (package D).
   *
   * The run history is read on mount and again when its revision moves (`historyRev`, from the
   * Missions panel's view), at most every few seconds; the shard history comes from the
   * screen's store.
   */
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import * as Card from '@/components/ui/card';
  import Stat from '@/components/common/Stat.svelte';
  import type { TelemetryMissionHistory } from '@/lib/contract/telemetry';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { LEFT_REASON, durationText, whenText } from '@/lib/telemetry';
  import { missionStats } from '@/lib/missions';
  import { historyCounts } from '@/lib/usage';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  let { historyRev = null, onruns }: { historyRev?: number | null; onruns?: (c: { runs: number; complete: number }) => void } = $props();

  let history = $state.raw<TelemetryMissionHistory | null>(null);
  let error = $state<string | null>(null);
  let req = 0;

  // On mount and when the history's revision moves; a primitive, so no reload loop.
  $effect(() => {
    void historyRev;
    const n = ++req;
    telemetryApi
      .missionHistory()
      .then((h) => {
        if (n !== req) return;
        history = h;
        error = null;
        onruns?.(historyCounts(h));
      })
      .catch((e: unknown) => {
        if (n === req) error = e instanceof Error ? e.message : String(e);
      });
  });

  /** The day table's clock: read again with every new history. */
  const now = $derived.by(() => {
    void history;
    return Date.now();
  });
  const stats = $derived(missionStats(telemetry.sessions?.items, history?.items, now));
  const t = $derived(stats.totals);
  const rate = $derived(t.runs ? `${Math.round((100 * t.complete) / t.runs)}%` : '—');
  const END_LABEL = (r: string) => (r === 'open' ? 'Still on it' : (LEFT_REASON[r as keyof typeof LEFT_REASON]?.label ?? r));
  const dayText = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' });
</script>

<Card.Root aria-labelledby="tele-mission-stats">
  <Card.Header>
    <Card.Title id="tele-mission-stats" class="flex items-center gap-2"><ChartColumn class="size-4" aria-hidden="true" /> Mission stats</Card.Title>
    <Card.Description class="text-[12px]">
      Totals from the shard history and the mission history kept on this computer. Arena Commander and seat time are on the Play time and Ships cards.
    </Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-4 text-[12px]">
    {#if error}<p class="text-warning" role="alert">{error}</p>{/if}
    {#if history?.error}<p class="text-warning" role="alert">{history.error}</p>{/if}
    {#if t.stints === 0 && t.runs === 0}
      <p class="text-muted-foreground">Nothing saved yet. Shards you join (with "Shard history" on) and contracts you finish (with "Missions" on) are counted here.</p>
    {:else}
      <div class="grid grid-cols-2 gap-2 @min-[520px]/tele:grid-cols-4">
        <Stat label="Time on shards" value={durationText(t.pu_s)} hint={`${t.stints} stays, ${t.shards} shards`} />
        <Stat label="Dropped" value={String(t.dropped)} hint={t.drops_per_10h === null ? 'per 10 h: under an hour played' : `${t.drops_per_10h} per 10 h played`} />
        <Stat label="Contracts" value={String(t.runs)} hint={`${t.complete} complete (${rate}), ${t.shared} shared`} />
        <Stat label="Longest stay" value={durationText(t.longest_stint_s)} hint={t.median_stint_s === null ? null : `median ${durationText(t.median_stint_s)}`} />
      </div>
      {#if t.first_ms !== null}<p class="text-muted-foreground">Since {whenText(t.first_ms)}.</p>{/if}

      {#if stats.days.length}
        <section class="grid gap-1" aria-labelledby="tele-stats-days">
          <h3 id="tele-stats-days" class="text-[13px] font-medium">Last 14 days</h3>
          <ul class="grid gap-0.5">
            {#each stats.days as d (d.day)}
              <li class="flex flex-wrap gap-x-3 gap-y-0.5 border-b py-0.5 last:border-b-0">
                <span class="w-[9ch] shrink-0">{dayText(d.day)}</span>
                <span class="mono w-[8ch] shrink-0 text-right" aria-label={d.play_s > 0 ? undefined : 'No time on shards'}>{d.play_s > 0 ? durationText(d.play_s) : '—'}</span>
                <span>{d.runs} run{d.runs === 1 ? '' : 's'}{#if d.runs}, {d.complete} complete{/if}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if stats.contracts.length}
        <section class="grid gap-1" aria-labelledby="tele-stats-contracts">
          <h3 id="tele-stats-contracts" class="text-[13px] font-medium">Your contracts</h3>
          <ul class="grid gap-1">
            {#each stats.contracts as c (c.contract)}
              <li class="grid gap-0.5 rounded-md border px-2 py-1">
                <span class="font-medium [overflow-wrap:anywhere]">{c.title ?? c.contract}</span>
                <span class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-0.5">
                  <span>{c.runs} run{c.runs === 1 ? '' : 's'}</span>
                  <span>{c.complete} complete</span>
                  {#if c.fail}<span>{c.fail} failed</span>{/if}
                  {#if c.abandon}<span>{c.abandon} abandoned</span>{/if}
                  {#if c.median_dur_s !== null}<span>median {durationText(c.median_dur_s)}</span>{/if}
                  {#if c.last_ms !== null}<span>last {whenText(c.last_ms)}</span>{/if}
                </span>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if stats.regions.length || stats.ends.length}
        <div class="grid gap-4 @min-[520px]/tele:grid-cols-2">
          {#if stats.regions.length}
            <section class="grid content-start gap-1" aria-labelledby="tele-stats-regions">
              <h3 id="tele-stats-regions" class="text-[13px] font-medium">Regions</h3>
              <ul class="grid grid-cols-[max-content_max-content_minmax(0,1fr)] gap-x-3 gap-y-0.5">
                {#each stats.regions as r (r.region)}
                  <li class="contents">
                    <span class="font-medium">{r.region}</span>
                    <span class="mono text-right">{durationText(r.time_s)}</span>
                    <span class="text-muted-foreground">{r.stints} {r.stints === 1 ? 'stay' : 'stays'}, {r.disconnects} dropped{#if r.drops_per_10h !== null}{' '}({r.drops_per_10h} per 10 h){/if}</span>
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
          {#if stats.ends.length}
            <section class="grid content-start gap-1" aria-labelledby="tele-stats-ends">
              <h3 id="tele-stats-ends" class="text-[13px] font-medium">How stays ended</h3>
              <ul class="grid grid-cols-[max-content_max-content] gap-x-3 gap-y-0.5">
                {#each stats.ends as e (e.reason)}
                  <li class="contents"><span>{END_LABEL(e.reason)}</span><span class="mono text-right">{e.n}</span></li>
                {/each}
              </ul>
            </section>
          {/if}
        </div>
      {/if}
    {/if}
  </Card.Content>
</Card.Root>
