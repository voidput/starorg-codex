<script lang="ts">
  /** The connected screens drawn to scale with their numbers, the main one marked "Game". Decorative: each screen's own line says where it sits. */
  import type { MonitorInfo } from '@/lib/display';
  import { cn } from '@/lib/utils';
  import { layout } from './monitorMap';

  let { monitors, used }: { monitors: readonly MonitorInfo[]; /** The ticked ones. */ used: (m: MonitorInfo) => boolean } = $props();
  const [W, H] = [420, 190];
  const rects = $derived(layout(monitors, W, H));
</script>

<div class="w-full max-w-[420px]" aria-hidden="true">
  <div class="relative w-full" style:aspect-ratio="{W} / {H}" data-testid="monitor-map">
    {#each rects as r (r.n)}
      <div
        class={cn('absolute flex items-center justify-center overflow-hidden rounded border p-px text-[12px] leading-tight', r.main ? 'bg-muted border-border text-muted-foreground' : used(r.monitor) ? 'border-primary bg-primary/15 text-foreground' : 'border-input bg-card text-muted-foreground')}
        style:left="{(r.x / W) * 100}%"
        style:top="{(r.y / H) * 100}%"
        style:width="calc({(r.w / W) * 100}% - 2px)"
        style:height="calc({(r.h / H) * 100}% - 2px)"
      >
        <span class="mono font-semibold">{r.n}</span>{#if r.main}<span class="ml-1.5">Game</span>{/if}
      </div>
    {/each}
  </div>
</div>
