<script lang="ts">
  /**
   * The panel overlay page's root (docs/plans/specs/v2-panel-designer.md 7): the source's panel at
   * the size its source states (the OBS source should match), on a see-through background, in its
   * look (a see-through surface keeps the look's 60 % floor unless the look turns it off).
   * View only: buttons arrive as state lamps and nothing here presses. Values come only from the
   * stream, which carries only the signals the panel reads (never identity-class ones). They go
   * when the connection breaks or the link stops, and the panel goes when a reconnect fails
   * (`panelPage`), so no old number stays on stream. Reduced motion is respected.
   */
  import { onDestroy } from 'svelte';
  import PanelBody from '@/components/designer/PanelBody.svelte';
  import { openPanelStream } from '@/lib/designer/panelStream';
  import type { EventSourceLike } from '@/lib/overlay/stream';
  import { EMPTY_PAGE, isStale, panelPage, slotOf } from '@/lib/designer/panelOverlay';
  import { toRuleValues } from '@/lib/designer/values';

  const slot = slotOf(location.pathname);
  let view = $state.raw(EMPTY_PAGE);
  let now = $state(Date.now());

  const timer = setInterval(() => (now = Date.now()), 1000);
  const stream = slot
    ? openPanelStream(`/p/${slot}/events`, panelPage((v) => (view = v), Date.now), { open: (u) => new EventSource(u) as unknown as EventSourceLike, setTimeout: (f, ms) => setTimeout(f, ms), clearTimeout: (t) => clearTimeout(t as number) })
    : null;
  onDestroy(() => {
    clearInterval(timer);
    stream?.stop();
  });

  const rule = $derived(toRuleValues(view.values));
  const stale = $derived(isStale(view, now));
  /** On a stream an empty team part draws nothing (lib/designer/team.ts `teamHidden`). */
  const team = $derived({ ...view.team, quiet: true });
</script>

{#if view.source?.panel}
  <div class="pov" style:width="{view.source.w}px" style:height="{view.source.h}px">
    <PanelBody panel={view.source.panel} look={view.source.look} values={view.values} {rule} now={Math.floor(now / 1000) * 1000} {stale} {team} teamNow={now} input="view" />
  </div>
{/if}

<style>
  .pov {
    position: absolute;
    left: 0;
    top: 0;
  }
  .pov > :global(*) {
    width: 100%;
    height: 100%;
  }
</style>
