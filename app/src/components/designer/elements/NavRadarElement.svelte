<script lang="ts">
  /**
   * `nav_radar`: the destination and the places around the pilot (lib/designer/nav.ts). Your heading
   * is up while it is known, else north. Two rings give the range; what is farther is an arrow on
   * the outer one. The destination is a filled diamond, a place a ring: never colour alone. An
   * estimate draws its rings dashed, at every size (its names' "≈" need room). A mark that moves by a
   * step that is seen slides to its new place (lib/designer/glide.ts); a hair's move is simply set.
   */
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { polar } from '@/lib/overlay/graphic';
  import { Glide } from '@/lib/designer/glide';
  import { missingWords, navGone, radarAt, radarLabels, radarOf, radarRadius, spokenRadar, type NavWhere } from '@/lib/designer/nav';

  /** `where`, `live`: as NavStripElement.svelte's. */
  let { values, labelPx = 14, wide = 1, where = 'own', live = false }: { values: TelemetrySignals | null; labelPx?: number; wide?: number; where?: NavWhere; live?: boolean } = $props();
  let w = $state(0);
  let h = $state(0);
  /** Each mark's place before, by what it is (a place keeps its mark while the list changes round it). */
  const slides = new Glide();
  /** Per mark: whether it slides now. Its name goes with it, so the two never part on the way. */
  const glides = $derived.by(() => {
    if (v.t !== 'radar' || !(d > 0)) return [];
    return v.spots.map((s) => {
      const p = polar(d / 2, d / 2, R * s.r, s.angle);
      const k = `${s.dest ? 'd' : 'p'}:${s.name}`;
      const [gx, gy] = [slides.of(`${k}:x`, p[0] / d), slides.of(`${k}:y`, p[1] / d)];
      return gx || gy;
    });
  });
  /** Too low for its note: the note in words instead. */
  const v = $derived(radarAt(radarOf(values), h));
  const noteH = $derived(v.t === 'radar' && v.note ? labelPx * 1.5 : 0);
  const d = $derived(Math.max(0, Math.min(w, h - noteH)));
  const px = $derived(Math.max(9, Math.min(labelPx * 0.86, d / 14)));
  const R = $derived(radarRadius(d, px));
  const at = (angle: number, r: number) => polar(d / 2, d / 2, R * r, angle);
  const north = $derived(at(v.t === 'radar' ? v.north : 0, 1));
  /** A small radar draws the marks alone; the words stay for a screen reader. */
  const labels = $derived(v.t === 'radar' && d >= 150 ? radarLabels(v.spots, d, px * wide) : []);
  /** A ring's range gives way to a mark that sits on it: the ring itself still shows the distance. */
  const under = (r: number) =>
    v.t === 'radar' &&
    v.spots.some((s) => {
      const p = at(s.angle, s.r);
      return Math.abs(p[0] - d / 2) < px * 3.4 && p[1] > d / 2 + R * r - px * 1.5 && p[1] < d / 2 + R * r + px * 0.4;
    });
</script>

{#if !navGone('nav_radar', values, live)}
<div class="cp-nav-radar" data-state={v.t} bind:clientWidth={w} bind:clientHeight={h} style:font-size="{Math.max(11, Math.min(labelPx, h / 6))}px">
  {#if v.t === 'missing'}
    {const m = $derived(missingWords(v.r, where))}
    <span class="cp-nav-words"><b class="cp-nav-head" data-tone="none">{m.head}</b><span class="cp-nav-note">{m.note}</span></span>
  {:else if v.t === 'words'}
    <span class="cp-nav-words"><b class="cp-nav-head">{v.head}</b><span class="cp-nav-note">{v.note}</span></span>
  {:else}
    <span class="cp-sr">{spokenRadar(v)}</span>
    {#if d >= 24}
      {const fovL = $derived(at(-30, 1))}
      {const fovR = $derived(at(30, 1))}
      <svg width={d} height={d} aria-hidden="true" data-approx={v.approx || undefined}>
        <!-- A recessed scope, as the dial's face. -->
        <circle class="cp-nav-face" cx={d / 2} cy={d / 2} r={R} />
        {#if v.headingUp}
          <path class="cp-nav-fov" d="M{d / 2} {d / 2} L{fovL[0]} {fovL[1]} A{R} {R} 0 0 1 {fovR[0]} {fovR[1]} Z" />
        {/if}
        <line class="cp-nav-axis" x1={d / 2} y1={d / 2 - R} x2={d / 2} y2={d / 2 + R} />
        <line class="cp-nav-axis" x1={d / 2 - R} y1={d / 2} x2={d / 2 + R} y2={d / 2} />
        {#each v.rings as g (g.r)}
          <circle class="cp-nav-ring" cx={d / 2} cy={d / 2} r={R * g.r} />
          {#if d >= 110 && !under(g.r)}<text class="cp-nav-range" x={d / 2} y={d / 2 + R * g.r - px * 0.35} font-size={px * 0.92} text-anchor="middle">{g.text}</text>{/if}
        {/each}
        <circle class="cp-nav-north-back" cx={north[0]} cy={north[1]} r={px * 0.75} />
        <text class="cp-nav-north" x={north[0]} y={north[1]} font-size={px} text-anchor="middle" dominant-baseline="central">N</text>
        {#each v.spots as s, i (i)}
          {const p = $derived(at(s.angle, s.r))}
          {const k = $derived(px * (s.dest ? 0.62 : 0.36))}
          <g class={s.dest ? 'cp-nav-goal' : 'cp-nav-place'} data-glide={glides[i]} style:transform="translate({p[0].toFixed(1)}px, {p[1].toFixed(1)}px)">
            {#if s.beyond}<path d="M0 {-k * 1.3} L{k} {k * 0.8} L{-k} {k * 0.8} Z" transform="rotate({s.angle})" />
            {:else if s.dest}<path d="M0 {-k * 1.2} L{k * 1.2} 0 L0 {k * 1.2} L{-k * 1.2} 0 Z" />
            {:else}<circle r={k} />{/if}
          </g>
        {/each}
        {#if v.headingUp}
          <path class="cp-nav-you" d="M{d / 2} {d / 2 - px * 0.8} L{d / 2 + px * 0.5} {d / 2 + px * 0.6} L{d / 2} {d / 2 + px * 0.3} L{d / 2 - px * 0.5} {d / 2 + px * 0.6} Z" />
        {:else}
          <circle class="cp-nav-you" cx={d / 2} cy={d / 2} r={px * 0.4} />
        {/if}
        {#each labels as l (l.i)}
          <text class="cp-nav-name" data-dest={v.spots[l.i]!.dest || undefined} data-glide={glides[l.i]} style:transform="translate({l.x.toFixed(1)}px, {l.y.toFixed(1)}px)" font-size={px} text-anchor={l.side} dominant-baseline="central">{l.text}</text>
        {/each}
      </svg>
    {/if}
    {#if noteH}<span class="cp-nav-note">{v.note}</span>{/if}
  {/if}
</div>
{/if}
