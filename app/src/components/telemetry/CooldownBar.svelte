<script lang="ts">
  /**
   * A cooldown's window (docs/plans/specs/telemetry-xeon-port.md, package B): from the last
   * end to the latest time (to the earliest when no latest is known), a tick at the earliest
   * time, the fill up to now. The same in words beside it, so the colour is never the only
   * signal.
   */
  import type { WindowBar } from '@/lib/missions';

  let { bar }: { bar: WindowBar } = $props();
</script>

<div class="grid gap-0.5">
  <div class="bg-muted relative h-1.5 overflow-hidden rounded-full" role="img" aria-label={`Cooldown window: ${bar.text}, ${Math.round(bar.now * 100)}% gone`}>
    <div class="bg-info/70 h-full rounded-full" style="width: {(bar.now * 100).toFixed(1)}%"></div>
    {#if bar.tick !== null}<div class="bg-foreground absolute top-0 h-full w-0.5" style="left: calc({(bar.tick * 100).toFixed(1)}% - 1px)" aria-hidden="true"></div>{/if}
  </div>
  <div class="text-muted-foreground">{bar.text}</div>
</div>
