<script lang="ts">
  /**
   * The Live cockpit's warning band, from two sources (`annunciators()` in lib/telemetry.ts):
   * the game's own cockpit lamps that are lit (minor as a warning, major as destructive,
   * "(flashing)" when they blink), then the app's thresholds (Health low, Hull critical, G-safe
   * off, …). Destructive ones first, each as icon + label in a tinted outline (never colour alone).
   * "All clear." at the same height when there are none, so nothing below jumps.
   */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { sortWarnings, type Annunciator } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let { items }: { items: Annunciator[] } = $props();

  const list = $derived(Array.isArray(items) ? sortWarnings(items) : []);
</script>

<div class="flex min-h-9 flex-wrap items-center gap-1.5" role="status">
  {#if list.length}
    {#each list as w (w.id)}
      <span class={cn('inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-[14px] leading-tight font-semibold', w.tone === 'destructive' ? 'border-destructive/50 bg-destructive/10 text-destructive' : 'border-warning/50 bg-warning/10 text-warning')}>
        {#if w.tone === 'destructive'}<CircleX class="size-4 shrink-0" aria-hidden="true" />{:else}<TriangleAlert class="size-4 shrink-0" aria-hidden="true" />{/if}
        {w.label}
      </span>
    {/each}
  {:else}
    <span class="text-muted-foreground inline-flex items-center gap-1.5 text-[13px]"><CircleCheck class="size-4 shrink-0" aria-hidden="true" />All clear.</span>
  {/if}
</div>
