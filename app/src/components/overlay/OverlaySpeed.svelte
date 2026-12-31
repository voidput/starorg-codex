<script lang="ts">
  /**
   * Speed (graphic look): a big number in an arc gauge. The projection has no ship maximum, so
   * the big gauge's arc is relative: full at the highest speed seen on this page for this ship
   * (at least 300 m/s), and that full-scale value is printed at the arc's end so the arc never
   * claims "near top speed" on its own. The small dial in the ship bar has no room for the scale,
   * so it draws the track only (no fill) with the number and its unit. G as a small meter beside
   * it (full at 9 G, warning tone over 6 G).
   */
  import { G_FULL, G_WARN, speedFull } from '@/lib/overlay/graphic';
  import { arcPath, clamp01, dash } from '@/lib/overlay/arcs';
  import { fixed } from '@/lib/telemetryFormat';

  let { speed, g, peak, size }: { speed: number | null; g: number | null; peak: number; size: 'mini' | 'big' } = $props();

  const full = $derived(speedFull(Math.max(peak, Math.abs(speed ?? 0))));
  const d = arcPath(50, 50, 42, -125, 125);
  const gAbs = $derived(g === null ? null : Math.abs(g));
</script>

<div class="ovg-speed" data-size={size}>
  <div class="ovg-dial">
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <path class="ovg-arc-track" {d} />
      {#if size === 'big'}<path class="ovg-arc" data-tone="ok" {d} pathLength="100" stroke-dasharray={dash(speed === null ? 0 : Math.abs(speed) / full)} />{/if}
    </svg>
    <div class="ovg-dial-mid">
      <span class="ovg-speed-num">{fixed(speed, 0)}</span>
      <span class="ov-label ovg-speed-unit">m/s</span>
    </div>
    {#if size === 'big'}<span class="ov-label ovg-dial-max">{full}</span>{/if}
  </div>
  <div class="ovg-g" data-tone={gAbs !== null && gAbs > G_WARN ? 'warn' : 'ok'}>
    <div class="ovg-gbar"><div class="ovg-gfill" style:transform="scaleY({clamp01(gAbs === null ? 0 : gAbs / G_FULL)})"></div></div>
    <div class="ovg-gtext"><span class="ovg-mval">{fixed(g, 1)}</span><span class="ov-label">G</span></div>
  </div>
</div>
