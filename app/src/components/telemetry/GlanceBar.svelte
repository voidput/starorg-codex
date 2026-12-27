<script lang="ts">
  /**
   * The cockpit at a glance, above every tab but Now: the ship's name (or "On foot"), the
   * innermost place name (where there is room), speed, a quantum item only while traveling
   * (time to arrival; dropped under 760px), hull, shields and health with small bars (quantum
   * fuel and oxygen where there is room), a CrimeStat chip only at 1 or more, the cockpit's
   * warning count (lit lamps included), and "Open cockpit". The values clip at the right
   * edge of a narrow window; the CrimeStat chip and the warning count sit outside that span,
   * beside "Open cockpit", so they never clip. Values come from the latest frame as text; no
   * live region (it changes up to 10 times a second).
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { ContextMode, TelemetryFrame } from '@/lib/contract/telemetry';
  import { barScale, glanceItems } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let { frame, mode = null, warnings, onopen }: { frame: TelemetryFrame | null; mode?: ContextMode | null; warnings: number; onopen: () => void } = $props();

  const g = $derived(glanceItems(frame?.snapshot ?? null, mode));
</script>

<div class="flex min-h-9 items-center gap-x-4 overflow-hidden border-b px-0.5 py-1.5 text-[12px] whitespace-nowrap" role="group" aria-label="Cockpit at a glance">
  {#if g.title}
    <span class="max-w-[14rem] min-w-[4rem] shrink truncate font-semibold" title={g.title}>{g.title}</span>
    {#if g.place}<span class="tele-glance-opt text-muted-foreground max-w-[12rem] shrink-0 truncate" title={g.place}>{g.place}</span>{/if}
    <span class="flex min-w-0 flex-1 items-center gap-x-4 overflow-hidden">
      {#each g.items as it (it.id)}
        <span class={cn('flex shrink-0 items-center gap-1.5', it.optional && 'tele-glance-opt', it.narrow && 'tele-glance-narrow')}>
          <span class="text-muted-foreground text-[11.5px]">{it.label}</span>
          <span class={cn('mono font-semibold', it.low && 'text-destructive')}>{it.text}{it.low ? ' LOW' : ''}</span>
          {#if it.bar !== null}
            <span class="tele-glance-bar bg-muted h-1 w-11 overflow-hidden rounded-full" aria-hidden="true"><span class={cn('meter-fill block', it.low ? 'bg-destructive' : 'bg-primary')} style="transform: scaleX({barScale(it.bar)})"></span></span>
          {/if}
        </span>
      {/each}
    </span>
    {#if g.crimeStat !== null}
      <span class="border-warning/50 bg-warning/10 text-warning shrink-0 rounded-md border px-1.5 font-semibold">CrimeStat {g.crimeStat}</span>
    {/if}
    {#if warnings > 0}
      <span class="text-destructive flex shrink-0 items-center gap-1 font-medium"><TriangleAlert class="size-3.5" aria-hidden="true" />{warnings} {warnings === 1 ? 'warning' : 'warnings'}</span>
    {/if}
  {:else}
    <span class="text-muted-foreground">No live data yet.</span>
  {/if}
  <button type="button" class="text-primary ml-auto flex shrink-0 items-center rounded-sm hover:underline focus-visible:ring-ring/60 outline-none focus-visible:ring-2" onclick={onopen}>Open cockpit<ChevronRight class="size-3.5" aria-hidden="true" /></button>
</div>

<style>
  @container tele (max-width: 1000px) {
    .tele-glance-opt {
      display: none;
    }
  }
  @container tele (max-width: 760px) {
    .tele-glance-bar,
    .tele-glance-narrow {
      display: none;
    }
  }
</style>
