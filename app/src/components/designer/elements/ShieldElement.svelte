<script lang="ts">
  /**
   * `shield`: the shield faces seen from above, the stream overlay's diagram (lib/overlay/graphic:
   * `faceArcs`, `arcPath`, `dashMid`, `levelTone`) drawn in the look's colours: one arc per face,
   * on its own side of the ship (`faceArcs`), filled from its middle; `total` adds the average in the middle.
   */
  import type { ShieldEl } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { arcPath, dash, dashMid, faceArcs, levelTone } from '@/lib/overlay/graphic';
  import { LOW } from '@/lib/overlay/items';
  import { isMissing, readingText, type Reading } from '@/lib/designer/values';
  import { Glide } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, wrong = false }: { el: ShieldEl; r: Reading; def: SignalDef | undefined; wrong?: boolean } = $props();
  const utc = inUtc();
  const faces = $derived(r.t === 'ratios' && !wrong ? r.v : []);
  const slides = new Glide();
  const arcs = $derived(faceArcs(faces.length).map((a, i) => {
    const v = faces[i] ?? 0;
    const t = levelTone(v, LOW.shield);
    return { ...a, glide: slides.of(i, v), d: arcPath(50, 50, 40, a.start, a.end), edge: arcPath(50, 50, 43.4, a.start, a.end), dash: faces.length > 1 ? dashMid(v) : dash(v), tone: t === 'danger' ? 'danger' : t === 'warn' ? 'warn' : 'ok' };
  }));
</script>

<div class="cp-shield">
  {#if wrong || isMissing(r) || faces.length === 0}
    <span class="cp-outline cp-shield">
      <svg viewBox="0 0 100 100" aria-hidden="true">{#each faceArcs(4) as a (a.label)}<path class="cp-gauge-track" d={arcPath(50, 50, 40, a.start, a.end)} />{/each}</svg>
      <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />
    </span>
  {:else}
    <svg viewBox="0 0 100 100" role="img" aria-label="Shield faces: {arcs.map((a, i) => `${a.label} ${Math.round((faces[i] ?? 0) * 100)}%`).join(', ')}">
      <circle class="cp-gauge-face" cx="50" cy="50" r="46" />
      <path class="cp-ship-shape" d="M50 27 L53.2 35.5 L60.5 45 L60.5 49.5 L54.2 47.6 L53 53.5 L47 53.5 L45.8 47.6 L39.5 49.5 L39.5 45 L46.8 35.5 Z" />
      {#each arcs as a (a.label)}
        <path class="cp-gauge-track" d={a.d} />
        <!-- A double ring: a translucent backing of the face's tone under a bright edge along its outside. -->
        <path class="cp-gauge-fill cp-shield-back" data-glide={a.glide} data-tone={a.tone} d={a.d} pathLength="100" stroke-dasharray={a.dash} />
        <path class="cp-shield-edge" data-glide={a.glide} data-tone={a.tone} d={a.edge} pathLength="100" stroke-dasharray={a.dash} stroke-width="1.6" />
      {/each}
    </svg>
    {#if el.total}<span class="cp-value cp-shield-total">{readingText(r, def, { utc })}</span>{/if}
  {/if}
</div>
