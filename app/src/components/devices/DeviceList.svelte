<script lang="ts">
  /**
   * The Devices screen's list (devices spec section 12): one row per device, the user's label or
   * the model, its state as words, and how many lights are bound. Remembered devices that are not
   * plugged in stay in the list, greyed. A row is a button; the open one is marked current.
   */
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { DeviceSummary } from '@/lib/contract/devices';
  import { deviceName, rowLine, stateChip } from '@/lib/devices';
  import { cn } from '@/lib/utils';

  let { devices, selected, onselect }: { devices: DeviceSummary[]; selected: string | null; onselect: (id: string) => void } = $props();
  const rows = $derived(Array.isArray(devices) ? devices : []);
</script>

<nav aria-label="Devices">
  <ul class="grid gap-1.5">
    {#each rows as d (d.id)}
      <li>
        <button
          type="button"
          class={cn(
            'hover:bg-accent/60 focus-visible:ring-ring/60 grid min-h-11 w-full gap-1 rounded-md border px-3 py-2 text-left outline-none focus-visible:ring-2',
            selected === d.id && 'border-primary bg-accent/40',
            d.state === 'disconnected' && 'opacity-70',
          )}
          aria-current={selected === d.id ? 'true' : undefined}
          onclick={() => onselect(d.id)}
        >
          <span class="flex flex-wrap items-center gap-2">
            <span class="font-medium">{deviceName(d)}</span>
            <ToneBadge tone={stateChip(d).tone} label={stateChip(d).label} class="ml-auto" />
          </span>
          <span class="text-muted-foreground text-[12px]">{rowLine(d)}</span>
        </button>
      </li>
    {/each}
  </ul>
</nav>
