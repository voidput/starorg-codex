<script lang="ts">
  /**
   * Quantum travel (graphic look): a ring filled by the spool while spooling or aligning, full
   * while travelling, with the time to arrival. Hidden otherwise; it fades in and out
   * (lib/overlay/motion.ts) and its ring eases to the spool's new value (overlay.css).
   */
  import { qtRing } from '@/lib/overlay/graphic';
  import { arcPath, dash } from '@/lib/overlay/arcs';
  import { part } from '@/lib/overlay/motion';
  import type { BarData } from '@/lib/overlay/types';

  let { bar }: { bar: BarData | null } = $props();
  const q = $derived(qtRing(bar));
  const d = arcPath(50, 50, 40, 0, 360);
</script>

{#if q}
  <div class="ovg-qt" transition:part={{ y: 0 }}>
    <div class="ovg-qt-ring">
      <svg viewBox="0 0 100 100" aria-hidden="true">
        <path class="ovg-arc-track" {d} />
        <path class="ovg-arc" data-tone="ok" {d} pathLength="100" stroke-dasharray={dash(q.fill)} />
      </svg>
      <span class="ovg-qt-word">{q.word === 'QT' ? 'QT' : q.word.slice(0, 2)}</span>
    </div>
    <div class="ovg-qt-text">
      <span class="ov-label">{q.word === 'QT' ? 'Quantum' : q.word === 'ALIGN' ? 'Aligning' : 'Spooling'}</span>
      {#if q.eta}<span class="ovg-mval">{q.eta}</span>{/if}
    </div>
  </div>
{/if}
