<script lang="ts">
  /**
   * Quantum travel on the Live cockpit (`vehicle.state.quantum_travel`; docs/plans/specs/
   * telemetry-xeon-port.md, package A): shown only while it has something to say (aligning,
   * traveling, cooling down, or the drive spooling). Spool and calibration as bars with their
   * percent in text; the destination, time to arrival and distance only when the frame sends
   * them (none of the three has been seen in a real frame yet).
   */
  import type { TelemetryQuantum } from '@/lib/contract/telemetry';
  import { barWidth, pct, quantumStrip } from '@/lib/telemetry';

  let { quantum }: { quantum: TelemetryQuantum | null } = $props();

  const q = $derived(quantumStrip(quantum));
</script>

{#if q}
  <div class="bg-info/5 border-info/40 grid gap-2 rounded-lg border px-3 py-2" role="group" aria-label="Quantum travel">
    <div class="flex flex-wrap items-baseline gap-x-3 gap-y-0.5 text-[12.5px]">
      <span class="font-semibold">Quantum: {q.state}</span>
      {#if q.destination}<span class="break-words"><span class="text-muted-foreground">to</span> {q.destination}</span>{/if}
      {#if q.eta}<span><span class="text-muted-foreground">arrives in</span> <span class="mono">{q.eta}</span></span>{/if}
      {#if q.distance}<span><span class="text-muted-foreground">left</span> <span class="mono">{q.distance}</span></span>{/if}
    </div>
    <div class="grid grid-cols-1 gap-x-4 gap-y-1.5 @min-[520px]/tele:grid-cols-2">
      {#each [{ label: 'Spool', v: q.spool }, { label: 'Calibration', v: q.calibration }] as b (b.label)}
        <div class="grid min-w-0 gap-1">
          <div class="flex items-baseline justify-between gap-2 text-[11.5px]">
            <span class="text-muted-foreground">{b.label}</span>
            <span class="mono">{pct(b.v)}</span>
          </div>
          <div class="bg-muted h-1.5 overflow-hidden rounded-full" role="meter" aria-label={b.label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(b.v * 100)}>
            <div class="bg-info h-full rounded-full transition-[width] duration-100" style="width: {barWidth(b.v)}"></div>
          </div>
        </div>
      {/each}
    </div>
  </div>
{/if}
