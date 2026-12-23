<script lang="ts">
  /**
   * Quantum travel on the Live cockpit (`vehicle.state.quantum_travel`; docs/plans/specs/
   * telemetry-xeon-port.md, package A): shown only while it has something to say (aligning,
   * traveling, cooling down, or the drive spooling). Spool and calibration as bars with their
   * percent in text, cut rather than rounded (`pctDown`: 99.6% reads 99%, never 100% early);
   * the destination, time to arrival and distance only when the frame sends them (none of the
   * three has been seen in a real frame yet).
   * The quantum floor (`low`, lib/cockpit/qtFloor.ts; docs/telemetry-qt-floor.md): in NAV below
   * the body's estimated floor the card shows a phase before Idle/Spooling, "Too low: climb
   * 1.4 km" in amber with a bar filling as you climb, the spool and calibration bars beside it;
   * spooling down there it reads "Blocked by atmosphere (est.)" instead of looking ready.
   */
  import type { TelemetryQuantum } from '@/lib/contract/telemetry';
  import type { QtFloorView } from '@/lib/cockpit/qtFloor';
  import { barWidth, pctDown, pctDownValue, quantumStrip } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let {
    quantum,
    low = null,
  }: {
    quantum: TelemetryQuantum | null;
    /** NAV below the quantum floor; null: not. */
    low?: QtFloorView['low'];
  } = $props();

  const q = $derived(quantumStrip(quantum));
  const bars = $derived([
    ...(low ? [{ label: 'Climb', v: low.fill, tone: 'bg-warning', text: low.climb }] : []),
    { label: 'Spool', v: q?.spool ?? quantum?.spool ?? 0, tone: 'bg-info', text: '' },
    { label: 'Calibration', v: q?.calibration ?? quantum?.calibration ?? 0, tone: 'bg-info', text: '' },
  ]);
</script>

{#if q || low}
  <div class={cn('relative grid gap-2 rounded-lg border px-3 py-2', low ? 'bg-warning/5 border-warning/50' : 'bg-info/5 border-info/40')} role="group" aria-label="Quantum travel">
    <div class="flex flex-wrap items-baseline gap-x-3 gap-y-0.5 text-[12.5px]">
      {#if low}
        <span class="text-warning font-semibold" title={low.title}>Quantum: {low.text}{#if !low.blocked}{' '}<span class="text-muted-foreground font-normal">est.</span>{/if}</span>
        <span class="sr-only">{low.title}</span>
      {:else if q}
        <span class="font-semibold">Quantum: {q.state}</span>
        {#if q.destination}<span class="break-words"><span class="text-muted-foreground">to</span> {q.destination}</span>{/if}
        {#if q.eta}<span><span class="text-muted-foreground">arrives in</span> <span class="mono">{q.eta}</span></span>{/if}
        {#if q.distance}<span><span class="text-muted-foreground">left</span> <span class="mono">{q.distance}</span></span>{/if}
      {/if}
    </div>
    <div class={cn('grid grid-cols-1 gap-x-4 gap-y-1.5', low ? '@min-[520px]/tele:grid-cols-3' : '@min-[520px]/tele:grid-cols-2')}>
      {#each bars as b (b.label)}
        <div class="grid min-w-0 gap-1">
          <div class="flex items-baseline justify-between gap-2 text-[11.5px]">
            <span class="text-muted-foreground">{b.label}</span>
            <span class="mono">{b.text || pctDown(b.v)}</span>
          </div>
          <div class="bg-muted h-1.5 overflow-hidden rounded-full" role="meter" aria-label={b.label === 'Climb' ? 'Climb to the quantum altitude (estimate)' : b.label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pctDownValue(b.v) ?? undefined} aria-valuetext={b.text || undefined}>
            <div class={cn('h-full rounded-full transition-[width] duration-100', b.tone)} style="width: {barWidth(b.v)}"></div>
          </div>
        </div>
      {/each}
    </div>
  </div>
{/if}
