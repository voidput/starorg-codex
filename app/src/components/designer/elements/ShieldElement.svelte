<script lang="ts">
  /**
   * `shield`: the shield faces seen from above, the stream overlay's diagram (lib/overlay/graphic:
   * `faceArcs`, `arcPath`, `dashMid`, `levelTone`) drawn in the look's colours: one arc per face,
   * on its own side of the ship (`faceArcs`), filled from its middle; `total` adds the average in the middle.
   * A face that was hit shows how long until it recharges (`shieldRecharge.ts`) inside its arc; the ship
   * then makes room for the numbers. A ring too small for them stays as it is.
   */
  import type { ShieldEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { FACE_STACK } from '@/lib/designer/look';
  import { rechargeOf, rechargeSpots, showsRecharge } from '@/lib/designer/shieldRecharge';
  import type { SignalDef } from '@/lib/designer/signals';
  import { arcPath, dash, dashMid, faceArcs, levelTone } from '@/lib/overlay/graphic';
  import { LOW } from '@/lib/overlay/items';
  import { isMissing, readingText, type Reading } from '@/lib/designer/values';
  import { Glide, Hit } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import { facePart, type Instrument } from '@/lib/designer/instrumentStyle';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, wrong = false, values = null, instrument = 'classic' }: { el: ShieldEl; r: Reading; def: SignalDef | undefined; wrong?: boolean; values?: TelemetrySignals | null; instrument?: Instrument } = $props();
  const utc = inUtc();
  const faces = $derived(r.t === 'ratios' && !wrong ? r.v : []);
  const slides = new Glide();
  /** A face that took a hit is marked once on its outer edge (instruments.css `.cp-face-hit`). */
  const hits = new Hit();
  const arcs = $derived(faceArcs(faces.length).map((a, i) => {
    const v = faces[i] ?? 0;
    const t = levelTone(v, LOW.shield);
    return { ...a, glide: slides.of(i, v), hit: hits.of(i, faces[i] ?? null), d: arcPath(50, 50, 40, a.start, a.end), wash: arcPath(50, 50, 33.5, a.start, a.end), dash: faces.length > 1 ? dashMid(v) : dash(v), tone: t === 'danger' ? 'danger' : t === 'warn' ? 'warn' : 'ok' };
  }));
  /** One face in the look's own form: its whole track, and the part it has left. */
  const formOf = (a: { start: number; end: number }, v: number) => {
    const g = { cx: 50, cy: 50, r: 46, t: 10, start: a.start, sweep: a.end - a.start };
    return { track: facePart(instrument, g, 1), lit: facePart(instrument, g, v) };
  };
  let w = $state(0);
  let h = $state(0);
  const waits = $derived(showsRecharge(el) ? rechargeOf(values, faces.length) : []);
  const spots = $derived(waits.some(Boolean) ? rechargeSpots(faces.length, arcs.map((a) => a.mid), Math.min(w, h)) : null);
  const words = $derived(arcs.map((a, i) => `${a.label} ${Math.round((faces[i] ?? 0) * 100)}%${waits[i] ? ` ${waits[i].long}` : ''}`).join(', '));
</script>

<div class="cp-shield">
  {#if wrong || isMissing(r) || faces.length === 0}
    <span class="cp-outline cp-shield">
      <svg viewBox="0 0 100 100" aria-hidden="true">{#each faceArcs(4) as a (a.label)}<path class="cp-gauge-track" d={arcPath(50, 50, 40, a.start, a.end)} />{/each}</svg>
      <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />
    </span>
  {:else}
    <svg viewBox="0 0 100 100" role="img" bind:clientWidth={w} bind:clientHeight={h} aria-label="Shield faces: {words}">
      <circle class="cp-gauge-face" cx="50" cy="50" r="46" />
      {#if spots === null || faces.length > 1}<path class="cp-ship-shape" data-small={spots !== null || undefined} d="M50 25 L54 35 L64 46 L64 51 L55.5 48.2 L54 57 L58 61 L42 61 L46 57 L44.5 48.2 L36 51 L36 46 L46 35 Z" />{/if}
      {#each arcs as a, i (a.label)}
        {#if instrument !== 'classic'}
          {@const form = formOf(a, faces[i] ?? 0)}
          <path class="cp-form" data-base={a.tone} data-line={form.track.w ? '' : undefined} data-round={form.track.round || undefined} d={form.track.d} stroke-width={form.track.w || undefined} />
          {#if form.lit.d}<path class="cp-form" data-lit data-tone={a.tone} data-line={form.lit.w ? '' : undefined} data-round={form.lit.round || undefined} d={form.lit.d} stroke-width={form.lit.w || undefined} />{/if}
        {:else}
          <path class="cp-gauge-track" d={a.d} />
        {/if}
        {#if a.tone === 'danger'}<path class="cp-ring-wash" d={a.wash} stroke-width="2" />{/if}
        {#if instrument === 'classic'}<path class="cp-gauge-fill" data-glide={a.glide} data-tone={a.tone} d={a.d} pathLength="100" stroke-dasharray={a.dash} />{/if}
        {#key a.hit}{#if a.hit > 0}<path class="cp-face-hit" d={arcPath(50, 50, 45, a.start, a.end)} stroke-width="1.6" />{/if}{/key}
      {/each}
      {#if spots}
        {#each waits as x, i (i)}{#if x}<text class="cp-face-wait" font-family={FACE_STACK.inter} x={spots.at[i]![0]} y={spots.at[i]![1]} font-size={spots.size} text-anchor="middle" dominant-baseline="central">{x.short}</text>{/if}{/each}
      {/if}
    </svg>
    {#if el.total}<span class="cp-value cp-shield-total">{readingText(r, def, { utc })}</span>{/if}
  {/if}
</div>
