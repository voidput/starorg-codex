<script lang="ts">
  /**
   * Live telemetry -> Missions -> Farming now (docs/plans/specs/telemetry-xeon-port.md,
   * package B): the contracts you run again and again (completed at least twice since the farm
   * session began, and open again or on cooldown), from `telemetry_mission_cooldowns.farm`.
   * The session line: runs, earnings and per hour, with a note when the total includes the
   * contract's typical payout instead of a measured one, or misses some. Each row: runs,
   * typical payout, and running since or the cooldown's stage and window. Payouts are memory
   * only. Drawn only when there is a row; the parent hides it while quiet.
   */
  import Repeat from '@lucide/svelte/icons/repeat';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import CooldownBar from './CooldownBar.svelte';
  import type { MissionFarm } from '@/lib/contract/telemetry';
  import { clock, durationText } from '@/lib/telemetry';
  import { PAYOUT_RULE, STAGE_VIEW, auec, farmRowState, farmSessionText, typicalText } from '@/lib/missions';

  let { farm, now }: { farm: MissionFarm; now: number } = $props();

  const rows = $derived(Array.isArray(farm.rows) ? farm.rows : []);
  const st = $derived(farm.session ? farmSessionText(farm.session) : null);
</script>

{#if rows.length > 0}
  <section class="grid gap-1.5" aria-labelledby="tele-missions-farm">
    <h3 id="tele-missions-farm" class="flex items-center gap-1.5 text-[13px] font-medium"><Repeat class="size-3.5" aria-hidden="true" /> Farming now <span class="text-muted-foreground font-normal">{rows.length}</span></h3>
    {#if st}
      <p class="flex flex-wrap gap-x-3 gap-y-0.5">
        <span>{st.runs}</span>
        <span class="mono">{st.earned}</span>
        {#if st.rate}<span class="mono">{st.rate}</span>{/if}
      </p>
      {#each st.notes as n (n)}<p class="text-muted-foreground">{n}</p>{/each}
    {/if}
    <ul class="grid gap-1" aria-label="Contracts you farm, most runs first">
      {#each rows as r (r.contract)}
        {@const s = farmRowState(r, now)}
        {@const typ = typicalText(r)}
        <li class="grid gap-1 rounded-md border px-2 py-1.5">
          <div class="flex flex-wrap items-center gap-2">
            <span class="font-medium [overflow-wrap:anywhere]">{r.title}</span>
            <span class="text-muted-foreground">{r.runs} runs</span>
            {#if s.running}<ToneBadge tone="info" label="Running" hint="Open again now" />{:else if s.stage}{@const sv = STAGE_VIEW[s.stage]}<ToneBadge tone={sv.tone} label={sv.label} hint={sv.hint} />{/if}
          </div>
          <div class={s.stage === 'up' ? 'text-success' : ''}>{s.text}</div>
          {#if s.bar}<CooldownBar bar={s.bar} />{/if}
          {#if typ}<div class="text-muted-foreground" title={PAYOUT_RULE}>{typ}</div>{/if}
          {#if r.last_runs.length}
            <ol class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-0.5" aria-label="Last runs, newest first">
              {#each r.last_runs as x (x.ended_ms)}
                <li><span class="mono">{clock(x.ended_ms).slice(0, 5)}</span>{#if x.dur_s !== null}{' '}<span class="mono">{durationText(x.dur_s)}</span>{/if}{#if x.auec !== null}{' '}<span class="mono text-success">about {auec(x.auec, true)}</span>{/if}</li>
              {/each}
            </ol>
          {/if}
        </li>
      {/each}
    </ul>
    <p class="text-muted-foreground">Kept in memory only. Payouts are estimates from wallet changes; nothing about money is saved.</p>
  </section>
{/if}
