<script lang="ts">
  /**
   * The cockpit at a glance, above every tab but Now: the ship's name (or "On foot"), speed,
   * hull, shields and health with small bars (quantum and oxygen where there is room), the
   * cockpit's warning count, and "Open cockpit". Values come from the latest frame as text;
   * no live region (it changes up to 10 times a second).
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { TelemetryFrame } from '@/lib/contract/telemetry';
  import { barWidth, glanceItems } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let { frame, warnings, onopen }: { frame: TelemetryFrame | null; warnings: number; onopen: () => void } = $props();

  const g = $derived(glanceItems(frame?.snapshot ?? null));
</script>

<div class="flex min-h-9 items-center gap-x-4 overflow-hidden border-b px-0.5 py-1.5 text-[12px] whitespace-nowrap" role="group" aria-label="Cockpit at a glance">
  {#if g.title}
    <span class="max-w-[14rem] shrink-0 truncate font-semibold">{g.title}</span>
    <span class="flex min-w-0 flex-1 items-center gap-x-4 overflow-hidden">
      {#each g.items as it (it.label)}
        <span class={cn('flex shrink-0 items-center gap-1.5', it.optional && 'tele-glance-opt')}>
          <span class="text-muted-foreground text-[11.5px]">{it.label}</span>
          <span class={cn('mono font-semibold', it.low && 'text-destructive')}>{it.text}{it.low ? ' LOW' : ''}</span>
          {#if it.bar !== null}
            <span class="tele-glance-bar bg-muted h-1 w-11 overflow-hidden rounded-full" aria-hidden="true"><span class={cn('block h-full rounded-full', it.low ? 'bg-destructive' : 'bg-primary')} style="width: {barWidth(it.bar)}"></span></span>
          {/if}
        </span>
      {/each}
      {#if warnings > 0}
        <span class="text-destructive flex shrink-0 items-center gap-1 font-medium"><TriangleAlert class="size-3.5" aria-hidden="true" />{warnings} {warnings === 1 ? 'warning' : 'warnings'}</span>
      {/if}
    </span>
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
    .tele-glance-bar {
      display: none;
    }
  }
</style>
