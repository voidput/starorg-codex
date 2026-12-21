<script lang="ts">
  /**
   * Live telemetry -> Now: "This PC" in one line (docs/plans/specs/telemetry-displayinfo.md),
   * for when the Session tab's Server card, which carries the same values, is not on the page
   * (Game.log events or Missions off). Your own fps, frame and GPU time and the frame's shard
   * (when Game.log names none) from game.debug, or the note when frames come without them.
   */
  import type { CardItem } from '@/lib/session';
  import { NET_NOTE } from '@/lib/session';

  let { items, note = null }: { items: readonly CardItem[]; note?: string | null } = $props();
</script>

<section class="bg-card text-card-foreground grid gap-1 rounded-xl border px-4 py-2 text-[12px]" aria-labelledby="tele-thispc">
  <h3 id="tele-thispc" class="text-muted-foreground">This PC, {NET_NOTE.toLowerCase()}</h3>
  {#if Array.isArray(items) && items.length}
    <dl class="flex flex-wrap gap-x-5 gap-y-1">
      {#each items as n (n.id)}<div><dt class="text-muted-foreground">{n.label}</dt><dd class="mono">{n.text}</dd></div>{/each}
    </dl>
  {:else if note}
    <p class="text-muted-foreground">{note}</p>
  {/if}
</section>
