<script lang="ts">
  /**
   * The panel overlay page's root (docs/plans/specs/v2-panel-designer.md 7): the source's panel at
   * the size its source states (the OBS source should match), on a see-through background, in its
   * look (a see-through surface keeps the look's 60 % floor unless the look turns it off).
   * View only: buttons arrive as state lamps and nothing here presses. Values come only from the
   * stream, which carries only the signals the panel reads (never identity-class ones); stale
   * after 2 s without one, or while the link is not streaming. Reduced motion is respected.
   */
  import { onDestroy } from 'svelte';
  import PanelBody from '@/components/designer/PanelBody.svelte';
  import { openPanelStream } from '@/lib/designer/panelStream';
  import type { EventSourceLike } from '@/lib/overlay/stream';
  import { readSource, readValues, slotOf, type PanelSourcePage } from '@/lib/designer/panelOverlay';
  import { toRuleValues } from '@/lib/designer/values';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  const slot = slotOf(location.pathname);
  let source = $state.raw<PanelSourcePage | null>(null);
  let values = $state.raw<TelemetrySignals | null>(null);
  let link = $state('idle');
  let at = $state(0);
  let now = $state(Date.now());
  let seq = 0;

  const timer = setInterval(() => (now = Date.now()), 1000);
  const stream = slot
    ? openPanelStream(`/p/${slot}/events`, {
        source: (raw) => (source = readSource(raw) ?? source),
        state: (l) => (link = l),
        values: (raw) => {
          at = Date.now();
          values = readValues(raw, ++seq, at);
        },
        connected: () => {},
      }, { open: (u) => new EventSource(u) as unknown as EventSourceLike, setTimeout: (f, ms) => setTimeout(f, ms), clearTimeout: (t) => clearTimeout(t as number) })
    : null;
  onDestroy(() => {
    clearInterval(timer);
    stream?.stop();
  });

  const rule = $derived(toRuleValues(values));
  const stale = $derived(link !== 'streaming' || !values || now - at > 2000);
</script>

{#if source?.panel}
  <div class="pov" style:width="{source.w}px" style:height="{source.h}px">
    <PanelBody panel={source.panel} look={source.look} {values} {rule} now={Math.floor(now / 1000) * 1000} {stale} input="view" />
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
