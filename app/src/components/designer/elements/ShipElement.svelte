<script lang="ts">
  /**
   * `ship`: the ship from above. An arc per shield face with its level beside it, the hull as the
   * ship's own fill from the bottom up, and warning marks down the sides while they are on.
   */
  import { LOW } from '@/lib/overlay/items';
  import { arcPath, dash, dashMid, faceArcs, levelTone, polar } from '@/lib/overlay/graphic';
  import type { ShipEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { defOf } from '@/lib/designer/pluginValues';
  import { TONE_WORD, isMissing, levelOf, readSignal, toneFor, type Reading } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/catalog';
  import { textWidth, wordPx } from '@/lib/designer/fit';
  import { Glide, Hit } from '@/lib/designer/glide';
  import { facePart, type Instrument } from '@/lib/designer/instrumentStyle';
  import MissingFace from './MissingFace.svelte';
  import PanelIcon from './PanelIcon.svelte';

  let { el, r, wrong = false, values, labelPx = 14, wide = 1, instrument = 'classic' }: { el: ShipEl; r: Reading; wrong?: boolean; values: TelemetrySignals | null; labelPx?: number; wide?: number; instrument?: Instrument } = $props();
  let w = $state(0);
  let h = $state(0);
  const uid = $props.id();
  const faces = $derived(r.t === 'ratios' && !wrong ? r.v : []);
  const hullR = $derived(el.hull ? readSignal(values, el.hull) : null);
  const hull = $derived(hullR ? levelOf(hullR, defOf(el.hull!)) : null);
  const word = (t: string) => (t === 'danger' ? 'danger' : t === 'warn' ? 'warn' : 'ok');
  const gone = $derived(wrong || isMissing(r) || !faces.length);
  const slides = new Glide();
  /** A face that took a hit is marked once on its outer edge (instruments.css `.cp-face-hit`). */
  const hits = new Hit();
  const arcs = $derived(faceArcs(gone ? 4 : faces.length).map((a, i) => ({ ...a, v: faces[i] ?? 0, glide: slides.of(i, faces[i] ?? 0), hit: hits.of(i, gone ? null : (faces[i] ?? null)), tone: word(levelTone(faces[i] ?? 0, LOW.shield)) })));
  const hullTone = $derived(hull === null ? null : word(levelTone(hull, 0.3)));
  const hullGlide = $derived(slides.of('hull', hull));

  /** Marks that are on now: the others leave no trace, so a quiet ship is quiet. */
  const marks = $derived(
    (el.marks ?? []).map((m, i) => {
      const def = defOf(m.signal);
      const x = readSignal(values, m.signal);
      const tone = toneFor(x, undefined, def);
      const on = tone === 'warn' || tone === 'danger' || (x.t === 'alert' && x.active) || (x.t === 'bool' && x.v);
      return { i, m, on, tone: tone ?? 'warn', label: m.label ?? signalWords(m.signal) };
    }),
  );
  /** What the longest warning needs beside the ship at 11 px: the ship gives way before a word is cut. */
  const markW = $derived(textWidth(Math.max(1, ...marks.map((m) => m.label.length)) + 3.5, 11, true) * wide + 12);
  const side = $derived(marks.length > 0 && w >= h * 1.25);
  const under = $derived(marks.length > 0 && !side && h >= 150);
  const rowH = $derived(Math.max(15, Math.min(labelPx * 1.8, 34)));
  const D = $derived(Math.max(0, Math.min(side ? Math.max(w * 0.3, Math.min(w * 0.62, w - markW)) : w, under ? h - rowH * Math.ceil(marks.length / 2) - 6 : h) - 2));
  const col = $derived(side ? w - D - 14 : w / 2 - 6);
  const markPx = $derived(wordPx(Math.max(1, ...marks.map((m) => m.label.length + 3.5)), (col - 8) / wide, Math.min(labelPx * 1.15, rowH * 0.6)));
  const S = $derived(Math.max(4, D * 0.075));
  const c = $derived(D / 2);
  const facePx = $derived(Math.min(labelPx, D * 0.075));
  const R = $derived(c - S / 2 - (facePx >= 10 && arcs.length > 1 ? facePx * 1.35 : 2));
  const spoken = $derived(`Shield ${arcs.map((a) => `${a.label} ${Math.round(a.v * 100)}%`).join(', ')}${hull !== null ? `, hull ${Math.round(hull * 100)}%` : ''}${marks.filter((m) => m.on).map((m) => `, ${m.label} ${m.tone === 'ok' ? 'on' : TONE_WORD[m.tone].toLowerCase()}`).join('')}`);
  const SHAPE = 'M50 14 L55 30 L69 49 L70 58 L56.5 53.5 L55 65 L60 71 L40 71 L45 65 L43.5 53.5 L30 58 L31 49 L45 30 Z';
</script>

<div class="cp-ship" data-side={side || undefined} bind:clientWidth={w} bind:clientHeight={h}>
  {#if gone}
    <span class="cp-outline"><svg width={D} height={D} aria-hidden="true">{#each arcs as a (a.label)}<path class="cp-ring-track" d={arcPath(c, c, R, a.start, a.end)} stroke-width={S} />{/each}</svg>
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} /></span>
  {:else}
    <span class="cp-sr">{spoken}</span>
    <svg width={D} height={D} aria-hidden="true">
      <circle class="cp-gauge-face" cx={c} cy={c} r={Math.max(0, R + S / 2 + 1)} />
      {#each arcs as a (a.label)}
        {@const d = arcPath(c, c, R, a.start, a.end)}
        {#if instrument !== 'classic'}
          {@const g = { cx: c, cy: c, r: R + S / 2, t: S, start: a.start, sweep: a.end - a.start }}
          {@const track = facePart(instrument, g, 1)}
          {@const lit = facePart(instrument, g, a.v)}
          <path class="cp-form" data-base={a.tone} data-line={track.w ? '' : undefined} data-round={track.round || undefined} d={track.d} stroke-width={track.w || undefined} />
          {#if lit.d}<path class="cp-form" data-lit data-tone={a.tone} data-line={lit.w ? '' : undefined} data-round={lit.round || undefined} d={lit.d} stroke-width={lit.w || undefined} />{/if}
        {:else}<path class="cp-ring-track" {d} stroke-width={S} />{/if}
        {#if a.tone === 'danger'}<path class="cp-ring-wash" d={arcPath(c, c, Math.max(4, R - S * 0.85), a.start, a.end)} stroke-width={Math.max(1.5, S * 0.25)} />{/if}
        {#if instrument === 'classic'}<path class="cp-ring-fill" data-glide={a.glide} data-tone={a.tone} {d} stroke-width={S} pathLength="100" stroke-dasharray={arcs.length > 1 ? dashMid(a.v) : dash(a.v)} />{/if}
        {#key a.hit}{#if a.hit > 0}<path class="cp-face-hit" d={arcPath(c, c, R + S / 2 + 0.5, a.start, a.end)} stroke-width={Math.max(1.5, S * 0.3)} />{/if}{/key}
        {#if facePx >= 10 && arcs.length > 1}
          {@const p = polar(c, c, R - S / 2 - facePx * 1.25, a.mid)}
          <text class="cp-face-text" data-tone={a.tone} x={p[0]} y={p[1]} font-size={facePx} text-anchor="middle" dominant-baseline="central">{Math.round(a.v * 100)}</text>
        {/if}
      {/each}
      <g transform="translate({c - D * 0.27} {c - D * 0.24}) scale({(D * 0.54) / 100})">
        <!-- The hull's level: the window over its fill slides down as it drops (a transform: nothing is laid out again). -->
        <clipPath id="{uid}-h"><rect class="cp-hull-level" data-glide={hullGlide} x="0" y="14" width="100" height="80" style:transform="translateY({(57 * (1 - (hull ?? 0))).toFixed(2)}px)" /></clipPath>
        <path class="cp-hull" d={SHAPE} />
        {#if hull !== null}<path class="cp-hull-fill" data-tone={hullTone} d={SHAPE} clip-path="url(#{uid}-h)" />{/if}
      </g>
    </svg>
    {#if side || under}
      <span class="cp-ship-marks" aria-hidden="true" style:font-size="{markPx}px" style:width={side ? `${col}px` : '100%'}>
        {#each marks as m (m.i)}
          <span class="cp-ship-mark" data-on={m.on || undefined} data-tone={m.on ? m.tone : undefined}>{#if m.m.icon}<PanelIcon name={m.m.icon} class="cp-icon" />{/if}<span class="cp-label">{m.label}</span></span>
        {/each}
      </span>
    {/if}
  {/if}
</div>
