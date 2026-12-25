<script lang="ts">
  /** A held button's ring (CockpitButton, a panel's key): drawn by the hold, never on its own. */
  import { cn } from '@/lib/utils';
  let { progress, danger = false, full = false }: { /** 0..1 (hold.ts `holdProgress`). */ progress: number; danger?: boolean; /** The whole track beside the arc: a hold that goes round and again. */ full?: boolean } = $props();
  const hue = $derived(danger ? 'text-destructive' : 'text-primary');
</script>

<svg class="cb-ring pointer-events-none absolute inset-0 size-full overflow-visible" aria-hidden="true">
  {#if full}<rect x="1.5" y="1.5" rx="6" class={cn('cb-ring-full', hue)} style="width: calc(100% - 3px); height: calc(100% - 3px)"></rect>{/if}
  <rect x="1.5" y="1.5" rx="6" pathLength="100" class={cn('cb-ring-track', hue)} style="width: calc(100% - 3px); height: calc(100% - 3px); stroke-dashoffset: {100 - progress * 100}"></rect>
</svg>

<style>
  .cb-ring-track,
  .cb-ring-full {
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
  }
  .cb-ring-track {
    stroke-dasharray: 100;
  }
  /* A hold's whole track, at once: a short hold still reads as one. */
  .cb-ring-full {
    opacity: 0.4;
  }
</style>
