<script lang="ts">
  /**
   * Shields seen from above (graphic look): a small ship in the middle and one arc per shield
   * face around it, each filled to its level and coloured by state, with the total in the
   * middle. Four faces sit on their own side of the ship; of other counts the order is
   * not known, so they read F1..Fn clockwise from the top. Each face fills from its middle outwards, and a face under its low
   * mark tints its whole track, so a dropped face shows on its side of the ship. A face that
   * drops flashes once (opacity only, off with anim=off and reduced motion). One ring for a
   * bubble shield or when no face is sent (filled clockwise from the top).
   */
  import { shieldFaces } from '@/lib/overlay/graphic';
  import { arcPath, dash, dashMid, faceArcs, levelTone, polar } from '@/lib/overlay/arcs';
  import { LOW } from '@/lib/overlay/low';
  import { pct } from '@/lib/telemetryFormat';
  import type { BarData } from '@/lib/overlay/types';

  let { bar, hits, size }: { bar: BarData | null; hits: number[]; size: 'mini' | 'card' | 'big' } = $props();

  const sh = $derived(shieldFaces(bar));
  const arcs = $derived(faceArcs(sh.faces.length));
  /** Ring radius: room for the face labels outside it on the big diagram. */
  const r = $derived(size === 'big' ? 33 : 42);
  const labels = $derived(size === 'big' && arcs.length > 1);
</script>

<div class="ovg-shield" data-size={size} data-off={sh.off ? '' : undefined} data-tone={sh.off ? 'off' : levelTone(sh.total, LOW.shield)}>
  <svg viewBox="0 0 100 100" aria-hidden="true">
    {#if size !== 'mini'}
      <path class="ovg-ship-shape" d="M50 27 L53.2 35.5 L60.5 45 L60.5 49.5 L54.2 47.6 L53 53.5 L47 53.5 L45.8 47.6 L39.5 49.5 L39.5 45 L46.8 35.5 Z" />
    {/if}
    {#each arcs as a, i (a.label)}
      {@const d = arcPath(50, 50, r, a.start, a.end)}
      {@const tone = levelTone(sh.faces[i], LOW.shield)}
      <path class="ovg-arc-track" data-tone={tone} {d} />
      <path class="ovg-arc" data-tone={tone} {d} pathLength="100" stroke-dasharray={arcs.length > 1 ? dashMid(sh.faces[i]) : dash(sh.faces[i])} />
      {#if hits[i]}
        {#key hits[i]}<path class="ovg-hit" {d} />{/key}
      {/if}
    {/each}
  </svg>
  <div class="ovg-shield-mid">
    <span class="ovg-shield-total">{sh.off ? 'OFF' : pct(sh.total)}</span>
  </div>
  {#if labels}
    {#each arcs as a (a.label)}
      {@const [x, y] = polar(50, 50, 44, a.mid)}
      <span class="ovg-face" data-side={a.label === 'Left' || a.label === 'Right' ? a.label : undefined} style:left="{x}%" style:top="{y}%">{a.label}</span>
    {/each}
  {/if}
</div>
