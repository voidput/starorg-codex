<script lang="ts">
  /** `tape`: a scale that moves under a fixed mark (`step` between ticks, `span` shown); variants ticks (across) and ladder (up and down). */
  import type { TapeEl } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { isMissing, readingText, type Reading } from '@/lib/designer/values';
  import { tapeGap } from '@/lib/designer/fit';
  import { Scroll } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import { wallMark, type Instrument } from '@/lib/designer/instrumentStyle';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, wrong = false, variant, labelPx = 12, instrument = 'classic', flip = false }: { el: TapeEl; r: Reading; def: SignalDef | undefined; wrong?: boolean; variant: string; labelPx?: number; instrument?: Instrument; /** A wall at the left of the view: its scale runs along the left edge, its value towards the middle. */ flip?: boolean } = $props();
  const utc = inUtc();
  const unit = $derived(def && def.kind.t === 'number' ? def.kind.unit : '');
  const span = $derived(el.span ?? (unit === 'deg' ? 90 : unit === 'm' ? 1000 : 200));
  const step = $derived(el.step ?? span / 8);
  const v = $derived(r.t === 'number' && !wrong ? r.v : null);
  /**
   * Where the scale stands (lib/designer/glide.ts `Scroll`): its ticks are drawn about an anchor and
   * the strip slides by `shift`, so a new value moves the scale rather than drawing it anew.
   */
  const scroll = new Scroll();
  const pos = $derived(scroll.of(v, span, unit === 'deg' ? 360 : undefined));
  /** The strip's ticks: their number of steps, place 0..100 on the strip, and label; a span past each end, so a slide never shows a bare end. */
  const ticks = $derived.by(() => {
    if (pos === null || !(step > 0)) return [];
    const from = Math.ceil((pos.anchor - span * 1.5) / step);
    const to = Math.min(Math.floor((pos.anchor + span * 1.5) / step), from + 199);
    // At most about six labels in view, on whole multiples of steps, none on the mark (or under the value's box on a ladder).
    const every = Math.max(1, Math.ceil(Math.floor(span / step + 1e-9) / 6));
    const out: { t: number; at: number; label: string; major: boolean; labelled: boolean }[] = [];
    for (let n = from; n <= to; n++) {
      const t = n * step;
      const shown = unit === 'deg' ? ((Math.round(t) % 360) + 360) % 360 : Math.round(t);
      const at = ((t - pos.anchor) / span) * 100 + 50;
      /** Where it is seen now, with the strip slid. */
      const seen = at - pos.shift * 100;
      out.push({ t: n, at, label: String(shown), major: ((n % every) + every) % every === 0, labelled: ((n % every) + every) % every === 0 && Math.abs(seen - 50) > gap && seen > edge && seen < 100 - edge });
    }
    return out;
  });
  /** The strip slid by the value's way from the anchor: the ticks in the drawing's units, the labels in shares of the tape. */
  const shift = $derived((pos?.shift ?? 0) * 100);
  let w = $state(0);
  let h = $state(0);
  /** Up and down where there is height for it; in a wide, low cell the scale runs across in every look, and in a tall, narrow one (a wall) it always stands. */
  const ladder = $derived((variant === 'ladder' && h >= w * 0.7) || h >= w * 1.6);
  const styled = $derived(instrument !== 'classic');
  /** A mark's reach and weight, CSS px. */
  const reach = $derived(ladder ? Math.min(26, w * 0.24) : Math.max(5, Math.min(14, h * 0.26)));
  const weight = $derived(Math.max(1.2, Math.min(2.4, reach / 9)));
  const text = $derived(v === null ? '' : readingText(r, def, { utc }));
  /** The pointer value's size: the label size, within the tape's height. */
  // Never under the least type size (11 px): a low tape keeps its value readable and drops its scale labels.
  const px = $derived(Math.max(11, Math.min(labelPx, (ladder ? h / 4 : h / 2.6) || labelPx)));
  // Labels keep clear of the value's box up and down, by its height. Across the box sits on the row
  // above the labels, so a label keeps clear of the mark only, by its own width (a heading of 034
  // still shows its 30).
  const labelChars = $derived(unit === 'deg' ? 3 : String(Math.round(Math.abs(pos?.anchor ?? 0) + span)).length);
  const gap = $derived(ladder ? Math.min(50, (((ladder && styled ? px * 1.3 : px * 0.75) + 8) / Math.max(1, h)) * 100) : tapeGap(w, labelChars, px));
  /** A wall's value: up to 1.7 times its scale's numbers, never into the marks. */
  const boxPx = $derived(ladder && styled ? Math.max(11, Math.min(px * 1.7, (w - reach - 24) / Math.max(1, text.length) / 0.62)) : px);
  /** Labels keep off the ends, where half of one would be cut. */
  const edge = $derived(ladder ? ((px * 0.6) / Math.max(1, h)) * 100 : ((px * 1.6) / Math.max(1, w)) * 100);
  /** Room for a band of scale labels at all (across: under the value's row). */
  const labelsFit = $derived(ladder ? w >= text.length * px * 0.6 + 40 : h >= px * 2.05 + 6);
</script>

<div class="cp-tape" data-ladder={ladder || undefined} data-wall={(ladder && styled) || undefined} data-flip={(ladder && styled && flip) || undefined} bind:clientWidth={w} bind:clientHeight={h} style:--tape-px="{px}px">
  {#if wrong || isMissing(r) || v === null}
    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true" opacity="0.5">{#each [10, 30, 50, 70, 90] as p (p)}{#if ladder}<line class="cp-tick" x1={styled && flip ? 0 : 70} x2={styled && flip ? 30 : 100} y1={p} y2={p} vector-effect="non-scaling-stroke" />{:else}<line class="cp-tick" x1={p} x2={p} y1="60" y2="100" vector-effect="non-scaling-stroke" />{/if}{/each}</svg>
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />
  {:else}
    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
      <g class="cp-tape-ticks" data-glide={pos?.glide} style:transform={ladder ? `translateY(${shift.toFixed(2)}px)` : `translateX(${(-shift).toFixed(2)}px)`}>
        {#each styled ? [] : ticks as t (t.t)}
          {#if ladder}
            <line class="cp-tick" x1="70" x2="100" y1={100 - t.at} y2={100 - t.at} vector-effect="non-scaling-stroke" />
          {:else}
            <line class="cp-tick" x1={t.at} x2={t.at} y1="60" y2="100" vector-effect="non-scaling-stroke" />
          {/if}
        {/each}
      </g>
      {#if ladder}
        <line class="cp-mark" x1="0" x2="100" y1="50" y2="50" vector-effect="non-scaling-stroke" />
      {:else}
        <line class="cp-mark" x1="50" x2="50" y1="0" y2="100" vector-effect="non-scaling-stroke" />
      {/if}
    </svg>
    {#if styled}
      <!-- The look's own marks, in px so none is stretched; they slide with the scale. -->
      <svg class="cp-tape-form" viewBox="0 0 {Math.max(1, w)} {Math.max(1, h)}" aria-hidden="true">
        <g class="cp-tape-ticks" data-glide={pos?.glide} style:transform={ladder ? `translateY(${((shift * h) / 100).toFixed(1)}px)` : `translateX(${((-shift * w) / 100).toFixed(1)}px)`}>
          {#each ticks as t (t.t)}
            {@const m = wallMark(instrument, t.major, reach, weight)}
            <path class="cp-form" data-major={t.major || undefined} data-line={m.w ? '' : undefined} d={m.d} stroke-width={m.w || undefined} transform={ladder ? (flip ? `translate(0 ${((100 - t.at) * h) / 100}) scale(-1 1)` : `translate(${w} ${((100 - t.at) * h) / 100})`) : `translate(${(t.at * w) / 100} ${h}) rotate(90)`} />
          {/each}
        </g>
      </svg>
    {/if}
    <span class="cp-tape-labels" aria-hidden="true">
      <span class="cp-tape-strip" data-glide={pos?.glide} style:transform={ladder ? `translateY(${shift.toFixed(2)}%)` : `translateX(${(-shift).toFixed(2)}%)`}>
        {#each labelsFit ? ticks.filter((t) => t.labelled) : [] as t (t.t)}
          <span class="cp-tape-label" style={ladder ? `top: ${100 - t.at}%` : `left: ${t.at}%`}>{t.label}</span>
        {/each}
      </span>
    </span>
    <span class="cp-value cp-tape-value" style:font-size={boxPx !== px ? `${boxPx}px` : undefined}>{text}</span>
  {/if}
</div>
